# CLI reference

[← Bandleader](../README.md) · [Interactive sessions](session.md) · [Examples](../examples/README.md)

Running `bandleader` without arguments opens an interactive session. A subcommand runs once and exits. Inside a session, you can type `/push --preview` for `bandleader push --preview`.

Project commands use the root of the current Git repository, even when you run them in a subdirectory. For a task spanning several repositories, run the commands from the parent project.

In the syntax below, `<…>` marks a value and `[…]` marks an optional argument. Omit the brackets when typing the command.

## Help and setup

| Command | Purpose |
|---|---|
| `bandleader -h`, `bandleader --help` | Show general help. For a specific command, use `bandleader help push` or `bandleader push --help` |
| `bandleader -V`, `bandleader --version` | Print the installed version |
| `bandleader init` | Offer to initialize OpenSpec and save project checks in `.bandleader.toml` |
| `bandleader config` | Edit global settings |
| `bandleader config --project` | Edit overrides for the current project |
| `bandleader doctor` | Check Git, OpenSpec, and each configured provider's login without generating content |
| `bandleader skills list` | List the names and paths of local skills |
| `bandleader skills show <name>` | Print the selected skill's `SKILL.md` |
| `bandleader skills add <path>` | Register a local skill directory in the global settings |

You can edit global settings, run diagnostics, and browse global skills outside a Git repository. Inside a project, `doctor` also uses project settings. It doesn't test access to Linear, `origin`, or GitHub pull requests.

## Start a task

```text
bandleader new "<description>" [--id <change>] [--repo <aliases>] [--skill <role:name>]
bandleader run <change> [--repo <aliases>] [--skill <role:name>]
bandleader linear <issue> [--file <json>] [--preview] [--repo <aliases>] [--skill <role:name>]
```

- `new` creates a change. Omitting `--id` generates a name in the form `task-<timestamp in microseconds>-<pid>`.
- `run` starts a new run from a snapshot of `openspec/changes/<change>/`. To continue a paused run, use `resume`.
- `linear` reads an issue through Codex MCP or a local JSON export supplied with `--file`. Issue `DEMO-42` becomes change `demo-42`. The `--preview` flag returns JSON with the issue, root, checks, and selected projects. A preview without `--file` requires access to Linear.
- A change ID starts with a lowercase ASCII letter and can contain lowercase ASCII letters, digits, and hyphens. The name `archive` is reserved. Pass the ID without the directory path.
- `--repo api,web` selects aliases from the [registry](linear.md). You can repeat the flag.
- `--skill developer:style --skill reviewer:review` adds [skills](configuration.md) to roles for this run. Use registered names.

The following commands show independent ways to start or preview a task. Each project can have one active run. You can still preview a Linear issue while a run is active.

```sh
bandleader new "Add CSV export" --id export-csv
bandleader run export-csv
bandleader linear DEMO-42 --repo api,web --preview
```

## Resume a run and inspect results

| Command | Result |
|---|---|
| `bandleader status` | JSON with the latest checkpoint, batch number, correction count, and paths |
| `bandleader report` | Events for the current run or a final summary with checks, files, and review results |
| `bandleader resume` | Check the worktrees and write journal, then continue an unfinished run |
| `bandleader cancel` | After confirmation, mark a paused run as `cancelled` and keep its files |

These commands refer to the latest run in the current project. Save any changes you need before starting another task. If you have `jq` installed, use it to locate the worktree and check its files.

```sh
worktree=$(bandleader status | jq -er '.worktree') && git -C "$worktree" status --short
```

The `status` command reports the current stage in `stage`. A final `report` uses `status` for the outcome. During a pause, `report` can return `stage` and `events` while the final summary is still pending. See [Run artifacts](data.md) for the files behind these reports.

## Publish

```text
bandleader push [--preview] [--branch <name>] [--draft | --no-pr]
```

`--dry-run` is an alias for `--preview`. Use `--branch` to choose a new branch name, `--no-pr` to skip pull requests, or `--draft` to create drafts. The same [publishing and retry rules](publishing.md) apply inside and outside a session.

## Exit codes

These codes apply to individual CLI invocations. A successful `status` or `report` means Bandleader read the data successfully. Check the task's actual outcome before publishing.

| Code | Meaning |
|---|---|
| `0` | Normal completion, including declining a push at the confirmation prompt |
| `1` | Execution error or a pause reported as an error. Read the message and check `status` |
| `2` | Invalid command-line arguments |
| `130` | Interrupted with Ctrl+C |

In an interactive session, most errors return you to the prompt. Exit with `/exit` or Ctrl+D. The `/chat`, `/cd`, `/reset`, and `/clear` commands are available inside a [session](session.md).
