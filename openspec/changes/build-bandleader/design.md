# Design

## Context

CLI authentication, structured output envelopes and skill formats differ. Model output and repository configuration cross trust boundaries. Only the controller may advance the state machine.

## Goals / Non-Goals

Keep the controller local and deterministic. Model outputs can vary. No hosted service, API-key billing, background queue, automatic purchases or publishing.

## Decisions

- With no command, display local project and checkpoint details next to a terminal-sized ASCII wordmark and conductor. Parse commands in process with the existing CLI parser, keeping confirmations, run locks and recovery unchanged. Only explicit commands may start or resume work.
- Route ordinary messages to the current planner as a coordinator. Reuse the subscription-backed provider adapter with an ephemeral request and a reply-only schema. Include recent successful exchanges and selected checkpoint fields. Keep chat out of run storage, reset it on a project or provider/model change and never dispatch model output as a command.
- Q1–6. Start one task or change per repository. Create a detached worktree, run approved local checks, require human plan approval and share two corrections across the run. Expose filtered source snapshots to roles.
- Q7–13. Accept a new description or a snapshot of a change. Use explicit subscription models, pause on quota, replan blockers and retest each batch. Review the complete diff, blocking on medium and higher.
- Q14–21. Store provider, model, effort and skills by role in global and project TOML. Freeze effective settings. Use fresh sessions, validate JSON with one format retry and persist state atomically. The controller applies only validated OpenSpec documents or developer edits. Leave the worktree and summary available.
- Q22–28. The Rust migration replaces the initial Python packaging with one Cargo binary. Generate provider schemas from the same Rust types that validate responses. Preserve existing configuration, project paths and checkpoint encoding. Confirm setup and checks during initialization, run a baseline and check logins and billing before generation. Lock per repository and retain run history outside the checkout.
- Q29–36. Discover local portable and native skills. Resolve path rules and one-run overrides. Confirm sources and fingerprints. Persist interview questions and answers. Run optional blocking audits through the same review policy and fix budget.
- Resolve child aliases from the root repos.json. Keep the OpenSpec change in the parent worktree and mount each selected detached checkout at its registered, ignored path. Pin every HEAD and the verification commands in the run state. Scope developer writes to selected children. Run checks in each child and review one diff with repository-qualified paths.
- Import only issue data through the configured Codex Linear MCP get_issue tool or a matching local JSON export. Preview selection before starting. Resume from the recorded task and repository snapshot.
- Keep publication separate from execution. Preview the pinned checkpoint locally and require confirmation before creating commits or contacting remotes. Use private Git indexes and commit-tree to preserve each worktree. Check all destinations first, require an absent remote ref on creation and recognize a published commit by its tree and parent on retry.
- For github.com origins use the authenticated local GitHub CLI to resolve the default target branch and look up pull requests by owner, head and base. Confirm the proposed text together with publication. Create missing pull requests only after all branches are available, using drafts for unfinished checkpoints. Support branch-only publication with `--no-pr`.

## Risks / Trade-offs

Provider credit settings can require manual confirmation. A model may ignore instructions. Use independent checks. CLI skills and project tests are trusted executable code. A worktree alone does not sandbox it. Detect unexpected edits on resume and require reconciliation before continuing.
