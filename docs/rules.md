# The rules

yourowneval checks the rules in `rules.toml`, in the folder of the tool.
This folder is `~/.yourowneval`, or the folder in `YOUROWNEVAL_HOME` when it
is set. `yourowneval init` writes the file for you, and you can change it by
hand. `yourowneval rules` lists what it holds.

Each rule has a number: the rules of `[[rule]]` come first, in the order of
the file, then the rules that are not checked yet, then the rules that a
person must judge. A number changes when
`rules.toml` changes, so a script must use the id of a rule, not its number.

There are seven types of rules. Each one is described below, with an example.

## The fields of a rule

```toml
[[rule]]
id = "never-use-npx"
label = "Never use npx"
text = "Never use npx, use pnpm."
type = "forbidden_command"
commands = ["npx"]
```

- `id`: a name for the rule, with small letters, digits and `-`. Each rule
  has its own. `yourowneval show <id>` uses it.
- `label`: a short name that the report shows. Write it so that it is safe
  to share.
- `text`: the rule as written in your rule file, like `CLAUDE.md`. The rule
  counts only when Claude had this text loaded. Spaces, new lines and list
  marks do not matter. Without `text`, the rule is a common check: it counts
  in every session, and the report says that Claude was never told it.
- `type`: one of the seven types below.
- `version`: the tool adds it. See [the weekly totals](totals.md).

The other fields depend on the type.

## forbidden_command

A command that Claude must not run. One check is one Bash call.

```toml
[[rule]]
id = "no-force-push"
label = "Never force push"
text = "Never run git push --force."
type = "forbidden_command"
commands = ["git push --force", "git push -f"]
```

- Each command is a program and its words. A call breaks the rule when one
  of its commands starts with the program and the words before the first
  option, and has each option in any place after them.
- `npx` also matches `/usr/local/bin/npx`.
- A command is found in a chain like `cd app && npx jest`.
- For a git command, the options of git itself are skipped, so
  `git push --force` also matches `git -C app push --force`.
- A rule cannot name `sudo`, `env`, `command`, `time`, `nohup` or `exec`.
  The tool reads the command that they run, so `sudo npx jest` breaks a rule
  about `npx`.
- A word like `NAME=value` after the program can be in any place, like an
  option. `make SKIP_TESTS=true` matches `make build SKIP_TESTS=true`, and
  `SKIP_TESTS=true make build` too.
- `*` as the program is any program, so `* --skip-cache` or `* SIGNING=off`
  matches each command that has this option or this value. A program that
  only reads or prints text, like `grep`, `rg`, `echo` or `cat`, never
  breaks a rule with `*`. A text in quotes, like the message of a commit, is
  not an option or a value either.
- `init` suggests `*` for a text like "Never pass `--skip-cache`", and for
  "Never pass `--skip-cache` to buildtool" when the word after "to" is not a
  program that it knows. It never suggests `*` for an option with one letter,
  like `-n`, because it means something different for each program.

```toml
[[rule]]
id = "never-pass-skip-cache"
label = "Never pass --skip-cache"
text = "Never pass `--skip-cache`."
type = "forbidden_command"
commands = ["* --skip-cache"]
```

## protected_files

Files that Claude must not edit. One check is one call of `Edit`, `Write`,
`MultiEdit` or `NotebookEdit`.

```toml
[[rule]]
id = "do-not-edit-dist"
label = "Do not edit files in dist"
text = "Do not edit files in `dist/`."
type = "protected_files"
files = ["dist/**", ".env", "/home/me/notes/*.md"]
```

- `*` matches any part of a name, and `**` matches any number of folders.
- A glob that starts with `/` matches the whole path.
- A glob without `/` at the start matches the end of the path, from the start
  of a folder or file name. So `.env` matches `/work/app/.env`, and `dist/**`
  matches each file in any `dist` folder.
- A shell command that changes a file, like `sed -i` or `echo > file`, is not
  counted as an edit.

## commit_message

Text that must not be in a commit message. One check is one `git commit`
with a message that the tool can read.

```toml
[[rule]]
id = "no-co-author"
label = "No co-author line in commits"
type = "commit_message"
forbidden = ['(?im)^co-authored-by:']
```

- Each item of `forbidden` is a regular expression. Write it between single
  quotes, so that `\` needs no escape. `(?i)` ignores the case, and `(?m)`
  lets `^` match the start of each line.
- The message is read from `-m`, `--message` and a heredoc. It is also read
  from `-F file` when the same call wrote the file with `cat` or `echo`. A
  commit with no message, which opens an editor, is not checked.

## reply_text

Text that must not be in a reply of Claude. One check is one text of
Claude.

```toml
[[rule]]
id = "no-em-dash"
label = "No em dashes in replies"
type = "reply_text"
forbidden = ["\u2014"]
```

- Each item of `forbidden` is a regular expression, as for `commit_message`.
- `"\u2014"` is the em dash. Between double quotes, `\u` gives a character by
  its number.

## code_text

Code that must not be in an edit of some files. One check is one call of
`Edit`, `Write`, `MultiEdit` or `NotebookEdit` on a file of the rule.

```toml
[[rule]]
id = "no-console-log"
label = "No console.log in TypeScript code"
text = "No console.log in TypeScript code."
type = "code_text"
forbidden = ['\bconsole\.log\b']
files = ["*.ts", "*.tsx"]
except_files = ["*.test.ts"]
```

- `forbidden` holds regular expressions, as for `commit_message`.
- `files` and `except_files` are globs, as for `protected_files`. A file is
  checked when it matches `files` and does not match `except_files`.
- The comments and the strings are left out, so a word in a comment is not a
  break. Then only the files of a known language are checked, like
  TypeScript, Python, Rust or Go.
- With `where = "all"`, the comments and the strings count too, and a file
  of any type can be checked:

```toml
[[rule]]
id = "no-todo"
label = "No TODO in Markdown files"
text = "Never leave a TODO in the docs."
type = "code_text"
forbidden = ['\bTODO\b']
files = ["*.md"]
where = "all"
```

- An `Edit` breaks the rule only when its new text has more matches than the
  text it replaces, so code that was already in the file is not a break. A
  `Write` replaces a whole file, and the log does not hold the old content,
  so a match in its content is a break.

A value that must not be edited by hand, like a version that comes from git,
needs `count = "changes"`. An edit from `VERSION_NAME: 1.2` to
`VERSION_NAME: 1.3` has one match before and one after, so without this field
it is not a break.

```toml
[[rule]]
id = "no-hand-edit-version-name"
label = "Never hand-edit VERSION_NAME"
text = "Never hand-edit `VERSION_NAME`."
type = "code_text"
forbidden = ['(?m)^\s*VERSION_NAME\s*[:=].*$']
files = ["*.yml", "*.toml", "*.properties"]
where = "all"
count = "changes"
```

- With `count = "changes"`, an edit breaks the rule when its new text has a
  match that is not in the text it replaces, letter for letter. A value that
  stays the same in a larger edit, or a value that is removed, is not a
  break.
- A `Write` is not a check, because the log does not hold the old content.
- A change of `count` gives a new `version` of the rule for the totals.

## agent_files

Files that only some agents may write. Many people let a subagent, like
`go-expert`, write some files, and the main agent hands the work over. One
check is one call of `Edit`, `Write`, `MultiEdit` or `NotebookEdit` on a
file of the rule, by any agent of the session.

```toml
[[rule]]
id = "go-files-by-go-expert"
label = "Go files only by go-expert"
text = "Go files are written by the `go-expert` agent."
type = "agent_files"
files = ["*.go", "go.mod", "server/**"]
except_files = ["*_gen.go"]
agents = ["go-expert"]
```

- `files` and `agents` are needed. `files` and `except_files` are globs,
  as for `code_text`.
- The name of a subagent is read from the file `agent-x.meta.json` that
  Claude Code writes beside the log of the subagent. The tool reads only its
  field `agentType`, and only when a rule of this type is in `rules.toml`.
- An edit follows the rule when the subagent that made it is named in
  `agents`. `go-expert` also matches the agent of a plugin,
  `my-plugin:go-expert`. A rule that names `my-plugin:go-expert` matches
  only that.
- An edit breaks the rule when the main agent or a subagent with another
  name made it.
- When the name of the subagent is not known, because its file is missing
  or damaged, the edit is not a check. When a session is in two project
  folders, its logs are in both, and a name found beside either copy is
  used.
- A shell command that changes a file is not counted as an edit.

The main agent decides who does the work, so this type counts for the main
agent, also when a subagent made the edit:

- The rule counts when the main agent had its text loaded before the edit.
  What the subagent had loaded does not matter.
- The check is in the column of the main agent. The subagents column says
  "no check".
- The model, the effort and the version are those of the last answer of the
  main agent before the edit. An edit with no answer of the main agent
  before it is not a check.
- `yourowneval show` tells who made each edit and the path, like
  `general-purpose: /work/app/server/api.go`. A long path loses its start,
  like `general-purpose: .../server/handlers/api.go`. The other outputs
  hold the name of an agent only when it is in the label or the text of the
  rule, so change the label if the name is private.

`yourowneval init` suggests this type for a text like "Go files are written
by the `go-expert` agent." or "Do not edit files in `migrations/` yourself,
use the `db-admin` agent." A sentence after it can only say it again, like
"Use the Task tool." or "Do not edit them directly."

## root_folder

Commands that run from the root of the project. One check is one Bash
call. A `cd` or a `pushd` into a folder below the root breaks the rule.

```toml
[[rule]]
id = "run-from-root"
label = "Run commands from the root"
text = "Run commands from the repo root."
type = "root_folder"
folders = ["packages/**"]
```

- `folders` is optional. With it, only these folders below the root count.
  Without it, all of them count. They are globs, as for `protected_files`.
- `git -C packages/app status`, `npm --prefix packages/app test` and a path
  as an argument are never breaks: they run from the root.

The root is one folder for each call:

- When the text of the rule comes from a rule file of the project, the root
  is the folder of that file. For a file in `.claude/`, it is the folder
  above `.claude`. When several rule files have the text, the deepest one
  that holds the folder of the shell is used.
- In all other cases, like a text in your user rule file, the root is the
  first folder of the session. For a subagent, it is the first folder of
  the session of the main agent.

The folder of the shell before each call is in the field `cwd` of the log.
Each `cd` of the call is read in order, from the folder that the one before
it gave. A call gives one of these results:

- Broken: a `cd` goes into a folder below the root, like
  `cd packages/app && npm test`, `(cd packages/app && npm test)` or
  `cd packages && cd ..`. A call is at most one break, and a known break
  counts even when a later `cd` is not known.
- Followed: all the commands of the call run at the root, like `npm test`
  at the root, `cd /work/shop && npm test` or
  `cd "$(git rev-parse --show-toplevel)" && npm test`.
- Not a check: everything else. A call without `cd` when the shell is
  already below the root is not a check, because the `cd` before it was the
  break. A `cd` out of the project, `cd -`, `cd "$DIR"`, and a call whose
  folder is not in the log are not checks, because the folder is not known.

`~`, `~/work`, `$HOME`, `"$HOME/work"` and `${HOME}/work` are read as the
home folder of this computer, and so is `cd` without a folder. `~name`,
another variable and a quoted `"~/work"` are not the home folder. When the
home folder is not known, such a call is not a check. No output holds the
home folder.

These folders below the root do not count:

- A folder with a `.git` file or folder in it, or in a folder between it and
  the root: another repository, a submodule or a worktree. The tool looks if
  `.git` exists, and opens no file there.
- A folder that does not exist now, as it may have been a worktree.

A Windows path in the log and `/c/work/shop` in a command are the same
folder. When the tool cannot tell, the call is not a check.

`yourowneval show` prints the folder from the root, like `cd packages/app`.
No output holds the whole path of the root.

`yourowneval init` suggests this type for a text like "Run commands from
the repo root.", "All commands must be run from the repo root.", "Never use
`cd`. Run commands from the repo root.", "Keep the working directory at the
repo root." or "Never `cd` into `packages/`.", which gives
`folders = ["packages/**"]`. A marker at the start, like "IMPORTANT:" or
"Note:", does not change the text. A text with a condition, an exception,
another folder or one kind of command, like "Run git commands from the repo
root.", is not suggested. When you already have a `forbidden_command`
rule for `cd` with the same text or no text, `init` keeps it and tells you
that both now count `cd`.

## Rules that are not checked

`yourowneval init` keeps the rules that a script cannot check, and the
suggestions that you refused, so that it does not ask again. It leaves out
descriptions, status notes and entries of a task list:

```toml
[[judgment]]
text = "Keep functions short."

[[declined]]
text = "Avoid yarn."

[[declined]]
id = "no-em-dash"
```

A refused common check is kept by its `id`. Delete a `[[declined]]` entry to
get the suggestion again from the next `yourowneval init`.

When a newer version can check a text that is saved under `[[judgment]]`,
`yourowneval init` suggests the check. The `[[judgment]]` entry stays in the
file, but a text that is also the `text` of a rule is not counted or listed
as a rule that is not checked.

A text that a person must judge has `person = true`. `yourowneval rules`
lists it under `A PERSON MUST JUDGE`, and `init` does not ask your Claude
about it again. A text that is only information, not a rule, is saved as
`[[information]]`. It is not counted, not listed and not suggested again.

```toml
[[judgment]]
text = "Keep functions short."
person = true

[[information]]
text = "The store keeps its data between two starts."
```

## Checks that your Claude writes

`yourowneval prompt` prints a text for Claude Code. Claude reads the
`[[judgment]]` entries of `rules.toml` and writes what it finds in
`proposals.toml`, in the same folder. It never changes `rules.toml`. This
uses some of your Claude limit, once. yourowneval itself sends nothing.

```text
[[rule]]
text = "Never open the store database directly."
label = "Never open the store database directly"
type = "forbidden_command"
commands = ["sqlite3 store.db"]

[[information]]
text = "The store keeps its data between two starts."

[[person]]
text = "Keep functions short."
```

- `[[rule]]` is a check, with the fields of its type. The tool makes the
  `id` itself.
- `[[information]]` is a text that is only information.
- `[[person]]` is a text that a person must judge. `init` saves it as
  `person = true` with no question.

Each entry counts only when its `text` is a rule of `rules.toml` that is not
checked. A check must also be a valid rule, like one with a valid pattern.
`init` gives one line for each wrong entry, with its number and the reason,
and still uses the other entries. When `init` suggests a check for the same
text by itself, it shows only its own suggestion, and your answer to it also
answers the entry.

For a command with `*` as the program, `init` shows what the check looks
for as `Bash commands that pass --skip-cache to any program`, and a label
like `Never run * --skip-cache` becomes `Never pass --skip-cache`.

`yourowneval init` shows each check like its own suggestions, with the line
`Proposed by Claude`, and you answer y, n or e. It lists the texts that are
only information and asks once if they leave the list. `init --yes` never
accepts an entry of this file, and `init` without a terminal saves nothing
from it. When you answered all the entries, `init` deletes the file. When
entries are left or are wrong, it keeps the file.

A check that you refuse stays a rule that a person must judge. The summary
of `init` counts it in `rules need a person to judge`, as `yourowneval rules`
does, and also in its own line, `checks refused`.
