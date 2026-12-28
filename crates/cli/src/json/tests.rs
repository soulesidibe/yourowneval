use std::collections::BTreeMap;
use std::time::{Duration, UNIX_EPOCH};

use yourowneval_core::check::{AgentKey, Counts, RuleResult};
use yourowneval_core::logs::Stats;
use yourowneval_core::rules::parse;

use super::*;

const RULES: &str = r#"
[[rule]]
id = "no-npx"
label = "Never use npx"
text = "never use npx, use pnpm"
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "no-wip"
label = "No WIP commits"
type = "commit_message"
forbidden = ["wip"]
"#;

fn counts(checks: usize, breaks: usize, sessions: usize, broken: usize) -> Counts {
    Counts {
        checks,
        breaks,
        sessions_checked: sessions,
        sessions_broken: broken,
        ..Counts::default()
    }
}

fn key(model: &str, subagent: bool) -> AgentKey {
    AgentKey {
        model: model.to_string(),
        subagent,
    }
}

fn sample(with_text: bool) -> String {
    let rules = parse(RULES).unwrap().rules;
    let mut npx = BTreeMap::new();
    npx.insert(key("claude-opus-5-5", false), counts(120, 9, 40, 6));
    npx.insert(key("claude-opus-5-5", true), counts(310, 2, 12, 1));
    let mut wip = BTreeMap::new();
    let mut unread = counts(4, 0, 2, 0);
    unread.message_not_readable = 3;
    wip.insert(key("claude-sonnet-5-6", false), unread);
    let result = |rule, totals| RuleResult {
        rule,
        merged: Vec::new(),
        groups: BTreeMap::new(),
        totals,
        breaks: Vec::new(),
        loaded_main: true,
        loaded_subagent: true,
    };
    let results = vec![result(&rules[0], npx), result(&rules[1], wip)];
    let stats = Stats {
        files: 3,
        damaged_lines: 2,
        unknown_format: 1,
        unreadable: 4,
        unopened_links: 5,
    };
    let now = UNIX_EPOCH + Duration::from_secs(1_798_000_000);
    let input = Input {
        days: 30,
        sessions: 212,
        judgment: 8,
        stats: &stats,
        now,
    };
    render(&results, &input, with_text).unwrap()
}

#[test]
fn one_json_object_on_one_line() {
    let text = sample(false);
    assert_eq!(
        text,
        format!(
            concat!(
                r#"{{"schema":1,"tool_version":"{}","generated_at":"2026-12-23T04:26:40Z","#,
                r#""window_days":30,"sessions":212,"rules":["#,
                r#"{{"id":"no-npx","label":"Never use npx","type":"forbidden_command","from_rule_file":true,"counts":["#,
                r#"{{"model":"claude-opus-5-5","agent":"main","checks":120,"breaks":9,"sessions":40,"broken_sessions":6}},"#,
                r#"{{"model":"claude-opus-5-5","agent":"subagent","checks":310,"breaks":2,"sessions":12,"broken_sessions":1}}]}},"#,
                r#"{{"id":"no-wip","label":"No WIP commits","type":"commit_message","from_rule_file":false,"counts":["#,
                r#"{{"model":"claude-sonnet-5-6","agent":"main","checks":4,"breaks":0,"sessions":2,"broken_sessions":0}}]}}],"#,
                r#""judgment_rules":8,"#,
                r#""skipped":{{"damaged_lines":2,"unknown_format":1,"message_not_readable":3,"unreadable_files":4,"unopened_links":5}}}}"#,
                "\n"
            ),
            env!("CARGO_PKG_VERSION")
        )
    );
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(value.is_object());
}

#[test]
fn the_rule_text_only_when_asked() {
    assert!(!sample(false).contains("use pnpm"));
    let text = sample(true);
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["rules"][0]["text"], "never use npx, use pnpm");
    // A common check has no text.
    assert!(value["rules"][1].get("text").is_none(), "{text}");
}

#[test]
fn time_in_utc() {
    assert_eq!(utc(UNIX_EPOCH), "1970-01-01T00:00:00Z");
    assert_eq!(
        utc(UNIX_EPOCH + Duration::from_secs(951_782_400)),
        "2000-02-29T00:00:00Z"
    );
    assert_eq!(
        utc(UNIX_EPOCH + Duration::from_millis(1_798_000_000_999)),
        "2026-12-23T04:26:40Z"
    );
}
