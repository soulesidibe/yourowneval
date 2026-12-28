# yourowneval

Does Claude follow your rules?

yourowneval reads your Claude Code logs on your computer and shows which
rules of your `CLAUDE.md` Claude followed and which it broke.

![A picture of a report: four rules, each with its count of breaks](docs/cards/hooks.png)

## Try it

On macOS and Linux:

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/soulesidibe/yourowneval/releases/latest/download/yourowneval-installer.sh | sh
```

On Windows, in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/soulesidibe/yourowneval/releases/latest/download/yourowneval-installer.ps1 | iex"
```

With Homebrew:

```sh
brew install soulesidibe/tap/yourowneval
```

You can also [build it from the source](#build-from-the-source). To update
the tool, run the same install command again. With Homebrew, run
`brew upgrade yourowneval`.

Open a new terminal. Find the rules that can be checked, then see the report:

```sh
yourowneval init
yourowneval
```

Here is a report, with invented numbers:

```console
$ yourowneval
Last 30 days, 40 sessions

BROKEN                                           main agent     subagents
  4  No em dashes in replies (common check)      14 of 40       0 of 10
       claude-opus-5-5                           14 of 40       no check
       claude-sonnet-5-6                         no check       0 of 10
  3  No console.log in TypeScript code           5 of 40        no check
       A Claude Code hook can block this.
  1  Never use npx                               8 of 140       5 of 20
       claude-opus-5-5                           8 of 140       no check
       claude-sonnet-5-6                         no check       5 of 20
       A Claude Code hook can block this.
  2  Do not edit files in dist                   4 of 80        no check
       A Claude Code hook can block this.

FOLLOWED
  5  No co-author line in commits (common check) 0 of 20        no check

14 of 40 means 14 breaks in 40 checks.
A common check is not in your rule files. Claude was never told it.

Next
  See each break of a rule        yourowneval show 4
  Make a picture to share         yourowneval report --card my-rules.png
  See the 1 unchecked rule        yourowneval rules
```

A rule counts only in the sessions where Claude had it loaded. The main
agent and the subagents are counted apart, because a subagent gets its own
rules.

## What it checks

A script can check seven types of rules:

- `forbidden_command`: a command that Claude must not run, like "Never use
  npx."
- `protected_files`: files that Claude must not edit, like "Do not edit files
  in `dist/`."
- `commit_message`: a text that must not be in a commit message, like "No
  co-author line in commits."
- `reply_text`: a text that must not be in a reply, like "No em dashes in
  replies."
- `code_text`: code that must not be in an edit of some files, like "No
  console.log in TypeScript code."
- `agent_files`: files that only a named agent may edit, like "Go files are
  written by the `go-expert` agent."
- `root_folder`: commands that must run from the root of the project, like
  "Run commands from the repo root."

[docs/rules.md](docs/rules.md) shows each type with an example of
`rules.toml`.

## What it cannot check

Many rules need human judgment, like "Keep functions short." A script cannot
check them, so yourowneval does not try. It keeps them in a list:

```console
$ yourowneval rules
CHECKED (5)
  1  Never use npx                               commands
  2  Do not edit files in dist                   file edits
  3  No console.log in TypeScript code           code
  4  No em dashes in replies                     replies
  5  No co-author line in commits                commit messages

NOT CHECKED YET (1)
  6  Keep functions short.

Next
  Read a rule in full             yourowneval show 6
  Check more rules                yourowneval prompt
```

It lists the first 10 rules that are not checked. `yourowneval rules --all`
lists all of them, and `yourowneval rules --full` prints the full text of
each rule.

`yourowneval init` suggests a rule only for a part of a file: a list item or
a sentence in a form that it knows, about a clear command, path or text. It
skips code blocks, headings and tables, and each rule with a condition, like
"unless I ask". It uses simple patterns and no AI model, so a suggestion can
be wrong. It shows what each check looks for and how often it was broken in
the last 30 days. You accept each one, or edit its label, or refuse it. It
never changes your rule files. It saves your choices in `rules.toml`, and you
can change that file by hand.

Your own Claude can write checks for the rules that are not checked. Paste
this in Claude Code:

```text
Run "yourowneval prompt" and do what it says.
```

Claude sorts the rules and writes its checks in `proposals.toml`. Then
`yourowneval init` asks you about each check. This uses some of your Claude
limit, only when you ask it. yourowneval itself still sends nothing.

## See each break

`yourowneval show` lists the breaks of one rule, newest first, with the text
around each one. Give it the number of the rule, or its id:

```text
$ yourowneval show 1 --limit 2
1  Never use npx
Id: never-use-npx
Last 30 days: 13 breaks in 160 checks. Newest first.

2026-12-06 00:38:04 UTC  claude-opus-5-5  main agent
  npx vitest run

2026-12-05 21:58:04 UTC  claude-sonnet-5-6  subagent
  npx tsc

Showing 2 of 13 breaks. Use --limit 13 to see all.
```

This output holds your commands and messages. The other outputs do not.

## Share the report

`yourowneval report --markdown` prints a Markdown table, and
`yourowneval report --json` prints one JSON object for other tools (see
[docs/json.md](docs/json.md)). They hold counts, labels and model names. They
hold the text of your rules only with `--with-rule-text`.

`yourowneval report --card card.png` makes a picture of 1600 by 900 pixels.
It shows the words of the picture and asks before it writes the file. There
are three designs, each dark or light:

| Design | Dark | Light |
| --- | --- | --- |
| All the rules, as plates on hooks | ![Hooks, dark](docs/cards/hooks.png) | ![Hooks, light](docs/cards/hooks-light.png) |
| The most broken rule, written again and again | ![Lines, dark](docs/cards/lines.png) | ![Lines, light](docs/cards/lines-light.png) |
| "Claude vs my rules" and the score | ![Score, dark](docs/cards/score.png) | ![Score, light](docs/cards/score-light.png) |

```sh
yourowneval report --card card.png
yourowneval report --card card.png --light
yourowneval report --card card.png --style lines
yourowneval report --card card.png --style lines --light
yourowneval report --card card.png --style score
yourowneval report --card card.png --style score --light
```

## Privacy

yourowneval sends nothing. It has no network code and uses no AI model.

It reads:

- the Claude Code logs in `~/.claude/projects`, or in the `projects` folder
  of `CLAUDE_CONFIG_DIR` when it is set, or in the folder of `--logs`;
- the logs behind each link in this folder, also when the link goes to a
  folder on another disk;
- your user rule file, `~/.claude/CLAUDE.md`. The rule files of your projects
  are read from the logs, where Claude Code wrote them;
- the field `agentType` of each `agent-x.meta.json` beside the log of a
  subagent, only when an `agent_files` rule needs the name of the agent;
- if a folder that a `cd` names exists and has `.git`, only when a
  `root_folder` rule needs it. It opens no file there;
- its own files.

It saves its files in `~/.yourowneval`, or in the folder of
`YOUROWNEVAL_HOME` when it is set:

- `rules.toml`: the rules that you accepted;
- `totals.json`: the counts of each week, so that they stay when Claude Code
  deletes its logs. It holds no text, no path and no project name. See
  [docs/totals.md](docs/totals.md);
- `rule-options.json`: a copy of what each rule looks for, to see when you
  change a rule.

It writes a picture only where you ask, and it never changes the logs or your
rule files. With `--logs`, it saves no totals.

To check that it has no network code, read the list of its crates, and
search the code:

```sh
cargo tree --locked
grep -rn "std::net" crates/*/src
```

A test fails when a known crate for network access is in `Cargo.lock`, or
when the code uses the network types of Rust:

```sh
cargo test --locked --test network
```

## Limits

- It reads the logs of Claude Code only.
- A shell command that changes a file, like `sed -i` or `echo > file`, is not
  counted as an edit.
- It shows counts for each model, but each model did other work, with other
  rules. It does not say that one model is better.
- It counts what Claude tried, also when a hook or you refused it.

## Remove it

First remove the program, in the way that you installed it.

**With the script, on macOS or Linux.** The script can add a line to your
shell files, so that your terminal finds the program. Look for this line:

```sh
grep -s "yourowneval/env.sh" ~/.profile ~/.bashrc ~/.bash_profile ~/.bash_login ~/.zshrc ~/.zshenv
```

Delete the line from each file in the result. Then delete the files of the
script:

```sh
rm -f ~/.local/bin/yourowneval ~/.config/fish/conf.d/yourowneval.env.fish
rm -rf ~/.config/yourowneval
```

**With the script, on Windows.** In PowerShell:

```powershell
Remove-Item "$HOME\.local\bin\yourowneval.exe"
Remove-Item -Recurse "$env:LOCALAPPDATA\yourowneval" -ErrorAction SilentlyContinue
```

The script also adds the folder `.local\bin` to your `Path`. Remove it from
your `Path` if no other program uses this folder.

**With Homebrew.** Run `brew uninstall yourowneval`.

Then delete the folder of the tool. It holds your rules and your weekly
counts:

```sh
rm -r ~/.yourowneval
```

If you set `YOUROWNEVAL_HOME`, delete that folder instead. The tool keeps
nothing in any other place, except the pictures that you made.

## Build from the source

You need Rust 1.87 or newer. In the folder of the source:

```sh
cargo build --release --locked
cargo test --workspace --locked
```

The program is `target/release/yourowneval`. Copy it to a folder in your
`PATH`. To remove it, delete this copy.

## License

Apache License 2.0, see [LICENSE](LICENSE).
