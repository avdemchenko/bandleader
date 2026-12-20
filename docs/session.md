# Interactive sessions and coordinator chat

[← Bandleader](../README.md) · [CLI reference](cli.md)

Run `bandleader` without arguments to open a session. The terminal shows the ASCII logo and conductor, your project and branch, the latest run's stage, and the coordinator's name. Opening a session only reads local state. You can start chatting right away.

```sh
cd ~/projects/reports
bandleader
```

Try asking “What stage is the latest task at?” and then “What should I check before release?” The default coordinator is Astra (`gpt-6.3-astra`, `high`). The effective `[planner]` settings determine the provider, model, and reasoning effort.

Before sending the first message, Bandleader asks you to confirm that you have subscription quota available and no paid fallback. Chat only checks the coordinator's CLI login. You can chat without OpenSpec or the other roles. A conversation doesn't start a run, and Bandleader never executes commands from the coordinator's replies.

## Messages and commands

For regular CLI commands, you can omit both `bandleader` and the leading slash. The prompt returns after a command, error, or pause.

| Input | What happens |
|---|---|
| `How should we add CSV export to reports?` | Discuss the idea with the coordinator |
| `/chat DEMO-42` | Send the text as a message even if it looks like an issue ID or command |
| `/reset` | Clear the conversation and keep the current run |
| `/new "Export reports" --id export --repo api,web` | Name a new change and select the repositories |
| `DEMO-42 --preview` | Preview the Linear issue and selected repositories |
| `DEMO-42` | Run `linear DEMO-42` |
| `status`, `report`, `resume` | Inspect the checkpoint, read the report, or resume the run |
| `push --preview` | Review the files and PR descriptions before publishing |
| `/cd ~/projects/reports` | Switch projects and start a fresh conversation |
| `/help`, `/clear`, `/exit` | Show help, redraw the screen while keeping the conversation, or leave the session |

Use `/chat` explicitly for a question that starts with `new`, `linear`, `run`, `skills`, or `cd`. A standalone issue ID or an ID followed by flags triggers an import. “Is DEMO-42 ready?” goes to chat. Mentioning an issue in a question doesn't fetch it from Linear. Use [Linear import](linear.md) to read the issue.

## What the coordinator remembers

Bandleader sends the current message, recent exchanges, project name, and a short summary of the latest run. This can include the stage, task counts, and check results when available. Bandleader leaves out source files, the full task description, local paths, and run logs. The coordinator can suggest a command. To start work, enter `/new "description"`, `/linear DEMO-42`, or a standalone issue ID yourself.

Bandleader keeps up to 128 KiB of recent successful message and reply pairs in memory. It uses a temporary directory for each response and keeps the conversation out of run history. Exiting, switching directories with `/cd`, or changing the provider or model resets the conversation. A new connection requires a fresh subscription confirmation.

A new session can still show the saved stage. Use `/resume` to continue the run. Use `/reset` to clear the conversation or `/clear` to redraw the screen.

## Turn a discussion into a task

Suppose the CSV should respect the filters in the UI. Enter each line separately and include the requirements you agreed on in `/new`.

```text
What edge cases should we test when exporting CSV?
What if a title contains commas or line breaks?
/new "Export filtered rows to CSV. Test quotes, commas, and line breaks" --id export-csv
```

## Terminal controls

Exit with `/exit`, `q`, `quit`, or Ctrl+D. On macOS, use the left and right arrows to move the cursor and the up and down arrows to browse the current session's input history. Bandleader keeps this history in memory. Setting `NO_COLOR` or redirecting output selects the monochrome logo. Single commands such as `bandleader status` run once without the banner.
