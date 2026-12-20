# Configuration and skills

[← Bandleader](../README.md) · [CLI reference](cli.md)

Use `bandleader config` to edit `~/.config/bandleader/config.toml`. Select a role by number, choose a provider, and set the exact model ID and reasoning effort. Codex and Antigravity offer a model catalog. You can also type an ID manually. For Claude, enter the full model name. Press `S` to save.

Use `bandleader config --project` to override individual fields in the project's `.bandleader.toml`. Each run keeps a snapshot of its settings.

## How Bandleader resolves settings

Bandleader reads the [built-in defaults](../src/defaults.toml), then the global configuration, then the project configuration. If you set `XDG_CONFIG_HOME`, the global file is `$XDG_CONFIG_HOME/bandleader/config.toml`.

A later value replaces the entire field, including lists. For example, setting `skills = []` on a role clears all its inherited skills. Bandleader rejects unknown fields and symbolic links to configuration files.

| Role | Responsibilities | Provider | Model | Effort |
|---|---|---|---|---|
| `planner` | Coordinator chat, interview, and planning | `codex` | `gpt-6.3-astra` | `high` |
| `developer` | Implementation and corrections | `antigravity` | `gemini-helium-xhigh` | `xhigh` |
| `reviewer` | Review and optional audit | `claude` | `claude-opus-5-5` | `high` |

You can assign any of the three providers to any role. Set `model` to an exact model ID available to your account. Bandleader rejects the aliases `auto`, `default`, `opus`, `sonnet`, `haiku`, and `opusplan`.

Valid `effort` values are the empty string, `none`, `low`, `medium`, `high`, `xhigh`, `max`, and `ultra`. The combinations you can use depend on the CLI and model.

## TOML fields

| Field | Default | Purpose |
|---|---|---|
| `<role>.skills` | `[]` | Skills for the role's development stages. Chat receives no skills |
| `checks.setup` | `[]` | Commands to prepare a clean worktree before the baseline tests |
| `checks.tests` | `[]` | Required tests, linters, and other checks |
| `run.fixes` | `2` | Shared correction budget from 0 to 10. Set it to 0 to disable correction attempts |
| `run.timeout` | `1800` | Positive integer in seconds for each check command or model call |
| `run.interview` | `false` | Ask the planner to gather requirements before drafting the plan |
| `run.audit` | `false` | Run an additional security audit after review |
| `skills.directories` | `[]` | Absolute paths to skill directories or their parents. The `~/` prefix is supported |
| `skills.interview`, `skills.audit` | `[]` | Additional skills for the corresponding stages |
| `skills.exclude` | `[]` | Glob patterns for files to exclude from model context and publication |
| `skills.rules` | `[]` | An array of tables. Each rule requires nonempty `paths`, `roles`, and `skills` lists |

## Example project

For Rust, start with the [example configuration without extra skills](../examples/project.toml). The following pnpm project uses custom skills. Replace the skill names with installed ones or remove the corresponding fields and rules.

```toml
[planner]
provider = "codex"
model = "gpt-6.3-astra"
effort = "high"

[developer]
provider = "antigravity"
model = "gemini-helium-xhigh"
effort = "xhigh"
skills = ["style"]

[reviewer]
provider = "claude"
model = "claude-opus-5-5"
effort = "high"

[checks]
setup = ["pnpm install --frozen-lockfile"]
tests = ["pnpm test", "pnpm run lint", "pnpm run typecheck"]

[run]
fixes = 2
timeout = 1800
interview = false
audit = true

[skills]
audit = ["security-review"]
exclude = ["customer-data/**", "dumps/**"]

[[skills.rules]]
paths = ["frontend/**"]
roles = ["developer", "reviewer"]
skills = ["react"]
```

## Configure checks

Bandleader splits each command into arguments and runs it directly. The exit code determines whether the check passes. Shell operators such as `&&`, `|`, and `>` have no special meaning here. For pipelines or redirection, put the commands in a trusted project script and run it with a command such as `bash ci/test.sh`.

During initial setup, `init` suggests commands based on `package.json` and pnpm, Yarn, or npm lockfiles, or on `Cargo.toml`, `go.mod`, `pyproject.toml`, or a `tests/` directory. Try the suggested commands in a clean clone.

For each [child repository](linear.md), Bandleader starts with the suggestions for that project's files. A nonempty `verifyCommands` list in the registry replaces the suggested tests. The child's `.bandleader.toml` then overrides individual fields in `[checks]`. Each child needs at least one test command. Parent checks run first.

## Add and assign skills

This example assumes you have a `SKILL.md` file in `~/my-skills/style/` and an existing change named `add-csv-export`.

```sh
bandleader skills add ~/my-skills/style
bandleader skills list
bandleader skills show style
bandleader config
bandleader run add-csv-export --skill reviewer:style
```

In the configuration menu, choose **4 Skills**, select a role or optional stage, and enter comma-separated names. Use **6 Limits & optional stages** to enable the interview or audit. Both stages have built-in instructions and can run without extra skills.

For a single run, pass `--skill` with `planner`, `developer`, or `reviewer` before the colon. Repeat the flag for multiple assignments. Use the names shown by `bandleader skills list`.

### Discovery and duplicate names

Bandleader looks for directories containing `SKILL.md` under `~/.agents/skills`, `~/.codex/skills`, `~/.claude/skills`, Gemini skill directories, `~/.config/bandleader/skills`, the project's `.agents/skills` and `.claude/skills`, and accessible plugin caches. `skills add` registers a local directory by path without downloading anything from GitHub.

If several directories share a name, additional entries get an eight-character suffix. Check the full path before assigning a skill. A native skill's name must match its directory name.

### Portable and native skills

A plain name loads portable instructions and resources. A reference such as `native:claude:review` ties the invocation to a provider. Each call can use one native command alongside portable skills. Codex uses `$name` and Antigravity and Claude use `/name`. Update the binding if you switch providers.

Plugin dependencies, MCP connections, third-party hooks, and skill scripts may be unavailable. Put executable checks that must pass in `checks.tests`. Native clients may also apply their own global instructions. Bandleader can verify that it supplied a skill, but model compliance with each instruction can vary.

### Path rules and snapshots

Implementation uses paths from the plan to select rules. Review uses changed paths. The example above matches files under `frontend/`. For multiple repositories, include the project's registered path, such as `repos/reports-web/frontend/**`. Put standing planner instructions in `planner.skills`.

At the start of a run, confirm the skill sources. Bandleader records checksums and blocks a resource if its contents change. New settings apply to future runs. The `resume` command reads the saved configuration, so editing `run.fixes` or `checks.tests` in the project won't change an existing run.
