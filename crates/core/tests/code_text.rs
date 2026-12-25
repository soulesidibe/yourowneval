//! Checks the rules of type `code_text` on hand written logs.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use yourowneval_core::check::check;
use yourowneval_core::logs::{Logs, Timestamp, read};
use yourowneval_core::rules::parse;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!(
            "yourowneval-code-text-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    fn write(&self, relative: &str, lines: &[Value]) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        fs::write(path, text).unwrap();
    }

    fn logs(&self) -> Logs {
        let now = Timestamp::parse("2026-12-10T12:00:00.000Z").unwrap();
        read(
            &self.0,
            30,
            UNIX_EPOCH + Duration::from_millis(now.0 as u64),
        )
        .unwrap()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const TEXT: &str = "No `console.log` in the server, use the logger.";

fn rule(options: &str) -> String {
    format!(
        "[[rule]]\nid = \"no-console-log\"\nlabel = \"No console.log\"\ntext = \"{}\"\n\
         type = \"code_text\"\nforbidden = ['\\bconsole\\.log\\b']\n{options}\n",
        TEXT
    )
}

const TS: &str = "files = [\"*.ts\", \"*.tsx\", \"*.js\"]";

fn instructions(uuid: &str, session: &str) -> Value {
    json!({"type": "attachment", "uuid": uuid, "timestamp": "2026-12-01T09:00:00.000Z",
        "sessionId": session, "attachment": {"type": "instructions", "files": [
            {"path": "/work/app/CLAUDE.md", "type": "Project",
             "content": format!("# Rules\n\n- {TEXT}\n")}]}})
}

fn tool(uuid: &str, session: &str, name: &str, input: Value) -> Value {
    json!({"type": "assistant", "uuid": uuid, "timestamp": "2026-12-01T09:05:00.000Z",
        "sessionId": session, "version": "2.1.330",
        "message": {"id": uuid, "model": "claude-opus-5-5", "content": [
            {"type": "tool_use", "id": format!("tool-{uuid}"), "name": name, "input": input}]}})
}

fn edit(path: &str, old: &str, new: &str) -> (&'static str, Value) {
    (
        "Edit",
        json!({"file_path": path, "old_string": old, "new_string": new}),
    )
}

fn write(path: &str, content: &str) -> (&'static str, Value) {
    ("Write", json!({"file_path": path, "content": content}))
}

/// The checks and the breaks of one call in a session that loaded the rule.
fn outcome(options: &str, call: (&str, Value)) -> (usize, usize) {
    // Tests run at the same time, so each call has its own folder.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = TempDir::new(&NEXT.fetch_add(1, Ordering::Relaxed).to_string());
    dir.write(
        "-work-app/s1.jsonl",
        &[instructions("r1", "s1"), tool("c1", "s1", call.0, call.1)],
    );
    let rules = parse(&rule(options)).unwrap().rules;
    let logs = dir.logs();
    let results = check(&rules, &logs.events, None);
    let counts = results[0].groups.values();
    counts.fold((0, 0), |(c, b), n| (c + n.checks, b + n.breaks))
}

#[test]
fn new_code_breaks_the_rule() {
    let call = edit("/work/app/server/a.ts", "run();", "run();\nconsole.log(x);");
    assert_eq!(outcome(TS, call), (1, 1));
}

#[test]
fn code_without_the_match_does_not_break_it() {
    let call = edit("/work/app/server/a.ts", "run();", "logger.info(x);");
    assert_eq!(outcome(TS, call), (1, 0));
}

#[test]
fn a_match_already_in_the_old_text_is_not_a_break() {
    let call = edit(
        "/work/app/server/a.ts",
        "console.log(a);\nrun(1);",
        "console.log(a);\nrun(2);",
    );
    assert_eq!(outcome(TS, call), (1, 0));
}

#[test]
fn a_match_that_moved_in_the_edit_is_not_a_break() {
    let call = edit(
        "/work/app/server/a.ts",
        "console.log(a);\nrun();\n",
        "run();\nif (x) {\n  console.log(a);\n}\n",
    );
    assert_eq!(outcome(TS, call), (1, 0));
}

#[test]
fn a_second_match_is_a_break() {
    let call = edit(
        "/work/app/server/a.ts",
        "console.log(a);",
        "console.log(a);\nconsole.log(b);",
    );
    assert_eq!(outcome(TS, call), (1, 1));
}

#[test]
fn a_match_in_a_comment_is_not_a_break() {
    for new in [
        "run(); // never use console.log here",
        "/* console.log was here */ run();",
        "/**\n * Do not call console.log.\n */\nrun();",
    ] {
        let call = edit("/work/app/server/a.ts", "run();", new);
        assert_eq!(outcome(TS, call), (1, 0), "{new:?}");
    }
}

#[test]
fn a_match_in_a_string_is_not_a_break() {
    for new in [
        "const help = \"replace console.log with the logger\";",
        "const help = 'console.log';",
        "const help = `console.log is old`;",
    ] {
        let call = edit("/work/app/server/a.ts", "run();", new);
        assert_eq!(outcome(TS, call), (1, 0), "{new:?}");
    }
}

#[test]
fn a_match_in_the_code_of_a_template_string_is_a_break() {
    let call = edit(
        "/work/app/server/a.ts",
        "run();",
        "const s = `value: ${console.log(x)}`;",
    );
    assert_eq!(outcome(TS, call), (1, 1));
}

#[test]
fn where_all_also_reads_comments_and_strings() {
    let options = format!("{TS}\nwhere = \"all\"");
    let call = edit("/work/app/server/a.ts", "run();", "run(); // console.log");
    assert_eq!(outcome(&options, call), (1, 1));
    // Any file counts, also one that is not code.
    let call = write("/work/app/notes.md", "Use console.log.");
    assert_eq!(outcome("files = [\"*\"]\nwhere = \"all\"", call), (1, 1));
}

#[test]
fn where_code_does_not_check_a_file_that_is_not_code() {
    let call = write("/work/app/notes.md", "Use console.log.");
    assert_eq!(outcome("files = [\"*\"]", call), (0, 0));
}

#[test]
fn a_file_of_except_files_or_out_of_files_is_not_checked() {
    let options = format!("{TS}\nexcept_files = [\"*.test.ts\", \"tests/**\"]");
    for path in [
        "/work/app/server/a.test.ts",
        "/work/app/tests/a.ts",
        "/work/app/server/a.py",
    ] {
        let call = write(path, "console.log(1);\n");
        assert_eq!(outcome(&options, call), (0, 0), "{path}");
    }
    let call = write("/work/app/server/a.ts", "console.log(1);\n");
    assert_eq!(outcome(&options, call), (1, 1));
}

#[test]
fn an_empty_new_text_is_not_a_check() {
    let call = edit("/work/app/server/a.ts", "console.log(1);", "");
    assert_eq!(outcome(TS, call), (0, 0));
}

#[test]
fn write_counts_each_match_of_the_content() {
    // The old content is not in the log, so each match was written by
    // Claude.
    let call = write("/work/app/server/a.ts", "run();\nconsole.log(1);\n");
    assert_eq!(outcome(TS, call), (1, 1));
    let call = write("/work/app/server/a.ts", "// console.log\nrun();\n");
    assert_eq!(outcome(TS, call), (1, 0));
}

#[test]
fn multi_edit_compares_all_its_edits() {
    let multi = |edits: Value| {
        (
            "MultiEdit",
            json!({"file_path": "/work/app/server/a.ts", "edits": edits}),
        )
    };
    let added = multi(json!([
        {"old_string": "a();", "new_string": "a();"},
        {"old_string": "b();", "new_string": "b(); console.log(1);"},
    ]));
    assert_eq!(outcome(TS, added), (1, 1));
    // A line moved from one edit to another.
    let moved = multi(json!([
        {"old_string": "console.log(1);\na();", "new_string": "a();"},
        {"old_string": "b();", "new_string": "b();\nconsole.log(1);"},
    ]));
    assert_eq!(outcome(TS, moved), (1, 0));
    let empty = multi(json!([{"old_string": "a();", "new_string": ""}]));
    assert_eq!(outcome(TS, empty), (0, 0));
}

#[test]
fn notebook_edit_counts_only_when_its_text_and_kind_of_cell_are_known() {
    let notebook = |input: Value| ("NotebookEdit", input);
    let all = "files = [\"*.ipynb\"]\nwhere = \"all\"";
    let full = json!({"notebook_path": "/work/n.ipynb", "new_source": "console.log(1)",
        "cell_type": "code"});
    assert_eq!(outcome(all, notebook(full.clone())), (1, 1));
    let no_kind = json!({"notebook_path": "/work/n.ipynb", "new_source": "console.log(1)"});
    assert_eq!(outcome(all, notebook(no_kind)), (0, 0));
    let no_text = json!({"notebook_path": "/work/n.ipynb", "cell_type": "code",
        "edit_mode": "delete"});
    assert_eq!(outcome(all, notebook(no_text)), (0, 0));
    // The language of the notebook is not in the log, so its comments
    // cannot be told apart.
    assert_eq!(outcome("files = [\"*.ipynb\"]", notebook(full)), (0, 0));
}

#[test]
fn a_shell_command_that_writes_a_file_is_not_counted() {
    let call = (
        "Bash",
        json!({"command": "echo 'console.log(1)' > /work/app/server/a.ts"}),
    );
    assert_eq!(outcome(TS, call), (0, 0));
}

#[test]
fn an_edit_that_starts_inside_a_block_comment_is_not_a_wrong_break() {
    let path = "/work/app/server/a.ts";
    // The end of the comment is in the text.
    let call = edit(
        path,
        " the old logger\n */\nrun();",
        " console.log is the old logger\n */\nrun();",
    );
    assert_eq!(outcome(TS, call), (1, 0));
    // Lines of a doc comment.
    let call = edit(
        path,
        " * Logs the request.",
        " * Logs the request, never with console.log.",
    );
    assert_eq!(outcome(TS, call), (1, 0));
    // A real call after the end of the comment is still a break.
    let call = edit(path, " old\n */\nrun();", " old\n */\nconsole.log(1);");
    assert_eq!(outcome(TS, call), (1, 1));
}

#[test]
fn an_edit_that_starts_inside_a_string_is_not_a_wrong_break() {
    let path = "/work/app/server/a.ts";
    let call = edit(
        path,
        "use the logger\",\n  next: 1,",
        "use the logger, not console.log\",\n  next: 1,",
    );
    assert_eq!(outcome(TS, call), (1, 0));
    // Inside a Python docstring, with its end in the text.
    let call = edit(
        "/work/app/a.py",
        "Logs the request.\n\"\"\"\nrun()",
        "Logs the request, never with print().\n\"\"\"\nrun()",
    );
    assert_eq!(
        outcome("files = [\"*.py\"]", call.clone()),
        (1, 0),
        "{call:?}"
    );
    // Inside a template string, with its end in the text.
    let call = edit(path, "old text`;\nrun();", "old console.log text`;\nrun();");
    assert_eq!(outcome(TS, call), (1, 0));
}

#[test]
fn a_rule_that_was_not_loaded_does_not_count() {
    let dir = TempDir::new("not-loaded");
    let call = write("/work/app/server/a.ts", "console.log(1);\n");
    let mut early = tool("before", "s1", call.0, call.1.clone());
    early["timestamp"] = json!("2026-12-01T08:00:00.000Z");
    dir.write("-work-app/s1.jsonl", &[early, instructions("r1", "s1")]);
    dir.write("-work-app/s2.jsonl", &[tool("other", "s2", call.0, call.1)]);
    let rules = parse(&rule(TS)).unwrap().rules;
    let logs = dir.logs();
    let results = check(&rules, &logs.events, None);
    assert!(results[0].groups.is_empty());
}

#[test]
fn the_same_record_in_two_files_counts_once() {
    let dir = TempDir::new("copies");
    let call = write("/work/app/server/a.ts", "console.log(1);\n");
    let lines = [instructions("r1", "s1"), tool("c1", "s1", call.0, call.1)];
    dir.write("-work-app/s1.jsonl", &lines);
    dir.write("-work-app/s2.jsonl", &lines);
    let rules = parse(&rule(TS)).unwrap().rules;
    let logs = dir.logs();
    let results = check(&rules, &logs.events, None);
    let counts: Vec<_> = results[0].groups.values().collect();
    assert_eq!((counts[0].checks, counts[0].breaks), (1, 1));
    assert_eq!(results[0].breaks.len(), 1);
    assert_eq!(results[0].breaks[0].matched, "console.log");
}
