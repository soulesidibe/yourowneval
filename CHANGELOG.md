# Change log

## 0.1.0

The first release. yourowneval reads your Claude Code logs on your computer and shows which rules of your `CLAUDE.md` Claude broke. It sends nothing.

- `yourowneval init` finds the rules that a script can check. You accept, edit or refuse each one.
- `yourowneval` shows the breaks of the last 30 days for each rule and each model. The main agent and the subagents have separate counts.
- `yourowneval show` lists each break of a rule, with the text around it.
- `yourowneval rules` lists the rules that it checks, and the rules that a script cannot check.
- `yourowneval report --card` makes a picture to share, in three designs, dark or light.
- `yourowneval report --markdown` and `--json` print the same counts for other tools.
- The tool keeps the counts of each week when Claude Code deletes its old logs.

It checks seven types of rules:

- commands that Claude must not run;
- files that Claude must not edit;
- texts that must not be in a commit message;
- texts that must not be in a reply;
- code that must not be in an edit;
- files that only a named agent may edit;
- commands that must run from the root of the project.

### Changes after the test version 0.0.5

- The tool now reads the logs behind links, also when a link goes to a folder on another disk. Before, it left them out and did not tell you.
- When a link does not open, for example because the disk is not connected, the report tells you how many log folders are missing.
- When two rules check the same thing, the report shows one line for them, with the number of the other rule.
- When you refused some checks, the end of `init` tells you how many.
- The report no longer reads old sessions that cannot change the result. When the reading takes more than 5 seconds, a line tells you.

### Changes after the test version 0.0.4

- The report and `yourowneval rules` are shorter and easier to read. They use colors in a terminal.
- Each rule has a number. `yourowneval show 5` shows the breaks of rule 5, or the full text of a rule that is not checked.
- The report suggests the next commands, like the one that makes a picture to share.
- `init` finds more rules, like "Never pass `--skip-cache`", "Never hand-edit `VERSION_NAME`" and "Uses `useStore`, not `createStore`". Run `yourowneval init` again to get the suggestions for rules that you already saved.
- `yourowneval prompt` prints a text for Claude Code. Your own Claude then writes checks for more rules, and `init` asks you about each one. This uses some of your Claude limit.
- `rules` has a separate list for the rules that a person must judge.
- Text from your logs can no longer change the colors or the content of your terminal. `rules.toml` is saved in a safer way.

### Changes after the test version 0.0.3

- A new type of rule, `root_folder`, checks a rule like "Run commands from the repo root" or "Never `cd` into `packages/`". Run `yourowneval init` again to get the suggestion for a rule that you already saved.
- If you wrote a `forbidden_command` rule for `cd` by hand, delete it. It also counts a `cd` to the root.

### Changes after the test version 0.0.2

- A new type of rule, `agent_files`, checks a rule like "Go files are written by the `go-expert` agent". Run `yourowneval init` again to get the suggestion for a rule that you already saved.
- The report now says "rules are not checked, because a script cannot check them", and not "rules need human judgment".
- "Do not edit `migrations/` yourself, use the `db-admin` agent" gives an `agent_files` check. Before, it counted the edits of the right agent as breaks.
- `yourowneval show` keeps the end of a long path.

### Changes after the test version 0.0.1

- `init` no longer lists issue entries, status notes and descriptions as rules.
- `init` also finds more real rules, like "Convert the old modules when you change them".

`init` does not clean a list that you saved with 0.0.1. To get the new list, delete the `[[judgment]]` entries in `~/.yourowneval/rules.toml`, then run `yourowneval init` again.

### Known limits

- It reads the logs of Claude Code only.
- For a `root_folder` rule, a `cd` to a folder outside the project is not counted. The report does not tell you yet how many commands it left out.
- We did not test the installation on a Mac with an Intel processor, or with Homebrew on Linux.

## 0.0.5, 0.0.4, 0.0.3, 0.0.2 and 0.0.1

Test versions, to check the tool and its installation on macOS, Linux and Windows.
