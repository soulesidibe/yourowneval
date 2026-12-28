# The weekly totals

Claude Code deletes its logs after 30 days by default. So each
`yourowneval report`, in any format, also saves weekly totals in
`totals.json`, in the folder of the tool. This folder is `~/.yourowneval`, or
the folder in `YOUROWNEVAL_HOME` when it is set. A week keeps its totals when
its logs are deleted.

`yourowneval report --all` shows the totals of all saved weeks, by model. It
also saves the weeks of the logs that are still there, first. Beside each
model, it shows how many of its weeks count for a comparison, like
`claude-opus-5-5 (4 of 5 weeks count)`. A week counts when it has at least
20 checks, and a model needs 5 of them.

## Logs of another folder

The totals hold only the logs of this computer, in the folder of Claude Code.
With `--logs <folder>`, the report reads the logs of that folder and saves
nothing: no `totals.json`, no `rule-options.json` and no `version` in
`rules.toml`. These logs can be of another person or of another computer,
and a common check counts in every session, so their counts would be mixed
with yours for ever. `report --all` cannot be used with `--logs`.

If your logs are always in another folder, set `CLAUDE_CONFIG_DIR` to the
folder of Claude Code, as for Claude Code itself. The logs are then read from
its `projects` folder, and their weeks are saved.

## What the file holds

The file holds counts, rule ids, model names, weeks, Claude Code versions
and effort levels. It never holds a text, a path, a project name or a session
number, and no hash of them. For a rule of type `code_text`, a check is one
edit, and the file never holds the code of the edit.

```json
{
  "schema": 1,
  "rules": {
    "no-npx": {
      "version": "3f9c0a7d21e4b5c8",
      "weeks": [
        {
          "week": "2026-W49",
          "model": "claude-opus-5-5",
          "agent": "main",
          "checks": 120,
          "breaks": 9,
          "sessions": 40,
          "sessions_with_break": 6,
          "claude_code_versions": ["2.1.330"],
          "effort_levels": ["high"]
        }
      ]
    }
  }
}
```

## Versions

`schema` changes when a field changes its meaning or goes away. A new field
can come with the same `schema`. So yourowneval accepts the fields that it
does not know, at each level of the file, and keeps them when it writes the
file again. When a week gets a count with more checks, the fields that this
version does not know go with the old count. When a rule starts again, they
go with its old weeks.

When `schema` is higher than the one that this version knows, a newer
version of yourowneval wrote the file. The file is not damaged: it is not
changed and not renamed. The report tells you, and still shows the logs that
are still there. Update yourowneval to save the weekly totals again.

A file with no `schema` is read as `schema` 1.

## Fields

| Field | Type | Meaning |
| --- | --- | --- |
| `schema` | number | The version of this format. It is `1`, and it is the first field. |
| `rules` | object | The totals of each rule, by the id of the rule in `rules.toml`. |

### A rule

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | string | The `version` of the rule in `rules.toml` when its weeks were counted. |
| `weeks` | array | One entry for each ISO week, model and agent, sorted in this order. |

### A week

| Field | Type | Meaning |
| --- | --- | --- |
| `week` | string | The ISO 8601 week in UTC, like `2026-W49`. A week starts on Monday. |
| `model` | string | The model, as the logs name it. |
| `agent` | string | `main` for the main agent, `subagent` for the subagents. |
| `checks` | number | The times that the rule was checked. |
| `breaks` | number | The checks that broke the rule. |
| `sessions` | number | The sessions with at least one check. |
| `sessions_with_break` | number | The sessions with at least one break. |
| `claude_code_versions` | array | The Claude Code versions of the checks, sorted. |
| `effort_levels` | array | The effort levels of the checks, sorted. |

## How the totals are kept

Each report reads the logs that are still there, so a week can be read
again with fewer logs. For each entry, the count with more checks is kept,
with its own breaks. The two counts are never added. So a second run adds
nothing, and a week keeps its full count when some of its logs are deleted.
Logs on a disk that is not connected, behind a link, are like deleted logs.

## When a rule changes

When you change what a rule looks for, its old totals no longer mean the
same, and the rule starts again with no week. To see the change, each rule
of `rules.toml` has a random `version`:

```toml
[[rule]]
id = "no-npx"
version = "3f9c0a7d21e4b5c8"
label = "Never use npx"
type = "forbidden_command"
commands = ["npx"]
```

The tool adds the `version` to a rule that has none. When you change one of
these options of a rule by hand, the tool gives the rule a new `version`:
`type`, `commands`, `files`, `forbidden`, `except_files`, `where`, `agents`
or `folders`. It sees the change in
`rule-options.json`, a private copy of the options of each rule in the
folder of the tool. A new label or a new rule text keeps the version. To
start a rule again yourself, change its `version` to other small letters and
digits.

## Damaged file

When `totals.json` cannot be read, it is kept as `totals.damaged.json`, the
report tells you, and new totals start from the logs that are still there.
The file is always written in full in a new file first, then put in the place
of the old one, so a crash never leaves half a file. Two runs at the same
time wait for each other, with the file `yourowneval.lock`.

On macOS and Linux, only you can read the files of the tool and open its
folder.

## How to delete the totals

Delete `totals.json` in the folder of the tool:

```sh
rm ~/.yourowneval/totals.json
```

To also delete the private copy of the options, delete
`~/.yourowneval/rule-options.json`. The next report saves the weeks of the
logs that are still there, and starts again from them.
