# The rules

yourowneval checks the rules in `rules.toml`, in the folder of the tool.
This folder is `~/.yourowneval`, or the folder in `YOUROWNEVAL_HOME` when it
is set. `yourowneval init` writes the file for you, and you can change it by
hand. `yourowneval rules` lists what it holds.

There are six types of rules. Each one is described below, with an example.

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
- `type`: one of the six types below.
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
