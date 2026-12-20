use crate::{common::*, config, models, run};
use anyhow::{ensure, Result};
use serde::Serialize;
use serde_json::json;
use std::{
    collections::VecDeque,
    io::{self, Write},
    path::PathBuf,
};

const HISTORY_BYTES: usize = 128 * 1024;

#[derive(Serialize)]
struct Turn {
    user: String,
    assistant: String,
}

#[derive(Default)]
pub(super) struct Chat {
    scope: Option<(Option<PathBuf>, String, String)>,
    turns: VecDeque<Turn>,
}

fn name(model: &str) -> &str {
    if model.ends_with("-astra") {
        "Astra"
    } else {
        model
    }
}

pub(super) fn label() -> String {
    match config::settings(repository().ok().as_deref()) {
        Ok(cfg) => format!(
            "Coordinator · {} · {}",
            name(&cfg.planner.model),
            cfg.planner.effort
        ),
        Err(_) => "Check coordinator settings with /config".into(),
    }
}

impl Chat {
    pub(super) fn reset(&mut self) {
        self.turns.clear();
        println!("Conversation cleared.");
    }

    pub(super) fn send(&mut self, message: &str) -> Result<()> {
        ensure!(!message.is_empty(), "Use /chat <message>");
        ensure!(
            !PRIVATE.is_match(message),
            "Potentially sensitive message. Nothing sent."
        );
        let root = repository().ok();
        let cfg = config::settings(root.as_deref())?;
        let role = &cfg.planner;
        let scope = (root.clone(), role.provider.clone(), role.model.clone());
        if self.scope.as_ref() != Some(&scope) {
            if !self.turns.is_empty() {
                self.reset();
            }
            println!("Chat · {} / {} · {}\nSends messages, recent conversation and checkpoint metadata to the coordinator.", role.provider, role.model, role.effort);
            models::confirm_quota()?;
            self.scope = Some(scope);
        }

        let checkpoint = root.as_deref().map(|root| {
            run::chat_checkpoint(root).unwrap_or_else(|error| {
                eprintln!("Checkpoint unavailable: {error}");
                serde_json::Value::Null
            })
        });
        let context = json!({
            "coordinator": {"name":name(&role.model), "model":role.model, "effort":role.effort},
            "project": root.as_deref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).map(redact),
            "checkpoint": checkpoint,
            "history": self.turns,
            "message": message,
        });
        print!("{} › ", name(&role.model));
        io::stdout().flush()?;
        let reply = match models::chat(&cfg, context) {
            Ok(reply) => reply,
            Err(error) => {
                println!();
                return Err(error);
            }
        };
        println!("{reply}\n");

        // Drop only complete exchanges. A failed turn never becomes conversation history.
        self.turns.push_back(Turn {
            user: message.to_owned(),
            assistant: reply,
        });
        let mut bytes: usize = self
            .turns
            .iter()
            .map(|t| t.user.len() + t.assistant.len())
            .sum();
        while bytes > HISTORY_BYTES {
            let Some(oldest) = self.turns.pop_front() else {
                break;
            };
            bytes -= oldest.user.len() + oldest.assistant.len();
        }
        Ok(())
    }
}
