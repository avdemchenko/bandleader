#!/bin/sh
# Run with sh examples/preview.sh. No remote, provider or Linear login is needed.
set -eu

here=$(CDPATH= cd "$(dirname "$0")" && pwd)
demo=$(mktemp -d "${TMPDIR:-/tmp}/bandleader-demo.XXXXXXXX")
trap 'rm -rf "$demo"' EXIT
trap 'exit 1' HUP INT TERM
export XDG_CONFIG_HOME="$demo/config" XDG_DATA_HOME="$demo/data"
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME="Demo" GIT_AUTHOR_EMAIL="demo@example.org"
export GIT_COMMITTER_NAME="$GIT_AUTHOR_NAME" GIT_COMMITTER_EMAIL="$GIT_AUTHOR_EMAIL"
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE

mkdir -p "$demo/reports/repos"
cd "$demo/reports"
git init -q
printf '/repos/\n' > .gitignore
cp "$here/repos.json" .
git add .gitignore repos.json
git commit -qm "Create the registry"
for repo in reports-api reports-web
do
    git init -q "repos/$repo"
    git -C "repos/$repo" commit -qm "Initial commit" --allow-empty
done

bandleader linear DEMO-42 --file "$here/issue.json" --preview
