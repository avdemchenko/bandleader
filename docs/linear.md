# Linear and multiple repositories

[← Bandleader](../README.md) · [CLI reference](cli.md)

Run commands from the root of the project that will hold the OpenSpec plan. To work across child repositories, provide a `repos.json` registry and local clones. You can manage the run from the parent without running `init` in each child.

```sh
cd ~/projects/reports
bandleader linear DEMO-42 --preview
bandleader linear DEMO-42
```

The preview reads the issue title, description, and URL. It shows the selected child repositories, their HEAD commits, and their check commands. It creates no worktrees and makes no model calls. Starting the run fetches the latest issue again and shows you the commands before asking for confirmation.

Bandleader looks for the full repository names from the registry in the title and description. If there are no matches or you want a different selection, specify the aliases explicitly.

```sh
bandleader linear DEMO-42 --repo api,web --preview
bandleader linear DEMO-42 --repo api,web --skill planner:cross-repo-feature
```

The second command assumes you have installed the `cross-repo-feature` skill. Omit `--skill planner:cross-repo-feature` if you don't use it. Inspect the run with `bandleader status` or `bandleader report`. Use `bandleader resume` only for an interrupted run.

## Read an issue

To fetch an issue online, configure the `linear` MCP server in your local Codex client. Check the connection with `codex mcp list`. Bandleader uses the experimental `codex app-server` protocol and calls only the `get_issue` tool in an ephemeral session. It leaves the issue status unchanged, skips comments and attachments, and doesn't ask you for API keys.

To read an export instead, use `bandleader linear DEMO-42 --file /path/to/issue.json`. The [example JSON](../examples/issue.json) shows the expected format.

- Provide `id` or `identifier` with the value `DEMO-42` and a nonempty `title`. The fields `description` and `url` are optional.
- If both keys are present, `identifier` takes precedence, so `id` can contain a UUID.
- The CLI uppercases the issue key you enter. An issue named `DEMO-42` produces the OpenSpec change ID `demo-42`.
- Resuming uses the issue snapshot saved at the start of the run.

When the root has no `repos.json` and you omit `--repo`, Bandleader works in one repository. The preview shows an empty `repositories` array and uses the root project's `checks`.

## Choose repositories

You can also start from a description or existing OpenSpec documents. Choose the command that matches your starting point.

```sh
bandleader new "Update the profile API contract and edit form" --repo api,web --id profile
bandleader run profile --repo api,web
```

For `new` and `run`, use `--repo` to select child projects. For `linear` without that flag, Bandleader matches individual words in the issue against each entry's `name` field. Matching is case-sensitive. Pass `--repo api` to select just the API even if the issue names both projects. If an alias is unknown or no names match, the CLI lists the available aliases.

## Set up the parent repository

```text
reports/
├── .git/
├── .gitignore          # includes /repos/
├── repos.json
├── openspec/           # one plan for all projects
└── repos/
    ├── reports-api/    # its own .git and origin
    └── reports-web/    # its own .git and origin
```

1. Copy the [sample registry](../examples/repos.json) to the parent root, fill in the real repository names, and replace the demo's `git diff --check` with each project's tests.
2. Add `/repos/` to the parent's `.gitignore` and commit that file before starting the run.
3. Check that each child has its own clone at the intended commit and a unique alias.
4. Save the [sample issue export](../examples/issue.json) as `issue.json` in the current directory to try the preview.

```sh
git check-ignore -v repos/reports-api repos/reports-web
git -C repos/reports-api status --short --branch
git -C repos/reports-web status --short --branch
bandleader linear DEMO-42 --file issue.json --preview
```

The preview displays the registry commands without executing them. Bandleader checks that the parent ignores child paths when preparing the actual worktree.

### Registry fields

| Field | Meaning |
|---|---|
| `reposDir` | Parent directory for child repositories. Defaults to `repos` |
| `repositories` | Array of projects in the order Bandleader will process them |
| `alias` | Unique short name used by `--repo` |
| `name` | Full repository name to look for in a Linear issue |
| `path` | Path relative to the parent root, directly under `reposDir` |
| `verifyCommands` | Optional list of test commands for the child |

The parent must ignore every selected path, and each child must be an independent Git repository with at least one commit. Dependency lockfiles guide setup command selection. To override individual commands, edit `[checks]` in the child's `.bandleader.toml`. Any root checks run in addition to child checks. Review the commands before approving the run.

## During the run

The parent worktree holds one OpenSpec plan. Inside it, Bandleader creates a separate detached worktree for each selected project. Models receive filtered files from the parent and selected children. The developer can edit files only in the selected children.

Paths in the plan, skill rules, and combined diff start with the full registry path, such as `repos/reports-web/app/`. After each batch, Bandleader runs checks across the selected projects, stopping at the first failure. Review covers the combined diff. The report lists individual worktree paths and test results by project.

**Save the changes in each child before removing the parent worktree.** The parent repository ignores the contents of `repos/`. You control when to publish changes and create pull requests.

Try the [offline demo](../examples/README.md) to check repository selection. After the combined review, see [Publishing](publishing.md).
