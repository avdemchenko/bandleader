use anyhow::{bail, ensure, Context, Result};
use regex::Regex;
use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Read, Seek, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock,
    },
    time::{Duration, Instant},
};

static INTERRUPT: LazyLock<Arc<AtomicBool>> = LazyLock::new(|| Arc::new(AtomicBool::new(false)));
static READING_INPUT: LazyLock<Arc<AtomicBool>> =
    LazyLock::new(|| Arc::new(AtomicBool::new(false)));

pub fn handle_interrupts() -> io::Result<()> {
    use signal_hook::{consts::SIGINT, flag};
    // During a prompt there is no child to clean up and read_line retries EINTR.
    flag::register_conditional_shutdown(SIGINT, 130, Arc::clone(&READING_INPUT))?;
    flag::register(SIGINT, Arc::clone(&INTERRUPT))?;
    Ok(())
}

pub static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
    r"-----BEGIN [A-Z ]*PRIVATE KEY-----|\b(?:sk-|gh[pousr]_|github_pat_|xox[baprs]-)[A-Za-z0-9_-]{16,}",
    r"|AKIA[A-Z0-9]{16}|AIza[\w-]{35}|https?://[^/\s]+:[^/\s]+@",
    r#"|(?i:\bbearer\s+[A-Za-z0-9._~+/=-]{6,}|\b[\w-]*(?:password|passwd|token|api[_-]?key|secret)["']?\s*[:=]\s*["']?[^\s"',;]+|--(?:password|token|api-key|secret)\s+\S+)"#
)).unwrap()
});

pub fn redact(s: &str) -> String {
    PRIVATE
        .replace_all(s, "[redacted]")
        .chars()
        .filter(|c| !c.is_control() || matches!(*c, '\n' | '\t'))
        .collect()
}

pub fn during_input<T>(read: impl FnOnce() -> io::Result<T>) -> Result<T> {
    ensure!(!interrupted(), "Interrupted");
    READING_INPUT.store(true, Ordering::SeqCst);
    let result = if interrupted() {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        read()
    };
    READING_INPUT.store(false, Ordering::SeqCst);
    ensure!(!interrupted(), "Interrupted");
    Ok(result?)
}

pub fn read_line(prompt: &str) -> Result<Option<String>> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut line = String::new();
    let bytes = during_input(|| io::stdin().read_line(&mut line))?;
    Ok((bytes > 0).then(|| line.trim().to_owned()))
}

pub fn ask(prompt: &str) -> Result<String> {
    read_line(prompt)?.context("Interrupted")
}

pub fn confirm(prompt: &str) -> Result<bool> {
    Ok(matches!(
        ask(&format!("{prompt} [y/N] "))?.to_lowercase().as_str(),
        "y" | "yes" | "д" | "да"
    ))
}

pub fn home() -> Result<PathBuf> {
    Ok(PathBuf::from(env::var_os("HOME").context("HOME not set")?))
}

pub fn text(path: &Path) -> Result<&str> {
    path.to_str().context("Expected a UTF-8 path")
}

pub fn digest(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub fn safe(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !name.contains('\\') && !name.chars().any(char::is_control),
        "Invalid path: {name:?}"
    );
    let mut path = root.to_owned();
    for part in name.split('/') {
        ensure!(
            !matches!(part, "" | "." | "..") && !part.eq_ignore_ascii_case(".git"),
            "Unsafe path: {name}"
        );
        path.push(part);
        ensure!(!path.is_symlink(), "Refusing symlink: {}", path.display());
    }
    Ok(path)
}

pub fn walk(root: &Path) -> Result<Vec<String>> {
    fn visit(root: &Path, dir: &Path, names: &mut Vec<String>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if matches!(
                path.file_name().and_then(|s| s.to_str()),
                Some(".git" | "__pycache__")
            ) {
                continue;
            }
            ensure!(!path.is_symlink(), "Unexpected link: {}", path.display());
            if path.is_dir() {
                visit(root, &path, names)?;
            } else if path.is_file() {
                names.push(text(path.strip_prefix(root)?)?.to_owned());
            }
        }
        Ok(())
    }
    let mut names = Vec::new();
    visit(root, root, &mut names)?;
    names.sort();
    Ok(names)
}

pub fn atomic(path: &Path, data: impl AsRef<[u8]>) -> Result<()> {
    ensure!(
        !path.is_symlink(),
        "Refusing linked file: {}",
        path.display()
    );
    let dir = path.parent().context("No parent directory")?;
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(data.as_ref())?;
    if path.exists() {
        temp.as_file()
            .set_permissions(path.metadata()?.permissions())?;
    }
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

pub fn dump(path: impl AsRef<Path>, value: &impl Serialize) -> Result<()> {
    atomic(path.as_ref(), serde_json::to_string_pretty(value)? + "\n")
}

pub fn load<T: DeserializeOwned>(path: impl AsRef<Path>) -> Result<T> {
    let path = path.as_ref();
    serde_json::from_slice(&fs::read(path).with_context(|| path.display().to_string())?)
        .with_context(|| format!("Invalid JSON: {}", path.display()))
}

pub fn interrupted() -> bool {
    INTERRUPT.load(Ordering::Relaxed)
}

pub struct Output {
    pub code: i32,
    pub out: String,
    pub err: String,
}

pub fn subprocess(cwd: &Path, argv: &[&str]) -> Result<Command> {
    ensure!(!interrupted(), "Interrupted");
    let program = argv.first().context("Empty command")?;
    let mut cmd = Command::new(program);
    cmd.args(&argv[1..])
        .current_dir(cwd)
        .process_group(0)
        .env_clear();
    for key in [
        "HOME",
        "PATH",
        "USER",
        "LOGNAME",
        "TMPDIR",
        "LANG",
        "LC_ALL",
        "TERM",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
    ] {
        if let Some(value) = env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.env("OPENSPEC_TELEMETRY", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("NO_COLOR", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1");
    if *program == "claude" {
        cmd.env("CLAUDE_CODE_DISABLE_MODEL_ACCESS_FALLBACK", "1");
    }
    Ok(cmd)
}

pub fn command(cwd: &Path, argv: &[&str], timeout: u64, input: Option<&str>) -> Result<Output> {
    execute(subprocess(cwd, argv)?, timeout, input)
}

fn execute(mut cmd: Command, timeout: u64, input: Option<&str>) -> Result<Output> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    if let Some(prompt) = input {
        let mut file = tempfile::tempfile()?;
        file.write_all(prompt.as_bytes())?;
        file.rewind()?;
        cmd.stdin(file);
    } else {
        cmd.stdin(Stdio::null());
    }
    // File-backed streams cannot deadlock on a full pipe while waiting for a timeout.
    let stdout = tempfile::tempfile()?;
    let stderr = tempfile::tempfile()?;
    let mut child = cmd
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()
        .with_context(|| format!("Cannot start {program}"))?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if interrupted() || start.elapsed().as_secs() >= timeout {
            let group = -(child.id() as i32);
            // The child leads a dedicated process group, including any test runners.
            unsafe {
                libc::kill(group, libc::SIGTERM);
            }
            std::thread::sleep(Duration::from_millis(250));
            unsafe {
                libc::kill(group, libc::SIGKILL);
            }
            child.wait()?;
            bail!(
                "{program}: interrupted or timed out after {}s",
                start.elapsed().as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    fn read(mut file: fs::File) -> Result<String> {
        file.rewind()?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }
    Ok(Output {
        code: status.code().unwrap_or(-1),
        out: read(stdout)?,
        err: read(stderr)?,
    })
}

pub fn checked(cwd: &Path, argv: &[&str]) -> Result<String> {
    checked_command(subprocess(cwd, argv)?, None)
}

pub fn checked_command(cmd: Command, input: Option<&str>) -> Result<String> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let p = execute(cmd, 120, input)?;
    if p.code != 0 {
        let detail = if p.err.is_empty() { &p.out } else { &p.err };
        bail!(
            "{} failed ({}): {}",
            program,
            p.code,
            redact(detail).chars().take(1200).collect::<String>()
        );
    }
    Ok(p.out)
}

pub fn git(root: &Path, args: &[&str]) -> Result<String> {
    let mut cmd = vec![
        "git",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
    ];
    cmd.extend_from_slice(args);
    checked(root, &cmd)
}

pub fn repository() -> Result<PathBuf> {
    Ok(
        PathBuf::from(git(&env::current_dir()?, &["rev-parse", "--show-toplevel"])?.trim_end())
            .canonicalize()?,
    )
}
