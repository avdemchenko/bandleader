# Offline examples

[← Bandleader](../README.md) · [Installation](../docs/getting-started.md) · [Repository registry](../docs/linear.md)

## Select two projects from one issue

Run the demo from the root of your Bandleader clone with the installed CLI.

```sh
sh examples/preview.sh
```

If you haven't installed the CLI, use a local release build.

```sh
cargo build --locked --release
PATH="$PWD/target/release:$PATH" sh examples/preview.sh
```

The [script](preview.sh) creates a temporary parent Git repository and two independent repositories inside it. None have remotes. The script copies the [registry](repos.json) into the parent and reads an [exported issue](issue.json). The `linear DEMO-42 --file … --preview` command skips network access, model calls, dependency installation, and tests. The script removes its temporary directory when it exits.

Look for these fields in the JSON output. The absolute path and Git commit IDs can vary between runs.

| Field | Expected value |
|---|---|
| `issue.id` | `DEMO-42` |
| `change` | `demo-42` |
| `repositories[0].alias` | `api` |
| `repositories[1].alias` | `web` |
| `repositories[1].path` | `repos/reports-web` |

The issue description mentions `reports-api` and `reports-web`. Bandleader selects those projects by name and lists them in the order of the registry's `repositories` array. The sample check, `git diff --check`, looks for problems in the diff. Replace it with your projects' test commands in a real registry.

## Preview the same issue in one repository

Run this command from the root of the Bandleader clone, which has a commit and no root-level `repos.json`.

```sh
bandleader linear DEMO-42 --file examples/issue.json --preview
```

This time the issue applies to the root repository. The expected output includes `"repositories": []` because no child projects are involved.

[project.toml](project.toml) shows settings for a Rust project with a `Cargo.lock` file. Copy the sections you need into your project's `.bandleader.toml`, keeping your other local settings. Choose a model you can access with `bandleader config --project`. Before starting a real run, complete [project setup](../docs/getting-started.md). Omitting `--preview` takes you to the confirmation prompts.
