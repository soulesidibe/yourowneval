# The rules

yourowneval checks the rules in `rules.toml`, in the folder of the tool.
This folder is `~/.yourowneval`, or the folder in `YOUROWNEVAL_HOME` when it
is set. `yourowneval init` writes the file for you, and you can change it by
hand. `yourowneval rules` lists what it holds.

There are five types of rules. Each one is described below, with an example.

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
- `type`: one of the five types below.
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

## Rules that need human judgment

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
