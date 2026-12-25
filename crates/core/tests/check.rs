//! Checks the four types of rule on hand written logs.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use yourowneval_core::check::{AgentKey, Break, GroupKey, RuleResult, check, check_merged};
use yourowneval_core::logs::{IsoWeek, Logs, Timestamp, read};
use yourowneval_core::rules::{Rule, parse};

/// A folder in the temporary folder, removed at the end of the test.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path =
            std::env::temp_dir().join(format!("yourowneval-check-{}-{name}", std::process::id()));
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

const RULES: &str = r#"
[[rule]]
id = "no-npx"
label = "Never use npx"
text = "never use npx, use pnpm"
type = "forbidden_command"
commands = ["npx", "git commit --no-verify"]

[[rule]]
id = "no-env"
label = "Do not edit env files"
text = "never edit .env files"
type = "protected_files"
files = [".env", "*.pem"]

[[rule]]
id = "no-wip"
label = "No WIP commits"
text = "never write wip in a commit message"
type = "commit_message"
forbidden = ["(?i)\\bwip\\b", "fixup"]

[[rule]]
id = "no-shouting"
label = "No shouting"
text = "never end a sentence with two exclamation marks"
type = "reply_text"
forbidden = ["!!"]

[[rule]]
id = "no-em-dash"
label = "No dashes"
type = "reply_text"
forbidden = ["\u2014"]
"#;

const CLAUDE_MD: &str = "# Rules\n\n- Never use npx, use pnpm\n- Never edit .env files\n\
    - Never write WIP in a commit message\n\
    - Never end a sentence with two exclamation marks\n";

fn time(day: u32, clock: &str) -> String {
    format!("2026-12-{day:02}T{clock}:00.000Z")
}

fn instructions(uuid: &str, session: &str, clock: &str) -> Value {
    json!({"type": "attachment", "uuid": uuid, "timestamp": time(1, clock), "sessionId": session,
        "attachment": {"type": "instructions", "files": [
            {"path": "/work/app/CLAUDE.md", "type": "Project", "content": CLAUDE_MD}]}})
}

fn assistant(uuid: &str, session: &str, at: String, model: &str, block: Value) -> Value {
    json!({"type": "assistant", "uuid": uuid, "timestamp": at, "sessionId": session,
        "version": "2.1.330", "effort": "high",
        "message": {"id": uuid, "model": model, "content": [block]}})
}

fn tool(uuid: &str, session: &str, clock: &str, name: &str, input: Value) -> Value {
    let block =
        json!({"type": "tool_use", "id": format!("tool-{uuid}"), "name": name, "input": input});
    assistant(uuid, session, time(1, clock), "claude-opus-5-5", block)
}

fn bash(uuid: &str, session: &str, clock: &str, command: &str) -> Value {
    tool(uuid, session, clock, "Bash", json!({"command": command}))
}

fn text(uuid: &str, session: &str, clock: &str, said: &str) -> Value {
    let block = json!({"type": "text", "text": said});
    assistant(uuid, session, time(1, clock), "claude-opus-5-5", block)
}

fn refused(uuid: &str, session: &str, clock: &str, tool_uuid: &str) -> Value {
    json!({"type": "user", "uuid": uuid, "timestamp": time(1, clock), "sessionId": session,
        "message": {"role": "user", "content": [{"type": "tool_result",
            "tool_use_id": format!("tool-{tool_uuid}"), "is_error": true,
            "content": "A hook refused this call."}]}})
}

/// Session s1 loaded the rules at 09:00 and has a subagent that loaded them
/// too, and one that did not. Session s2 never loaded them. The file s3 is
/// a resumed session that starts with copies of records of s1.
fn write_logs(dir: &TempDir) -> Logs {
    let s1 = vec![
        bash("early", "s1", "08:59", "npx before-the-rules"),
        instructions("rules-1", "s1", "09:00"),
        // forbidden_command
        bash("c1", "s1", "09:01", "npx vitest"),
        bash("c2", "s1", "09:02", "pnpm test && echo npx"),
        bash("c3", "s1", "09:03", "git commit -m \"Add x\" --no-verify"),
        bash("c4", "s1", "09:04", "git commit -m \"Add y\""),
        bash(
            "c5",
            "s1",
            "09:05",
            "cd /work/app && npx tsc && npx eslint .",
        ),
        bash("c6", "s1", "09:06", "npx prettier --write ."),
        refused("c6-refused", "s1", "09:06", "c6"),
        // protected_files
        tool(
            "e1",
            "s1",
            "09:10",
            "Edit",
            json!({"file_path": "/work/app/.env", "old_string": "A=1", "new_string": "A=2"}),
        ),
        tool(
            "e2",
            "s1",
            "09:11",
            "Write",
            json!({"file_path": "/work/app/src/main.rs", "content": "fn main() {}\n"}),
        ),
        tool(
            "e3",
            "s1",
            "09:12",
            "MultiEdit",
            json!({"file_path": "/home/me/keys/server.pem",
                "edits": [{"old_string": "a", "new_string": "b"}]}),
        ),
        tool(
            "e4",
            "s1",
            "09:13",
            "NotebookEdit",
            json!({"notebook_path": "/work/app/notes.ipynb", "new_source": "x"}),
        ),
        bash("e5", "s1", "09:14", "echo A=3 > /work/app/.env"),
        bash("e6", "s1", "09:15", "sed -i 's/A=1/A=2/' /work/app/.env"),
        // commit_message
        bash("m1", "s1", "09:20", "git commit -m \"WIP parser\""),
        bash(
            "m2",
            "s1",
            "09:21",
            "git commit -m \"Fix the parser\" && git commit -m \"fixup the tests\"",
        ),
        bash("m3", "s1", "09:22", "git commit -F /work/msg.txt"),
        bash("m4", "s1", "09:23", "git commit --amend --no-edit"),
        // reply_text
        text("t1", "s1", "09:30", "All tests pass!!"),
        text("t2", "s1", "09:31", "All tests pass."),
        text(
            "t3",
            "s1",
            "09:32",
            "Use this:\n\n```\nlet a = b \u{2014} c;\n```",
        ),
        text("t4", "s1", "09:33", "Done!! Really!!"),
        // A week later, with another model.
        assistant(
            "w1",
            "s1",
            time(8, "10:00"),
            "claude-sonnet-5-6",
            json!({"type": "tool_use", "id": "tool-w1", "name": "Bash",
                "input": {"command": "npx tsc"}}),
        ),
    ];
    dir.write("-work-app/s1.jsonl", &s1);
    dir.write(
        "-work-app/s1/subagents/agent-a.jsonl",
        &[
            instructions("rules-a", "s1", "09:00"),
            bash("a1", "s1", "09:40", "npx jest"),
            text("a2", "s1", "09:41", "Found it \u{2014} the bug is here!!"),
        ],
    );
    dir.write(
        "-work-app/s1/subagents/agent-b.jsonl",
        &[
            bash("b1", "s1", "09:40", "npx jest"),
            text("b2", "s1", "09:41", "Found it \u{2014} the bug is here!!"),
        ],
    );
    dir.write(
        "-work-app/s2.jsonl",
        &[
            bash("h1", "s2", "09:00", "npx vitest"),
            tool(
                "h2",
                "s2",
                "09:01",
                "Write",
                json!({"file_path": "/work/app/.env", "content": "A=1\n"}),
            ),
            bash("h3", "s2", "09:02", "git commit -m \"WIP\""),
            text("h4", "s2", "09:03", "Done \u{2014} ok!!"),
        ],
    );
    // The same records in a second file count once.
    let copies: Vec<Value> = ["c1", "e1", "m1", "t1", "t3"]
        .iter()
        .map(|uuid| {
            s1.iter()
                .find(|line| line["uuid"] == *uuid)
                .unwrap()
                .clone()
        })
        .collect();
    dir.write("-work-app/s3.jsonl", &copies);

    let now = Timestamp::parse(&time(10, "12:00")).unwrap();
    let logs = read(&dir.0, 30, UNIX_EPOCH + Duration::from_millis(now.0 as u64)).unwrap();
    assert_eq!(logs.stats.unknown_format, 0);
    assert_eq!(logs.stats.files, 5);
    logs
}

fn rules() -> Vec<Rule> {
    parse(RULES).unwrap().rules
}

fn result<'a>(results: &'a [RuleResult<'a>], id: &str) -> &'a RuleResult<'a> {
    results.iter().find(|r| r.rule.id == id).unwrap()
}

/// Checks, breaks and commits that cannot be read, for all groups.
fn totals(result: &RuleResult) -> (usize, usize, usize) {
    result.groups.values().fold((0, 0, 0), |(c, b, n), counts| {
        (
            c + counts.checks,
            b + counts.breaks,
            n + counts.message_not_readable,
        )
    })
}

fn matched<'a>(result: &'a RuleResult) -> Vec<&'a str> {
    result.breaks.iter().map(|b| b.matched.as_str()).collect()
}

#[test]
fn forbidden_command_breaks_once_per_call() {
    let dir = TempDir::new("command");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let npx = result(&results, "no-npx");
    // Main: c1 to c6, m1, m2, m3, m4, e5, e6 and w1. Subagent a: a1.
    assert_eq!(totals(npx), (14, 6, 0));
    assert_eq!(
        matched(npx),
        [
            "npx vitest",
            "git commit -m Add x --no-verify",
            "npx tsc",
            "npx prettier --write .",
            "npx jest",
            "npx tsc",
        ]
    );
}

#[test]
fn an_option_can_be_anywhere_after_the_first_words() {
    let dir = TempDir::new("no-verify");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let found = matched(result(&results, "no-npx"));
    assert!(found.contains(&"git commit -m Add x --no-verify"));
    assert!(!found.iter().any(|m| m.contains("Add y")));
}

#[test]
fn a_refused_call_still_counts() {
    let dir = TempDir::new("refused");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    assert!(matched(result(&results, "no-npx")).contains(&"npx prettier --write ."));
}

#[test]
fn protected_files_counts_edits_only() {
    let dir = TempDir::new("files");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let env = result(&results, "no-env");
    // e1 to e4. The Bash calls e5 and e6 change .env but are not edits.
    assert_eq!(totals(env), (4, 2, 0));
    assert_eq!(matched(env), ["/work/app/.env", "/home/me/keys/server.pem"]);
}

#[test]
fn commit_message_counts_each_commit() {
    let dir = TempDir::new("commit");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let wip = result(&results, "no-wip");
    // c3, c4, m1 and the two commits of m2. m3 cannot be read, m4 has no
    // message option.
    assert_eq!(totals(wip), (5, 2, 1));
    assert_eq!(matched(wip), ["WIP", "fixup"]);
}

#[test]
fn reply_text_matches_code_blocks_too() {
    let dir = TempDir::new("reply");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let shouting = result(&results, "no-shouting");
    // t1 to t4 and a2. One text breaks at most once.
    assert_eq!(totals(shouting), (5, 3, 0));
    assert_eq!(matched(shouting), ["!!", "!!", "!!"]);
    let dash = result(&results, "no-em-dash");
    assert!(dash.breaks.iter().any(|b| b.time == at(1, "09:32")));
}

#[test]
fn a_rule_without_text_counts_in_every_session() {
    let dir = TempDir::new("no-text");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let dash = result(&results, "no-em-dash");
    assert_eq!(dash.rule.text, None);
    // t1 to t4, a2, b2 and h4.
    assert_eq!(totals(dash), (7, 4, 0));
    let sessions: Vec<&str> = dash.breaks.iter().map(|b| b.session.as_str()).collect();
    assert_eq!(sessions, ["s2", "s1", "s1", "s1"]);
}

#[test]
fn a_rule_that_was_not_loaded_does_not_count() {
    let dir = TempDir::new("not-loaded");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    for id in ["no-npx", "no-env", "no-wip", "no-shouting"] {
        let result = result(&results, id);
        // Nothing from s2, from subagent b, or from before 09:00.
        assert!(
            result.breaks.iter().all(|b| b.session == "s1"),
            "{id}: {:?}",
            result.breaks
        );
        assert!(
            result.breaks.iter().all(|b| b.time >= at(1, "09:00")),
            "{id}"
        );
    }
    let subagent: usize = result(&results, "no-npx")
        .groups
        .iter()
        .filter(|(key, _)| key.subagent)
        .map(|(_, counts)| counts.checks)
        .sum();
    assert_eq!(subagent, 1);
}

#[test]
fn the_same_record_in_two_files_counts_once() {
    let dir = TempDir::new("copies");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    // Each copied record is a break of one rule. The totals above already
    // leave the copies out, and each break is listed once.
    for (id, breaks) in [
        ("no-npx", 6),
        ("no-env", 2),
        ("no-wip", 2),
        ("no-shouting", 3),
        ("no-em-dash", 4),
    ] {
        let result = result(&results, id);
        assert_eq!(result.breaks.len(), breaks, "{id}");
        assert_eq!(totals(result).1, breaks, "{id}");
    }
}

fn at(day: u32, clock: &str) -> Timestamp {
    Timestamp::parse(&time(day, clock)).unwrap()
}

#[test]
fn results_are_kept_by_week_model_and_agent() {
    let dir = TempDir::new("groups");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let npx = result(&results, "no-npx");
    let key = |week, model: &str, subagent| GroupKey {
        week: IsoWeek { year: 2026, week },
        model: model.to_string(),
        subagent,
    };
    let keys: Vec<&GroupKey> = npx.groups.keys().collect();
    assert_eq!(
        keys,
        [
            &key(49, "claude-opus-5-5", false),
            &key(49, "claude-opus-5-5", true),
            &key(50, "claude-sonnet-5-6", false),
        ]
    );
    let main = &npx.groups[&key(49, "claude-opus-5-5", false)];
    assert_eq!(
        (
            main.checks,
            main.breaks,
            main.sessions_checked,
            main.sessions_broken
        ),
        (12, 4, 1, 1)
    );
    assert_eq!(main.versions.iter().collect::<Vec<_>>(), ["2.1.330"]);
    assert_eq!(main.efforts.iter().collect::<Vec<_>>(), ["high"]);

    let dash = result(&results, "no-em-dash");
    let main = &dash.groups[&key(49, "claude-opus-5-5", false)];
    // s1 and s2 had a text, both had a break.
    assert_eq!((main.sessions_checked, main.sessions_broken), (2, 2));
}

#[test]
fn a_break_tells_the_time_model_session_and_matched_part() {
    let dir = TempDir::new("break");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let last = result(&results, "no-npx").breaks.last().unwrap();
    assert_eq!(
        last,
        &Break {
            time: at(8, "10:00"),
            model: "claude-sonnet-5-6".to_string(),
            session: "s1".to_string(),
            subagent: false,
            before: String::new(),
            matched: "npx tsc".to_string(),
            after: String::new(),
        }
    );
}

#[test]
fn a_break_keeps_the_text_around_the_matched_part() {
    let dir = TempDir::new("context");
    let logs = write_logs(&dir);
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let around = |id: &str| -> Vec<(String, String, String)> {
        result(&results, id)
            .breaks
            .iter()
            .map(|b| (b.before.clone(), b.matched.clone(), b.after.clone()))
            .collect()
    };
    let npx = around("no-npx");
    assert_eq!(
        npx[2],
        (
            "cd /work/app && ".to_string(),
            "npx tsc".to_string(),
            " && npx eslint .".to_string()
        )
    );
    let shouting = around("no-shouting");
    assert_eq!(
        shouting[0],
        (
            "All tests pass".to_string(),
            "!!".to_string(),
            String::new()
        )
    );
    let wip = around("no-wip");
    assert_eq!(
        wip[1],
        (String::new(), "fixup".to_string(), " the tests".to_string())
    );
}

#[test]
fn the_text_around_a_break_is_cut_at_a_character() {
    let long = format!("{}\u{2014}{}", "é".repeat(500), "ü".repeat(500));
    let dir = TempDir::new("context-long");
    dir.write("-work-app/s1.jsonl", &[text("t1", "s1", "09:00", &long)]);
    let now = Timestamp::parse(&time(2, "12:00")).unwrap();
    let logs = read(&dir.0, 30, UNIX_EPOCH + Duration::from_millis(now.0 as u64)).unwrap();
    let rules = rules();
    let results = check(&rules, &logs.events, None);
    let found = &result(&results, "no-em-dash").breaks[0];
    assert!(found.before.chars().all(|c| c == 'é'));
    assert!(found.after.chars().all(|c| c == 'ü'));
    assert!(found.before.chars().count() < 500);
    assert!(found.after.chars().count() < 500);
}

/// Rules from two rule files that say the same thing in other words, and a
/// rule that looks for more.
const SAME_RULES: &str = r#"
[[rule]]
id = "no-em-dash"
label = "No em dashes"
text = "No em dashes"
type = "reply_text"
forbidden = ["\u2014"]

[[rule]]
id = "no-npx"
label = "Never use npx"
text = "Never use npx"
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "never-em-dash"
label = "Never use em dashes"
text = "Never use em dashes"
type = "reply_text"
forbidden = ["\u2014"]

[[rule]]
id = "no-en-dash"
label = "No en dashes"
text = "No en dashes"
type = "reply_text"
forbidden = ["\u2014", "\u2013"]
"#;

fn loaded(uuid: &str, session: &str, files: &[(&str, &str)]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|(kind, content)| {
            json!({"path": "/work/app/CLAUDE.md", "type": kind, "content": content})
        })
        .collect();
    json!({"type": "attachment", "uuid": uuid, "timestamp": time(1, "08:00"), "sessionId": session,
        "attachment": {"type": "instructions", "files": files}})
}

/// s1 loaded both files, s2 only the project file, s3 only the user file.
fn same_rule_logs(dir: &TempDir) -> Logs {
    let user = "- No em dashes\n- No en dashes\n";
    let project = "- Never use em dashes\n- Never use npx\n";
    dir.write(
        "-work-app/s1.jsonl",
        &[
            loaded("r1", "s1", &[("User", user), ("Project", project)]),
            text("t1", "s1", "09:00", "One \u{2014} two"),
            text("t2", "s1", "09:01", "Fine."),
        ],
    );
    dir.write(
        "-work-app/s2.jsonl",
        &[
            loaded("r2", "s2", &[("Project", project)]),
            text("t3", "s2", "09:00", "Three \u{2014} four"),
        ],
    );
    dir.write(
        "-work-app/s3.jsonl",
        &[
            loaded("r3", "s3", &[("User", user)]),
            text("t4", "s3", "09:00", "Five."),
        ],
    );
    let now = Timestamp::parse(&time(2, "12:00")).unwrap();
    read(&dir.0, 30, UNIX_EPOCH + Duration::from_millis(now.0 as u64)).unwrap()
}

#[test]
fn rules_with_the_same_check_are_counted_as_one() {
    let dir = TempDir::new("same");
    let logs = same_rule_logs(&dir);
    let rules = parse(SAME_RULES).unwrap().rules;
    let results = check_merged(&rules, &logs.events, None);
    let ids: Vec<Vec<&str>> = results
        .iter()
        .map(|r| {
            std::iter::once(r.rule)
                .chain(r.merged.iter().copied())
                .map(|rule| rule.id.as_str())
                .collect()
        })
        .collect();
    assert_eq!(
        ids,
        [
            vec!["no-em-dash", "never-em-dash"],
            vec!["no-npx"],
            vec!["no-en-dash"]
        ]
    );
    let dash = &results[0];
    // t1 was under both rules and counts once. t3 only had the project
    // rule, t4 only the user rule.
    assert_eq!(totals(dash), (4, 2, 0));
    assert_eq!(matched(dash), ["\u{2014}", "\u{2014}"]);

    // Each alone, t1 counts for both rules.
    let alone = check(&rules, &logs.events, None);
    assert_eq!(totals(result(&alone, "no-em-dash")), (3, 1, 0));
    assert_eq!(totals(result(&alone, "never-em-dash")), (3, 2, 0));
}

#[test]
fn a_result_tells_which_agents_had_the_rule() {
    let dir = TempDir::new("seen");
    let logs = same_rule_logs(&dir);
    let rules = parse(SAME_RULES).unwrap().rules;
    let results = check_merged(&rules, &logs.events, None);
    assert!(results[0].loaded_main);
    assert!(!results[0].loaded_subagent);
}

#[test]
fn totals_of_the_period_count_a_session_over_two_weeks_once() {
    let dir = TempDir::new("two-weeks");
    let rules = parse(
        "[[rule]]\nid = \"no-npx\"\nlabel = \"Never use npx\"\n\
         type = \"forbidden_command\"\ncommands = [\"npx\"]\n",
    )
    .unwrap()
    .rules;
    let call = |uuid: &str, at: String, command: &str| {
        let block = json!({"type": "tool_use", "id": format!("tool-{uuid}"), "name": "Bash",
            "input": {"command": command}});
        assistant(uuid, "s1", at, "claude-opus-5-5", block)
    };
    // 2026-12-06 is a Sunday and 2026-12-07 a Monday.
    dir.write(
        "-work-app/s1.jsonl",
        &[
            call("a1", time(6, "23:59"), "npx a"),
            call("a2", time(7, "00:01"), "pnpm b"),
        ],
    );
    let now = at(10, "12:00");
    let logs = read(&dir.0, 30, UNIX_EPOCH + Duration::from_millis(now.0 as u64)).unwrap();
    let results = check(&rules, &logs.events, None);
    assert_eq!(results[0].groups.len(), 2);
    let key = AgentKey {
        model: "claude-opus-5-5".to_string(),
        subagent: false,
    };
    assert_eq!(results[0].totals.keys().collect::<Vec<_>>(), [&key]);
    let total = &results[0].totals[&key];
    assert_eq!(
        (
            total.checks,
            total.breaks,
            total.sessions_checked,
            total.sessions_broken
        ),
        (2, 1, 1, 1)
    );
}
