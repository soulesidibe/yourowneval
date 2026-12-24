//! Finds from which moment a rule was loaded, in hand written logs.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use yourowneval_core::loaded::{Loaded, RuleSource};
use yourowneval_core::logs::{Agent, Block, Event, EventKind, Logs, RuleKind, Timestamp, read};

/// A folder in the temporary folder, removed at the end of the test.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path =
            std::env::temp_dir().join(format!("yourowneval-loaded-{}-{name}", std::process::id()));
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
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn time(clock: &str) -> String {
    format!("2026-12-01T{clock}:00.000Z")
}

fn at(clock: &str) -> Timestamp {
    Timestamp::parse(&time(clock)).unwrap()
}

fn file(path: &str, kind: &str, content: &str) -> Value {
    json!({"path": path, "type": kind, "content": content})
}

fn instructions(uuid: &str, session: &str, clock: &str, files: &[Value]) -> Value {
    json!({"type": "attachment", "uuid": uuid, "timestamp": time(clock), "sessionId": session,
        "attachment": {"type": "instructions", "files": files}})
}

fn nested(uuid: &str, session: &str, clock: &str, file: Value) -> Value {
    json!({"type": "attachment", "uuid": uuid, "timestamp": time(clock), "sessionId": session,
        "attachment": {"type": "nested_memory", "path": file["path"].clone(), "content": file}})
}

fn text(uuid: &str, session: &str, clock: &str, text: &str) -> Value {
    json!({"type": "assistant", "uuid": uuid, "timestamp": time(clock), "sessionId": session,
        "message": {"id": uuid, "model": "claude-opus-5-5",
            "content": [{"type": "text", "text": text}]}})
}

const PROJECT: &str = "/work/app/CLAUDE.md";
const USER: &str = "/home/me/.claude/CLAUDE.md";
const WEB: &str = "/work/app/web/CLAUDE.md";
const MEMORY: &str = "/home/me/.claude/projects/-work-app/memory/MEMORY.md";

/// Session s1 has a main agent and two subagents, s2 has no rule record and
/// s3 was compacted.
fn write_logs(dir: &TempDir) -> Logs {
    let project = file(PROJECT, "Project", "# Rules\n\n- never use npx\n");
    dir.write(
        "-work-app/s1.jsonl",
        &[
            json!({"type": "user", "uuid": "m0", "timestamp": time("08:59")}),
            instructions(
                "m1",
                "s1",
                "09:00",
                &[
                    project.clone(),
                    file(USER, "User", "* No em dashes\n"),
                    file(MEMORY, "AutoMem", "- the app uses vitest\n"),
                ],
            ),
            text("m2", "s1", "09:10", "main before"),
            nested(
                "m3",
                "s1",
                "09:20",
                file(
                    WEB,
                    "Project",
                    "1. Always run the web tests\n   before a commit\n",
                ),
            ),
            text("m4", "s1", "09:30", "main after"),
        ],
    );
    dir.write(
        "-work-app/s1/subagents/agent-a.jsonl",
        &[
            instructions("a1", "s1", "09:15", std::slice::from_ref(&project)),
            text("a2", "s1", "09:16", "sub a"),
        ],
    );
    dir.write(
        "-work-app/s1/subagents/workflows/w1/agent-b.jsonl",
        &[text("b1", "s1", "09:17", "sub b")],
    );
    dir.write("-work-app/s2.jsonl", &[text("h1", "s2", "09:00", "helper")]);
    dir.write(
        "-work-app/s3.jsonl",
        &[
            instructions("c1", "s3", "08:00", std::slice::from_ref(&project)),
            text("c2", "s3", "08:30", "before compaction"),
            instructions(
                "c3",
                "s3",
                "09:00",
                &[file(PROJECT, "Project", "- keep functions short\n")],
            ),
            text("c4", "s3", "09:30", "after compaction"),
        ],
    );
    let now = UNIX_EPOCH + Duration::from_millis(at("12:00").0 as u64);
    let logs = read(&dir.0, 30, now).unwrap();
    assert_eq!(logs.stats.unknown_format, 0);
    logs
}

fn event<'a>(logs: &'a Logs, said: &str) -> &'a Event {
    logs.events
        .iter()
        .find(|event| {
            matches!(&event.kind, EventKind::Assistant { block: Block::Text(t), .. } if t == said)
        })
        .unwrap()
}

#[test]
fn rule_loaded_at_the_start() {
    let dir = TempDir::new("start");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("never use npx");
    assert_eq!(rule.since("s1", &Agent::Main), Some(at("09:00")));
    assert!(rule.counts(event(&logs, "main before")));
    assert!(rule.counts(event(&logs, "main after")));
}

#[test]
fn rule_loaded_later_by_nested_memory() {
    let dir = TempDir::new("nested");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("Always run the web tests before a commit");
    assert_eq!(rule.since("s1", &Agent::Main), Some(at("09:20")));
    assert!(!rule.counts(event(&logs, "main before")));
    assert!(rule.counts(event(&logs, "main after")));
}

#[test]
fn an_event_at_the_moment_of_loading_counts() {
    let dir = TempDir::new("same-time");
    dir.write(
        "-work-app/s1.jsonl",
        &[
            instructions(
                "m1",
                "s1",
                "09:00",
                &[file(PROJECT, "Project", "- use pnpm\n")],
            ),
            text("m2", "s1", "09:00", "same time"),
        ],
    );
    let now = UNIX_EPOCH + Duration::from_millis(at("12:00").0 as u64);
    let logs = read(&dir.0, 30, now).unwrap();
    let loaded = Loaded::new(&logs.events);
    assert!(loaded.rule("use pnpm").counts(event(&logs, "same time")));
}

#[test]
fn rule_never_loaded() {
    let dir = TempDir::new("never");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("use yarn");
    assert_eq!(rule.since("s1", &Agent::Main), None);
    assert!(logs.events.iter().all(|event| !rule.counts(event)));
}

#[test]
fn session_with_no_rule_record() {
    let dir = TempDir::new("helper");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("never use npx");
    assert_eq!(rule.since("s2", &Agent::Main), None);
    assert!(!rule.counts(event(&logs, "helper")));
}

#[test]
fn subagent_with_and_without_the_rule() {
    let dir = TempDir::new("subagent");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);
    let sub_a = event(&logs, "sub a");
    let sub_b = event(&logs, "sub b");
    assert!(matches!(sub_a.agent, Agent::Subagent(_)));
    assert!(matches!(sub_b.agent, Agent::Subagent(_)));
    assert_ne!(sub_a.agent, sub_b.agent);

    // The subagent got the project file in its own record.
    let npx = loaded.rule("never use npx");
    assert_eq!(npx.since("s1", &sub_a.agent), Some(at("09:15")));
    assert!(npx.counts(sub_a));

    // The main agent got the user file, this subagent did not.
    let dashes = loaded.rule("no em dashes");
    assert_eq!(dashes.since("s1", &Agent::Main), Some(at("09:00")));
    assert_eq!(dashes.since("s1", &sub_a.agent), None);
    assert!(!dashes.counts(sub_a));
}

#[test]
fn two_subagents_of_one_session_where_only_one_has_the_rule() {
    let dir = TempDir::new("two-subagents");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("never use npx");
    let sub_a = event(&logs, "sub a");
    let sub_b = event(&logs, "sub b");
    assert_eq!(sub_a.session, sub_b.session);
    assert!(rule.counts(sub_a));
    assert_eq!(rule.since("s1", &sub_b.agent), None);
    assert!(!rule.counts(sub_b));
}

#[test]
fn compaction_does_not_reset_the_first_moment() {
    let dir = TempDir::new("compacted");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);

    // The second record no longer has the rule, and it stays loaded.
    let npx = loaded.rule("never use npx");
    assert_eq!(npx.since("s3", &Agent::Main), Some(at("08:00")));
    assert!(npx.counts(event(&logs, "before compaction")));
    assert!(npx.counts(event(&logs, "after compaction")));

    // A rule of the second record only is loaded from that record.
    let short = loaded.rule("keep functions short");
    assert_eq!(short.since("s3", &Agent::Main), Some(at("09:00")));
    assert!(!short.counts(event(&logs, "before compaction")));
    assert!(short.counts(event(&logs, "after compaction")));
}

#[test]
fn rule_text_with_other_white_space_and_list_marker() {
    let dir = TempDir::new("normalize");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);
    for text in ["-   no EM\tdashes", "1) No em dashes", "  + no em dashes\n"] {
        assert_eq!(
            loaded.rule(text).since("s1", &Agent::Main),
            Some(at("09:00")),
            "{text}"
        );
    }
    // A text over two lines of a list item, written on one line.
    let web = loaded.rule("* always run the web tests before a commit");
    assert_eq!(web.since("s1", &Agent::Main), Some(at("09:20")));
    // The whole text must be a part of the file.
    assert_eq!(
        loaded.rule("no em dashes ever").since("s1", &Agent::Main),
        None
    );
    assert_eq!(loaded.rule("   ").since("s1", &Agent::Main), None);
}

#[test]
fn auto_memory_is_not_a_rule_file() {
    let dir = TempDir::new("automem");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);
    assert_eq!(
        loaded.rule("the app uses vitest").since("s1", &Agent::Main),
        None
    );
    assert!(loaded.files().all(|file| !file.content.contains("vitest")));
}

#[test]
fn distinct_rule_files_of_the_period() {
    let dir = TempDir::new("files");
    let logs = write_logs(&dir);
    let loaded = Loaded::new(&logs.events);
    let files: Vec<_> = loaded.files().cloned().collect();
    let source = |kind, content: &str| RuleSource {
        kind,
        content: content.into(),
    };
    assert_eq!(
        files,
        [
            source(RuleKind::Project, "# Rules\n\n- never use npx\n"),
            source(RuleKind::User, "* No em dashes\n"),
            source(RuleKind::Project, "- keep functions short\n"),
            source(
                RuleKind::Project,
                "1. Always run the web tests\n   before a commit\n"
            ),
        ]
    );
}

fn time_on(day: &str, clock: &str) -> String {
    format!("2026-{day}T{clock}:00.000Z")
}

fn noon(day: &str) -> std::time::SystemTime {
    UNIX_EPOCH + Duration::from_millis(Timestamp::parse(&time_on(day, "12:00")).unwrap().0 as u64)
}

/// Writes an older session and a session resumed from it, whose file starts
/// with a copy of the old rule record. `old` and `new` are the session names.
fn write_resumed(dir: &TempDir, old: &str, new: &str) -> Logs {
    let rule = instructions(
        "r1",
        old,
        "09:00",
        &[file(PROJECT, "Project", "- never use npx\n")],
    );
    dir.write(
        &format!("-work-app/{old}.jsonl"),
        &[rule.clone(), text("o1", old, "09:10", "old answer")],
    );
    dir.write(
        &format!("-work-app/{new}.jsonl"),
        &[
            rule,
            text("o1", old, "09:10", "old answer"),
            text("n1", new, "10:00", "new answer"),
        ],
    );
    let now = UNIX_EPOCH + Duration::from_millis(at("12:00").0 as u64);
    read(&dir.0, 30, now).unwrap()
}

fn texts_said(logs: &Logs, said: &str) -> usize {
    logs.events
        .iter()
        .filter(
            |e| matches!(&e.kind, EventKind::Assistant { block: Block::Text(t), .. } if t == said),
        )
        .count()
}

#[test]
fn copied_rule_record_counts_for_the_resumed_session() {
    let dir = TempDir::new("resumed");
    let logs = write_resumed(&dir, "s1", "s2");
    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("never use npx");
    assert_eq!(rule.since("s1", &Agent::Main), Some(at("09:00")));
    assert_eq!(rule.since("s2", &Agent::Main), Some(at("09:00")));
    assert!(rule.counts(event(&logs, "new answer")));
    assert!(rule.counts(event(&logs, "old answer")));
    // A copied assistant record is still counted once.
    assert_eq!(texts_said(&logs, "old answer"), 1);
}

#[test]
fn resumed_session_does_not_depend_on_the_order_of_files() {
    // The same logs as above, with the new session first by name.
    let dir = TempDir::new("resumed-order");
    let logs = write_resumed(&dir, "s2", "s1");
    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("never use npx");
    assert_eq!(rule.since("s2", &Agent::Main), Some(at("09:00")));
    assert_eq!(rule.since("s1", &Agent::Main), Some(at("09:00")));
    assert!(rule.counts(event(&logs, "new answer")));
    assert_eq!(texts_said(&logs, "old answer"), 1);
}

#[test]
fn copied_rule_record_of_a_subagent_keeps_its_agent() {
    let dir = TempDir::new("resumed-subagent");
    let rule = instructions(
        "r1",
        "s1",
        "09:00",
        &[file(PROJECT, "Project", "- never use npx\n")],
    );
    dir.write(
        "-work-app/s2/subagents/agent-a.jsonl",
        &[rule, text("a1", "s2", "10:00", "sub answer")],
    );
    dir.write(
        "-work-app/s2.jsonl",
        &[text("m1", "s2", "10:00", "main answer")],
    );
    let now = UNIX_EPOCH + Duration::from_millis(at("12:00").0 as u64);
    let logs = read(&dir.0, 30, now).unwrap();
    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("never use npx");
    assert!(rule.counts(event(&logs, "sub answer")));
    assert!(!rule.counts(event(&logs, "main answer")));
}

#[test]
fn rule_record_older_than_the_period_is_kept_for_an_active_session() {
    let dir = TempDir::new("old-rule");
    let npx = file(PROJECT, "Project", "- never use npx\n");
    let stale = file(USER, "User", "- no em dashes\n");
    let record = |uuid: &str, session: &str, day: &str, files: &[Value]| {
        json!({"type": "attachment", "uuid": uuid, "timestamp": time_on(day, "09:00"),
            "sessionId": session, "attachment": {"type": "instructions", "files": files}})
    };
    let say = |uuid: &str, session: &str, day: &str, said: &str| {
        json!({"type": "assistant", "uuid": uuid, "timestamp": time_on(day, "10:00"),
            "sessionId": session, "message": {"id": uuid, "model": "claude-opus-5-5",
                "content": [{"type": "text", "text": said}]}})
    };
    // s1 began 40 days before and goes on today.
    dir.write(
        "-work-app/s1.jsonl",
        &[
            record("r1", "s1", "11-14", std::slice::from_ref(&npx)),
            say("a1", "s1", "11-14", "long ago"),
            say("a2", "s1", "12-24", "today"),
        ],
    );
    // s2 has nothing in the period.
    dir.write(
        "-work-app/s2.jsonl",
        &[
            record("r2", "s2", "11-14", std::slice::from_ref(&stale)),
            say("b1", "s2", "11-14", "stale"),
        ],
    );
    let logs = read(&dir.0, 30, noon("12-24")).unwrap();
    // Other old records are still dropped.
    assert_eq!(texts_said(&logs, "long ago"), 0);
    assert_eq!(texts_said(&logs, "stale"), 0);

    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("never use npx");
    assert_eq!(
        rule.since("s1", &Agent::Main),
        Timestamp::parse(&time_on("11-14", "09:00"))
    );
    assert!(rule.counts(event(&logs, "today")));
    assert_eq!(loaded.rule("no em dashes").since("s2", &Agent::Main), None);
    let files: Vec<_> = loaded.files().cloned().collect();
    assert_eq!(
        files,
        [RuleSource {
            kind: RuleKind::Project,
            content: "- never use npx\n".into()
        }]
    );
}

#[test]
fn old_rule_record_copied_into_a_resumed_file_counts_for_it() {
    let dir = TempDir::new("old-copy");
    let rule = json!({"type": "attachment", "uuid": "r1", "timestamp": time_on("11-14", "09:00"),
        "sessionId": "s1", "attachment": {"type": "instructions",
            "files": [file(PROJECT, "Project", "- never use npx\n")]}});
    dir.write(
        "-work-app/s2.jsonl",
        &[
            rule,
            json!({"type": "assistant", "uuid": "n1", "timestamp": time_on("12-24", "10:00"),
                "sessionId": "s2", "message": {"id": "n1", "model": "claude-opus-5-5",
                    "content": [{"type": "text", "text": "today"}]}}),
        ],
    );
    let logs = read(&dir.0, 30, noon("12-24")).unwrap();
    let loaded = Loaded::new(&logs.events);
    let rule = loaded.rule("never use npx");
    assert!(rule.counts(event(&logs, "today")));
    // The old session has nothing in the period.
    assert_eq!(rule.since("s1", &Agent::Main), None);
}
