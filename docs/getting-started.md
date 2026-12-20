# Getting started

[← Bandleader](../README.md) · [CLI reference](cli.md)

## What you need

| Goal | Requirements after installing Bandleader |
|---|---|
| Check the CLI and [run the demo](../examples/README.md) | Git and a standard `sh` shell |
| Explore the interactive session | Run `bandleader`, then enter `/help` |
| Chat with the coordinator | Sign in to the CLI configured under `[planner]` and make sure you have access to the selected model |
| Preview an exported issue | Git, a JSON export, and `bandleader linear DEMO-42 --file issue.json --preview` |
| Fetch an issue from Linear | Codex with the `linear` MCP server connected |
| Start a development run | A Git repository with at least one commit, OpenSpec 2, logins for the configured roles, and your project's dependencies |
| Publish changes | Write access to `origin` and a Git user name and email. GitHub pull requests also require `gh` |

## Build and install

Bandleader runs on macOS and Linux. Install Git and [Rust with Cargo](https://rust-lang.org/tools/install/) 1.89 or later. To install directly from the default branch, run the following command.

```sh
cargo install --locked --git https://github.com/avdemchenko/bandleader.git bandleader
```

If you want a local copy of the source and examples, build and install from a clone instead.

```sh
git clone https://github.com/avdemchenko/bandleader.git
cd bandleader
cargo build --locked --release
./target/release/bandleader --version
cargo install --locked --path .
```

After either installation, check which binary your shell finds.

```sh
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
command -v bandleader
bandleader --version
bandleader --help
```

To keep the installation inside your clone, use `cargo install --locked --path . --root "$PWD/dist"`. Run `./dist/bin/bandleader --help` or add it to your current shell with `export PATH="$PWD/dist/bin:$PATH"`.

Bandleader itself only needs Python for its end-to-end tests. After an upgrade, check `bandleader --version` and run `bandleader status` in the project where you started the task. Use `bandleader resume` for a paused run.

## Set up OpenSpec and the coding CLIs

Development runs require [OpenSpec](https://github.com/Fission-AI/OpenSpec) 2. Bandleader has been tested with `@fission-ai/openspec@2.0.0`, which requires Node.js 22.12.0 or later. If you use npm, install it as follows.

```sh
node --version
npm install --global @fission-ai/openspec@2.0.0
openspec --version
```

Install the clients for the roles you plan to use. By default, [Codex](https://github.com/openai/codex) handles chat and planning, [Antigravity](https://antigravity.google/docs/cli/headless/) implements changes, and [Claude Code](https://code.claude.com/docs/en/headless) reviews them. Check that your shell can find the tools.

```sh
git --version
openspec --version
command -v codex
command -v agy
command -v claude
```

You can assign the same provider to several roles in `bandleader config`. Choose the exact model IDs available to your account and press `S` to save. See [Configuration and skills](configuration.md) for defaults and constraints.

If a client needs authentication, run `codex login` with your ChatGPT account, `agy login`, or `claude auth login` with your Claude account in a regular terminal. `bandleader doctor` checks logins without asking models to generate content. Check the billing settings in each account before the first model call.

## Start a run in your repository

Choose a project you trust. Check the branch and starting commit. Commit any code changes the task depends on. Bandleader creates a separate worktree from HEAD, so ordinary uncommitted code changes stay in your original checkout.

```sh
git status --short --branch
git rev-parse --verify HEAD
bandleader doctor
```

Once the checks pass, configure the project.

```sh
bandleader init
bandleader config --project
```

`init` offers to initialize OpenSpec without generating extra tool files. It saves the commands you approve in `.bandleader.toml`. Make sure the test command actually discovers tests. Configure dependency installation for a clean worktree. Bandleader leaves untracked `node_modules`, `.venv`, and local `.env` files in the original checkout.

Press Enter to keep a suggested command list or enter `-` to clear it. Separate multiple commands with semicolons. Review `.bandleader.toml` in the project root after saving. See the [Rust example](../examples/project.toml). A single-repository run requires a Git commit and at least one test command.

Choose **one** way to start. To create a change from a description, run this command.

```sh
bandleader new "Add CSV export for reports" --id add-csv-export
```

If you already have a change in `openspec/changes/add-csv-export/`, start from those documents instead.

```sh
bandleader run add-csv-export
```

## Review the result

At the `Approve` prompt, review the scope, proposed files, and acceptance criteria. When the run finishes, use `bandleader report` to find the `artifacts` directory and inspect `changes.diff` there. Run `bandleader push --preview` before publishing.

- [Plan approval, tests, and manual acceptance](workflow.md)
- [Chat with the coordinator](session.md)
- [Select multiple repositories](linear.md)
- [Recover an interrupted run](troubleshooting.md)
