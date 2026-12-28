# The JSON report

`yourowneval report --json` prints one JSON object on one line to the
standard output, and nothing else. Errors go to the standard error, the
standard output stays empty and the exit code is not 0. An error is also
given when no log was found or when `rules.toml` does not exist.

```json
{"schema":1,"tool_version":"0.1.0","generated_at":"2026-12-26T10:00:00Z","window_days":30,"sessions":212,
 "rules":[{"id":"no-npx","label":"Never use npx","type":"forbidden_command","from_rule_file":true,
   "counts":[{"model":"claude-opus-5-5","agent":"main","checks":120,"breaks":9,"sessions":40,"broken_sessions":6}]}],
 "judgment_rules":8,"skipped":{"damaged_lines":0,"unknown_format":0,"message_not_readable":0,"unreadable_files":0,"unopened_links":0}}
```

The report holds counts, ids, labels and model names. It never holds a
path, a project name, a session number, a command or a message. It holds
the text of a rule only with `--with-rule-text`.

## Versions

`schema` changes when a field changes its meaning or goes away. A new field
can come with the same `schema`, so a tool must accept fields that it does
not know.

## Fields

| Field | Type | Meaning |
| --- | --- | --- |
| `schema` | number | The version of this format. It is `1`. |
| `tool_version` | string | The version of yourowneval that made the report. |
| `generated_at` | string | When the report was made, in UTC, like `2026-12-26T10:00:00Z`. |
| `window_days` | number | The number of days read, up to now. This is `--days`. |
| `sessions` | number | The sessions with an event in the period. |
| `rules` | array | One object for each rule of `rules.toml`, in the order of the file. |
| `judgment_rules` | number | The rules of `rules.toml` that are not checked, because a script cannot check them. |
| `skipped` | object | What could not be read. See below. |

### A rule

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | The id of the rule in `rules.toml`. |
| `label` | string | The short name of the rule, written by the user. |
| `type` | string | `forbidden_command`, `protected_files`, `commit_message`, `reply_text`, `code_text`, `agent_files` or `root_folder`. A check of `code_text` or `agent_files` is one edit of a file. A check of `root_folder` is one Bash call. The JSON never holds the code of an edit. |
| `from_rule_file` | boolean | `true` when the rule comes from a rule file such as `CLAUDE.md`. It then counts only when Claude had the rule loaded. `false` for a common check, which counts in every session. |
| `text` | string | The text of the rule in the rule file. Only with `--with-rule-text`, and only when `from_rule_file` is `true`. |
| `counts` | array | One object for each model and agent that had a check or a commit message that could not be read, sorted by model, then main agent first. Empty when the rule was never checked. |

Two rules that check the same thing each have their own entry with their
own counts. The text report shows them once.

For `code_text`, one check is one call of `Edit`, `MultiEdit` or `Write` on a
file of the rule, and one call has at most one break. An `Edit` or a
`MultiEdit` breaks the rule only when its new text has more matches than its
old text, so code that was already in the file is not a break. The log does
not hold the old content of a file that `Write` replaces, so each match in
the content of a `Write` is a break: Claude wrote it.

### A count

| Field | Type | Meaning |
| --- | --- | --- |
| `model` | string | The model, like `claude-opus-5-5`. |
| `agent` | string | `main` for the main agent, `subagent` for all the subagents. |
| `checks` | number | The times the rule was checked. A call is one check, except for `commit_message`, where each commit of a call is one check. |
| `breaks` | number | The checks that broke the rule. |
| `sessions` | number | The sessions with at least one check. |
| `broken_sessions` | number | The sessions with at least one break. |

### Skipped

| Field | Type | Meaning |
| --- | --- | --- |
| `damaged_lines` | number | Log lines that are not valid JSON. |
| `unknown_format` | number | Log records of a known type in a shape that this version cannot read. |
| `message_not_readable` | number | Commits whose message cannot be read without running the shell, such as `git commit -F file` with a file that the call did not write. They are not checks. A commit counts once for each `commit_message` rule that was loaded. |
| `unreadable_files` | number | Log files or folders that could not be read, or could be read only in part. |
| `unopened_links` | number | Links to log folders that do not open, because their target is missing or cannot be read, such as a folder on a disk that is not connected. Their logs are not counted. |
