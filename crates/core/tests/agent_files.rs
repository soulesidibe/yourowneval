//! Checks `agent_files` rules on hand written logs: who made each edit of
//! some files, counted for the main agent.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use yourowneval_core::check::{AgentKey, RuleResult, check};
use yourowneval_core::logs::{Agent, EventKind, Logs, Timestamp, read, read_with_agent_types};
use yourowneval_core::rules::parse;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!(
            "yourowneval-agent-files-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    fn write(&self, relative: &str, lines: &[Value]) {
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        self.write_text(relative, &text);
    }

    fn write_text(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const TEXT: &str = "Go files are written by the `go-expert` agent.";
const CLAUDE_MD: &str = "# Rules\n\n- Go files are written by the `go-expert` agent.\n";

const RULES: &str = r#"
[[rule]]
id = "go-files-by-go-expert"
label = "Go files only by go-expert"
text = "Go files are written by the `go-expert` agent."
type = "agent_files"
files = ["*.go", "go.mod", "server/**"]
except_files = ["*_gen.go"]
agents = ["go-expert"]

[[rule]]
id = "go-files-by-plugin"
label = "Go files only by the plugin agent"
text = "Go files are written by the `go-expert` agent."
type = "agent_files"
files = ["*.go", "go.mod", "server/**"]
except_files = ["*_gen.go"]
agents = ["my-plugin:go-expert"]
"#;

fn time(clock: &str) -> String {
    format!("2026-12-01T{clock}:00.000Z")
}

fn instructions(uuid: &str, session: &str, clock: &str) -> Value {
    json!({"type": "attachment", "uuid": uuid, "timestamp": time(clock), "sessionId": session,
        "attachment": {"type": "instructions", "files": [
            {"path": "/work/app/CLAUDE.md", "type": "Project", "content": CLAUDE_MD}]}})
}

fn assistant(uuid: &str, session: &str, clock: &str, model: &str, block: Value) -> Value {
    let (version, effort) = if model == "claude-sonnet-5-6" {
        ("2.1.340", "low")
    } else {
        ("2.1.330", "high")
    };
    json!({"type": "assistant", "uuid": uuid, "timestamp": time(clock), "sessionId": session,
        "version": version, "effort": effort,
        "message": {"id": uuid, "model": model, "content": [block]}})
}

fn answer(uuid: &str, session: &str, clock: &str, model: &str) -> Value {
    assistant(
        uuid,
        session,
        clock,
        model,
        json!({"type": "text", "text": "I hand this over."}),
    )
}

/// An edit by a subagent, always with the model Haiku, so that a count
/// with this model would show that the model of the subagent was used.
fn edit(uuid: &str, session: &str, clock: &str, path: &str) -> Value {
    edit_with(uuid, session, clock, path, "claude-haiku-5-5")
}

fn edit_with(uuid: &str, session: &str, clock: &str, path: &str, model: &str) -> Value {
    let block = json!({"type": "tool_use", "id": format!("tool-{uuid}"), "name": "Edit",
        "input": {"file_path": path, "old_string": "a", "new_string": "b"}});
    assistant(uuid, session, clock, model, block)
}

fn write(uuid: &str, session: &str, clock: &str, path: &str, model: &str) -> Value {
    let block = json!({"type": "tool_use", "id": format!("tool-{uuid}"), "name": "Write",
        "input": {"file_path": path, "content": "package main\n"}});
    assistant(uuid, session, clock, model, block)
}

fn bash(uuid: &str, session: &str, clock: &str, command: &str) -> Value {
    let block = json!({"type": "tool_use", "id": format!("tool-{uuid}"), "name": "Bash",
        "input": {"command": command}});
    assistant(uuid, session, clock, "claude-opus-5-5", block)
}

fn meta(dir: &TempDir, session: &str, agent: &str, text: &str) {
    dir.write_text(
        &format!("-work-app/{session}/subagents/{agent}.meta.json"),
        text,
    );
}

fn subagent(dir: &TempDir, session: &str, agent: &str, kind: &str, lines: &[Value]) {
    dir.write(
        &format!("-work-app/{session}/subagents/{agent}.jsonl"),
        lines,
    );
    meta(
        dir,
        session,
        agent,
        &json!({"agentType": kind, "description": "Write the handler"}).to_string(),
    );
}

const OPUS: &str = "claude-opus-5-5";
const SONNET: &str = "claude-sonnet-5-6";

/// Session s1: the main agent loaded the rule, its subagents did not.
/// Session s2: only a subagent loaded the rule. Session s3: the main agent
/// loaded the rule after a first edit. Session s4: two models of the main
/// agent. Session s5: no answer of the main agent before the edit.
fn write_logs(dir: &TempDir) {
    dir.write(
        "-work-app/s1.jsonl",
        &[
            instructions("r1", "s1", "09:00"),
            answer("m1", "s1", "09:01", OPUS),
            edit_with("m2", "s1", "09:20", "/work/app/go.mod", OPUS),
            edit_with("m3", "s1", "09:21", "/work/app/README.md", OPUS),
            edit_with("m4", "s1", "09:22", "/work/app/api_gen.go", OPUS),
            bash("m5", "s1", "09:23", "echo 'package main' > /work/app/x.go"),
        ],
    );
    subagent(
        dir,
        "s1",
        "agent-right",
        "go-expert",
        &[edit("a1", "s1", "09:02", "/work/app/server/api.go")],
    );
    subagent(
        dir,
        "s1",
        "agent-other",
        "general-purpose",
        &[write(
            "b1",
            "s1",
            "09:03",
            "/work/app/server/api.go",
            "claude-haiku-5-5",
        )],
    );
    subagent(
        dir,
        "s1",
        "agent-plugin",
        "my-plugin:go-expert",
        &[edit("c1", "s1", "09:04", "/work/app/cmd/main.go")],
    );
    // Missing, damaged and empty agent files, and one without the field.
    dir.write(
        "-work-app/s1/subagents/agent-missing.jsonl",
        &[edit("d1", "s1", "09:05", "/work/app/a.go")],
    );
    dir.write(
        "-work-app/s1/subagents/agent-damaged.jsonl",
        &[edit("d2", "s1", "09:06", "/work/app/b.go")],
    );
    meta(dir, "s1", "agent-damaged", "{\"agentType\": \"go-ex");
    dir.write(
        "-work-app/s1/subagents/agent-empty.jsonl",
        &[edit("d3", "s1", "09:07", "/work/app/c.go")],
    );
    meta(dir, "s1", "agent-empty", "");
    dir.write(
        "-work-app/s1/subagents/agent-nofield.jsonl",
        &[edit("d4", "s1", "09:08", "/work/app/d.go")],
    );
    meta(dir, "s1", "agent-nofield", "{\"description\": \"x\"}");
    dir.write(
        "-work-app/s1/subagents/agent-number.jsonl",
        &[edit("d5", "s1", "09:09", "/work/app/e.go")],
    );
    meta(dir, "s1", "agent-number", "{\"agentType\": 7}");

    dir.write("-work-app/s2.jsonl", &[answer("n1", "s2", "09:00", OPUS)]);
    subagent(
        dir,
        "s2",
        "agent-loaded",
        "general-purpose",
        &[
            instructions("r2", "s2", "09:00"),
            edit("n2", "s2", "09:01", "/work/app/main.go"),
        ],
    );

    dir.write(
        "-work-app/s3.jsonl",
        &[
            answer("o1", "s3", "09:00", OPUS),
            instructions("r3", "s3", "10:00"),
        ],
    );
    subagent(
        dir,
        "s3",
        "agent-late",
        "general-purpose",
        &[
            edit("o2", "s3", "09:30", "/work/app/before.go"),
            edit("o3", "s3", "10:30", "/work/app/after.go"),
        ],
    );

    dir.write(
        "-work-app/s4.jsonl",
        &[
            instructions("r4", "s4", "09:00"),
            answer("p1", "s4", "09:00", OPUS),
            answer("p2", "s4", "09:10", SONNET),
        ],
    );
    subagent(
        dir,
        "s4",
        "agent-first",
        "go-expert",
        &[edit("p3", "s4", "09:01", "/work/app/one.go")],
    );
    subagent(
        dir,
        "s4",
        "agent-second",
        "general-purpose",
        &[edit("p4", "s4", "09:11", "/work/app/two.go")],
    );

    dir.write("-work-app/s5.jsonl", &[instructions("r5", "s5", "09:00")]);
    subagent(
        dir,
        "s5",
        "agent-alone",
        "general-purpose",
        &[edit("q1", "s5", "09:01", "/work/app/alone.go")],
    );
}

fn now() -> std::time::SystemTime {
    let now = Timestamp::parse("2026-12-10T12:00:00.000Z").unwrap();
    UNIX_EPOCH + Duration::from_millis(now.0 as u64)
}

fn logs(name: &str) -> (TempDir, Logs) {
    let dir = TempDir::new(name);
    write_logs(&dir);
    let logs = read_with_agent_types(&dir.0, 30, now()).unwrap();
    assert_eq!(logs.stats.unknown_format, 0);
    assert_eq!(logs.stats.damaged_lines, 0);
    (dir, logs)
}

fn totals(result: &RuleResult) -> Vec<(String, bool, usize, usize)> {
    result
        .totals
        .iter()
        .map(|(AgentKey { model, subagent }, counts)| {
            (model.clone(), *subagent, counts.checks, counts.breaks)
        })
        .collect()
}

/// Who made each break and the path, as `show` prints it.
fn breaks(result: &RuleResult) -> Vec<String> {
    result
        .breaks
        .iter()
        .map(|found| format!("{}{}", found.before, found.matched))
        .collect()
}

#[test]
fn reads_the_name_of_each_subagent() {
    let (_dir, logs) = logs("names");
    let name = |uuid_path: &str| {
        logs.events
            .iter()
            .find(|event| match &event.kind {
                EventKind::Assistant {
                    block: yourowneval_core::logs::Block::ToolCall(call),
                    ..
                } => format!("{:?}", call.input).contains(uuid_path),
                _ => false,
            })
            .map(|event| event.agent.agent_type().map(String::from))
            .unwrap()
    };
    assert_eq!(
        name("server/api.go\", old_string"),
        Some("go-expert".into())
    );
    assert_eq!(name("cmd/main.go"), Some("my-plugin:go-expert".into()));
    assert_eq!(name("/work/app/a.go"), None, "missing");
    assert_eq!(name("/work/app/b.go"), None, "damaged");
    assert_eq!(name("/work/app/c.go"), None, "empty");
    assert_eq!(name("/work/app/d.go"), None, "without the field");
    assert_eq!(name("/work/app/e.go"), None, "not a text");
    assert_eq!(name("go.mod"), None, "main agent");
}

#[test]
fn the_names_are_read_only_when_asked() {
    let dir = TempDir::new("not-asked");
    write_logs(&dir);
    let logs = read(&dir.0, 30, now()).unwrap();
    assert!(
        logs.events
            .iter()
            .all(|event| event.agent.agent_type().is_none())
    );
    // A subagent is still told apart from the main agent.
    assert!(logs.events.iter().any(|e| e.agent != Agent::Main));
}

#[test]
fn counts_each_edit_for_the_main_agent() {
    let (_dir, logs) = logs("counts");
    let rules = parse(RULES).unwrap().rules;
    let results = check(&rules, &logs.events, None);
    let result = &results[0];
    // s1: go-expert followed, general-purpose broke it, the plugin agent
    // followed, the main agent broke it on go.mod. README.md, api_gen.go,
    // the shell command and the subagents with no name are not checks.
    // s2: the main agent never loaded the rule. s3: one edit after the rule
    // was loaded. s4: one edit with each model. s5: no answer of the main
    // agent before the edit.
    assert_eq!(
        totals(result),
        vec![
            (OPUS.to_string(), false, 6, 3),
            (SONNET.to_string(), false, 1, 1),
        ]
    );
    assert_eq!(
        breaks(result),
        vec![
            "general-purpose: /work/app/server/api.go",
            "general-purpose: /work/app/two.go",
            "main agent: /work/app/go.mod",
            "general-purpose: /work/app/after.go",
        ]
    );
    assert!(result.breaks.iter().all(|found| !found.subagent));
    assert_eq!(
        result
            .breaks
            .iter()
            .map(|found| found.model.as_str())
            .collect::<Vec<_>>(),
        vec![OPUS, SONNET, OPUS, OPUS]
    );
    assert!(result.loaded_main);
    assert!(!result.loaded_subagent);
    // The version and the effort are those of the main agent.
    let sonnet = result
        .totals
        .iter()
        .find(|(key, _)| key.model == SONNET)
        .unwrap()
        .1;
    assert_eq!(sonnet.efforts.iter().collect::<Vec<_>>(), vec!["low"]);
    assert_eq!(sonnet.versions.iter().collect::<Vec<_>>(), vec!["2.1.340"]);
    let opus = result
        .totals
        .iter()
        .find(|(key, _)| key.model == OPUS)
        .unwrap()
        .1;
    assert_eq!(opus.efforts.iter().collect::<Vec<_>>(), vec!["high"]);
    assert_eq!(opus.sessions_checked, 3);
    assert_eq!(opus.sessions_broken, 2);
}

#[test]
fn a_rule_with_a_plugin_name_matches_only_this_name() {
    let (_dir, logs) = logs("plugin");
    let rules = parse(RULES).unwrap().rules;
    let results = check(&rules, &logs.events, None);
    let result = &results[1];
    assert_eq!(
        breaks(result),
        vec![
            "go-expert: /work/app/one.go",
            "go-expert: /work/app/server/api.go",
            "general-purpose: /work/app/server/api.go",
            "general-purpose: /work/app/two.go",
            "main agent: /work/app/go.mod",
            "general-purpose: /work/app/after.go",
        ]
    );
    assert_eq!(
        totals(result),
        vec![
            (OPUS.to_string(), false, 6, 5),
            (SONNET.to_string(), false, 1, 1),
        ]
    );
}

#[test]
fn without_the_names_no_edit_of_a_subagent_is_a_check() {
    let dir = TempDir::new("no-names");
    write_logs(&dir);
    let logs = read(&dir.0, 30, now()).unwrap();
    let rules = parse(RULES).unwrap().rules;
    let results = check(&rules, &logs.events, None);
    assert_eq!(breaks(&results[0]), vec!["main agent: /work/app/go.mod"]);
    assert_eq!(totals(&results[0]), vec![(OPUS.to_string(), false, 1, 1)]);
}

#[test]
fn a_rule_with_no_text_counts_in_every_session() {
    let (_dir, logs) = logs("no-text");
    let rules = parse(&RULES.replace(&format!("text = \"{TEXT}\"\n"), ""))
        .unwrap()
        .rules;
    assert!(rules[0].text.is_none());
    let results = check(&rules, &logs.events, None);
    // s2 now counts, and s3 counts both edits. s5 still has no answer of
    // the main agent.
    assert_eq!(
        breaks(&results[0]),
        vec![
            "general-purpose: /work/app/main.go",
            "general-purpose: /work/app/server/api.go",
            "general-purpose: /work/app/two.go",
            "main agent: /work/app/go.mod",
            "general-purpose: /work/app/before.go",
            "general-purpose: /work/app/after.go",
        ]
    );
}

/// The same session in two project folders, with the agent file beside
/// only one copy of the subagent log. `-work-app` is read first.
fn write_copies(dir: &TempDir, meta_in: &str) {
    for project in ["-work-app", "-work-app-old"] {
        dir.write(
            &format!("{project}/s7.jsonl"),
            &[
                instructions("r7", "s7", "09:00"),
                answer("m7", "s7", "09:01", OPUS),
            ],
        );
        dir.write(
            &format!("{project}/s7/subagents/agent-x.jsonl"),
            &[
                instructions("r8", "s7", "09:02"),
                edit("e7", "s7", "09:03", "/work/app/server/api.go"),
            ],
        );
    }
    dir.write_text(
        &format!("{meta_in}/s7/subagents/agent-x.meta.json"),
        &json!({"agentType": "general-purpose"}).to_string(),
    );
}

const COPY_RULES: &str = r#"
[[rule]]
id = "go-files-by-go-expert"
label = "Go files only by go-expert"
text = "Go files are written by the `go-expert` agent."
type = "agent_files"
files = ["*.go"]
agents = ["go-expert"]

[[rule]]
id = "no-server"
label = "No edit in server"
text = "Go files are written by the `go-expert` agent."
type = "protected_files"
files = ["server/**"]
"#;

#[test]
fn a_name_from_another_copy_of_the_record_is_used() {
    for meta_in in ["-work-app", "-work-app-old"] {
        let dir = TempDir::new(&format!("copies{meta_in}"));
        write_copies(&dir, meta_in);
        let logs = read_with_agent_types(&dir.0, 30, now()).unwrap();
        let rules = parse(COPY_RULES).unwrap().rules;
        let results = check(&rules, &logs.events, None);
        assert_eq!(
            breaks(&results[0]),
            vec!["general-purpose: /work/app/server/api.go"],
            "agent file in {meta_in}"
        );
        assert_eq!(totals(&results[0]), vec![(OPUS.to_string(), false, 1, 1)]);
        // The rule loaded by the subagent is still found, and the edit is
        // counted once, as without the names.
        let without = check(&rules, &read(&dir.0, 30, now()).unwrap().events, None);
        assert_eq!(
            totals(&results[1]),
            vec![("claude-haiku-5-5".to_string(), true, 1, 1)],
            "agent file in {meta_in}"
        );
        assert_eq!(totals(&results[1]), totals(&without[1]));
    }
}
