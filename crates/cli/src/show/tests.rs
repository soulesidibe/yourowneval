use std::collections::BTreeMap;

use yourowneval_core::check::{Counts, GroupKey};
use yourowneval_core::logs::{IsoWeek, Timestamp};
use yourowneval_core::rules::parse;

use super::*;
use crate::layout::{strip, width};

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
    assert_eq!(width(&text), WIDTH);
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

const LONG_PATH: &str = "/home/me/projects/a-very-long-folder-name-for-the-company/backend/services/\
                         server/handlers/api.go";

#[test]
fn a_long_path_is_cut_at_its_start_and_the_agent_is_kept() {
    let text = path_snippet(&found("general-purpose: ", LONG_PATH, ""), PLAIN);
    assert!(text.chars().count() <= WIDTH, "{text}");
    assert!(text.starts_with("general-purpose: .../"), "{text}");
    assert!(text.ends_with("/server/handlers/api.go"), "{text}");

    let text = path_snippet(&found("", LONG_PATH, ""), PLAIN);
    assert!(text.chars().count() <= WIDTH, "{text}");
    assert!(text.starts_with(".../"), "{text}");
    assert!(text.ends_with("/server/handlers/api.go"), "{text}");

    // A short path stays whole, and a name that is long is still printed.
    let name = "my-plugin:".repeat(8);
    let text = path_snippet(&found(&format!("{name}: "), "/work/app/api.go", ""), PLAIN);
    assert_eq!(text, format!("{name}: /work/app/api.go"));
    let text = path_snippet(&found(&format!("{name}: "), LONG_PATH, ""), PLAIN);
    assert!(text.starts_with(&format!("{name}: ...")), "{text}");
    assert!(text.ends_with("/api.go"), "{text}");
}

#[test]
fn a_break_of_a_rule_about_files_shows_the_end_of_the_path() {
    let rules = parse(
        r#"
[[rule]]
id = "go-by-go-expert"
label = "Go files only by go-expert"
type = "agent_files"
files = ["*.go"]
agents = ["go-expert"]

[[rule]]
id = "no-server"
label = "No edit in server"
type = "protected_files"
files = ["server/**"]
"#,
    )
    .unwrap()
    .rules;
    for (rule, before) in [(&rules[0], "general-purpose: "), (&rules[1], "")] {
        let result = RuleResult {
            rule,
            merged: Vec::new(),
            groups: BTreeMap::new(),
            totals: BTreeMap::new(),
            breaks: vec![found(before, LONG_PATH, "")],
            loaded_main: true,
            loaded_subagent: false,
        };
        let text = render(&result, &rules, 30, 10, PLAIN);
        let line = text.lines().last().unwrap();
        assert!(line.ends_with("/server/handlers/api.go"), "{line}");
        assert!(line.starts_with(&format!("  {before}...")), "{line}");
    }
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
        render(&result, &rules, 30, 2, PLAIN),
        "\
1  No em dashes
Ids: no-em-dash (1), never-em-dash (2). These rules check the same thing.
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

const NUMBERED: &str = r#"
[[rule]]
id = "never-use-npx"
label = "Never use npx"
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "no-em-dash"
label = "No em dashes"
type = "reply_text"
forbidden = ["\u2014"]

[[rule]]
id = "1"
label = "No tabs"
type = "reply_text"
forbidden = ["\t"]

[[judgment]]
text = "Keep functions short."
"#;

#[test]
fn a_rule_is_found_by_its_number_or_its_id() {
    let file = parse(NUMBERED).unwrap();
    assert_eq!(find(&file, "2"), Ok(Target::Checked("no-em-dash")));
    assert_eq!(
        find(&file, "never-use-npx"),
        Ok(Target::Checked("never-use-npx"))
    );
    // An id made of digits wins over a number.
    assert_eq!(find(&file, "1"), Ok(Target::Checked("1")));
    assert_eq!(find(&file, "3"), Ok(Target::Checked("1")));
    assert_eq!(
        find(&file, "4"),
        Ok(Target::Unchecked(4, "Keep functions short."))
    );
    for number in ["0", "5", "90", "99999999999999999999999"] {
        assert_eq!(
            find(&file, number),
            Err(format!(
                "No rule has the number {number}. See the numbers: yourowneval rules"
            ))
        );
    }
    assert_eq!(
        find(&file, "no-tabs"),
        Err("No rule has the id no-tabs in rules.toml.".to_string())
    );
    assert_eq!(
        find(&file, "+2"),
        Err("No rule has the id +2 in rules.toml.".to_string())
    );
}

#[test]
fn a_rule_that_is_not_checked_shows_its_full_text() {
    let text = "Keep functions short.\n\n- Even **tests**, with a very long line that goes on and on well past eighty columns.";
    let plain = unchecked(7, text, PLAIN);
    assert_eq!(
        plain,
        "Rule 7 is not checked yet. Here is its full text:\n\n\
         Keep functions short.\n\n\
         - Even **tests**, with a very long line that goes on and on well past eighty columns.\n"
    );
    let color = unchecked(7, text, Style { color: true });
    assert!(color.starts_with("Rule \x1b[33m7\x1b[0m is not"), "{color}");
    assert_eq!(strip(&color), plain);
}

fn one_break(model: &str, matched: &str) -> String {
    let rules = parse(RULES).unwrap().rules;
    let mut found = found("before ", matched, " after");
    found.model = model.to_string();
    let result = RuleResult {
        rule: &rules[0],
        merged: Vec::new(),
        groups: BTreeMap::new(),
        totals: BTreeMap::new(),
        breaks: vec![found],
        loaded_main: true,
        loaded_subagent: false,
    };
    render(&result, &rules, 30, 10, Style { color: true })
}

#[test]
fn show_in_color() {
    let color = one_break("claude-opus-5-5", "\u{2014}");
    assert_eq!(
        color,
        "\x1b[33m1\x1b[0m  \x1b[1mNo em dashes\x1b[0m\n\
         Id: no-em-dash\n\
         A common check. It is not in your rules files, so Claude was never told it.\n\
         Last 30 days: 1 break in 0 checks. Newest first.\n\
         \n2026-12-01 09:01:00 UTC  \x1b[2mclaude-opus-5-5\x1b[0m  main agent\n\
         \x20 before \x1b[1;31m\u{2014}\x1b[0m after\n"
            .replace("rules files", "rule files")
    );
}

#[test]
fn every_line_of_show_fits_in_80_columns() {
    let long_model = "claude-model-with-a-name-that-is-much-too-long-to-fit-in-the-line";
    for matched in [
        "不要在生产环境中直接修改数据库的结构也不要删除任何表格或者任何数据和索引不要在生产环境中",
        "لا تستخدم npx أبدا في أي مشروع من مشاريع الشركة لأن الأوامر تختلف كثيرا بين الأجهزة",
    ] {
        let text = strip(&one_break(long_model, matched));
        for line in text.lines() {
            assert!(width(line) <= 80, "{line}");
        }
        assert!(
            text.contains("claude-model-with-a-name-that-is-much-to...  main agent"),
            "{text}"
        );
    }
}
