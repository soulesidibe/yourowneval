use std::collections::BTreeMap;

use yourowneval_core::check::{Counts, GroupKey};
use yourowneval_core::logs::{IsoWeek, Timestamp};
use yourowneval_core::rules::parse;

use super::*;

const PLAIN: Style = Style { color: false };

fn found(before: &str, matched: &str, after: &str) -> Break {
    Break {
        time: Timestamp::parse("2026-12-01T09:01:00.000Z").unwrap(),
        model: "claude-opus-5-5".to_string(),
        session: "s1".to_string(),
        subagent: false,
        before: before.to_string(),
        matched: matched.to_string(),
        after: after.to_string(),
    }
}

#[test]
fn a_snippet_keeps_the_text_around_the_match_on_one_line() {
    let text = snippet(&found("cd /work/app &&\n ", "npx tsc", " && ls"), PLAIN);
    assert_eq!(text, "cd /work/app && npx tsc && ls");
}

#[test]
fn a_long_snippet_is_cut_on_both_sides_to_fit() {
    let before = "a".repeat(200);
    let after = "b".repeat(200);
    let text = snippet(&found(&before, "npx", &after), PLAIN);
    assert_eq!(text.chars().count(), WIDTH);
    assert!(text.starts_with("...aaa"), "{text}");
    assert!(text.ends_with("bbb..."), "{text}");
    assert!(text.contains("anpxb"), "{text}");
}

#[test]
fn a_snippet_cannot_drive_the_terminal() {
    let text = snippet(&found("\x1b[2J", "\u{2014}", "\x07end"), PLAIN);
    assert_eq!(text, "?[2J\u{2014}?end");
}

#[test]
fn the_match_is_red_in_color() {
    let text = snippet(&found("a ", "npx", " b"), Style { color: true });
    assert_eq!(text, "a \x1b[1;31mnpx\x1b[0m b");
}

const RULES: &str = r#"
[[rule]]
id = "no-em-dash"
label = "No em dashes"
type = "reply_text"
forbidden = ["\u2014"]

[[rule]]
id = "never-em-dash"
label = "Never use em dashes"
type = "reply_text"
forbidden = ["\u2014"]
"#;

#[test]
fn breaks_are_listed_newest_first_up_to_the_limit() {
    let rules = parse(RULES).unwrap().rules;
    let mut breaks = Vec::new();
    for minute in 1..=3 {
        let mut one = found("", "\u{2014}", &format!(" break {minute}"));
        one.time = Timestamp::parse(&format!("2026-12-01T09:0{minute}:00.000Z")).unwrap();
        one.subagent = minute == 3;
        breaks.push(one);
    }
    let mut groups = BTreeMap::new();
    groups.insert(
        GroupKey {
            week: IsoWeek {
                year: 2026,
                week: 49,
            },
            model: "claude-opus-5-5".to_string(),
            subagent: false,
        },
        Counts {
            checks: 40,
            breaks: 3,
            ..Counts::default()
        },
    );
    let result = RuleResult {
        rule: &rules[0],
        merged: vec![&rules[1]],
        groups,
        totals: BTreeMap::new(),
        breaks,
        loaded_main: true,
        loaded_subagent: true,
    };
    assert_eq!(
        render(&result, 30, 2, PLAIN),
        "\
No em dashes
Ids: no-em-dash, never-em-dash. These rules check the same thing.
A common check. It is not in your rule files, so Claude was never told it.
Last 30 days: 3 breaks in 40 checks. Newest first.

2026-12-01 09:03:00 UTC  claude-opus-5-5  subagent
  \u{2014} break 3

2026-12-01 09:02:00 UTC  claude-opus-5-5  main agent
  \u{2014} break 2

Showing 2 of 3 breaks. Use --limit 3 to see all.
"
    );
}
