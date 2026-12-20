use crate::{
    common::*,
    config::{self, Config},
    linear::Issue,
    models::{self, Batch, BatchKind, Implementation, Plan, Questions, Review},
    project::{self, Writes},
    skills,
    workspace::Workspace,
    Action,
};
use anyhow::{bail, ensure, Context, Result};
use regex::Regex;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

mod push;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum Stage {
    Setup,
    Baseline,
    Interview,
    Answer,
    Plan,
    Validate,
    Approve,
    Implementation,
    Tests,
    Review,
    Audit,
    Acceptance,
    Finalize,
    Completed,
    Failed,
    Cancelled,
}

impl Stage {
    fn terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

#[derive(Serialize, Deserialize)]
struct State {
    id: String,
    change: String,
    task: String,
    base: String,
    worktree: PathBuf,
    #[serde(default)]
    workspace: Workspace,
    stage: Stage,
    batch: usize,
    fixes: usize,
    version: usize,
    round: usize,
    feedback: Option<String>,
    revision: String,
    started: f64,
    events: Vec<Value>,
    #[serde(default)]
    approved_revision: Option<String>,
    #[serde(default)]
    review_fix: bool,
    #[serde(default)]
    manual_checks: BTreeMap<usize, String>,
}

#[derive(Serialize, Deserialize)]
struct Write {
    previous: Option<String>,
    content: Option<String>,
}

#[derive(Deserialize)]
struct Pending {
    state: State,
    writes: BTreeMap<String, Write>,
}

fn now() -> Result<f64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs_f64())
}

fn storage(root: &Path) -> Result<PathBuf> {
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or(home()?.join(".local/share"));
    let name = root
        .file_name()
        .context("Invalid repository path")?
        .to_string_lossy();
    Ok(data
        .join("bandleader/projects")
        .join(format!("{name}-{}", &digest(text(root)?)[..12])))
}

fn latest(dir: &Path) -> Result<PathBuf> {
    let id = fs::read_to_string(dir.join("latest")).context("No runs in this repository")?;
    safe(&dir.join("runs"), id.trim())
}

fn hash_file(path: &Path) -> Result<Option<String>> {
    if path.try_exists()? {
        Ok(Some(digest(fs::read(path)?)))
    } else {
        Ok(None)
    }
}

fn recover(run: &Path) -> Result<State> {
    let path = run.join("pending.json");
    if !path.try_exists()? {
        return load(run.join("state.json"));
    }
    let Pending { mut state, writes } = load(&path)?;
    state.workspace.verify(&state.worktree)?;
    for (name, edit) in writes {
        let path = safe(&state.worktree, &name)?;
        let current = hash_file(&path)?;
        let target = edit.content.as_ref().map(digest);
        if current == target {
            continue;
        }
        ensure!(
            current == edit.previous,
            "Partial write conflicts with {name}. Inspect pending.json."
        );
        if let Some(content) = edit.content {
            atomic(&path, content)?;
        } else {
            fs::remove_file(path)?;
        }
    }
    state.revision = state.workspace.revision(&state.worktree)?;
    dump(run.join("state.json"), &state)?;
    fs::remove_file(path)?;
    Ok(state)
}

fn start(root: &Path, dir: &Path, action: Action) -> Result<()> {
    let preview = matches!(action, Action::Linear { preview: true, .. });
    if !preview && dir.join("latest").try_exists()? {
        let previous: State = load(latest(dir)?.join("state.json"))?;
        ensure!(
            previous.stage.terminal(),
            "An active run exists. Use bandleader resume or cancel."
        );
    }
    let id = format!(
        "{}-{}",
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros(),
        std::process::id()
    );
    let mut imported = None;
    let (change, task, existing, extras, repos) = match action {
        Action::Linear {
            issue,
            file,
            repo,
            skill,
            ..
        } => {
            let key = issue.to_ascii_uppercase();
            let linear = Issue::read(&key, file.as_deref())?;
            let task = linear.task();
            imported = Some(linear);
            (key.to_ascii_lowercase(), task, false, skill, repo)
        }
        Action::New {
            task,
            id: change,
            skill,
            repo,
        } => (
            change.unwrap_or_else(|| format!("task-{id}")),
            task.trim().to_owned(),
            false,
            skill,
            repo,
        ),
        Action::Run {
            change,
            skill,
            repo,
        } => {
            let task = format!("Implement existing OpenSpec change {change}");
            (change, task, true, skill, repo)
        }
        _ => unreachable!(),
    };
    ensure!(
        Regex::new("^[a-z][a-z0-9-]*$")?.is_match(&change) && change != "archive",
        "Use a lowercase kebab-case change ID"
    );
    ensure!(
        !task.is_empty() && !PRIVATE.is_match(&task),
        "Empty or potentially sensitive task"
    );
    let mut cfg = config::settings(Some(root))?;
    for extra in extras {
        cfg.assign(&extra)?;
    }
    let workspace = Workspace::select(root, &repos, imported.as_ref().map(|_| task.as_str()))?;
    if preview {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({"issue":imported,"change":change,"repositories":workspace,"checks":cfg.checks,"root":root})
            )?
        );
        return Ok(());
    }
    ensure!(
        !workspace.single() || (!cfg.checks.tests.is_empty() && safe(root, "openspec")?.is_dir()),
        "Run bandleader init first"
    );
    let source = safe(root, &format!("openspec/changes/{change}"))?;
    ensure!(
        if existing {
            source.is_dir()
        } else {
            !source.exists()
        },
        "Missing or conflicting change {change}"
    );
    if let Some(issue) = &imported {
        println!("{}", redact(&issue.task()));
    }
    if !workspace.single() {
        println!(
            "Selected child repositories, pinned HEADs and checks:\n{}",
            serde_json::to_string_pretty(&workspace)?
        );
    }
    let config = toml::to_string_pretty(&cfg)?;
    println!("Base: HEAD. Only the selected change and OpenSpec config are copied from your checkout.\n{config}");
    ensure!(
        confirm("Trust this project and the listed commands, including tests of generated code?")?,
        "Commands not approved"
    );
    let run = dir.join("runs").join(&id);
    let worktree = dir.join("worktrees").join(&id);
    fs::create_dir_all(dir.join("runs"))?;
    fs::create_dir_all(dir.join("worktrees"))?;
    fs::create_dir(&run)?;
    if let Some(issue) = imported {
        dump(run.join("linear.json"), &issue)?;
    }
    skills::snapshot(root, &cfg, &run)?;
    models::preflight(&cfg)?;
    let base = git(root, &["rev-parse", "--verify", "HEAD"])?
        .trim()
        .to_owned();
    atomic(&run.join("config.toml"), config)?;
    println!("Worktree: {}", worktree.display());
    project::prepare(root, &worktree, &base, &change, existing)?;
    let worktree = worktree.canonicalize()?;
    workspace.prepare(root, &worktree)?;
    let revision = workspace.revision(&worktree)?;
    let state = State {
        id: id.clone(),
        change,
        task,
        base,
        worktree,
        workspace,
        stage: Stage::Setup,
        batch: 0,
        fixes: 0,
        version: 0,
        round: 0,
        feedback: None,
        revision,
        started: now()?,
        events: vec![],
        approved_revision: None,
        review_fix: false,
        manual_checks: BTreeMap::new(),
    };
    dump(run.join("state.json"), &state)?;
    atomic(&dir.join("latest"), id)?;
    Job {
        run,
        cfg,
        s: state,
        tick: Instant::now(),
    }
    .execute()
}

fn session_state(root: &Path) -> Result<Option<(PathBuf, State)>> {
    let dir = storage(root)?;
    if !dir.join("latest").try_exists()? {
        return Ok(None);
    }
    let run = latest(&dir)?;
    let state = load(run.join("state.json"))?;
    Ok(Some((run, state)))
}

pub fn session_status(root: &Path) -> Result<String> {
    let Some((_, state)) = session_state(root)? else {
        return Ok("No runs yet".into());
    };
    let hint = if state.stage.terminal() {
        "/report"
    } else {
        "/resume"
    };
    Ok(format!("{} · {:?} · {hint}", state.change, state.stage))
}

// Deliberately omit local paths, task descriptions, logs, diffs and review text.
pub fn chat_checkpoint(root: &Path) -> Result<Value> {
    let Some((dir, state)) = session_state(root)? else {
        return Ok(Value::Null);
    };
    let aliases: Vec<_> = state
        .workspace
        .targets(&state.base)
        .into_iter()
        .map(|(alias, _, _)| alias)
        .collect();
    let mut info = json!({
        "change": state.change, "stage": state.stage, "batch": state.batch + 1,
        "fixes": state.fixes, "repositories": aliases,
    });
    if state.stage.terminal() && dir.join("summary.json").is_file() {
        let summary: Value = load(dir.join("summary.json"))?;
        info["tests_passed"] = json!(summary["tests"]["passed"].as_bool());
        info["completed_tasks"] = json!(summary["tasks"]["complete"].as_u64());
        info["total_tasks"] = json!(summary["tasks"]["total"].as_u64());
        info["manual_checks_confirmed"] = json!(summary["manual_checks"]["confirmed"].as_bool());
    }
    Ok(info)
}

fn status(dir: &Path, report: bool) -> Result<()> {
    let run = latest(dir)?;
    let s: State = load(run.join("state.json"))?;
    let summary = run.join("summary.json");
    let mut info = json!({"change":s.change,"stage":s.stage,"fixes":s.fixes,"batch":s.batch+1,
                          "worktree":s.worktree,"artifacts":run});
    if !s.workspace.single() {
        info["repositories"] = s.workspace.summary(&s.worktree);
    }
    if !s.manual_checks.is_empty() && !matches!(s.stage, Stage::Finalize | Stage::Completed) {
        info["pending_acceptance"] = json!(s.manual_checks);
    }
    if report {
        if summary.try_exists()? {
            info = load(summary)?;
        } else {
            info["events"] = json!(s.events);
            if s.stage == Stage::Acceptance {
                for name in ["review", "audit"] {
                    let path = run.join(format!("{name}.json"));
                    if path.try_exists()? {
                        info[name] = load(path)?;
                    }
                }
            }
        }
    }
    println!("{}", serde_json::to_string_pretty(&info)?);
    Ok(())
}

pub fn dispatch(action: Action) -> Result<()> {
    let root = repository()?;
    let dir = storage(&root)?;
    match action {
        Action::Status => return status(&dir, false),
        Action::Report => return status(&dir, true),
        Action::Push(options) if options.preview => return push::run(&dir, options),
        Action::Linear { preview: true, .. } => return start(&root, &dir, action),
        _ => {}
    }
    fs::create_dir_all(&dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("lock"))?;
    lock.try_lock()
        .map_err(|_| anyhow::anyhow!("Another Bandleader process is running in this project"))?;
    match action {
        Action::Init => config::initialize(&root),
        Action::Push(options) => push::run(&dir, options),
        Action::Resume | Action::Cancel => {
            let run = latest(&dir)?;
            let mut s: State = load(run.join("state.json"))?;
            ensure!(
                !s.stage.terminal(),
                "Run already finished. Use bandleader report."
            );
            if matches!(action, Action::Cancel) {
                if confirm("Cancel this run, keeping the worktree and artifacts?")? {
                    s.stage = Stage::Cancelled;
                    dump(run.join("state.json"), &s)?;
                }
                return Ok(());
            }
            let cfg: Config = toml::from_str(&fs::read_to_string(run.join("config.toml"))?)?;
            let cfg = cfg.validate()?;
            ensure!(
                !s.workspace.single() || !cfg.checks.tests.is_empty(),
                "Missing checks"
            );
            ensure!(
                s.worktree.is_dir() && git(&s.worktree, &["rev-parse", "HEAD"])?.trim() == s.base,
                "Restore the original worktree and HEAD before resuming"
            );
            let s = recover(&run)?;
            let mut job = Job {
                cfg,
                run,
                s,
                tick: Instant::now(),
            };
            let current = job.s.workspace.revision(&job.s.worktree)?;
            if current != job.s.revision
                || !matches!(job.s.stage, Stage::Acceptance | Stage::Finalize)
            {
                models::preflight(&job.cfg)?;
            }
            if current != job.s.revision {
                println!(
                    "Unexpected edits in {}\n{}",
                    job.s.worktree.display(),
                    job.s.workspace.changed(&job.s.worktree)?.join("\n")
                );
                ensure!(
                    confirm("Keep edits and restart planning with approval and checks?")?,
                    "Restore the worktree to the last checkpoint before resuming"
                );
                job.s.revision = current;
                job.s.batch = 0;
                job.s.feedback = None;
                job.s.manual_checks.clear();
                job.advance(Stage::Setup)?;
            }
            job.execute()
        }
        _ => start(&root, &dir, action),
    }
}

struct Job {
    run: PathBuf,
    cfg: Config,
    s: State,
    tick: Instant,
}

impl State {
    fn check_revision(&self) -> Result<()> {
        ensure!(
            git(&self.worktree, &["rev-parse", "HEAD"])?.trim() == self.base
                && self.workspace.revision(&self.worktree)? == self.revision,
            "Worktree changed outside the controller. Inspect {} and resume.",
            self.worktree.display()
        );
        Ok(())
    }
}

impl Job {
    fn advance(&mut self, stage: Stage) -> Result<()> {
        self.commit_stage(stage, Writes::new())
    }

    fn commit_stage(&mut self, stage: Stage, writes: Writes) -> Result<()> {
        let previous = self.s.stage;
        let seconds = self.tick.elapsed().as_secs_f64();
        self.s
            .events
            .push(json!({"stage":previous,"seconds":seconds}));
        self.s.stage = stage;
        if writes.is_empty() {
            dump(self.run.join("state.json"), &self.s)?;
        } else {
            self.s.check_revision()?;
            let mut pending = BTreeMap::new();
            for (name, content) in writes {
                let previous = hash_file(&safe(&self.s.worktree, &name)?)?;
                pending.insert(name, Write { previous, content });
            }
            dump(
                self.run.join("pending.json"),
                &json!({"state":self.s, "writes":pending}),
            )?;
            self.s = recover(&self.run)?;
        }
        println!("  {previous:?} → {stage:?}  {seconds:.2}s");
        Ok(())
    }

    fn batch_dir(&self) -> PathBuf {
        self.run
            .join("batches")
            .join(format!("v{}-{:03}", self.s.version, self.s.batch + 1))
            .join(format!("try-{}", self.s.fixes))
    }

    fn diff(&self, files: &project::Files) -> Result<(Vec<String>, String)> {
        let (paths, diff) =
            self.s
                .workspace
                .changes(&self.s.worktree, files, &self.cfg.skills.exclude)?;
        atomic(&self.run.join("changes.diff"), &diff)?;
        Ok((paths, diff))
    }

    fn generate<T: schemars::JsonSchema + Serialize + DeserializeOwned>(
        &self,
        stage: &str,
        output: &Path,
        mut context: Value,
        mut paths: Vec<String>,
    ) -> Result<T> {
        let files = self
            .s
            .workspace
            .sources(&self.s.worktree, &self.cfg.skills.exclude)?;
        if !self.s.workspace.single() {
            context["repositories"] = json!(self.s.workspace);
        }
        context["task"] = json!(self.s.task);
        context["change"] = json!(self.s.change);
        if let Some(feedback) = &self.s.feedback {
            context["feedback"] = load(safe(&self.run, feedback)?)?;
        }
        if matches!(stage, "review" | "audit") {
            if !self.s.manual_checks.is_empty() {
                context["pending_acceptance"] = json!(self.s.manual_checks);
            }
            let (changed, diff) = self.diff(&files)?;
            paths = changed;
            context["diff"] = json!(diff);
        }
        models::generate(
            &self.run,
            &self.cfg,
            models::Request {
                stage,
                context,
                files: &files,
                paths: &paths,
            },
            output,
        )
    }

    fn answers(&self) -> Result<Vec<Value>> {
        let path = self.run.join("answers.json");
        if path.try_exists()? {
            load(path)
        } else {
            Ok(vec![])
        }
    }

    fn interview(&mut self) -> Result<()> {
        let result: Questions = self.generate(
            "interview",
            &self.run.join("questions.json"),
            json!({"answers":self.answers()?}),
            vec![],
        )?;
        self.advance(if result.questions.is_empty() {
            Stage::Plan
        } else {
            Stage::Answer
        })
    }

    fn answer(&mut self) -> Result<()> {
        let mut answers = self.answers()?;
        let questions: Questions = load(self.run.join("questions.json"))?;
        for (index, q) in questions.questions.iter().enumerate() {
            if answers
                .iter()
                .any(|a| a["round"] == self.s.round && a["index"] == index)
            {
                continue;
            }
            println!("{}", redact(&q.question));
            let value = ask(&format!(
                "{} [Enter accepts, /q pauses] ",
                redact(&q.recommendation)
            ))?;
            ensure!(value != "/q", "Interview paused");
            ensure!(!PRIVATE.is_match(&value), "Potential secret in answer");
            let answer = if value.is_empty() {
                &q.recommendation
            } else {
                &value
            };
            answers.push(
                json!({"round":self.s.round,"index":index,"question":q.question,
                                "recommendation":q.recommendation,"answer":answer}),
            );
            dump(self.run.join("answers.json"), &answers)?;
        }
        self.s.round += 1;
        self.advance(Stage::Interview)
    }

    fn plan(&mut self) -> Result<()> {
        self.s.version += 1;
        let output = self.run.join(format!("plan-{}.json", self.s.version));
        let plan: Plan =
            self.generate("plan", &output, json!({"answers":self.answers()?}), vec![])?;
        if let Err(error) = plan.require_batches() {
            // Retain the numbered response and retry from Plan only on explicit resume.
            dump(self.run.join("state.json"), &self.s)?;
            bail!("{error}\nPlanning paused. Use bandleader resume to request a new plan.");
        }
        let writes = project::documents(&self.s.worktree, &self.s.change, &plan)?;
        dump(self.run.join("plan.json"), &plan)?;
        self.s.batch = 0;
        self.s.feedback = None;
        self.s.review_fix = false;
        self.s.manual_checks.clear();
        self.s.approved_revision = None;
        self.commit_stage(Stage::Validate, writes)
    }

    fn replan(&mut self, feedback: Value) -> Result<()> {
        dump(self.run.join("feedback.json"), &feedback)?;
        self.s.feedback = Some("feedback.json".into());
        self.advance(Stage::Plan)
    }

    fn validate(&mut self) -> Result<()> {
        let plan: Plan = load(self.run.join("plan.json"))?;
        // Older versions could checkpoint a blocked planner response at Validate.
        let result = plan.require_batches().and_then(|()| {
            self.s
                .workspace
                .validate_plan(&self.s.worktree, &self.s.change, &plan)
        });
        match result {
            Ok(info) => {
                dump(self.run.join("openspec.json"), &info)?;
                self.advance(Stage::Approve)
            }
            Err(error) => {
                eprintln!("{error}");
                if confirm("Request a corrected OpenSpec plan?")? {
                    self.replan(json!({"validation":error.to_string()}))
                } else {
                    bail!("Validation paused. Use bandleader resume to continue.")
                }
            }
        }
    }

    fn approve(&mut self) -> Result<()> {
        let plan: Plan = load(self.run.join("plan.json"))?;
        println!("\nPLAN {}  {}", self.s.change, redact(&plan.summary));
        for (i, batch) in plan.batches.iter().enumerate() {
            println!(
                "{} {}{} {:?} {:?}",
                i + 1,
                if batch.kind == Some(BatchKind::Verification) {
                    "[manual verification] "
                } else {
                    ""
                },
                redact(&batch.summary),
                batch.tasks,
                batch.paths
            );
        }
        let folder = safe(
            &self.s.worktree,
            &format!("openspec/changes/{}", self.s.change),
        )?;
        println!("{}", folder.display());
        loop {
            match ask("[A]pprove  [V]iew documents  [R]equest changes  [Q]uit: ")?
                .to_lowercase()
                .as_str()
            {
                "v" => {
                    for path in walk(&folder)? {
                        if path.ends_with(".md") {
                            println!(
                                "{path}\n{}",
                                redact(&fs::read_to_string(safe(&folder, &path)?)?)
                            );
                        }
                    }
                }
                "r" => {
                    let msg = ask("Changes: ")?;
                    ensure!(
                        !msg.is_empty() && !PRIVATE.is_match(&msg),
                        "Empty or sensitive feedback"
                    );
                    return self.replan(json!({"request":msg}));
                }
                "a" => {
                    self.s.check_revision()?;
                    self.s.approved_revision = Some(self.s.revision.clone());
                    return self.advance(Stage::Implementation);
                }
                "q" | "" => bail!("Awaiting plan approval"),
                _ => {}
            }
        }
    }

    fn verification(&mut self, batch: &Batch) -> Result<()> {
        let info = project::progress(&self.s.worktree, &self.s.change)?;
        let pending = project::pending_tasks(&info)?;
        for id in &batch.tasks {
            let task = pending
                .get(id)
                .context("Verification task is no longer pending")?;
            self.s.manual_checks.insert(*id, task.clone());
        }
        println!("Running automated checks. Manual acceptance stays open through review.");
        self.advance(Stage::Tests)
    }

    // 0.3.1 could stop after saving a read-only assessment, before advancing to Tests.
    // Never replay writes or use a no-op as a correction for failed tests or review.
    fn saved_assessment(&self, batch: &Batch, plan: &Plan) -> Result<Option<Implementation>> {
        let dir = self.batch_dir();
        let output = dir.join("implementation.json");
        let request = dir.join("implementation.request.json");
        if !output.try_exists()? || !request.try_exists()? {
            return Ok(None);
        }
        let result: Implementation = load(output)?;
        if !result.edits.is_empty()
            || !result.blocker.trim().is_empty()
            || result.summary.trim().is_empty()
        {
            return Ok(None);
        }
        let req: Value = load(request)?;
        let ctx = &req["context"];
        if req["stage"] != "implementation"
            || ctx["batch"] != json!(batch)
            || ctx["change"] != self.s.change
            || ctx["task"] != self.s.task
            || ctx["plan"] != plan.summary
            || ctx["full_change_correction"] != false
            || !ctx["feedback"].is_null()
        {
            return Ok(None);
        }
        Ok(Some(result))
    }

    fn implementation(&mut self) -> Result<()> {
        let plan: Plan = load(self.run.join("plan.json"))?;
        let batch = plan.batches.get(self.s.batch).context("Unknown batch")?;
        println!(
            "  Batch {}/{}  {}",
            self.s.batch + 1,
            plan.batches.len(),
            redact(&batch.summary)
        );
        let initial = self.s.feedback.is_none() && !self.s.review_fix;
        if initial && batch.kind == Some(BatchKind::Verification) {
            return self.verification(batch);
        }
        if initial && batch.kind.is_none() && self.s.approved_revision.is_some() {
            if let Some(saved) = self.saved_assessment(batch, &plan)? {
                println!(
                    "Saved assessment without edits:\n{}",
                    redact(&saved.summary)
                );
                println!("Choose verification only if this batch requires no code changes. Tasks stay open until manual confirmation after review.");
                match ask("[V]erification only  [R]etry implementation  [Q]uit: ")?
                    .to_lowercase()
                    .as_str()
                {
                    "v" => return self.verification(batch),
                    "r" => {}
                    _ => bail!("Paused. Saved assessment retained."),
                }
            }
        }
        let mut paths = batch.paths.clone();
        if self.s.feedback.is_some() {
            paths.extend(self.s.workspace.changed(&self.s.worktree)?);
        }
        let result: Implementation = self.generate(
            "implementation",
            &self.batch_dir().join("implementation.json"),
            json!({"batch":batch,"plan":plan.summary,"full_change_correction":self.s.review_fix}),
            paths,
        )?;
        if !result.blocker.trim().is_empty() {
            dump(self.run.join("blocker.json"), &result)?;
            self.s.feedback = Some("blocker.json".into());
            return self.advance(Stage::Plan);
        }
        if result.edits.is_empty() {
            let detail = redact(&result.summary);
            if initial && batch.kind.is_none() && !detail.trim().is_empty() {
                bail!("No edits returned. Use bandleader resume to classify this older batch as verification or retry.\n{detail}");
            }
            bail!("Expected implementation edits or a blocker. Tasks remain open.\n{detail}");
        }
        let files = self
            .s
            .workspace
            .sources(&self.s.worktree, &self.cfg.skills.exclude)?;
        let writes = project::edits(
            &self.s.worktree,
            &files,
            &result.edits,
            &self.cfg.skills.exclude,
            &self.s.workspace,
        )?;
        self.s.feedback = None;
        self.commit_stage(Stage::Tests, writes)
    }

    fn repair(&mut self, evidence: &Path) -> Result<()> {
        if self.s.fixes >= self.cfg.run.fixes {
            return self.finish(Stage::Failed, "Correction limit reached");
        }
        self.s.fixes += 1;
        self.s.feedback = Some(text(evidence.strip_prefix(&self.run)?)?.to_owned());
        self.advance(Stage::Implementation)
    }

    fn tests(&mut self) -> Result<()> {
        let tests = self.s.workspace.checks(
            &self.s.worktree,
            &self.cfg.checks,
            false,
            self.cfg.run.timeout,
        )?;
        let path = self.batch_dir().join("tests.json");
        dump(&path, &tests)?;
        self.s.check_revision()?;
        if tests["passed"] != true {
            return self.repair(&path);
        }
        let plan: Plan = load(self.run.join("plan.json"))?;
        let tasks = &plan
            .batches
            .get(self.s.batch)
            .context("Unknown batch")?
            .tasks;
        let writes =
            if self.s.review_fix || tasks.iter().all(|id| self.s.manual_checks.contains_key(id)) {
                Writes::new()
            } else {
                project::mark(&self.s.worktree, &self.s.change, tasks)?
            };
        if self.s.batch + 1 == plan.batches.len() {
            self.commit_stage(Stage::Review, writes)
        } else {
            self.s.batch += 1;
            self.commit_stage(Stage::Implementation, writes)
        }
    }

    fn review(&mut self) -> Result<()> {
        let stage = if self.s.stage == Stage::Audit {
            "audit"
        } else {
            "review"
        };
        let path = self.run.join(format!("{stage}-{}.json", self.s.fixes));
        let info = project::progress(&self.s.worktree, &self.s.change)?;
        let expected = if self.s.manual_checks.is_empty() {
            "all_done"
        } else {
            "ready"
        };
        ensure!(
            info["state"] == expected && project::pending_tasks(&info)? == self.s.manual_checks,
            "OpenSpec has unfinished tasks outside the approved manual checks"
        );
        let tasks: Vec<_> = info["tasks"]
            .as_array()
            .context("Missing tasks")?
            .iter()
            .map(|task| &task["description"])
            .collect();
        let tests: Value = load(self.batch_dir().join("tests.json"))?;
        ensure!(tests["passed"] == true, "Missing successful test evidence");
        let result: Review =
            self.generate(stage, &path, json!({"tasks":tasks,"tests":tests}), vec![])?;
        self.s.check_revision()?;
        let failed = result.blocking()?;
        dump(self.run.join(format!("{stage}.json")), &result)?;
        if failed {
            self.s.review_fix = true;
            self.repair(&path)
        } else if self.s.stage == Stage::Review && self.cfg.run.audit {
            self.advance(Stage::Audit)
        } else if !self.s.manual_checks.is_empty() {
            self.advance(Stage::Acceptance)
        } else {
            self.finish(Stage::Completed, "Approved")
        }
    }

    fn acceptance(&mut self) -> Result<()> {
        let info = project::progress(&self.s.worktree, &self.s.change)?;
        ensure!(
            !self.s.manual_checks.is_empty()
                && project::pending_tasks(&info)? == self.s.manual_checks,
            "Manual acceptance tasks changed"
        );
        println!(
            "Automated checks and review passed. Manual checks still required in {}:",
            self.s.worktree.display()
        );
        for task in self.s.manual_checks.values() {
            println!("  [ ] {}", redact(task));
        }
        ensure!(
            confirm("Have you performed and passed ALL listed checks on this revision?")?,
            "Manual acceptance pending. Use bandleader report or resume after verification."
        );
        let ids: Vec<_> = self.s.manual_checks.keys().copied().collect();
        let writes = project::mark(&self.s.worktree, &self.s.change, &ids)?;
        self.commit_stage(Stage::Finalize, writes)
    }

    fn finish(&mut self, status: Stage, reason: &str) -> Result<()> {
        let files = self
            .s
            .workspace
            .sources(&self.s.worktree, &self.cfg.skills.exclude)?;
        let (paths, _) = self.diff(&files)?;
        let tests: Value = load(self.batch_dir().join("tests.json"))?;
        let info = project::progress(&self.s.worktree, &self.s.change)?;
        ensure!(
            status != Stage::Completed || info["state"] == "all_done",
            "OpenSpec tasks are incomplete"
        );
        let mut summary = json!({"status":status, "reason":reason, "change":self.s.change,
            "worktree":self.s.worktree, "fixes":self.s.fixes,"duration_seconds":now()? - self.s.started,
            "paths":paths,"artifacts":self.run,"tests":tests,"tasks":info["progress"]});
        if !self.s.workspace.single() {
            summary["repositories"] = self.s.workspace.summary(&self.s.worktree);
        }
        if !self.s.manual_checks.is_empty() {
            summary["manual_checks"] =
                json!({"tasks":self.s.manual_checks, "confirmed":status == Stage::Completed});
        }
        for stage in ["review", "audit"] {
            let path = self.run.join(format!("{stage}.json"));
            if path.try_exists()? {
                summary[stage] = load(path)?;
            }
        }
        dump(self.run.join("summary.json"), &summary)?;
        self.advance(status)?;
        println!("{}", serde_json::to_string_pretty(&summary)?);
        ensure!(status == Stage::Completed, "{reason}");
        Ok(())
    }

    fn execute(&mut self) -> Result<()> {
        while !self.s.stage.terminal() {
            self.s.check_revision()?;
            self.tick = Instant::now();
            println!(
                "\n{:?} · {}  fixes {}/{}",
                self.s.stage, self.s.change, self.s.fixes, self.cfg.run.fixes
            );
            match self.s.stage {
                Stage::Setup => {
                    let setup = self.s.workspace.checks(
                        &self.s.worktree,
                        &self.cfg.checks,
                        true,
                        self.cfg.run.timeout,
                    )?;
                    dump(self.run.join("setup.json"), &setup)?;
                    ensure!(setup["passed"] == true, "Setup failed");
                    self.advance(Stage::Baseline)?;
                }
                Stage::Baseline => {
                    let results = self.s.workspace.checks(
                        &self.s.worktree,
                        &self.cfg.checks,
                        false,
                        self.cfg.run.timeout,
                    )?;
                    dump(self.run.join("baseline.json"), &results)?;
                    ensure!(
                        results["passed"] == true,
                        "Baseline failed. Resolve the existing issue before continuing."
                    );
                    self.advance(if self.cfg.run.interview {
                        Stage::Interview
                    } else {
                        Stage::Plan
                    })?;
                }
                Stage::Interview => self.interview()?,
                Stage::Answer => self.answer()?,
                Stage::Plan => self.plan()?,
                Stage::Validate => self.validate()?,
                Stage::Approve => self.approve()?,
                Stage::Implementation => self.implementation()?,
                Stage::Tests => self.tests()?,
                Stage::Review | Stage::Audit => self.review()?,
                Stage::Acceptance => self.acceptance()?,
                Stage::Finalize => {
                    self.finish(Stage::Completed, "Approved and manually verified")?
                }
                Stage::Completed | Stage::Failed | Stage::Cancelled => break,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recover_partial_write_without_overwriting_later_edits() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let work = temp.path().join("work");
        fs::create_dir(&work)?;
        git(&work, &["init", "-q"])?;
        git(
            &work,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "commit",
                "--allow-empty",
                "-m",
                "base",
            ],
        )?;
        let base = git(&work, &["rev-parse", "HEAD"])?;
        let state = json!({"id":"demo","change":"demo","task":"demo","base":base.trim(),
            "worktree":work,"stage":"tests","batch":0,"version":1,"fixes":0,"round":0,
            "revision":"old","started":0.0,"events":[],"feedback":null});
        let pending = json!({"state":state, "writes":{
            "a":{"previous":null,"content":"updated"},
            "b":{"previous":digest("original"),"content":"final"}}});
        dump(temp.path().join("pending.json"), &pending)?;
        fs::write(work.join("a"), "updated")?;
        fs::write(work.join("b"), "changed by user")?;
        assert!(recover(temp.path()).is_err());
        assert_eq!(fs::read_to_string(work.join("b"))?, "changed by user");
        fs::write(work.join("b"), "original")?;
        assert_eq!(recover(temp.path())?.stage, Stage::Tests);
        assert_eq!(fs::read_to_string(work.join("b"))?, "final");
        assert!(!temp.path().join("pending.json").exists());
        Ok(())
    }
}
