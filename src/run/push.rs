//! Explicit publication of a checkpoint. Keep the worktree, its index and run state resumable.
use super::{latest, Stage, State};
use crate::{common::*, config::Config, linear::Issue, project, PushOptions};
use anyhow::{ensure, Context, Result};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

mod github;

fn defaults(run: &Path, change: &str) -> Result<(String, String)> {
    let file = run.join("linear.json");
    if !file.try_exists()? {
        return Ok((format!("feature/{change}"), format!("Implement {change}")));
    }
    let issue: Issue = load(file)?;
    let title = issue.title.lines().next().unwrap_or_default().trim();
    let slug = title
        .split(['(', '[', ':'])
        .next()
        .unwrap_or_default()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .take(5)
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    let branch = if slug.is_empty() {
        format!("feature/{change}")
    } else {
        format!("feature/{}-{slug}", issue.id)
    };
    Ok((branch, format!("{}: {title}", issue.id)))
}

fn origin(dir: &Path) -> Result<String> {
    let urls = git(dir, &["remote", "get-url", "--push", "--all", "origin"])?;
    ensure!(
        urls.lines().count() == 1,
        "Expected one push URL for origin"
    );
    let url = urls.trim_end();
    ensure!(
        !PRIVATE.is_match(url)
            && !url.contains(['?', '#'])
            && !url
                .split_once("://")
                .is_some_and(|(scheme, address)| scheme != "ssh" && address.contains('@')),
        "Use an origin URL without embedded credentials"
    );
    Ok(url.to_owned())
}

struct Target<'a> {
    alias: &'a str,
    dir: PathBuf,
    base: &'a str,
    url: String,
    paths: Vec<String>,
    pr: Option<github::PullRequest>,
}

impl Target<'_> {
    fn network(&self, args: &[&str]) -> Result<String> {
        let mut cmd = subprocess(&self.dir, &["git"])?;
        cmd.args(args);
        if let Some(socket) = env::var_os("SSH_AUTH_SOCK") {
            cmd.env("SSH_AUTH_SOCK", socket);
        }
        checked_command(cmd, None)
    }

    fn prepare(&self, reference: &str, message: &str) -> Result<Option<String>> {
        // Seed a private index from the pinned commit, never from the user's staged files.
        let temp = tempfile::tempdir()?;
        let index = |args: &[&str], input: Option<&str>| {
            let mut cmd = subprocess(&self.dir, &["git", "-c", "core.hooksPath=/dev/null"])?;
            cmd.env("GIT_INDEX_FILE", temp.path().join("index"))
                .args(args);
            checked_command(cmd, input)
        };
        index(&["read-tree", self.base], None)?;
        let names = self.paths.join("\0") + "\0";
        index(
            &["update-index", "--add", "--remove", "-z", "--stdin"],
            Some(&names),
        )?;
        let tree = index(&["write-tree"], None)?;
        let tree = tree.trim();

        // Check the push URL specifically, since origin may fetch from a different server.
        let remote = self.network(&["ls-remote", "--refs", "--", &self.url, reference])?;
        if let Some(oid) = remote.split_whitespace().next() {
            ensure!(
                oid.len() == self.base.len() && oid.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid remote commit ID"
            );
            let existing = git(&self.dir, &["show", "-s", "--format=%T %P", oid]);
            ensure!(
                existing.is_ok_and(|s| s.trim() == format!("{tree} {}", self.base)),
                "{reference} already exists with a different or unknown commit. Choose another --branch"
            );
            println!("  [{}] Already published at {oid}", self.alias);
            return Ok(None);
        }
        let commit = git(
            &self.dir,
            &["commit-tree", tree, "-p", self.base, "-m", message],
        )?;
        Ok(Some(commit.trim().to_owned()))
    }

    fn publish(&self, reference: &str, commit: &str) -> Result<()> {
        ensure!(
            origin(&self.dir)? == self.url,
            "Origin changed during confirmation"
        );
        // An empty expected value requires a nonexistent ref, even if another push raced us.
        self.network(&[
            "push",
            "--no-follow-tags",
            "--recurse-submodules=no",
            &format!("--force-with-lease={reference}:"),
            "origin",
            &format!("{commit}:{reference}"),
        ])?;
        println!("  [{}] Pushed {commit} to {reference}", self.alias);
        Ok(())
    }
}

pub(super) fn run(dir: &Path, options: PushOptions) -> Result<()> {
    let run = latest(dir)?;
    ensure!(
        !run.join("pending.json").try_exists()?,
        "Incomplete checkpoint. Run bandleader resume first"
    );
    let state: State = load(run.join("state.json"))?;
    state.check_revision()?;
    let config: Config = toml::from_str(&fs::read_to_string(run.join("config.toml"))?)?;
    let (default_branch, message) = defaults(&run, &state.change)?;
    let branch = options.branch.unwrap_or(default_branch);
    let reference = format!("refs/heads/{branch}");
    ensure!(
        !branch.starts_with(['-', '/'])
            && !branch.starts_with("refs/")
            && !PRIVATE.is_match(&branch)
            && !PRIVATE.is_match(&message)
            && git(&state.worktree, &["check-ref-format", &reference]).is_ok(),
        "Invalid branch or sensitive publication details"
    );
    println!(
        "{} · {:?} → origin/{branch}\nCommit: {}",
        state.change,
        state.stage,
        redact(&message)
    );
    if state.stage != Stage::Completed {
        println!("Warning: this run is unfinished. Publishing a snapshot does not complete review or acceptance.");
    }
    let mut targets = Vec::new();
    for (alias, prefix, base) in state.workspace.targets(&state.base) {
        let dir = state.worktree.join(prefix);
        let mut paths = project::changed(&dir)?;
        paths.retain(|name| {
            !name
                .split('/')
                .next()
                .unwrap()
                .eq_ignore_ascii_case("openspec")
        });
        if paths.is_empty() {
            continue;
        }
        for name in &paths {
            let path = safe(&dir, name)?;
            let exclude = &config.skills.exclude;
            ensure!(
                !project::excluded(name, exclude)
                    && !project::excluded(&format!("{prefix}/{name}"), exclude)
                    && (!path.try_exists()? || project::source(&path)?.is_some()),
                "Cannot publish excluded, oversized or binary change: {name}"
            );
        }
        let url = origin(&dir).with_context(|| format!("[{alias}] Check origin"))?;
        println!("  [{alias}] {url} · {} files", paths.len());
        for path in &paths {
            println!("    {}", redact(path));
        }
        let mut target = Target {
            alias,
            dir,
            base,
            url,
            paths,
            pr: None,
        };
        if !options.no_pr {
            if let Some(repo) = github::repository(&target.url) {
                let pr =
                    github::PullRequest::new(repo, &run, &state, &target, prefix, options.draft)?;
                pr.preview();
                target.pr = Some(pr);
            } else {
                println!("    Branch only (not a github.com origin)");
            }
        }
        targets.push(target);
    }
    ensure!(!targets.is_empty(), "No feature changes to publish");
    let prompt = if targets.iter().any(|t| t.pr.is_some()) {
        "Push these changes and open any missing GitHub pull requests?"
    } else {
        "Create commits and push these files to the listed repositories?"
    };
    if options.preview || !confirm(prompt)? {
        return Ok(());
    }

    // No cross-repository Git transaction exists. Check every target before the first push.
    state.check_revision()?;
    let mut pending = Vec::new();
    let mut requests = Vec::new();
    for target in &targets {
        if let Some(commit) = target
            .prepare(&reference, &message)
            .with_context(|| format!("[{}] Could not prepare push", target.alias))?
        {
            pending.push((target, commit));
        }
        if let Some(pr) = &target.pr {
            if let Some(base) = pr.preflight(&target.dir, &branch).with_context(|| {
                format!(
                    "[{}] Check GitHub CLI access or use --no-pr for branches only",
                    target.alias
                )
            })? {
                requests.push((target, pr, base));
            }
        }
    }
    state.check_revision()?;
    for (target, commit) in pending {
        target.publish(&reference, &commit).with_context(|| {
            format!(
                "[{}] Push failed. Retry the same command to skip matching published commits",
                target.alias
            )
        })?;
    }
    for (target, pr, base) in requests {
        pr.create(&target.dir, &branch, &base, &message)
            .with_context(|| {
                format!(
                    "[{}] Branch published. Retry the same command to create missing pull requests",
                    target.alias
                )
            })?;
    }
    Ok(())
}
