//! Read-only Linear import. Only the configured Codex MCP client handles OAuth.
use crate::common::*;
use anyhow::{bail, ensure, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::Stdio,
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
pub struct Issue {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

impl Issue {
    pub fn read(id: &str, file: Option<&Path>) -> Result<Self> {
        ensure!(
            Regex::new(r"^[A-Z][A-Z0-9]*-[1-9][0-9]*$")?.is_match(id),
            "Expected a Linear identifier like IT-87"
        );
        let data = if let Some(path) = file {
            load(path)?
        } else {
            fetch(id).context("Cannot read Linear. Check the linear server with codex mcp list and its login, or use --file <issue.json>")?
        };
        Self::parse(data, id)
    }

    fn parse(mut data: Value, id: &str) -> Result<Self> {
        // Some versions expose a UUID as id and the visible key as identifier.
        if let Some(key) = data.get("identifier").cloned() {
            data["id"] = key;
        }
        let issue: Self =
            serde_json::from_value(data).context("Expected a Linear issue with id and title")?;
        ensure!(issue.id == id, "Linear returned a different issue");
        ensure!(
            !issue.title.trim().is_empty() && !PRIVATE.is_match(&issue.task()),
            "Empty title or sensitive Linear content"
        );
        Ok(issue)
    }

    pub fn task(&self) -> String {
        format!(
            "{} — {}\n{}",
            self.id,
            self.title,
            self.description.as_deref().unwrap_or("")
        )
    }
}

fn fetch(issue_id: &str) -> Result<Value> {
    let tmp = tempfile::tempdir()?;
    let mut child = subprocess(tmp.path(), &["codex", "app-server", "--stdio"])?
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Cannot start codex app-server")?;
    let stream = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(16);
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    let result = (|| {
        let mut input = child.stdin.take().unwrap();
        let mut call = |id: u32, method: &str, params: Value| -> Result<Value> {
            let mut req = json!({"jsonrpc":"2.0", "method":method,"params":params});
            if id != 0 {
                req["id"] = json!(id);
            }
            writeln!(input, "{req}")?;
            input.flush()?;
            if id == 0 {
                return Ok(Value::Null);
            }
            loop {
                ensure!(!interrupted(), "Interrupted");
                ensure!(
                    Instant::now() < deadline,
                    "Codex MCP timed out during {method}"
                );
                let line = match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(line) => line?,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => bail!("Codex app-server stopped during {method}"),
                };
                let message: Value = serde_json::from_str(&line)?;
                if message.get("method").is_some() {
                    ensure!(
                        message.get("id").is_none(),
                        "Unexpected Codex approval request. Check MCP login separately."
                    );
                    continue;
                }
                if message["id"] != id {
                    continue;
                }
                ensure!(
                    message.get("error").is_none(),
                    "Codex MCP request failed during {method}"
                );
                return message
                    .get("result")
                    .cloned()
                    .context("Missing Codex response");
            }
        };
        call(
            1,
            "initialize",
            json!({"clientInfo":{"name":"bandleader","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}}),
        )?;
        call(0, "initialized", json!({}))?;
        let thread = call(
            2,
            "thread/start",
            json!({"cwd":tmp.path(),"sandbox":"read-only","approvalPolicy":"never","ephemeral":true}),
        )?;
        let thread_id = thread["thread"]["id"]
            .as_str()
            .context("Missing ephemeral thread ID")?;
        // No turn/start or model prompt. The only server tool called is get_issue.
        let response = call(
            3,
            "mcpServer/tool/call",
            json!({
                "threadId":thread_id, "server":"linear","tool":"get_issue","arguments":{"id":issue_id}
            }),
        )?;
        ensure!(
            response["isError"] != true,
            "Linear get_issue failed for {issue_id}"
        );
        if response["structuredContent"]["title"].is_string() {
            return Ok(response["structuredContent"].clone());
        }
        let body = response["content"][0]["text"]
            .as_str()
            .context("Missing Linear result")?;
        serde_json::from_str(body).context("Invalid Linear JSON")
    })();
    if child.try_wait()?.is_none() {
        // This process owns a dedicated group, including any stdio MCP subprocesses.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGTERM);
        }
        std::thread::sleep(Duration::from_millis(80));
        if child.try_wait()?.is_none() {
            child.kill()?;
        }
    }
    child.wait()?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_matching_issue_key() {
        let data = json!({"id":"uuid","identifier":"IT-87","title":"Title","description":null});
        assert!(Issue::parse(data.clone(), "IT-88").is_err());
        assert_eq!(Issue::parse(data, "IT-87").unwrap().id, "IT-87");
    }
}
