# How a task moves through Bandleader

[← Bandleader](../README.md) · [CLI reference](cli.md)

Bandleader records each stage transition on disk. When a run pauses, you can close the terminal and return to the latest checkpoint from the original project.

```mermaid
flowchart TD
    Start["Setup · Prepare worktrees"] --> Base["Baseline · Run initial tests"]
    Base -->|Interview enabled| Ask["Interview → Answer"]
    Base -->|Skip interview| Plan["Plan → Validate"]
    Ask --> Plan
    Plan --> Approval{"Approve the plan?"}
    Approval -->|R · Request changes| Plan
    Approval -->|A · Approve| Batch{"Next batch"}
    Batch -->|Code| Dev["Implementation"]
    Batch -->|Verification| Tests["Tests"]
    Dev -->|Blocker| Plan
    Dev -->|Edits| Tests
    Tests -->|More batches| Batch
    Tests -->|All batches passed| Review["Review"]
    Review -->|Passed with audit enabled| Audit["Audit"]
    Review -->|Passed without audit| Manual{"Manual checks pending?"}
    Audit -->|Passed| Manual
    Manual -->|Yes| Accept["Acceptance → Finalize"]
    Accept -->|Confirmed| Done["Completed"]
    Manual -->|No| Done
    Tests -->|Failure| Limit{"Corrections remaining?"}
    Review -->|Blocking findings| Limit
    Audit -->|Blocking findings| Limit
    Limit -->|Yes| Dev
    Limit -->|No| Failed["Failed"]
```

## Prepare the worktree

1. Review the commands, models, and assigned skills. Confirm that you trust the project and its commands and that your account meets the billing conditions. The run stops if Bandleader can't verify a required login.
2. Bandleader creates a detached Git worktree from HEAD. It copies the OpenSpec configuration and, for an existing change, a snapshot of the selected local change directory. Other local edits stay in your original checkout. Use a local OpenSpec store with the `spec-driven` schema and standard `tasks.md`. External stores are unsupported.
3. Setup and baseline tests must pass before the first model call. If you enabled the interview, Bandleader saves the questions and your answers. Press Enter to accept a recommendation or type `/q` to pause.

## Approve the plan

The planner writes or reviews the OpenSpec documents and groups unfinished tasks into batches. Bandleader runs strict validation and verifies that the batches cover the outstanding checkboxes.

| Key | Action |
|---|---|
| `V` | View the documents |
| `R` | Request changes and provide feedback |
| `A` | Approve the plan and start implementation |
| `Q` | Pause the run |

For a code batch, the developer returns structured operations to create text files, replace exact text, or delete files. Bandleader checks paths and surrounding context, applies the edits, and runs the checks after each batch. A blocker sends the task back to planning for another round of approval.

## Tests, review, and corrections

The reviewer receives the combined diff and the check results. If enabled, the security audit runs after a successful review. Findings rated critical, high, or medium block completion.

Tests, review, and audit share a correction budget. After fixing a review or audit finding, Bandleader repeats the checks, review, and any enabled audit. Each model call also allows one retry to correct invalid JSON. That retry consumes model quota.

The counter `fixes 2/2` means the run has used both corrections. The next batch can still proceed through tests and review. If another blocking issue requires a correction, the run ends with `failed`.

## Manual acceptance

For an initial `verification` batch, Bandleader runs automated checks without calling the developer. The corresponding tasks stay open throughout review and audit. At `Acceptance`, confirm only checks you actually performed on the current revision.

For example, a CSV export plan might separate implementing an endpoint from checking the downloaded file in a spreadsheet. The developer supplies code and tests for the endpoint. The spreadsheet task belongs to a `verification` batch and stays open until you verify the output.

1. Find the worktree in `bandleader status` and start the application from that copy.
2. Export a sample that includes quotes and line breaks. Open it and check the values, row count, and headers.
3. If you need more time, answer `N` to pause. Use `bandleader report` to review the findings and the `pending_acceptance` list.
4. Once all checks pass, run `bandleader resume` and confirm the result on the same revision. If the files are unchanged, Bandleader returns to confirmation without further model calls.

## Read the outcome

The files stay in the worktree. Use `bandleader report` to find its path. Publishing requires a separate `bandleader push` command. You decide when to merge and archive the change.

| State | Next step |
|---|---|
| `completed` | Read the final report, inspect the diff, and decide whether to [publish the branches](publishing.md) |
| `failed` | Inspect `reason`, `tests`, `review`, and `audit` when available. Save any edits you need before starting a new task |
| `cancelled` | The worktree stays on disk. This run is closed to `resume` |
| Any other stage after a stop | Check `bandleader status`, address the cause, and run `bandleader resume` |

Stage names are lowercase in JSON. For an interrupted run, start with [Troubleshooting](troubleshooting.md). See [Data and permissions](data.md) for the location of reports and logs.
