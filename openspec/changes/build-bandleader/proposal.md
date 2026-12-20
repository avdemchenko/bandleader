# Proposal

## Why

A single local task needs a repeatable path through planning, implementation, testing and independent review across three personal CLI subscriptions.

## What Changes

- Provide a native Rust CLI for one OpenSpec change per Git worktree.
- Start an interactive project session with a conversational coordinator when the CLI runs without arguments.
- Exchange schema-checked files and record resumable transitions.
- Support trusted skills, optional interviews and independent audits.
- Import a Linear issue and coordinate the selected Git repositories from a single meta-repository.
- Provide an explicit command to preview and publish a checkpoint to new feature branches and open GitHub pull requests.

## Capabilities

### New Capabilities

- `orchestration` — execute an approved change with explicit roles, test evidence and local history.

### Modified Capabilities

None.

## Impact

Requires local Git, OpenSpec and the configured provider CLIs. Rust and Cargo build the binary. Python is used by the offline integration fixtures. Model calls use subscription quota and send selected project content to the providers. The user retains control of commits, merges, publishing and archival.
