use crate::{
    common::*,
    config::{self, Config, ROLES},
    Skill,
};
use anyhow::{ensure, Context, Result};
use glob::{glob, Pattern};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

type Catalog = BTreeMap<String, PathBuf>;

fn expand(path: &str) -> Result<PathBuf> {
    Ok(match path.strip_prefix("~/") {
        Some(rest) => home()?.join(rest),
        None => PathBuf::from(path),
    })
}

fn matching(dir: &Path, suffix: &str) -> Result<Vec<PathBuf>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let pattern = format!("{}/{suffix}", Pattern::escape(text(dir)?));
    let mut paths = glob(&pattern)?.collect::<std::result::Result<Vec<_>, _>>()?;
    paths.sort();
    Ok(paths)
}

fn discover(root: Option<&Path>, cfg: &Config) -> Result<Catalog> {
    let user = home()?;
    let mut dirs: Vec<_> = [
        ".agents/skills",
        ".codex/skills",
        ".claude/skills",
        ".gemini/config/skills",
        ".gemini/antigravity-cli/skills",
        ".gemini/skills",
    ]
    .iter()
    .map(|p| user.join(p))
    .collect();
    dirs.push(config::config_dir()?.join("skills"));
    if let Some(root) = root {
        dirs.extend([root.join(".agents/skills"), root.join(".claude/skills")]);
    }
    for cache in [".codex/plugins/cache", ".claude/plugins/cache"] {
        dirs.extend(matching(&user.join(cache), "*/*/*/skills")?);
    }
    dirs.extend(matching(&user.join(".gemini/config/plugins"), "*/skills")?);
    for extra in &cfg.skills.directories {
        dirs.push(expand(extra)?);
    }
    let mut found = Catalog::new();
    for folder in dirs {
        ensure!(folder.is_absolute(), "Skill directories must be absolute");
        let files = if folder.join("SKILL.md").is_file() {
            vec![folder.join("SKILL.md")]
        } else {
            matching(&folder, "*/SKILL.md")?
        };
        for file in files {
            let path = file.parent().context("Bad skill path")?.canonicalize()?;
            if found.values().any(|p| p == &path) {
                continue;
            }
            let mut name = path
                .file_name()
                .context("Bad skill name")?
                .to_string_lossy()
                .to_string();
            if found.contains_key(&name) {
                name.push('-');
                name.push_str(&digest(text(&path)?)[..8]);
            }
            found.insert(name, path);
        }
    }
    Ok(found)
}

pub fn list(root: Option<&Path>, cfg: &Config) -> Result<()> {
    for (name, folder) in discover(root, cfg)? {
        println!("{name:30} {}", folder.display());
    }
    Ok(())
}

pub fn manage(action: Skill, root: Option<&Path>) -> Result<()> {
    let cfg = config::settings(root)?;
    match action {
        Skill::List => list(root, &cfg),
        Skill::Show { name } => {
            let found = discover(root, &cfg)?;
            let folder = found.get(&name).context("Unknown skill")?;
            println!("{}", fs::read_to_string(safe(folder, "SKILL.md")?)?);
            Ok(())
        }
        Skill::Add { path } => {
            let path = expand(text(&path)?)?.canonicalize()?;
            ensure!(
                safe(&path, "SKILL.md")?.is_file()
                    && path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(config::name_ok),
                "Expected a local skill directory containing SKILL.md"
            );
            config::register_skill(&path)?;
            println!(
                "Registered {}. Assign it with bandleader config.",
                path.display()
            );
            Ok(())
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Entry {
    name: String,
    path: PathBuf,
    native: bool,
    files: BTreeMap<String, String>,
    roles: Vec<String>,
}
type Manifest = BTreeMap<String, Entry>;

pub fn select(
    cfg: &Config,
    role: &str,
    stage: &str,
    paths: Option<&[String]>,
) -> Result<Vec<String>> {
    let mut names = cfg.role(role)?.skills.clone();
    if stage == "interview" || (paths.is_none() && role == "planner" && cfg.run.interview) {
        names.extend(cfg.skills.interview.clone());
    }
    if stage == "audit" || (paths.is_none() && role == "reviewer" && cfg.run.audit) {
        names.extend(cfg.skills.audit.clone());
    }
    for rule in &cfg.skills.rules {
        if !rule.roles.iter().any(|r| r == role) {
            continue;
        }
        if let Some(paths) = paths {
            let patterns = rule
                .paths
                .iter()
                .map(|p| Pattern::new(p))
                .collect::<Result<Vec<_>, _>>()?;
            if !paths
                .iter()
                .any(|path| patterns.iter().any(|pat| pat.matches(path)))
            {
                continue;
            }
        }
        names.extend(rule.skills.clone());
    }
    let mut seen = std::collections::HashSet::new();
    names.retain(|name| seen.insert(name.clone()));
    Ok(names)
}

pub fn snapshot(root: &Path, cfg: &Config, run: &Path) -> Result<()> {
    let found = discover(Some(root), cfg)?;
    let mut manifest = Manifest::new();
    let native_only = Regex::new(r"(?m)^disable-model-invocation:\s*true\s*$")?;
    for role in ROLES {
        let provider = &cfg.role(role)?.provider;
        for reference in select(cfg, role, "", None)? {
            let native = reference.starts_with("native:");
            let name = if native {
                reference
                    .strip_prefix(&format!("native:{provider}:"))
                    .context("Incompatible native skill")?
            } else {
                reference.as_str()
            };
            let src = found
                .get(name)
                .with_context(|| format!("Missing skill: {name}"))?;
            ensure!(
                config::name_ok(name)
                    && (!native || src.file_name().and_then(|s| s.to_str()) == Some(name)),
                "Invalid or ambiguous skill: {name}"
            );
            if let Some(entry) = manifest.get_mut(&reference) {
                entry.roles.push(role.into());
                continue;
            }
            let mut files = BTreeMap::new();
            for rel in walk(src)? {
                let p = safe(src, &rel)?;
                let data = fs::read(&p)?;
                ensure!(
                    !p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .starts_with(".env")
                        && !rel.ends_with(".pem")
                        && !rel.ends_with(".key")
                        && !PRIVATE.is_match(&String::from_utf8_lossy(&data)),
                    "Unsafe skill resource: {rel}"
                );
                files.insert(rel, digest(data));
            }
            ensure!(files.contains_key("SKILL.md"), "Missing SKILL.md");
            if !native {
                let body = fs::read_to_string(src.join("SKILL.md"))?;
                ensure!(
                    !native_only.is_match(&body),
                    "{name} requires explicit native invocation"
                );
            }
            manifest.insert(
                reference.clone(),
                Entry {
                    name: name.into(),
                    native,
                    path: src.clone(),
                    files,
                    roles: vec![role.into()],
                },
            );
        }
    }
    if !manifest.is_empty() {
        for (name, entry) in &manifest {
            println!(
                "{name} {:?} {} {}",
                entry.roles,
                entry.path.display(),
                &digest(serde_json::to_vec(&entry.files)?)[..12]
            );
            for path in entry.files.keys() {
                println!("  {path}");
            }
        }
        ensure!(
            confirm("Trust these skill sources and resources for this run?")?,
            "Skills not approved"
        );
    }
    dump(run.join("skills.json"), &manifest)
}

pub fn materialize(
    run: &Path,
    workspace: &Path,
    names: &[String],
    provider: &str,
) -> Result<(Vec<Value>, String)> {
    let manifest: Manifest = load(run.join("skills.json"))?;
    let mut portable = Vec::new();
    let mut native = String::new();
    for reference in names {
        let entry = manifest.get(reference).context("Unapproved skill")?;
        let name = &entry.name;
        ensure!(config::name_ok(name), "Invalid skill name");
        let dest = if entry.native {
            ensure!(native.is_empty(), "Only one native skill per call");
            native = format!("{}{name}", if provider == "codex" { "$" } else { "/" });
            workspace
                .join(if provider == "claude" {
                    ".claude"
                } else {
                    ".agents"
                })
                .join("skills")
                .join(name)
        } else {
            workspace.join("skill-resources").join(name)
        };
        for (rel, hash) in &entry.files {
            let data = fs::read(safe(&entry.path, rel)?)?;
            ensure!(
                digest(&data) == *hash,
                "Skill changed after approval: {reference}/{rel}"
            );
            atomic(&safe(&dest, rel)?, data)?;
        }
        if !entry.native {
            portable.push(
                json!({"name":name, "instructions":fs::read_to_string(dest.join("SKILL.md"))?,
                                 "resources":dest.strip_prefix(workspace)?}),
            );
        }
    }
    Ok((portable, native))
}
