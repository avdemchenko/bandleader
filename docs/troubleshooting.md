# Troubleshooting and recovery

[← Bandleader](../README.md) · [Workflow](workflow.md) · [Data and logs](data.md)

Start in the same project where you launched the task. For a multi-repository run, use the parent directory.

```sh
command -v bandleader
bandleader --version
git rev-parse --show-toplevel
bandleader status
bandleader report
```

Check `stage`, `batch`, `fixes`, and the `worktree` and `artifacts` paths. If a final report exists, check `status` and `reason`. In the reported worktree, run `git status --short` and `git diff HEAD`. Review new untracked files separately. For multiple repositories, repeat this inspection in each child worktree.

## The developer returned no edits

You may see `No implementation edits or blocker returned` or `Expected implementation edits or a blocker`. An implementation batch requires actual changes or an explicit explanation of why the plan needs to change. An empty response leaves tasks open.

1. Read the current batch description in `plan.json` and the developer's latest response in the run's artifacts directory.
2. If the batch still needs code changes, use `bandleader resume`. An interrupted model call may run again.
3. For a plan from version 0.3.1 with an untyped batch and a matching saved assessment, Bandleader offers `V`, `R`, or `Q`. Choose `V` only if the batch requires verification alone. Choose `R` to call the developer again or `Q` to keep the run paused.
4. If you chose verification, let the tests and review finish, then confirm the result manually at `Acceptance`. A failed test or blocking review finding still requires a real correction.

### What `fixes 2/2` means

The run has used both corrections. The next batch can still pass tests and review. If another correction is needed, the run ends with `failed` and the reason `Correction limit reached`. A failed run is terminal. Save the changes you need from the worktree, investigate the cause, and prepare a new task. Set the next run's budget in [Configuration](configuration.md).

## Pausing and resuming

| Symptom | What to do |
|---|---|
| `No runs in this repository` | Check the original project root and `XDG_DATA_HOME`. Separate clones and worktrees have different paths. Chat and previews alone don't create runs |
| `Another Bandleader process is running` | Wait for the active command in this project to finish. The `lock` file can remain on disk after the process releases the lock |
| `An active run exists` | Use `resume` to continue. To stop the remaining stages, run `cancel` and confirm |
| `Run already finished` | Use `report` for `completed`, `failed`, or `cancelled` runs. These states are final |
| `Setup failed` or `Baseline failed` | Compare `setup.json` or `baseline.json` with the clean worktree. Check dependencies, programs on `PATH`, and required services. Fix the cause and run `resume` |
| The plan is empty or fails validation | Read the planner's explanation and inspect the OpenSpec documents. At `Validate`, request a corrected plan. If paused at `Plan`, run `resume` |
| Manual acceptance is pending | Perform the checks listed in `pending_acceptance` on the current revision, then use `resume`. Unchanged files let you return to acceptance without new model calls |
| `Incomplete checkpoint` | Run `resume` to process `pending.json`. Publishing is blocked until the write completes |

Bandleader saves the effective configuration at the start of a run. If you need different commands, models, or skills to resolve the problem, save the files you want to keep and start a new run with the updated settings. Close the active run with `cancel` once you're sure you no longer need to resume it.

## Files changed after the run stopped

`resume` checks the original HEAD commits and the current file contents. If Bandleader finds external edits, it lists the paths and offers to keep the changes and repeat setup, tests, planning, and approval. Choosing this option resets earlier manual acceptance. If you decline to replan, restore the last checkpoint's contents from your own backup and retry. Inspect the differences before using any Git reset command.

When `pending.json` exists, Bandleader skips files that already match the intended result and completes writes only for files that still match the expected original content. If you see `Partial write conflicts`, save a separate copy of the conflicting file. Compare it with the previous content hash and intended result in the journal. Resolve the conflict in the worktree, then run `resume` again.

## Tools and integrations

| Symptom | What to check |
|---|---|
| `Run bandleader init first` | A single project needs a local `openspec/` directory and a nonempty `checks.tests` list. Run `bandleader init` |
| `Missing or conflicting change` | Use `run <change>` for an existing change directory. For `new`, choose an unused ID |
| `External OpenSpec stores are not supported` | Inspect `openspec context --json`. The OpenSpec root must match the worktree |
| Unverified login, unavailable model, or exhausted quota | Run `bandleader doctor`. Check the login and exact model ID in the affected role's CLI. Check remaining quota in the provider account |
| `Missing skill` or `Incompatible native skill` | Check `bandleader skills list`, `bandleader skills show <name>`, the directory name, and the provider. If a resource changed, restore the trusted version the run started with |
| `Cannot read Linear` | Run `codex mcp list` and verify the `linear` server login. To preview an export, use `bandleader linear DEMO-42 --file issue.json --preview` |
| No repositories selected | Compare the `name` fields with the issue text. Use `--repo api,web` with the aliases in `repos.json` |
| `Missing independent checkout` or a child path isn't ignored | Check that each project has its own clone with a commit and that the parent has committed its `.gitignore` |
| `No feature changes to publish` | Check the latest run and diff. Publication skips `openspec/` and, in multi-repository runs, the parent project's files |
| A branch is taken, a PR is closed, or a push partly succeeded | Check the `origin` URLs and active `gh` account. For a matching snapshot, repeat the command. For a conflicting branch or closed PR, choose a new name with `--branch` |

See also [Linear and the repository registry](linear.md) and [Publishing](publishing.md). When reporting a problem, include the version, stage, and a minimal example with identifying details removed. Remove private data, source code, and local paths from logs before sharing them.
