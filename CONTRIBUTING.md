# Developing Bandleader

[← Bandleader](README.md) · [Workflow](docs/workflow.md) · [Troubleshooting](docs/troubleshooting.md)

## Build and test locally

For development on macOS or Linux, install Rust 1.89 or later, Cargo with rustfmt and Clippy, Git, OpenSpec 2, and Python 3 with its standard library. Interactive line editing on macOS uses the system libedit library. [Cargo.lock](Cargo.lock) pins the Rust dependencies.

Run the following checks from the project root.

```sh
cargo build --locked --release
./target/release/bandleader --version
PATH="$PWD/target/release:$PATH" sh examples/preview.sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
OPENSPEC_TELEMETRY=0 openspec validate build-bandleader --strict --no-interactive
```

For a shorter feedback cycle, run the Rust unit tests or the CLI integration suite separately.

```sh
cargo test --locked --bin bandleader
cargo test --locked --release --test cli -- --nocapture
```

The [Rust integration test](tests/cli.rs) passes the compiled binary's path through `BANDLEADER_TEST_BIN` and starts the [end-to-end tests](tests/test_cycle.py). The test harness creates temporary Git repositories, isolates configuration, and runs [local provider simulations](tests/provider.py). It exercises the controller's stage transitions and real Git operations without calling cloud models.

After building in release mode, you can run an individual scenario from the project root. This example tests the multi-repository preview.

```sh
BANDLEADER_TEST_BIN="$PWD/target/release/bandleader" python3 -m unittest discover -s tests -p test_cycle.py -k test_meta_preview -v
```

## Code map

| Module | Responsibility |
|---|---|
| [main.rs](src/main.rs) | CLI parsing, command dispatch, and exit codes |
| [session.rs](src/session.rs), [banner.rs](src/session/banner.rs), [chat.rs](src/session/chat.rs) | Terminal input, message routing, checkpoint context, and conversation history |
| [config.rs](src/config.rs), [defaults.toml](src/defaults.toml) | TOML schema, validation, configuration precedence, and interactive settings |
| [skills.rs](src/skills.rs) | Skill discovery, selection by role and path, and checksums |
| [linear.rs](src/linear.rs) | Issue import through Codex MCP or a local JSON export |
| [workspace.rs](src/workspace.rs) | Repository registry, child worktrees, write boundaries, and combined checks |
| [project.rs](src/project.rs) | Source snapshots, OpenSpec, file operation validation, tests, and diffs |
| [models.rs](src/models.rs) | Provider logins, JSON schemas, requests, and response parsing |
| [run.rs](src/run.rs) | Project locks, stages, checkpoints, recovery, and reports |
| [push.rs](src/run/push.rs), [github.rs](src/run/push/github.rs) | Git commit preparation, branch publication, PR lookup, and PR creation |
| [common.rs](src/common.rs) | Process control, environment variables, paths, redaction, and atomic writes |

## What to check when making changes

- **CLI and chat.** Interactive commands and standalone invocations share a parser. Test the command with and without a leading `/` and try a similar question in chat. The coordinator's reply must never execute as a command.
- **Stage transitions.** Changes to `Stage` or `State` can affect existing checkpoints. Test loading the previous format, pausing, and resuming. The pending write journal stores file changes alongside the intended state.
- **Model responses.** Bandleader generates schemas from Rust types. If you change the contract, update the instructions, response validation, and simulated CLIs. Include a test for a malformed response.
- **Git.** Cover both a single repository and a parent with child repositories. For publication, check that HEAD and the index stay intact, an existing branch can't be overwritten, retries recover after partial failure, and PRs aren't duplicated.
- **Documentation.** When you change a command or setting, update the [CLI reference](docs/cli.md), [configuration tables](docs/configuration.md), and relevant examples. Keep real issues, credentials, and local run directories out of examples.

## Project documents

OpenSpec contains the [proposal](openspec/changes/build-bandleader/proposal.md), [design decisions](openspec/changes/build-bandleader/design.md), [requirements and scenarios](openspec/changes/build-bandleader/specs/orchestration/spec.md), and [task list](openspec/changes/build-bandleader/tasks.md). When changing behavior, compare the relevant scenario with the observable test result.

In your change description, explain the problem, the effect on users, what you tested, and any impact on existing runs.
