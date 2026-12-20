# Spec Delta

## Purpose

Coordinate one local OpenSpec change across user-selected coding assistants with auditable decisions.

## ADDED Requirements

### Requirement: Interactive project session
The CLI SHALL display a local interactive session with an ASCII wordmark and conductor when started without arguments.

#### Scenario: Enter a project with a paused run
- **WHEN** a user runs `bandleader` in a project with a checkpoint
- **THEN** the prompt shows the project and last stage without resuming the run or contacting providers

#### Scenario: Continue working in one session
- **WHEN** the user enters an explicit task command, Linear identifier or CLI command
- **THEN** the session uses the existing command and approval flow and returns to the prompt after completion, pause or a recoverable error

#### Scenario: One-shot invocation
- **WHEN** an explicit subcommand is supplied at startup
- **THEN** the CLI retains its ordinary output and exit status without displaying the session banner

### Requirement: Conversational coordinator
The session SHALL send ordinary text to the configured planner for discussion, keeping model replies separate from executable commands and run state.

#### Scenario: Ask a follow-up question
- **WHEN** a user confirms subscription safeguards and sends messages to the same coordinator
- **THEN** only the coordinator provider is required and recent successful exchanges accompany the next question without creating a task

#### Scenario: Protect conversation boundaries
- **WHEN** the user resets the conversation, changes projects, changes coordinator models or exits
- **THEN** later questions do not receive the earlier conversation and existing run artifacts are unchanged

### Requirement: Subscription-only execution
The controller SHALL use the configured official CLI with local account login, exclude API credentials, and stop on unverifiable login, unsupported model or exhausted quota.

#### Scenario: No automatic fallback
- **WHEN** a provider reports a usage limit
- **THEN** execution pauses with the previous successful artifacts intact

### Requirement: Isolated change and consent
The controller SHALL isolate the selected change in its own worktree and obtain approval of commands, skill sources, billing safeguards and the validated plan before their corresponding actions.

#### Scenario: Scope changes during implementation
- **WHEN** an implementer reports a blocker
- **THEN** a revised plan must pass validation and another human approval before editing continues

### Requirement: Structured execution
The controller SHALL use validated JSON files, test each batch with local commands, and require a final review and any configured audit of the tested revision.

#### Scenario: A check or review fails
- **WHEN** a command fails or a medium or higher finding is supported by evidence
- **THEN** the controller returns evidence to the implementer within a shared bounded repair budget

#### Scenario: Manual verification
- **WHEN** an approved batch contains only acceptance or rollout checks
- **THEN** the controller SHALL run automated checks, keep those tasks open through review and any audit, and require human confirmation on the same revision before marking the tasks complete

#### Scenario: Recover an earlier static assessment
- **WHEN** a legacy batch has a matching saved assessment without edits or a blocker and no outstanding correction
- **THEN** the user can explicitly classify the batch as verification without repeating the developer call or changing the repair budget

### Requirement: Durable handoff
The controller SHALL keep private per-project state, a configuration snapshot, worktree, diff and summary without merging or archiving.

#### Scenario: Resume a stopped task
- **WHEN** a user resumes after interruption
- **THEN** the controller checks for partial edits and continues from a checkpoint without replaying completed batches

### Requirement: Meta-repository operation
The controller SHALL accept a Linear issue from the root, resolve selected children through repos.json, keep separate Git histories, and coordinate one approved plan with per-repository checks and combined review.

#### Scenario: Preview from the root
- **WHEN** a user previews a Linear issue referencing registered repositories
- **THEN** the controller displays the selected checkouts and commands without creating worktrees, starting a model turn or modifying Linear

#### Scenario: Shared execution
- **WHEN** a user approves a plan involving multiple repositories
- **THEN** the controller restricts developer edits to selected child worktrees, verifies their state on resume, runs their checks and includes repository-qualified paths in the review and report

### Requirement: Explicit feature publication
The controller SHALL publish a checkpoint only after an explicit push command and confirmation, preserving the run state, worktree HEADs and indexes.

#### Scenario: Preview a feature
- **WHEN** a user runs `bandleader push --preview`
- **THEN** the controller lists the destinations and changed feature files without contacting a remote or creating commits

#### Scenario: Publish across repositories
- **WHEN** a user confirms publication of an unchanged checkpoint
- **THEN** the controller checks all destinations before pushing one commit per changed project to new branches, excluding the parent plan

#### Scenario: Retry after partial publication
- **WHEN** a remote already has the same tree and base commit
- **THEN** the controller skips that destination and never replaces a different remote branch

### Requirement: GitHub pull requests
The controller SHALL open missing GitHub pull requests for confirmed feature publications unless branch-only publication was requested.

#### Scenario: Publish a completed change
- **WHEN** all feature branches have been published successfully
- **THEN** the controller opens one pull request per changed GitHub repository against its default branch and prints each URL

#### Scenario: Retry with published branches
- **WHEN** a branch has already been published and a matching pull request is open
- **THEN** the controller prints its URL without creating a duplicate and can create missing pull requests for other repositories

#### Scenario: Publish a draft
- **WHEN** the change is unfinished or the user requests drafts
- **THEN** new pull requests are drafts and existing pull requests are unchanged
