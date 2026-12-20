use crate::{
    common::*,
    config,
    models::{Edit, Operation, Plan},
    workspace::Workspace,
};
use anyhow::{bail, ensure, Context, Result};
use glob::Pattern;
use regex::Regex;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
    time::Instant,
};

pub type Files = BTreeMap<String, String>;
pub type Writes = BTreeMap<String, Option<String>>;

pub fn excluded(name: &str, patterns: &[String]) -> bool {
    let s = name.to_lowercase();
    s.split('/').any(|p| {
        matches!(
            p,
            ".git"
                | ".claude"
                | ".gemini"
                | ".codex"
                | ".agents"
                | ".aws"
                | ".ssh"
                | ".bandleader.toml"
                | ".npmrc"
                | ".netrc"
                | ".pypirc"
                | ".gnupg"
                | ".docker"
                | ".gitmodules"
                | ".gitattributes"
                | ".mcp.json"
                | "credentials"
                | "id_rsa"
                | "id_ed25519"
        ) || [".env", "credentials.", "secrets.", ".secrets"]
            .iter()
            .any(|prefix| p.starts_with(*prefix))
    }) || [".key", ".pem", ".p12", ".pfx", ".jks"]
        .iter()
        .any(|suffix| s.ends_with(*suffix))
        || patterns
            .iter()
            .any(|p| Pattern::new(p).map_or(true, |pat| pat.matches(name)))
}

fn paths(work: &Path, args: &[&str]) -> Result<BTreeSet<String>> {
    Ok(git(work, args)?
        .split_terminator('\0')
        .map(str::to_owned)
        .collect())
}

pub fn changed(work: &Path) -> Result<Vec<String>> {
    let mut names = paths(work, &["diff", "--no-renames", "--name-only", "-z", "HEAD"])?;
    names.extend(paths(
        work,
        &["ls-files", "-z", "--others", "--exclude-standard"],
    )?);
    Ok(names.into_iter().collect())
}

// Preserve the original Python json.dumps byte layout for existing resumable checkpoints.
fn quote(s: &str) -> Result<String> {
    let mut quoted = String::new();
    for ch in serde_json::to_string(s)?.encode_utf16() {
        if ch < 127 {
            quoted.push(ch as u8 as char);
        } else {
            quoted.push_str(&format!("\\u{ch:04x}"));
        }
    }
    Ok(quoted)
}

pub fn revision(work: &Path) -> Result<String> {
    let mut entries = Vec::new();
    for name in changed(work)? {
        let path = work.join(&name);
        let info = if path.is_symlink() {
            quote(&format!("@{}", path.read_link()?.display()))?
        } else if path.is_file() {
            let file = safe(work, &name)?;
            format!(
                "[{}, \"{}\"]",
                file.metadata()?.mode(),
                digest(fs::read(file)?)
            )
        } else {
            "null".into()
        };
        entries.push(format!("{}: {info}", quote(&name)?));
    }
    let head = quote(&git(work, &["rev-parse", "HEAD"])?)?;
    Ok(digest(format!("[{head}, {{{}}}]", entries.join(", "))))
}

pub fn source(path: &Path) -> Result<Option<String>> {
    if !path.is_file() || path.metadata()?.len() > 2_000_000 {
        return Ok(None);
    }
    Ok(String::from_utf8(fs::read(path)?)
        .ok()
        .filter(|data| !data.contains('\0') && !PRIVATE.is_match(data)))
}

pub fn sources(work: &Path, exclude: &[String]) -> Result<Files> {
    let mut files = Files::new();
    for name in paths(
        work,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    )? {
        if excluded(&name, exclude) || work.join(&name).is_symlink() {
            continue;
        }
        let path = safe(work, &name)?;
        if let Some(data) = source(&path)? {
            files.insert(name, data);
        }
    }
    Ok(files)
}

pub fn changes(
    work: &Path,
    files: &Files,
    exclude: &[String],
    prefix: &str,
) -> Result<(Vec<String>, String)> {
    let from = format!("--src-prefix=a/{prefix}");
    let to = format!("--dst-prefix=b/{prefix}");
    let names = changed(work)?;
    let new = paths(work, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    let mut diff = String::new();
    for name in &names {
        let path = safe(work, name)?;
        ensure!(
            !excluded(name, exclude)
                && !excluded(&format!("{prefix}{name}"), exclude)
                && (files.contains_key(&format!("{prefix}{name}")) || !path.exists()),
            "Cannot review excluded, oversized or binary change: {name}"
        );
        if new.contains(name) {
            let p = command(
                work,
                &[
                    "git",
                    "diff",
                    "--no-index",
                    "--no-ext-diff",
                    "--no-textconv",
                    &from,
                    &to,
                    "--",
                    "/dev/null",
                    name,
                ],
                120,
                None,
            )?;
            ensure!(matches!(p.code, 0 | 1), "Failed to diff {name}");
            diff.push_str(&p.out);
        } else {
            diff.push_str(&git(
                work,
                &[
                    "--literal-pathspecs",
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    &from,
                    &to,
                    "HEAD",
                    "--",
                    name,
                ],
            )?);
        }
    }
    Ok((
        names
            .into_iter()
            .map(|name| format!("{prefix}{name}"))
            .collect(),
        redact(&diff),
    ))
}

fn openspec(work: &Path, args: &[&str]) -> Result<Value> {
    let mut cmd = vec!["openspec"];
    cmd.extend_from_slice(args);
    cmd.push("--json");
    let data: Value = serde_json::from_str(&checked(work, &cmd)?)?;
    let root = data["root"]["path"]
        .as_str()
        .context("Missing OpenSpec root")?;
    ensure!(
        Path::new(root).canonicalize()? == work,
        "External OpenSpec stores are not supported"
    );
    Ok(data)
}

fn ensure_local(work: &Path) -> Result<()> {
    safe(work, "openspec/config.yaml")?;
    safe(work, "openspec/changes")?;
    openspec(work, &["context"])?;
    Ok(())
}

pub fn prepare(root: &Path, work: &Path, base: &str, change: &str, existing: bool) -> Result<()> {
    git(root, &["worktree", "add", "--detach", text(work)?, base])?;
    let config = safe(root, "openspec/config.yaml")?;
    if config.is_file() {
        atomic(&safe(work, "openspec/config.yaml")?, fs::read(config)?)?;
    }
    fs::create_dir_all(safe(work, "openspec/changes")?)?;
    ensure_local(work)?;
    let rel = format!("openspec/changes/{change}");
    let dest = safe(work, &rel)?;
    if !existing {
        ensure!(!dest.exists(), "Change already exists. Use bandleader run");
        openspec(work, &["new", "change", change, "--schema", "spec-driven"])?;
        return Ok(());
    }
    let src = safe(root, &rel)?;
    let mut snapshot = Files::new();
    for name in walk(&src)? {
        let body = fs::read_to_string(safe(&src, &name)?)?;
        ensure!(
            !excluded(&name, &[]) && !PRIVATE.is_match(&body),
            "Potential private file: {name}"
        );
        snapshot.insert(name, body);
    }
    if dest.is_dir() {
        for name in walk(&dest)? {
            if !snapshot.contains_key(&name) {
                fs::remove_file(safe(&dest, &name)?)?;
            }
        }
    }
    for (name, data) in snapshot {
        atomic(&safe(&dest, &name)?, data)?;
    }
    Ok(())
}

pub fn documents(work: &Path, change: &str, plan: &Plan) -> Result<Writes> {
    let mut updates = Writes::new();
    let spec =
        Regex::new(r"^((proposal|design|tasks)\.md|specs/(?:[a-z0-9][a-z0-9-]*/)+spec\.md)$")?;
    let done = Regex::new(r"(?im)^\s*[-*+]\s+\[x\]\s+(.+)$")?;
    for doc in &plan.documents {
        let name = &doc.path;
        let key = format!("openspec/changes/{change}/{name}");
        ensure!(
            spec.is_match(name) && !updates.contains_key(&key) && !doc.content.trim().is_empty(),
            "Invalid OpenSpec document: {name}"
        );
        if name == "tasks.md" {
            let path = safe(work, &key)?;
            let old = if path.try_exists()? {
                fs::read_to_string(path)?
            } else {
                String::new()
            };
            let checked = |s: &str| {
                done.captures_iter(s)
                    .map(|c| c[1].to_owned())
                    .collect::<Vec<_>>()
            };
            ensure!(
                checked(&old) == checked(&doc.content),
                "Planner cannot alter completed checkboxes"
            );
        }
        updates.insert(key, Some(doc.content.clone()));
    }
    Ok(updates)
}

pub fn progress(work: &Path, change: &str) -> Result<Value> {
    let info = openspec(work, &["instructions", "apply", "--change", change])?;
    ensure!(
        info["schemaName"] == "spec-driven",
        "Expected a spec-driven change"
    );
    Ok(info)
}

pub fn validate_plan(work: &Path, change: &str, plan: &Plan) -> Result<Value> {
    ensure_local(work)?;
    openspec(
        work,
        &[
            "validate",
            change,
            "--type",
            "change",
            "--strict",
            "--no-interactive",
        ],
    )?;
    let data = progress(work, change)?;
    ensure!(
        data["state"] == "ready",
        "OpenSpec change is incomplete or has no pending tasks"
    );
    let pending: Vec<_> = pending_tasks(&data)?.into_keys().collect();
    let mut planned = Vec::new();
    for batch in &plan.batches {
        ensure!(
            !batch.tasks.is_empty() && !batch.summary.trim().is_empty() && !batch.paths.is_empty(),
            "Each batch needs a summary, pending tasks and paths"
        );
        planned.extend_from_slice(&batch.tasks);
        for name in &batch.paths {
            safe(work, name)?;
        }
    }
    planned.sort_unstable();
    ensure!(
        !pending.is_empty() && planned == pending,
        "Expected each pending checkbox exactly once: {pending:?}"
    );
    Ok(data)
}

pub fn pending_tasks(info: &Value) -> Result<BTreeMap<usize, String>> {
    let mut pending = BTreeMap::new();
    for (i, task) in info["tasks"]
        .as_array()
        .context("Missing OpenSpec tasks")?
        .iter()
        .enumerate()
    {
        if !task["done"].as_bool().context("Missing task status")? {
            let description = task["description"]
                .as_str()
                .context("Missing task description")?;
            pending.insert(i + 1, description.to_owned());
        }
    }
    Ok(pending)
}

pub fn mark(work: &Path, change: &str, tasks: &[usize]) -> Result<Writes> {
    let info = progress(work, change)?;
    let name = format!("openspec/changes/{change}/tasks.md");
    let path = safe(work, &name)?;
    let input = fs::read_to_string(&path)?;
    let mut lines: Vec<_> = input.split_inclusive('\n').map(str::to_owned).collect();
    let checkbox = Regex::new(r"^(\s*[-*+]\s+)\[ \]")?;
    for pos in tasks {
        let task = &info["tasks"][pos.checked_sub(1).context("Invalid task index")?];
        let src = task["sourcePath"].as_str().context("Missing task source")?;
        ensure!(
            Path::new(src).canonicalize()? == path && task["done"] == false,
            "Task tracking changed outside Bandleader"
        );
        let i = task["line"]
            .as_u64()
            .and_then(|n| n.checked_sub(1))
            .context("Invalid task line")?;
        let line = lines.get_mut(i as usize).context("Missing task line")?;
        ensure!(checkbox.is_match(line), "Expected pending checkbox");
        *line = checkbox.replace(line, "$1[x]").into_owned();
    }
    Ok(BTreeMap::from([(name, Some(lines.concat()))]))
}

pub fn edits(
    work: &Path,
    files: &Files,
    ops: &[Edit],
    patterns: &[String],
    workspace: &Workspace,
) -> Result<Writes> {
    let mut updates = Writes::new();
    for op in ops {
        let name = &op.path;
        let path = safe(work, name)?;
        let (checkout, local) = workspace.target(work, name)?;
        ensure!(
            !local
                .split('/')
                .next()
                .unwrap_or_default()
                .eq_ignore_ascii_case("openspec")
                && !excluded(name, patterns)
                && !excluded(local, patterns),
            "Protected path: {name}"
        );
        ensure!(
            updates.contains_key(name) || !path.try_exists()? || files.contains_key(name),
            "Cannot edit excluded file: {name}"
        );
        let current = match updates.get(name) {
            Some(v) => v.as_ref(),
            None => files.get(name),
        };
        let next = match (op.action, current) {
            (Operation::Create, None) if op.before.is_empty() => {
                ensure!(
                    command(
                        &checkout,
                        &["git", "check-ignore", "-q", "--", local],
                        120,
                        None
                    )?
                    .code
                        == 1,
                    "Cannot create ignored file: {name}"
                );
                Some(op.after.clone())
            }
            (Operation::Delete, Some(s)) if s == &op.before && op.after.is_empty() => None,
            (Operation::Replace, Some(s))
                if !op.before.is_empty() && s.matches(op.before.as_str()).count() == 1 =>
            {
                Some(s.replacen(op.before.as_str(), &op.after, 1))
            }
            _ => bail!("Unsafe or ambiguous edit: {name}"),
        };
        if let Some(s) = &next {
            ensure!(
                !PRIVATE.is_match(s) && !s.contains('\0') && s.len() <= 2_000_000,
                "Cannot review resulting file: {name}"
            );
        }
        updates.insert(name.clone(), next);
    }
    ensure!(
        updates.iter().any(|(k, v)| v.as_ref() != files.get(k)),
        "No implementation edits or blocker returned"
    );
    Ok(updates)
}

pub fn checks(work: &Path, commands: &[String], timeout: u64) -> Result<Value> {
    let mut results = Vec::new();
    let mut passed = true;
    for cmd in commands {
        println!("  $ {cmd}");
        let args = config::argv(cmd)?;
        let start = Instant::now();
        let p = command(
            work,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            timeout,
            None,
        )?;
        passed = p.code == 0;
        let failure = if passed {
            String::new()
        } else {
            let s = redact(&format!("{}\n{}", p.out, p.err));
            s.chars()
                .skip(s.chars().count().saturating_sub(4000))
                .collect()
        };
        results.push(json!({"command":cmd, "exit":p.code,"seconds":start.elapsed().as_secs_f64(),"failure":failure}));
        if !passed {
            println!("{failure}");
            break;
        }
    }
    Ok(json!({"passed":passed,"checks":results}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_checkpoint_encoding() -> Result<()> {
        let filename = quote("src/тест.txt")?;
        assert_eq!(filename, r#""src/\u0442\u0435\u0441\u0442.txt""#);
        let state = format!(
            r#"[{}, {{{filename}: [33188, "digest"], "x": null}}]"#,
            quote("abcdef\n")?
        );
        assert_eq!(
            digest(state),
            "39fc01c81e9aa7841ed8bf7c38a91b050d89bb8a0fcede68ade74e8a30b9e7e7"
        );
        Ok(())
    }

    #[test]
    fn developer_cannot_change_secrets_plan_or_external_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        std::os::unix::fs::symlink(dir, dir.join("link"))?;
        for path in [
            "../x",
            "/tmp/x",
            ".Git/config",
            "link/x",
            ".bandleader.toml",
            "openspec/tasks.md",
            ".env",
            "private.key",
            "secrets.json",
        ] {
            let op = Edit {
                action: Operation::Create,
                path: path.into(),
                before: String::new(),
                after: "new".into(),
            };
            assert!(
                edits(dir, &Files::new(), &[op], &[], &Workspace::default()).is_err(),
                "{path}"
            );
        }
        let files = Files::from([("code".into(), "same same".into())]);
        let op = Edit {
            action: Operation::Replace,
            path: "code".into(),
            before: "same".into(),
            after: "new".into(),
        };
        assert!(edits(dir, &files, &[op], &[], &Workspace::default()).is_err());
        assert!(!redact("token=example123").contains("example123"));
        assert!(!PRIVATE.is_match("task-20261219-130035-f426c8"));
        Ok(())
    }

    #[test]
    fn planner_cannot_check_off_work() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let plan: Plan = serde_json::from_value(json!({"summary":"skip", "batches":[],
            "documents":[{"path":"tasks.md","content":"- [x] 1.1 skipped"}]}))?;
        assert!(documents(temp.path(), "demo", &plan).is_err());
        Ok(())
    }
}
