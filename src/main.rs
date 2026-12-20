use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    /// Configure checks in the current Git repository
    Init,
    /// Choose providers, models, skills and limits
    Config {
        #[arg(long)]
        project: bool,
    },
    /// Check subscription logins without generating content
    Doctor,
    /// Read a Linear issue through Codex MCP and plan it from this repository
    Linear {
        /// Issue identifier, e.g. IT-87
        issue: String,
        /// Use an exported Linear issue JSON instead of connecting to MCP
        #[arg(long)]
        file: Option<PathBuf>,
        /// Show issue, selected repositories and commands without starting a run
        #[arg(long)]
        preview: bool,
        #[arg(long, value_delimiter = ',', value_name = "ALIAS")]
        repo: Vec<String>,
        #[arg(long, value_name = "ROLE:NAME")]
        skill: Vec<String>,
    },
    /// Plan a new OpenSpec change
    New {
        task: String,
        #[arg(long)]
        id: Option<String>,
        /// Child repositories from repos.json, e.g. api,web
        #[arg(long, value_delimiter = ',', value_name = "ALIAS")]
        repo: Vec<String>,
        #[arg(long, value_name = "ROLE:NAME")]
        skill: Vec<String>,
    },
    /// Implement an existing OpenSpec change
    Run {
        change: String,
        /// Child repositories from repos.json, e.g. api,web
        #[arg(long, value_delimiter = ',', value_name = "ALIAS")]
        repo: Vec<String>,
        #[arg(long, value_name = "ROLE:NAME")]
        skill: Vec<String>,
    },
    /// Show the most recent checkpoint
    Status,
    /// Resume a paused change
    Resume,
    /// Close a paused change, keeping the worktree
    Cancel,
    /// Show the summary and artifacts
    Report,
    /// Publish the latest checkpoint and open a pull request per changed GitHub repository
    Push(PushOptions),
    /// Manage local skills
    #[command(subcommand)]
    Skills(Skill),
}

#[derive(clap::Args)]
struct PushOptions {
    /// Preview files and pull requests locally without contacting remotes or creating commits
    #[arg(long, visible_alias = "dry-run")]
    preview: bool,
    /// Use the same new branch name in every repository
    #[arg(long)]
    branch: Option<String>,
    /// Publish branches without opening GitHub pull requests
    #[arg(long)]
    no_pr: bool,
    /// Open draft pull requests even for a completed run
    #[arg(long, conflicts_with = "no_pr")]
    draft: bool,
}

#[derive(Subcommand)]
enum Skill {
    List,
    Add { path: PathBuf },
    Show { name: String },
}

mod common;
mod config;
mod linear;
mod models;
mod project;
mod run;
mod session;
mod skills;
mod workspace;

fn dispatch(action: Action) -> anyhow::Result<()> {
    match action {
        Action::Config { project } => {
            let root = if project {
                Some(common::repository()?)
            } else {
                None
            };
            config::configure(root.as_deref())
        }
        Action::Doctor => {
            let root = common::repository().ok();
            anyhow::ensure!(
                models::doctor(&config::settings(root.as_deref())?)?,
                "One or more tools or logins unavailable"
            );
            Ok(())
        }
        Action::Skills(action) => skills::manage(action, common::repository().ok().as_deref()),
        other => run::dispatch(other),
    }
}

fn main() -> std::process::ExitCode {
    // Restrict new run artifacts, configs and scratch workspaces to the current user.
    unsafe {
        libc::umask(0o077);
    }
    let cli = Cli::parse();
    if let Err(error) = common::handle_interrupts() {
        eprintln!("bandleader: {error}");
        return std::process::ExitCode::FAILURE;
    }
    match cli.command.map_or_else(session::open, dispatch) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bandleader: {error:#}");
            if common::interrupted() {
                130.into()
            } else {
                std::process::ExitCode::FAILURE
            }
        }
    }
}
