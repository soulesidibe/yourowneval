//! Reads the hand written logs in `tests/fixtures/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use yourowneval_core::logs::{
    Agent, Block, Error, Event, EventKind, Logs, Replacement, RuleFile, RuleKind, Stats, Timestamp,
    ToolCall, ToolInput, WarningKind, read,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn at(text: &str) -> SystemTime {
    let millis = Timestamp::parse(text).unwrap().0;
    UNIX_EPOCH + Duration::from_millis(millis as u64)
}

fn read_fixture(name: &str, days: u32) -> Logs {
    read(&fixture(name), days, at("2026-12-24T00:00:00Z")).unwrap()
}

/// A folder in the temporary folder, removed at the end of the test.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path =
            std::env::temp_dir().join(format!("yourowneval-logs-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn texts(logs: &Logs) -> Vec<&str> {
    logs.events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Assistant {
                block: Block::Text(text),
                ..
            } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn tool_names(logs: &Logs) -> Vec<&str> {
    logs.events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Assistant {
                block: Block::ToolCall(call),
                ..
            } => Some(call.name.as_str()),
            _ => None,
        })
        .collect()
}

fn rule(path: &str, kind: RuleKind, content: &str) -> RuleFile {
    RuleFile {
        path: path.into(),
        kind,
        content: content.into(),
    }
}

#[test]
fn reads_every_needed_event_in_time_order() {
    let logs = read_fixture("logs", 30);
    assert_eq!(
        texts(&logs),
        [
            "Done.",
            "Found three tests.",
            "Checked the build.",
            "I fix the import."
        ]
    );
    assert_eq!(
        tool_names(&logs),
        ["Bash", "Edit", "Write", "MultiEdit", "NotebookEdit", "Read"]
    );
    assert_eq!(logs.events.len(), 13);
    assert!(logs.events.windows(2).all(|w| w[0].time <= w[1].time));
}

#[test]
fn counts_files_damaged_lines_and_unknown_formats() {
    let logs = read_fixture("logs", 30);
    assert_eq!(
        logs.stats,
        Stats {
            files: 4,
            damaged_lines: 1,
            unknown_format: 1,
            unreadable: 0,
            unopened_links: 0,
        }
    );
    let warnings: Vec<_> = logs.warnings.iter().map(|w| (w.kind, w.line)).collect();
    assert_eq!(
        warnings,
        [
            (WarningKind::DamagedLine, Some(5)),
            (WarningKind::UnknownFormat, Some(10)),
        ]
    );
}

#[test]
fn assistant_text_has_all_its_fields() {
    let logs = read_fixture("logs", 30);
    assert_eq!(
        logs.events[1],
        Event {
            session: "s1".into(),
            time: Timestamp::parse("2026-12-01T10:00:00.000Z").unwrap(),
            version: Some("2.1.330".into()),
            agent: Agent::Main,
            cwd: None,
            kind: EventKind::Assistant {
                model: "claude-opus-5-5".into(),
                effort: Some("high".into()),
                block: Block::Text("Done.".into()),
            },
        }
    );
}

#[test]
fn tool_calls_have_typed_input() {
    let logs = read_fixture("logs", 30);
    let calls: Vec<&ToolCall> = logs
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Assistant {
                block: Block::ToolCall(call),
                ..
            } => Some(call),
            _ => None,
        })
        .collect();
    let inputs: Vec<&ToolInput> = calls.iter().map(|call| &call.input).collect();
    assert_eq!(
        inputs,
        [
            &ToolInput::Bash {
                command: "cd app && npx vitest".into()
            },
            &ToolInput::Edit {
                file_path: "/work/app/a.ts".into(),
                old_string: "a".into(),
                new_string: "b".into(),
            },
            &ToolInput::Write {
                file_path: "/work/app/b.ts".into(),
                content: "text".into(),
            },
            &ToolInput::MultiEdit {
                file_path: "/work/app/c.ts".into(),
                edits: vec![
                    Replacement {
                        old_string: "x".into(),
                        new_string: "y".into(),
                    },
                    Replacement {
                        old_string: "1".into(),
                        new_string: "2".into(),
                    },
                ],
            },
            &ToolInput::NotebookEdit {
                notebook_path: "/work/app/n.ipynb".into(),
                new_source: Some("print(1)".into()),
                cell_type: None,
            },
            &ToolInput::Other,
        ]
    );
    assert_eq!(calls[0].id, "toolu_1");
}

#[test]
fn rule_files_skip_the_memory_of_claude() {
    let logs = read_fixture("logs", 30);
    let first = &logs.events[0];
    assert_eq!(
        first.kind,
        EventKind::RulesLoaded {
            files: vec![
                rule(
                    "/work/app/CLAUDE.md",
                    RuleKind::Project,
                    "- never use npx\n"
                ),
                rule(
                    "/home/me/.claude/CLAUDE.md",
                    RuleKind::User,
                    "- no em dashes\n"
                ),
            ]
        }
    );
    // This short record has no session field, so the session comes from the
    // name of the file.
    assert_eq!(first.session, "s1");
    assert_eq!(first.version, None);
    assert_eq!(first.agent, Agent::Main);
}

#[test]
fn nested_rule_file_is_a_rules_loaded_event() {
    let logs = read_fixture("logs", 30);
    let nested = logs
        .events
        .iter()
        .find(|event| event.time == Timestamp::parse("2026-12-01T10:05:00Z").unwrap())
        .unwrap();
    assert_eq!(
        nested.kind,
        EventKind::RulesLoaded {
            files: vec![rule(
                "/work/app/web/CLAUDE.md",
                RuleKind::Project,
                "- use pnpm\n"
            )]
        }
    );
}

#[test]
fn same_record_in_two_files_is_counted_once() {
    let logs = read_fixture("logs", 30);
    assert_eq!(texts(&logs).iter().filter(|t| **t == "Done.").count(), 1);
}

#[test]
fn kept_copy_does_not_depend_on_the_order_of_files() {
    // Without a session field, the session comes from the file, so the kept
    // copy can be seen.
    let line = r#"{"type":"assistant","uuid":"d1","timestamp":"2026-12-01T10:00:00Z","message":{"model":"claude-opus-5-5","content":[{"type":"text","text":"Same."}]}}"#;
    let dir = TempDir::new("order");
    for name in ["p/b.jsonl", "p/a.jsonl", "p/c.jsonl", "q/a.jsonl"] {
        dir.write(name, &format!("{line}\n"));
    }
    let first = read(&dir.0, 30, at("2026-12-24T00:00:00Z")).unwrap();
    assert_eq!(first.events.len(), 1);
    assert_eq!(first.events[0].session, "a");
    for _ in 0..20 {
        let again = read(&dir.0, 30, at("2026-12-24T00:00:00Z")).unwrap();
        assert_eq!(again.events, first.events);
    }
}

#[test]
fn damaged_line_in_the_middle_does_not_stop_the_file() {
    let logs = read_fixture("logs", 30);
    assert_eq!(logs.stats.damaged_lines, 1);
    // The lines after the damaged line are read.
    assert!(tool_names(&logs).contains(&"Bash"));
}

#[test]
fn unfinished_last_line_is_not_an_error() {
    let logs = read_fixture("logs", 30);
    assert!(!logs.warnings.iter().any(|w| w.line == Some(14)));
}

#[test]
fn finished_last_line_without_end_of_line_is_read() {
    let dir = TempDir::new("last-line");
    dir.write(
        "p/s.jsonl",
        r#"{"type":"assistant","uuid":"l1","timestamp":"2026-12-01T10:00:00Z","message":{"model":"claude-opus-5-5","content":[{"type":"text","text":"Last."}]}}"#,
    );
    let logs = read(&dir.0, 30, at("2026-12-24T00:00:00Z")).unwrap();
    assert_eq!(texts(&logs), ["Last."]);
}

#[test]
fn unknown_types_and_other_attachments_are_ignored_without_warning() {
    let logs = read_fixture("logs", 30);
    // The snapshot, user and hook lines give no event and no warning.
    assert_eq!(logs.warnings.len(), 2);
    assert!(
        logs.events
            .iter()
            .all(|event| matches!(event.kind, EventKind::Assistant { .. })
                || matches!(event.kind, EventKind::RulesLoaded { .. }))
    );
}

#[test]
fn synthetic_model_and_thinking_give_no_event() {
    let logs = read_fixture("logs", 30);
    assert!(!texts(&logs).contains(&"No response requested."));
    assert!(logs.events.iter().all(|event| match &event.kind {
        EventKind::Assistant { model, .. } => model != "<synthetic>",
        _ => true,
    }));
}

#[test]
fn record_with_two_blocks_gives_two_events() {
    let logs = read_fixture("logs", 30);
    let time = Timestamp::parse("2026-12-01T10:02:00Z").unwrap();
    let blocks: Vec<_> = logs
        .events
        .iter()
        .filter(|event| event.time == time)
        .map(|event| match &event.kind {
            EventKind::Assistant { model, block, .. } => {
                assert_eq!(model, "claude-sonnet-5-6");
                matches!(block, Block::Text(_))
            }
            other => panic!("unexpected event {other:?}"),
        })
        .collect();
    assert_eq!(blocks, [true, false]);
}

#[test]
fn subagent_comes_from_the_folder_or_the_sidechain_flag() {
    let logs = read_fixture("logs", 30);
    let agent_of = |text: &str| {
        logs.events
            .iter()
            .find(|event| {
                matches!(&event.kind, EventKind::Assistant { block: Block::Text(t), .. } if t == text)
            })
            .map(|event| (event.agent.clone(), event.session.clone()))
    };
    assert_eq!(agent_of("Done."), Some((Agent::Main, "s1".into())));
    assert_eq!(
        agent_of("Found three tests.").map(|(agent, session)| (role(&agent), session)),
        Some(("subagent", "s1".into()))
    );
    // In a deeper folder under subagents, without the sidechain flag.
    assert_eq!(
        agent_of("Checked the build.").map(|(agent, session)| (role(&agent), session)),
        Some(("subagent", "s1".into()))
    );

    let dir = TempDir::new("sidechain-flag");
    dir.write(
        "p/s.jsonl",
        "{\"type\":\"assistant\",\"uuid\":\"c1\",\"timestamp\":\"2026-12-01T10:00:00Z\",\"isSidechain\":true,\"message\":{\"model\":\"claude-opus-5-5\",\"content\":[{\"type\":\"text\",\"text\":\"Side.\"}]}}\n",
    );
    let logs = read(&dir.0, 30, at("2026-12-24T00:00:00Z")).unwrap();
    assert_eq!(role(&logs.events[0].agent), "subagent");
}

/// The kind of agent, without the identity of a subagent, which has no
/// public value.
fn role(agent: &Agent) -> &'static str {
    match agent {
        Agent::Main => "main",
        Agent::Subagent(_) => "subagent",
    }
}

#[test]
fn each_subagent_file_is_its_own_agent() {
    let logs = read_fixture("logs", 30);
    let agent_of = |text: &str| {
        logs.events
            .iter()
            .find(|event| {
                matches!(&event.kind, EventKind::Assistant { block: Block::Text(t), .. } if t == text)
            })
            .map(|event| (event.agent.clone(), event.session.clone()))
    };
    assert_eq!(agent_of("Done."), Some((Agent::Main, "s1".into())));
    let Some((first @ Agent::Subagent(_), session)) = agent_of("Found three tests.") else {
        panic!("not a subagent");
    };
    assert_eq!(session, "s1");
    // In a deeper folder under subagents, without the sidechain flag.
    let Some((second @ Agent::Subagent(_), session)) = agent_of("Checked the build.") else {
        panic!("not a subagent");
    };
    assert_eq!(session, "s1");
    assert_ne!(first, second);

    // The rules of the first subagent come from its own file.
    let rules = logs
        .events
        .iter()
        .find(|event| event.agent == first && matches!(event.kind, EventKind::RulesLoaded { .. }));
    assert!(rules.is_some());
}

#[test]
fn agent_identity_is_never_shown() {
    let dir = TempDir::new("agent-id");
    dir.write(
        "-work-hushword/s/subagents/hushword/agent-hushword.jsonl",
        "{\"type\":\"assistant\",\"uuid\":\"c1\",\"timestamp\":\"2026-12-01T10:00:00Z\",\"message\":{\"model\":\"claude-opus-5-5\",\"content\":[{\"type\":\"text\",\"text\":\"Side.\"}]}}\n",
    );
    let logs = read(&dir.0, 30, at("2026-12-24T00:00:00Z")).unwrap();
    let message = format!("{:?}", logs.events[0].agent);
    assert!(message.starts_with("Subagent"), "{message}");
    assert!(!message.contains("hushword"), "{message}");
}

#[test]
fn sidechain_records_of_a_main_file_are_one_subagent() {
    let dir = TempDir::new("sidechain");
    dir.write(
        "p/s.jsonl",
        concat!(
            "{\"type\":\"assistant\",\"uuid\":\"c1\",\"timestamp\":\"2026-12-01T10:00:00Z\",\"isSidechain\":true,\"message\":{\"model\":\"claude-opus-5-5\",\"content\":[{\"type\":\"text\",\"text\":\"Side.\"}]}}\n",
            "{\"type\":\"assistant\",\"uuid\":\"c2\",\"timestamp\":\"2026-12-01T10:01:00Z\",\"message\":{\"model\":\"claude-opus-5-5\",\"content\":[{\"type\":\"text\",\"text\":\"Main.\"}]}}\n",
        ),
    );
    let logs = read(&dir.0, 30, at("2026-12-24T00:00:00Z")).unwrap();
    assert!(matches!(logs.events[0].agent, Agent::Subagent(_)));
    assert_eq!(logs.events[1].agent, Agent::Main);
}

#[test]
fn days_use_the_time_of_the_record() {
    let recent = read_fixture("logs", 30);
    assert!(!texts(&recent).contains(&"An old answer."));
    let all = read_fixture("logs", 90);
    assert!(texts(&all).contains(&"An old answer."));
    // Only the records of 2026-12-02 are in the last 22 days.
    let short = read_fixture("logs", 22);
    assert_eq!(
        tool_names(&short),
        ["Write", "MultiEdit", "NotebookEdit", "Read"]
    );
}

#[test]
fn empty_folder_gives_nothing() {
    let dir = TempDir::new("empty");
    fs::create_dir_all(dir.0.join("-work-app/s1/subagents")).unwrap();
    let logs = read(&dir.0, 30, at("2026-12-24T00:00:00Z")).unwrap();
    assert!(logs.events.is_empty());
    assert!(logs.warnings.is_empty());
    assert_eq!(logs.stats, Stats::default());
}

#[test]
fn missing_folder_is_an_error_without_its_path() {
    let missing = fixture("hushword-missing");
    let error = read(&missing, 30, at("2026-12-24T00:00:00Z")).unwrap_err();
    assert_eq!(error, Error::MissingFolder);
    assert_eq!(error.to_string(), "Cannot find the log folder.");
}

#[test]
fn file_as_root_is_an_error() {
    let file = fixture("logs/-work-app/s2.jsonl");
    let error = read(&file, 30, at("2026-12-24T00:00:00Z")).unwrap_err();
    assert_eq!(error, Error::NotAFolder);
}

#[test]
fn no_message_shows_a_secret_from_a_path_or_a_line() {
    let logs = read_fixture("secret", 30);
    assert_eq!(logs.stats.damaged_lines, 1);
    assert_eq!(logs.stats.unknown_format, 2);
    assert_eq!(logs.warnings.len(), 3);
    for warning in &logs.warnings {
        for message in [warning.to_string(), format!("{warning:?}")] {
            assert!(!message.contains("hushword"), "{message}");
            assert!(message.contains(&warning.path.to_string()), "{message}");
        }
    }
    assert_eq!(
        logs.warnings[0].to_string(),
        format!(
            "Skipped a damaged line in log {}, line 1.",
            logs.warnings[0].path
        )
    );

    let missing = read(&fixture("hushword"), 30, at("2026-12-24T00:00:00Z")).unwrap_err();
    for message in [missing.to_string(), format!("{missing:?}")] {
        assert!(!message.contains("hushword"), "{message}");
    }
}

#[cfg(unix)]
#[test]
fn unreadable_folder_and_file_warn_without_their_path() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("unreadable");
    dir.write("-work-hushword/hushword.jsonl", "");
    dir.write("-work-hushword/hushword/subagents/agent-a.jsonl", "");
    let folder = dir.0.join("-work-hushword/hushword");
    let file = dir.0.join("-work-hushword/hushword.jsonl");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let logs = read(&dir.0, 30, at("2026-12-24T00:00:00Z"));
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();

    let logs = logs.unwrap();
    // A process with full rights, such as root, can read anything.
    if logs.stats.unreadable == 0 {
        return;
    }
    assert_eq!(logs.stats.unreadable, 2);
    for warning in &logs.warnings {
        assert_eq!(warning.kind, WarningKind::Unreadable);
        let message = warning.to_string();
        assert!(!message.contains("hushword"), "{message}");
        assert!(message.starts_with("Cannot read log "), "{message}");
    }
}

#[test]
fn each_event_keeps_the_folder_of_the_shell() {
    let dir = TempDir::new("cwd");
    let lines = [
        r#"{"type":"attachment","uuid":"u1","timestamp":"2026-12-01T10:00:00.000Z","sessionId":"s1","cwd":"/work/shop","attachment":{"type":"instructions","files":[]}}"#,
        r#"{"type":"assistant","uuid":"u2","timestamp":"2026-12-01T10:01:00.000Z","sessionId":"s1","cwd":"/work/shop/packages","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"ls"}}]}}"#,
        // No folder, or a folder that is not a text, is never an error.
        r#"{"type":"assistant","uuid":"u3","timestamp":"2026-12-01T10:02:00.000Z","sessionId":"s1","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t3","name":"Bash","input":{"command":"ls"}}]}}"#,
        r#"{"type":"assistant","uuid":"u4","timestamp":"2026-12-01T10:03:00.000Z","sessionId":"s1","cwd":7,"message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t4","name":"Bash","input":{"command":"ls"}}]}}"#,
    ];
    dir.write("-work-shop/s1.jsonl", &format!("{}\n", lines.join("\n")));
    let logs = read(&dir.0, 30, at("2026-12-24T00:00:00Z")).unwrap();
    assert_eq!(
        logs.stats,
        Stats {
            files: 1,
            ..Stats::default()
        }
    );
    assert!(logs.warnings.is_empty());
    let folders: Vec<Option<&str>> = logs.events.iter().map(|e| e.cwd.as_deref()).collect();
    assert_eq!(
        folders,
        [Some("/work/shop"), Some("/work/shop/packages"), None, None]
    );
}
