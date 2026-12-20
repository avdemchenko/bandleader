<p align="center">
  <img src="docs/assets/bandleader.png" alt="Bandleader" width="720">
</p>

**Bandleader is a terminal tool for planning, implementing, and reviewing changes across Git repositories.** Start with a conversation, a Linear issue, or an existing OpenSpec change. You approve the plan and decide when to publish.

For a feature that spans an API and a web app, Bandleader gives you one plan and one review of the combined diff. It runs each project's checks in a separate Git worktree and can open a pull request in each repository that changed.

## Try it locally

On macOS or Linux, install Git and Rust 1.89 or later with Cargo. Then run the offline demo.

```sh
git clone https://github.com/avdemchenko/bandleader.git
cd bandleader
cargo install --locked --path .
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
bandleader --version
sh examples/preview.sh
```

The demo reads a [sample issue](examples/issue.json) and prints the two projects it selects, `api` and `web`, along with their checks. It uses temporary repositories and needs no Linear account or model login.

## Start a session

Run `bandleader` in your project. Type a question to chat with Astra, the default coordinator.

> How should we test a CSV export that respects the current filters?

Ask follow-up questions as you would in any chat. When you're ready to start work, put the agreed requirements in `/new`. Bandleader keeps the conversation separate from the task.

A full run needs OpenSpec 2 and a login for each configured coding CLI. The default roles use Codex for planning, Antigravity for implementation, and Claude Code for review. Once you've [set up the tools](docs/getting-started.md), enter these commands one at a time in the session.

```text
/doctor
/init
/new "Export filtered reports as CSV and test the empty report case" --id add-csv-export
```

During `/init`, check the setup and test commands before saving them. At the approval prompt, press `V` to read the plan, `R` to request changes, or `A` to approve it. If you pause, use `/status` to see the last checkpoint and `/resume` to continue.

## Review and publish

```text
/report
/push --preview
/push
```

Use the report to locate the worktrees and inspect the diff. The local preview lists the files, destinations, and proposed pull requests. After you confirm `/push`, Bandleader pushes the feature branches and opens any missing GitHub PRs. Use `/push --draft` for draft PRs or `/push --no-pr` for branches only.

> **Data and permissions.** Bandleader stores checkpoints locally. The coordinator receives your messages and a brief summary of the latest run. During development, coding CLIs also send selected project files to their providers. Setup scripts and tests run with your user permissions. Review the [data and billing guide](docs/data.md) before your first run.

## Documentation

| Guide | What it covers |
|---|---|
| [Getting started](docs/getting-started.md) | Installation, provider logins, and project checks |
| [Interactive sessions](docs/session.md) | Talking to Astra, running commands, and resetting the conversation |
| [CLI reference](docs/cli.md) | Commands, arguments, flags, and exit codes |
| [Configuration and skills](docs/configuration.md) | Models, role assignments, skills, and retry limits |
| [Linear and multiple repositories](docs/linear.md) | Importing issues and selecting projects with `repos.json` |
| [Workflow](docs/workflow.md) | Plan approval, implementation, tests, review, and manual acceptance |
| [Publishing](docs/publishing.md) | Feature branches, draft PRs, and retries after a partial push |
| [Data and permissions](docs/data.md) | Local artifacts, provider context, and billing checks |
| [Troubleshooting](docs/troubleshooting.md) | Diagnosing failures and resuming interrupted runs |
| [Examples](examples/README.md) | Offline demos for one or two repositories |
| [Contributing](CONTRIBUTING.md) | Architecture, build commands, and tests |
