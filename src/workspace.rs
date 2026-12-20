//! One parent worktree holds OpenSpec. Selected child worktrees retain their own Git histories.
use crate::{
    common::*,
    config::{self, Checks},
    models::Plan,
    project::{self, Files},
};
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct Registry {
    #[serde(rename = "reposDir", default = "default_dir")]
    directory: String,
    repositories: Vec<Registration>,
}

fn default_dir() -> String {
    "repos".into()
}

#[derive(Deserialize)]
struct Registration {
    alias: String,
    name: String,
    path: String,
    #[serde(default, rename = "verifyCommands")]
    verify: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Member {
    alias: String,
    path: String,
    base: String,
    checks: Checks,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Workspace(Vec<Member>);

impl Workspace {
    pub fn single(&self) -> bool {
        self.0.is_empty()
    }

    // The parent of a multi-repository run owns the plan, never the feature commits.
    pub fn targets<'a>(&'a self, base: &'a str) -> Vec<(&'a str, &'a str, &'a str)> {
        if self.single() {
            return vec![("root", "", base)];
        }
        self.0
            .iter()
            .map(|m| (m.alias.as_str(), m.path.as_str(), m.base.as_str()))
            .collect()
    }

    pub fn select(root: &Path, aliases: &[String], issue: Option<&str>) -> Result<Self> {
        let registry = safe(root, "repos.json")?;
        if aliases.is_empty() && (issue.is_none() || !registry.exists()) {
            return Ok(Self::default());
        }
        let reg: Registry = load(registry)?;
        safe(root, &reg.directory)?;
        let mut members = vec![];
        let mut seen = BTreeSet::new();
        let mut found = BTreeSet::new();
        let mut available = vec![];
        let words: BTreeSet<_> = issue
            .unwrap_or_default()
            .split(|c: char| !c.is_alphanumeric() && !"-_.".contains(c))
            .map(|s| s.trim_end_matches('.'))
            .collect();
        for item in reg.repositories {
            ensure!(
                config::name_ok(&item.alias) && seen.insert(item.alias.clone()),
                "Invalid or duplicate repo alias: {}",
                item.alias
            );
            available.push(item.alias.clone());
            if aliases.is_empty() {
                if !words.contains(item.name.as_str()) {
                    continue;
                }
            } else if !aliases.contains(&item.alias) {
                continue;
            }
            let dir = safe(root, &item.path)?;
            ensure!(
                dir.parent() == Some(root.join(&reg.directory).as_path()) && !item.name.is_empty(),
                "Invalid repository path: {}",
                item.path
            );
            ensure!(
                found.insert(dir.clone()),
                "Duplicate repository path: {}",
                item.path
            );
            ensure!(
                dir.join(".git").exists() && !dir.join(".git").is_symlink(),
                "Missing independent checkout for {} at {}",
                item.alias,
                dir.display()
            );
            ensure!(
                Path::new(git(&dir, &["rev-parse", "--show-toplevel"])?.trim_end())
                    .canonicalize()?
                    == dir,
                "{} is not a Git root",
                item.path
            );
            let base = git(&dir, &["rev-parse", "--verify", "HEAD"])?
                .trim()
                .to_owned();
            let checks = config::member_checks(&dir, item.verify)?;
            members.push(Member {
                alias: item.alias,
                path: item.path,
                base,
                checks,
            });
        }
        ensure!(
            aliases.iter().all(|s| seen.contains(s)) && !members.is_empty(),
            "Select repositories with --repo <alias,alias>. Available: {}",
            available.join(", ")
        );
        Ok(Self(members))
    }

    pub fn prepare(&self, root: &Path, work: &Path) -> Result<()> {
        for member in &self.0 {
            let dest = safe(work, &member.path)?;
            ensure!(
                !dest.try_exists()?
                    && command(
                        work,
                        &["git", "check-ignore", "-q", "--", &member.path],
                        30,
                        None
                    )?
                    .code
                        == 0,
                "The parent must ignore the child path {} in its committed .gitignore",
                member.path
            );
            let source = safe(root, &member.path)?;
            git(
                &source,
                &["worktree", "add", "--detach", text(&dest)?, &member.base],
            )?;
        }
        Ok(())
    }

    pub fn verify(&self, work: &Path) -> Result<()> {
        for member in &self.0 {
            let dir = safe(work, &member.path)?;
            ensure!(
                dir.join(".git").is_file()
                    && !dir.join(".git").is_symlink()
                    && git(&dir, &["rev-parse", "HEAD"])?.trim() == member.base,
                "Restore the detached worktree for {} before resuming",
                member.alias
            );
        }
        Ok(())
    }

    pub fn revision(&self, work: &Path) -> Result<String> {
        let root = project::revision(work)?;
        if self.single() {
            return Ok(root);
        }
        self.verify(work)?;
        let mut parts = vec![root];
        for member in &self.0 {
            parts.push(project::revision(&safe(work, &member.path)?)?);
        }
        Ok(digest(serde_json::to_vec(&parts)?))
    }

    pub fn summary(&self, work: &Path) -> Value {
        Value::Array(self.0.iter().map(|m| json!({"alias":m.alias,"path":m.path,"base":m.base,"worktree":work.join(&m.path)})).collect())
    }

    pub fn sources(&self, work: &Path, exclude: &[String]) -> Result<Files> {
        let mut files = project::sources(work, exclude)?;
        for m in &self.0 {
            for (path, body) in project::sources(&safe(work, &m.path)?, exclude)? {
                let key = format!("{}/{path}", m.path);
                if !project::excluded(&key, exclude) {
                    files.insert(key, body);
                }
            }
        }
        Ok(files)
    }

    pub fn changes(
        &self,
        work: &Path,
        files: &Files,
        exclude: &[String],
    ) -> Result<(Vec<String>, String)> {
        let (mut paths, mut diff) = project::changes(work, files, exclude, "")?;
        for m in &self.0 {
            let (names, patch) = project::changes(
                &safe(work, &m.path)?,
                files,
                exclude,
                &format!("{}/", m.path),
            )?;
            paths.extend(names);
            diff.push_str(&patch);
        }
        Ok((paths, diff))
    }

    pub fn changed(&self, work: &Path) -> Result<Vec<String>> {
        let mut paths = project::changed(work)?;
        for m in &self.0 {
            paths.extend(
                project::changed(&safe(work, &m.path)?)?
                    .into_iter()
                    .map(|p| format!("{}/{p}", m.path)),
            );
        }
        Ok(paths)
    }

    pub fn target<'a>(&self, work: &Path, path: &'a str) -> Result<(PathBuf, &'a str)> {
        if self.single() {
            return Ok((work.to_owned(), path));
        }
        for m in &self.0 {
            if let Some(local) = path.strip_prefix(&m.path).and_then(|s| s.strip_prefix('/')) {
                let dir = safe(work, &m.path)?;
                safe(&dir, local)?;
                ensure!(
                    !local
                        .split('/')
                        .next()
                        .unwrap_or("")
                        .eq_ignore_ascii_case("openspec"),
                    "Protected path: {path}"
                );
                return Ok((dir, local));
            }
        }
        anyhow::bail!("Path outside selected repositories: {path}")
    }

    pub fn validate_plan(&self, work: &Path, change: &str, plan: &Plan) -> Result<Value> {
        for path in plan.batches.iter().flat_map(|b| &b.paths) {
            self.target(work, path)?;
        }
        project::validate_plan(work, change, plan)
    }

    pub fn checks(&self, work: &Path, root: &Checks, setup: bool, timeout: u64) -> Result<Value> {
        let run = |dir: &Path, checks: &Checks| {
            project::checks(
                dir,
                if setup { &checks.setup } else { &checks.tests },
                timeout,
            )
        };
        let mut result = run(work, root)?;
        if self.single() {
            return Ok(result);
        }
        result["repositories"] = json!({});
        for m in &self.0 {
            if result["passed"] != true {
                break;
            }
            println!("  [{}] {}", m.alias, m.path);
            let outcome = run(&safe(work, &m.path)?, &m.checks)?;
            result["passed"] = outcome["passed"].clone();
            result["repositories"][&m.alias] = outcome;
        }
        Ok(result)
    }
}
