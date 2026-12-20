use super::{Stage, State, Target};
use crate::{
    common::*,
    models::{BatchKind, Plan},
};
use anyhow::{ensure, Context, Result};
use regex::Regex;
use serde_json::{json, Value};
use std::{path::Path, sync::LazyLock};

pub(super) fn repository(url: &str) -> Option<String> {
    static GITHUB: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(?:https://github\.com/|git@github\.com:|ssh://git@github\.com(?::22)?/)",
            r"([a-zA-Z0-9-]+/[a-zA-Z0-9_.-]+)/?$"
        ))
        .unwrap()
    });
    let captures = GITHUB.captures(url)?;
    let path = &captures[1];
    let repo = path.strip_suffix(".git").unwrap_or(path);
    (!matches!(repo.split_once('/')?.1, "" | "." | "..")).then(|| repo.to_owned())
}

fn api(dir: &Path, endpoint: &str, args: &[&str], input: Option<&str>) -> Result<String> {
    let mut cmd = subprocess(dir, &["gh", "api", endpoint, "--hostname", "github.com"])?;
    cmd.env("GH_PROMPT_DISABLED", "1").args(args);
    checked_command(cmd, input)
}

pub(super) struct PullRequest {
    repo: String,
    body: String,
    draft: bool,
}

impl PullRequest {
    pub(super) fn new(
        repo: String,
        run: &Path,
        state: &State,
        target: &Target<'_>,
        prefix: &str,
        draft: bool,
    ) -> Result<Self> {
        let complete = state.stage == Stage::Completed;
        let mut changes = Vec::new();
        // Publish only summaries that touch this repository, never the issue description,
        // full plan, model transcripts or test output.
        if complete && run.join("plan.json").is_file() {
            let plan: Plan = load(run.join("plan.json"))?;
            for batch in plan.batches {
                if batch.kind == Some(BatchKind::Verification)
                    || batch
                        .tasks
                        .iter()
                        .all(|id| state.manual_checks.contains_key(id))
                {
                    continue;
                }
                if batch.paths.iter().any(|p| {
                    Path::new(p)
                        .strip_prefix(prefix)
                        .ok()
                        .and_then(Path::to_str)
                        .is_some_and(|local| target.paths.iter().any(|name| name == local))
                }) {
                    changes.push(format!("- {}", batch.summary.trim()));
                }
            }
        }
        if changes.is_empty() {
            changes.extend(target.paths.iter().map(|name| format!("- `{name}`")));
        }
        let mut body = format!("## Changes\n\n{}", changes.join("\n"));
        if !complete {
            body.push_str("\n\nWork in progress. Verification is incomplete.");
        } else if run.join("summary.json").is_file() {
            let summary: Value = load(run.join("summary.json"))?;
            let tests = if state.workspace.single() {
                &summary["tests"]
            } else {
                &summary["tests"]["repositories"][target.alias]
            };
            if let Some(checks) = tests["checks"].as_array() {
                let passed: Vec<_> = checks
                    .iter()
                    .filter(|c| c["exit"] == 0)
                    .filter_map(|c| c["command"].as_str())
                    .map(|cmd| format!("- `{cmd}`"))
                    .collect();
                if !passed.is_empty() {
                    body.push_str(&format!("\n\n## Checks passed\n\n{}", passed.join("\n")));
                }
            }
        }
        Ok(Self {
            repo,
            body: redact(&body),
            draft: draft || !complete,
        })
    }

    pub(super) fn preview(&self) {
        let kind = if self.draft { "Draft PR" } else { "PR" };
        println!(
            "    {kind} → {} (default branch, commit title)\n{}\n",
            self.repo, self.body
        );
    }

    // Query by owner and head so same-named branches in forks cannot match.
    pub(super) fn preflight(&self, dir: &Path, branch: &str) -> Result<Option<String>> {
        let endpoint = format!("repos/{}", self.repo);
        let base = api(dir, &endpoint, &["--jq", ".default_branch"], None)?;
        let base = base.trim();
        ensure!(
            !base.is_empty() && base != "null" && base != branch,
            "Invalid PR base: {base}"
        );
        let owner = self.repo.split_once('/').unwrap().0;
        let result = api(
            dir,
            &format!("{endpoint}/pulls"),
            &[
                "--method",
                "GET",
                "-f",
                "state=all",
                "-f",
                &format!("head={owner}:{branch}"),
                "-f",
                &format!("base={base}"),
            ],
            None,
        )?;
        let pulls: Vec<Value> = serde_json::from_str(&result)?;
        if let Some(pr) = pulls
            .iter()
            .find(|p| p["state"] == "open")
            .or_else(|| pulls.first())
        {
            let url = pr["html_url"]
                .as_str()
                .context("Missing pull request URL")?;
            ensure!(
                pr["state"] == "open",
                "A closed or merged PR exists at {url}. Choose another --branch"
            );
            println!("  [{}] Existing PR: {url}", self.repo);
            return Ok(None);
        }
        Ok(Some(base.to_owned()))
    }

    pub(super) fn create(&self, dir: &Path, head: &str, base: &str, title: &str) -> Result<()> {
        let body =
            json!({"head":head, "base":base, "title":title, "body":self.body, "draft":self.draft});
        let result = api(
            dir,
            &format!("repos/{}/pulls", self.repo),
            &["--method", "POST", "--input", "-"],
            Some(&body.to_string()),
        )?;
        let response: Value = serde_json::from_str(&result)?;
        let url = response["html_url"]
            .as_str()
            .context("Missing pull request URL")?;
        println!("  [{}] Created PR: {url}", self.repo);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_remotes() {
        for url in [
            "https://github.com/org/repo.git",
            "git@github.com:org/repo",
            "ssh://git@github.com/org/repo.git",
        ] {
            assert_eq!(repository(url).as_deref(), Some("org/repo"));
        }
        for url in [
            "https://github.com.example/org/repo.git",
            "/tmp/repo.git",
            "https://github.com/org/..",
        ] {
            assert_eq!(repository(url), None);
        }
    }
}
