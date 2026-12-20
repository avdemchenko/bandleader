use crate::{common::*, models, skills};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use toml::{Table, Value};

pub const ROLES: [&str; 3] = ["planner", "developer", "reviewer"];
const PROVIDERS: [&str; 3] = ["codex", "antigravity", "claude"];
const DEFAULTS: &str = include_str!("defaults.toml");

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub planner: Role,
    pub developer: Role,
    pub reviewer: Role,
    pub checks: Checks,
    pub run: Limits,
    pub skills: Skills,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    pub provider: String,
    pub model: String,
    pub effort: String,
    pub skills: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checks {
    pub setup: Vec<String>,
    pub tests: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub fixes: usize,
    pub timeout: u64,
    pub interview: bool,
    pub audit: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skills {
    pub directories: Vec<String>,
    pub interview: Vec<String>,
    pub audit: Vec<String>,
    pub rules: Vec<Rule>,
    pub exclude: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub paths: Vec<String>,
    pub roles: Vec<String>,
    pub skills: Vec<String>,
}

pub fn name_ok(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.chars().all(|c| c.is_alphanumeric() || "_.:-".contains(c))
}

pub fn argv(cmd: &str) -> Result<Vec<String>> {
    let args = shlex::split(cmd).context("Invalid quoting in check command")?;
    ensure!(
        !args.is_empty() && !PRIVATE.is_match(cmd) && !cmd.chars().any(char::is_control),
        "Expected a single-line check without credentials"
    );
    Ok(args)
}

impl Config {
    pub fn role(&self, name: &str) -> Result<&Role> {
        match name {
            "planner" => Ok(&self.planner),
            "developer" => Ok(&self.developer),
            "reviewer" => Ok(&self.reviewer),
            _ => bail!("Unknown role: {name}"),
        }
    }

    pub fn assign(&mut self, extra: &str) -> Result<()> {
        let (name, skill) = extra
            .split_once(':')
            .context("Use --skill reviewer:skill-name")?;
        ensure!(name_ok(skill), "Invalid skill: {skill}");
        let role = match name {
            "planner" => &mut self.planner,
            "developer" => &mut self.developer,
            "reviewer" => &mut self.reviewer,
            _ => bail!("Unknown role: {name}"),
        };
        role.skills.push(skill.to_owned());
        Ok(())
    }

    pub fn validate(self) -> Result<Self> {
        for name in ROLES {
            let r = self.role(name)?;
            ensure!(
                PROVIDERS.contains(&r.provider.as_str())
                    && name_ok(&r.model)
                    && !matches!(
                        r.model.to_lowercase().as_str(),
                        "auto" | "default" | "opus" | "sonnet" | "haiku" | "opusplan"
                    ),
                "Invalid provider or unpinned model for {name}"
            );
            ensure!(
                matches!(
                    r.effort.as_str(),
                    "" | "none" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra"
                ),
                "Invalid effort for {name}"
            );
        }
        ensure!(
            self.run.fixes <= 10 && self.run.timeout > 0,
            "Expected fixes 0..10 and timeout > 0"
        );
        for rule in &self.skills.rules {
            ensure!(
                !rule.roles.is_empty()
                    && !rule.paths.is_empty()
                    && !rule.skills.is_empty()
                    && rule.roles.iter().all(|s| ROLES.contains(&s.as_str())),
                "Invalid skill rule"
            );
            for pat in &rule.paths {
                glob::Pattern::new(pat)?;
            }
        }
        for pat in &self.skills.exclude {
            glob::Pattern::new(pat)?;
        }
        for cmd in self.checks.setup.iter().chain(&self.checks.tests) {
            argv(cmd)?;
        }
        Ok(self)
    }
}

pub fn config_dir() -> Result<PathBuf> {
    Ok(env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or(home()?.join(".config"))
        .join("bandleader"))
}

fn location(root: Option<&Path>) -> Result<PathBuf> {
    match root {
        Some(dir) => Ok(dir.join(".bandleader.toml")),
        None => Ok(config_dir()?.join("config.toml")),
    }
}

fn read(path: &Path) -> Result<Table> {
    ensure!(
        !path.is_symlink(),
        "Refusing linked config: {}",
        path.display()
    );
    if !path.try_exists()? {
        return Ok(Table::new());
    }
    Ok(toml::from_str(&fs::read_to_string(path)?)?)
}

fn section<'a>(table: &'a mut Table, key: &str) -> Result<&'a mut Table> {
    table
        .entry(key.to_owned())
        .or_insert_with(|| Value::Table(Table::new()))
        .as_table_mut()
        .context("Expected a configuration table")
}

fn merged(project: bool, layer: &Table) -> Result<Config> {
    let mut base: Table = toml::from_str(DEFAULTS)?;
    let global = if project {
        read(&location(None)?)?
    } else {
        Table::new()
    };
    for (key, fields) in global.iter().chain(layer.iter()) {
        section(&mut base, key)?.extend(fields.as_table().context("Expected a table")?.clone());
    }
    let cfg: Config = Value::Table(base).try_into()?;
    cfg.validate()
}

pub fn settings(root: Option<&Path>) -> Result<Config> {
    merged(root.is_some(), &read(&location(root)?)?)
}

pub fn register_skill(path: &Path) -> Result<()> {
    let global = location(None)?;
    let mut values = read(&global)?;
    let mut dirs = merged(false, &values)?.skills.directories;
    let path = text(path)?.to_owned();
    if !dirs.contains(&path) {
        dirs.push(path);
        section(&mut values, "skills")?.insert("directories".into(), Value::try_from(dirs)?);
        atomic(&global, toml::to_string_pretty(&values)?)?;
    }
    Ok(())
}

pub fn member_checks(root: &Path, verify: Vec<String>) -> Result<Checks> {
    let mut checks = suggest(root)?;
    if !verify.is_empty() {
        checks.tests = verify;
    }
    let values = read(&location(Some(root))?)?;
    if let Some(override_checks) = values.get("checks") {
        let mut base = Value::try_from(checks)?;
        base.as_table_mut().unwrap().extend(
            override_checks
                .as_table()
                .context("Expected a checks table")?
                .clone(),
        );
        checks = base.try_into()?;
    }
    ensure!(
        !checks.tests.is_empty(),
        "No checks for {}. Configure [checks] in its .bandleader.toml",
        root.display()
    );
    for cmd in checks.setup.iter().chain(&checks.tests) {
        argv(cmd)?;
    }
    Ok(checks)
}

fn suggest(root: &Path) -> Result<Checks> {
    let mut checks = Checks::default();
    let has = |name: &str| root.join(name).exists();
    if has("package.json") {
        let pkg: serde_json::Value = load(safe(root, "package.json")?)?;
        let manager = if has("pnpm-lock.yaml") {
            checks
                .setup
                .push("env HUSKY=0 pnpm install --frozen-lockfile".into());
            if pkg["scripts"].get("prisma:generate").is_some() {
                checks.setup.push("pnpm prisma:generate".into());
            }
            "pnpm"
        } else if has("yarn.lock") {
            checks
                .setup
                .push("env HUSKY=0 yarn install --frozen-lockfile".into());
            "yarn"
        } else {
            if has("package-lock.json") {
                checks.setup.push("env HUSKY=0 npm ci".into());
            }
            "npm"
        };
        for script in ["test", "lint", "typecheck"] {
            if pkg["scripts"].get(script).is_some() {
                checks.tests.push(format!("{manager} run {script}"));
            }
        }
    } else if has("Cargo.toml") {
        checks.tests.push("cargo test".into());
    } else if has("go.mod") {
        checks.tests.push("go test ./...".into());
    } else if has("pyproject.toml") || has("tests") {
        if has("uv.lock") {
            checks.setup.push("uv sync --frozen".into());
            checks.tests.push("uv run --frozen pytest".into());
        } else {
            checks
                .tests
                .push("python3 -m unittest discover -s tests".into());
        }
    }
    Ok(checks)
}

fn edit_checks(mut checks: Checks) -> Result<Value> {
    for (name, entries) in [("setup", &mut checks.setup), ("tests", &mut checks.tests)] {
        let line = ask(&format!(
            "{name} (separate with ;, '-' clears) [{}]: ",
            entries.join(" ; ")
        ))?;
        if !line.is_empty() {
            *entries = line
                .split(';')
                .map(str::trim)
                .filter(|x| !matches!(*x, "" | "-"))
                .map(str::to_owned)
                .collect();
        }
    }
    ensure!(
        !checks.tests.is_empty(),
        "At least one test command is required"
    );
    Ok(Value::try_from(checks)?)
}

pub fn initialize(root: &Path) -> Result<()> {
    if !safe(root, "openspec")?.is_dir() {
        ensure!(
            confirm("Initialize OpenSpec here with --tools none?")?,
            "OpenSpec required"
        );
        checked(
            root,
            &["openspec", "init", "--tools", "none", "--no-animation"],
        )?;
    }
    let path = location(Some(root))?;
    let mut values = read(&path)?;
    let checks = merged(true, &values)?.checks;
    let checks = if checks.tests.is_empty() {
        suggest(root)?
    } else {
        checks
    };
    values.insert("checks".into(), edit_checks(checks)?);
    merged(true, &values)?;
    let data = toml::to_string_pretty(&values)?;
    println!("{data}");
    if confirm(&format!("Save to {}?", path.display()))? {
        atomic(&path, data)?;
    }
    Ok(())
}

fn choose(label: &str, options: &[&str], current: &str) -> Result<String> {
    for (i, choice) in options.iter().enumerate() {
        println!("  {} {choice}", i + 1);
    }
    let value = ask(&format!("{label} [{current}]: "))?;
    if let Ok(i) = value.parse::<usize>() {
        if i > 0 && i <= options.len() {
            return Ok(options[i - 1].to_owned());
        }
    }
    Ok(if value.is_empty() {
        current.to_owned()
    } else {
        value
    })
}

pub fn configure(root: Option<&Path>) -> Result<()> {
    let path = location(root)?;
    let mut values = read(&path)?;
    let defaults: Config = toml::from_str(DEFAULTS)?;
    loop {
        let cfg = merged(root.is_some(), &values)?;
        println!("\nBANDLEADER  {}", path.display());
        for (i, name) in ROLES.iter().enumerate() {
            let r = cfg.role(name)?;
            println!(
                "{} {name}  {}  {}  {}  {}",
                i + 1,
                r.provider,
                r.model,
                r.effort,
                r.skills.join(", ")
            );
        }
        println!(
            "4 Skills   5 Commands   6 Limits & optional stages   7 Doctor   S Save   Q Cancel"
        );
        let answer = ask("> ")?.to_lowercase();
        match answer.as_str() {
            "q" => return Ok(()),
            "s" => {
                atomic(&path, toml::to_string_pretty(&values)?)?;
                println!("Saved {}", path.display());
                return Ok(());
            }
            "1" | "2" | "3" => {
                let name = ROLES[answer.parse::<usize>()? - 1];
                let current = cfg.role(name)?;
                let provider = choose("Provider", &PROVIDERS, &current.provider)?;
                let index = PROVIDERS
                    .iter()
                    .position(|p| *p == provider)
                    .context("Unknown provider")?;
                let default = if current.provider == provider {
                    current
                } else {
                    defaults.role(ROLES[index])?
                };
                let catalog = models::catalog(&provider).unwrap_or_default();
                let ids: Vec<_> = catalog.iter().map(String::as_str).collect();
                let model = choose("Model ID", &ids, &default.model)?;
                let effort = choose("Effort ('-' for CLI default)", &[], &default.effort)?;
                let role = section(&mut values, name)?;
                role.insert("provider".into(), Value::String(provider));
                role.insert("model".into(), Value::String(model));
                role.insert(
                    "effort".into(),
                    Value::String(if effort == "-" { String::new() } else { effort }),
                );
            }
            "4" => {
                skills::list(root, &cfg)?;
                let stage = choose(
                    "Role or stage",
                    &["planner", "developer", "reviewer", "interview", "audit"],
                    "developer",
                )?;
                let (table, key) = match stage.as_str() {
                    "interview" | "audit" => ("skills", stage.as_str()),
                    name if ROLES.contains(&name) => (name, "skills"),
                    _ => continue,
                };
                let names = ask("Comma-separated skills ('-' clears): ")?;
                if !names.is_empty() {
                    let list: Vec<_> = names
                        .split(',')
                        .map(str::trim)
                        .filter(|s| *s != "-")
                        .collect();
                    section(&mut values, table)?.insert(key.into(), Value::try_from(list)?);
                }
            }
            "5" => {
                values.insert("checks".into(), edit_checks(cfg.checks)?);
            }
            "6" => {
                let mut limits = cfg.run;
                limits.fixes = choose("fixes", &[], &limits.fixes.to_string())?.parse()?;
                limits.timeout = choose("timeout", &[], &limits.timeout.to_string())?.parse()?;
                for (name, flag) in [
                    ("interview", &mut limits.interview),
                    ("audit", &mut limits.audit),
                ] {
                    if confirm(&format!("Toggle {name} (now {flag})?"))? {
                        *flag = !*flag;
                    }
                }
                values.insert("run".into(), Value::try_from(limits)?);
            }
            "7" => {
                models::doctor(&cfg)?;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_rules() -> Result<()> {
        let values: Table = toml::from_str(
            r#"
            [developer]
            effort = "medium"
            [[skills.rules]]
            paths = ["src/**"]
            roles = ["developer"]
            skills = ["style"]
        "#,
        )?;
        let config: Config = toml::from_str(&toml::to_string_pretty(&merged(false, &values)?)?)?;
        let cfg = config.validate()?;
        let paths = ["src/a/b.rs".to_owned()];
        assert_eq!(cfg.developer.effort, "medium");
        assert_eq!(
            skills::select(&cfg, "developer", "implementation", Some(&paths))?,
            vec!["style"]
        );
        assert!(skills::select(&cfg, "reviewer", "review", Some(&paths))?.is_empty());
        assert!(argv("check --token private_value").is_err());
        Ok(())
    }
}
