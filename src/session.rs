//! A local command prompt. Commands use the same parser, approval prompts and locks as the CLI.
use crate::{common::*, dispatch, Cli};
use anyhow::{ensure, Context, Result};
use clap::{CommandFactory, Parser};
use std::{
    env,
    io::{self, IsTerminal},
    path::PathBuf,
};

mod banner;
mod chat;
use chat::Chat;

fn input() -> Result<Option<String>> {
    let prompt = banner::prompt();
    #[cfg(target_os = "macos")]
    if io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && env::var("TERM").as_deref() != Ok("dumb")
    {
        use std::ffi::{CStr, CString};
        use std::io::Write;
        #[link(name = "edit")]
        unsafe extern "C" {
            fn readline(prompt: *const libc::c_char) -> *mut libc::c_char;
            fn add_history(line: *const libc::c_char) -> libc::c_int;
        }
        io::stdout().flush()?;
        let prompt = CString::new(prompt)?;
        // SAFETY: only the main thread uses libedit. It copies history entries and
        // returns a malloc-owned line (or null for EOF). No history file is used.
        return during_input(|| unsafe {
            let ptr = readline(prompt.as_ptr());
            if ptr.is_null() {
                return Ok(None);
            }
            let line = CStr::from_ptr(ptr).to_string_lossy().trim().to_owned();
            if !line.is_empty() && !PRIVATE.is_match(&line) {
                add_history(ptr);
            }
            libc::free(ptr.cast());
            Ok(Some(line))
        });
    }
    read_line(prompt)
}

fn arguments(line: &str) -> Result<Option<Vec<String>>> {
    let command = line.strip_prefix('/').unwrap_or(line);
    let mut words = command.split_whitespace();
    let first = words.next().unwrap_or_default();
    let next = words.next();
    let no_arg_or_flag = next.is_none_or(|word| word.starts_with("--") || word == "-h");
    let ticket = no_arg_or_flag
        && first.split_once('-').is_some_and(|(team, id)| {
            team.starts_with(|c: char| c.is_ascii_alphabetic())
                && team.chars().all(|c| c.is_ascii_alphanumeric())
                && !id.is_empty()
                && id.chars().all(|c| c.is_ascii_digit())
        });
    // Do not tokenize conversation as a shell command, including questions about a ticket.
    let local = match first {
        "bandleader" | "cd" | "skills" | "linear" | "new" | "run" => true,
        "help" | "?" => next.is_none_or(|word| Cli::command().find_subcommand(word).is_some()),
        _ => no_arg_or_flag && Cli::command().find_subcommand(first).is_some(),
    };
    if !line.starts_with('/')
        && !ticket
        && !local
        && !matches!(line, "--help" | "-h" | "--version" | "-V")
    {
        return Ok(None);
    }
    let mut args = shlex::split(command).context("Unclosed quote")?;
    if ticket {
        args.insert(0, "linear".into());
    } else if first == "bandleader" {
        args.remove(0);
    }
    Ok(Some(args))
}

fn execute(line: &str, chat: &mut Chat) -> Result<()> {
    if let Some(message) = line.strip_prefix("/chat ") {
        return chat.send(message.trim());
    }
    let Some(args) = arguments(line)? else {
        return chat.send(line);
    };
    match args.first().map(String::as_str) {
        None => banner::show(),
        Some("chat") => anyhow::bail!("Use /chat <message>"),
        Some("reset") if args.len() == 1 => chat.reset(),
        Some("cd") => {
            ensure!(args.len() == 2, "Use /cd <directory>");
            let path = match args[1].as_str() {
                "~" => home()?,
                path if path.starts_with("~/") => home()?.join(&path[2..]),
                path => PathBuf::from(path),
            };
            env::set_current_dir(&path)
                .with_context(|| format!("Cannot open {}", path.display()))?;
            *chat = Chat::default();
            banner::context();
        }
        Some("help" | "?") if args.len() == 1 => {
            println!("Type a message to chat with the coordinator. Use /new \"task\" or a Linear ID to start work.");
            println!("  /chat <text> Send a message even if it looks like a command\n  /reset       Forget the conversation\n  /cd <path>   Change project and reset chat\n  /clear       Redraw without forgetting the conversation\n  /exit        Leave the session\n");
            Cli::command().print_help()?;
        }
        Some(_) => match Cli::try_parse_from(std::iter::once("bandleader".into()).chain(args)) {
            Ok(Cli {
                command: Some(action),
            }) => dispatch(action)?,
            Ok(_) => banner::show(),
            Err(error) => error.print()?,
        },
    }
    Ok(())
}

pub fn open() -> Result<()> {
    #[cfg(target_os = "macos")]
    // SAFETY: set the character locale for libedit before starting any worker threads.
    unsafe {
        libc::setlocale(libc::LC_CTYPE, c"".as_ptr());
    }
    banner::show();
    let mut chat = Chat::default();
    loop {
        let Some(line) = input()? else {
            println!();
            return Ok(());
        };
        match line.strip_prefix('/').unwrap_or(&line) {
            "" => continue,
            "exit" | "quit" | "q" => return Ok(()),
            "clear" => {
                if io::stdout().is_terminal() && env::var("TERM").as_deref() != Ok("dumb") {
                    print!("\x1b[2J\x1b[H");
                }
                banner::show();
            }
            _ => {
                if let Err(error) = execute(&line, &mut chat) {
                    if interrupted() {
                        return Err(error);
                    }
                    eprintln!("bandleader: {error:#}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_tasks_and_ticket_ids() -> Result<()> {
        assert_eq!(
            arguments("IT-87 --preview")?.unwrap(),
            ["linear", "IT-87", "--preview"]
        );
        assert_eq!(
            arguments("/push --preview")?.unwrap(),
            ["push", "--preview"]
        );
        assert_eq!(
            arguments("bandleader skills list")?.unwrap(),
            ["skills", "list"]
        );
        assert_eq!(
            arguments(r#"/new "Моя задача" --repo api,web"#)?.unwrap(),
            ["new", "Моя задача", "--repo", "api,web"]
        );
        for text in [
            "Привет",
            "Исправить текст кнопки Don't save",
            "IT-87 уже готов?",
            "IT-87 - что осталось?",
            "help me plan the release",
            "push creates a PR?",
        ] {
            assert_eq!(arguments(text)?, None);
        }
        assert!(arguments("/new \"incomplete").is_err());
        Ok(())
    }
}
