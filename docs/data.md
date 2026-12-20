# Data, permissions, and billing

[← Bandleader](../README.md) · [Configuration](configuration.md) · [Recovery](troubleshooting.md)

## Who receives your data

| Action | Data involved |
|---|---|
| Open `bandleader` | Bandleader reads local settings, Git information, and the latest checkpoint |
| Send a chat message | The planner's CLI receives the message, recent conversation, project name, and a short summary of the latest run. Bandleader leaves out project files, diffs, and logs |
| Run `linear --preview` | Without `--file`, Codex requests the issue from the Linear server. With `--file`, Bandleader reads the local export |
| Plan, implement, or review a change | The configured provider receives the material for that stage. This can include code, the task description, interview answers, skills, diffs, feedback, and check results |
| Run `push --preview` | Bandleader reads local changes, push URLs, and proposed PR content without contacting remote repositories |
| Confirm `push` | Git sends the commits. When opening a PR, `gh` sends the title, description, branch names, and draft flag |

Bandleader leaves the full plan, conversation transcripts, and raw test logs out of PR descriptions. The branch name and commit title can contain the Linear issue ID and title. The description can include file names, plan summaries, and command lines. Review them in the [publishing preview](publishing.md) before sending anything.

## What to check before starting

### Billing

`doctor` verifies logins. Check your remaining quota, model access, and billing settings in each provider account. Bandleader asks you to confirm that you have subscription quota available and no spendable paid credits, overage billing, or automatic credit reload enabled. Decline the prompt if you're unsure or the conditions aren't met. A retry to correct an invalid response format also consumes quota.

### Access to your computer

Bandleader runs installed CLIs, setup commands, tests, and Git with your user permissions. Git worktrees separate working files while sharing Git history. Modified tests and install scripts can execute code. Review the configuration, source, skills, and commands, especially in third-party repositories. Use a separate isolated environment for untrusted code.

### Environment variables

Bandleader clears the environment for child processes and passes a limited set of variables, including `HOME`, `PATH`, locale settings, and XDG directories. Git network operations can also use `SSH_AUTH_SOCK`.

API key variables from your shell aren't forwarded automatically. Installed clients may still read their own configuration and login files. Bandleader passes `useG1Credits=false` to Antigravity. These settings alone can't establish the actual cost of a call.

### File filtering

For development tasks, Bandleader prepares a temporary copy of tracked and new unignored text files from the worktree. Each file can be up to 2,000,000 bytes. Bandleader excludes symbolic links, invalid UTF-8, data containing null bytes, common credential paths such as `.env*`, `.ssh`, and `.npmrc`, the `.bandleader.toml` file, and certain patterns that resemble secrets. See [project.rs](../src/project.rs) and [common.rs](../src/common.rs) for the filtering rules.

Add your own exclusions under `[skills]`. The list replaces the entire inherited list.

```toml
[skills]
exclude = ["private/**", "exports/**", "repos/reports-api/fixtures/customers/**"]
```

File exclusions don't reliably remove sensitive data from a task description, issue content, interview answers, skill resources, or command output. Review those separately before starting.

## Where Bandleader stores files

The default configuration directory is `~/.config/bandleader/`. Run data lives under `~/.local/share/bandleader/`. Set `XDG_CONFIG_HOME` or `XDG_DATA_HOME` to change the corresponding parent directory. Use `bandleader status` to find the actual paths for the latest run.

```text
projects/<name>-<hash-of-absolute-path>/
├── latest                    # ID of the most recent run
├── lock                      # Project lock file
├── runs/<id>/                # The artifacts field in status
│   ├── state.json            # Stage, base commit, tasks, and events
│   ├── config.toml           # Effective configuration
│   ├── skills.json           # Skill sources and checksums
│   ├── linear.json           # Imported issue snapshot
│   ├── setup.json            # Setup results
│   ├── baseline.json         # Initial test results
│   ├── questions.json        # Interview questions
│   ├── answers.json          # Interview answers
│   ├── plan.json             # Current plan
│   ├── openspec.json         # Plan validation results
│   ├── review.json           # Latest review
│   ├── audit.json            # Optional audit
│   ├── changes.diff          # Combined diff
│   └── summary.json          # Final summary when available
└── worktrees/<id>/           # The worktree field in status
```

The files present depend on the stage and settings. Bandleader also stores requests, intermediate responses, and per-batch test results. A `pending.json` journal can appear during a write and allows recovery after an interruption. Keep these files intact and use `bandleader resume` to continue.

## Retention and cleanup

Bandleader keeps run history until you remove it. Protect reports, backups, and terminal output as you would your source code. Before manual cleanup, save the results for every child project and check whether you still need the worktree for `resume` or `push`. Moving the original repository changes the path Bandleader computes for its history.

Coordinator conversations stay out of run files. See [Interactive sessions](session.md) for the conversation size limit and reset behavior.
