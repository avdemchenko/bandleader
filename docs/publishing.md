# Publish branches and pull requests

[← Bandleader](../README.md) · [CLI reference](cli.md)

From the project root, run `bandleader push` to publish the latest checkpoint. By default, Bandleader opens one pull request per changed repository on github.com. To create PRs, install the [GitHub CLI](https://cli.github.com/) and sign in with `gh auth login`. Check the active account with `gh auth status`.

```sh
cd ~/projects/reports
bandleader push --preview
bandleader push
```

The preview shows the run stage, branch, commit and PR title, `origin` URLs, files, and proposed PR descriptions. The `--preview` flag, also available as `--dry-run`, works locally without contacting remotes or creating commits. When you run the command without the preview flag, review the details and enter `y` to publish. Pressing Enter cancels the operation.

For [DEMO-42](../examples/issue.json), titled `Export reports as CSV`, the suggested branch is `feature/DEMO-42-export-reports-as-csv`. To choose your own name, use `bandleader push --branch feature/DEMO-42-csv`. Tasks without a Linear issue default to `feature/<change>`.

## Choose a publishing mode

| Command | Result after confirmation |
|---|---|
| `bandleader push` | Push branches and create any missing PRs. Unfinished runs produce drafts |
| `bandleader push --draft` | Create new PRs as drafts, even after successful acceptance |
| `bandleader push --no-pr` | Push branches only. Repeat later without the flag to open PRs |
| `bandleader push --branch feature/export-v2` | Use the same custom branch name across all changed projects |

`--draft` and `--no-pr` are mutually exclusive. Add `--preview` to any mode to inspect the result locally. Repeat your chosen flags when publishing.

## Check the destinations

Each changed project must have one push URL for `origin`. Check the URL and Git identity in the relevant worktree.

```sh
git remote get-url --push --all origin
git config user.name
git config user.email
gh auth status
```

Bandleader recognizes GitHub PR destinations such as `https://github.com/owner/repo.git`, `git@github.com:owner/repo.git`, and `ssh://git@github.com/owner/repo.git`. An SSH host alias or a custom GitHub Enterprise domain won't match github.com. Other Git hosts receive branches only. Keep credentials out of URLs. Git and `gh` may use different accounts.

Check the preview carefully for new, unignored files in the worktree. An excluded, binary, or oversized changed file stops publication. Changes made outside Bandleader since the checkpoint or an incomplete write also stop the command. See [Troubleshooting](troubleshooting.md) for recovery steps.

## What Git and GitHub receive

After confirmation, Bandleader checks every destination before pushing the first branch. It looks up each GitHub repository's default branch and checks for existing PRs against that base. It opens new PRs only after all branches have been pushed successfully.

- **Commits.** Each changed project gets one commit based on its pinned starting commit. In a multi-repository run, only selected children are published. OpenSpec files stay local.
- **Working copies.** Bandleader preserves the HEAD and index of each worktree. It creates no local branches, performs no merge, and leaves Linear unchanged.
- **Git hooks.** Publication requires a configured Git user name, email, and write access to `origin`. The temporary index and `git commit-tree` workflow skips `pre-commit` and `commit-msg` hooks. A configured `pre-push` hook still runs during the push.
- **Completed runs.** New PRs are ready for review by default. The description includes relevant plan summaries and successful check commands from the report. Use `--draft` to create drafts.
- **Unfinished runs.** Bandleader shows a warning and creates new PRs as drafts with a file list. Publishing skips test execution and leaves acceptance pending. You can still resume a paused run.
- **Existing PRs.** Bandleader prints links to matching open PRs, preserves their status, and creates only missing ones. Choose another branch name if the previous PR was closed or merged.

## Retry a partial push

Publishing to multiple repositories isn't atomic. Suppose the `api` branch was created but Git denied access to `web`. Fix the access issue and repeat the original command with the same branch name. Bandleader compares the published commit's file tree and parent with the expected values. If they match, only `web` needs another push.

If both branches were pushed but one PR failed, repeating the command creates the missing PR. You can use the same approach after a branch-only push.

Bandleader never overwrites an existing remote branch. Use a new name with `--branch` after additional edits, when a different commit occupies the branch, or when local Git can't inspect the remote commit. Identical files alone are insufficient if the parent commit differs.
