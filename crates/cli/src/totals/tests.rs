use std::collections::BTreeMap;

use yourowneval_core::rules::parse;
use yourowneval_core::totals::{AgentKind, RuleTotals, Week};

use super::render;
use crate::Style;

const RULES: &str = "[[rule]]\nid = \"no-npx\"\nlabel = \"Never use npx\"\ntext = \"never use npx\"\n\
    type = \"forbidden_command\"\ncommands = [\"npx\"]\n";

const PLAIN: Style = Style { color: false };

fn week(week: u32, model: &str, agent: AgentKind, checks: usize, breaks: usize) -> Week {
    Week {
        week: format!("2026-W{week:02}"),
        model: model.to_string(),
        agent,
        checks,
        breaks,
        sessions: 1,
        sessions_with_break: usize::from(breaks > 0),
        claude_code_versions: Vec::new(),
        effort_levels: Vec::new(),
        other: Default::default(),
    }
}

fn totals(weeks: Vec<Week>) -> BTreeMap<String, RuleTotals> {
    BTreeMap::from([(
        "no-npx".to_string(),
        RuleTotals {
            version: "a1".to_string(),
            weeks,
            other: Default::default(),
        },
    )])
}

fn show(weeks: Vec<Week>) -> String {
    render(&parse(RULES).unwrap().rules, &totals(weeks), PLAIN)
}

fn assert_neutral(text: &str) {
    for word in ["changed", "better", "worse"] {
        assert!(!text.to_lowercase().contains(word), "{text}");
    }
}

#[test]
fn no_saved_week_says_so() {
    assert_eq!(show(Vec::new()), "No week is saved yet.\n");
}

#[test]
fn one_model_shows_its_counts_and_no_comparison() {
    let text = show(vec![
        week(48, "claude-opus-5-5", AgentKind::Main, 30, 2),
        week(49, "claude-opus-5-5", AgentKind::Subagent, 5, 0),
    ]);
    assert_eq!(
        text,
        "All saved weeks: 2026-W48 to 2026-W49\n\n\
         BROKEN                                           main agent     subagents\n\
         \x20 1  Never use npx                               2 of 30        0 of 5\n\
         \x20      claude-opus-5-5 (1 of 2 weeks count)      2 of 30        0 of 5\n\
         \n2 of 30 means 2 breaks in 30 checks.\n\
         A week counts for a comparison when it has at least 20 checks.\n"
    );
}

#[test]
fn two_models_tell_how_many_weeks_each_still_needs() {
    let mut weeks = Vec::new();
    for n in 40..45 {
        weeks.push(week(n, "claude-opus-5-5", AgentKind::Main, 20, 1));
    }
    // Two full weeks, one week of 19 checks, and one week that is full only
    // with the subagents.
    weeks.push(week(40, "claude-sonnet-5-6", AgentKind::Main, 25, 0));
    weeks.push(week(41, "claude-sonnet-5-6", AgentKind::Main, 20, 0));
    weeks.push(week(42, "claude-sonnet-5-6", AgentKind::Main, 19, 0));
    weeks.push(week(43, "claude-sonnet-5-6", AgentKind::Main, 10, 0));
    weeks.push(week(43, "claude-sonnet-5-6", AgentKind::Subagent, 10, 0));
    let text = show(weeks);
    assert!(
        text.contains("       claude-opus-5-5 (5 of 5 weeks count)      5 of 100       no check\n"),
        "{text}"
    );
    assert!(
        text.contains("       claude-sonnet-5-6 (3 of 4 weeks count)    0 of 74        0 of 10\n"),
        "{text}"
    );
    assert!(
        text.contains("       Needs 2 more weeks on claude-sonnet-5-6 before a comparison.\n"),
        "{text}"
    );
    assert!(!text.contains("on claude-opus-5-5"), "{text}");
    assert!(!text.contains("Enough weeks"), "{text}");
    assert_neutral(&text);
}

#[test]
fn one_more_week_is_singular() {
    let mut weeks = Vec::new();
    for n in 40..45 {
        weeks.push(week(n, "claude-opus-5-5", AgentKind::Main, 20, 0));
    }
    for n in 40..44 {
        weeks.push(week(n, "claude-sonnet-5-6", AgentKind::Main, 20, 0));
    }
    let text = show(weeks);
    assert!(
        text.contains("       Needs 1 more week on claude-sonnet-5-6 before a comparison.\n"),
        "{text}"
    );
}

#[test]
fn a_long_model_name_is_cut_and_keeps_its_weeks_within_80_columns() {
    let mut weeks = Vec::new();
    for n in 1..=52 {
        let checks = if n > 40 { 200 } else { 5 };
        weeks.push(week(
            n,
            "claude-haiku-4-5-20251001-long",
            AgentKind::Main,
            checks,
            1,
        ));
        weeks.push(week(n, "claude-sonnet-5-6", AgentKind::Subagent, 30, 0));
    }
    let text = show(weeks);
    let line = text
        .lines()
        .find(|line| line.starts_with("       claude-haiku"))
        .unwrap();
    assert!(
        line.contains("claude-haiku-4-... (12 of 52 weeks count) 52 of 2,600"),
        "{text}"
    );
    for line in text.lines() {
        assert!(crate::layout::width(line) <= 80, "{line}");
    }
}

#[test]
fn two_models_with_enough_weeks_say_that_the_comparison_comes_later() {
    let mut weeks = Vec::new();
    for n in 40..45 {
        weeks.push(week(n, "claude-opus-5-5", AgentKind::Main, 20, 3));
        weeks.push(week(n, "claude-sonnet-5-6", AgentKind::Subagent, 40, 0));
    }
    let text = show(weeks);
    assert!(
        text.contains("       Enough weeks to compare. The comparison comes in a later version.\n"),
        "{text}"
    );
    assert!(!text.contains("Needs"), "{text}");
    assert_neutral(&text);
}

const TWO_RULES: &str = "[[rule]]\nid = \"no-dist\"\nlabel = \"Do not edit dist\"\n\
    type = \"protected_files\"\nfiles = [\"dist/**\"]\n\n\
    [[rule]]\nid = \"no-npx\"\nlabel = \"Never use npx\"\ntext = \"never use npx\"\n\
    type = \"forbidden_command\"\ncommands = [\"npx\"]\n";

fn two_rules(style: Style) -> String {
    let mut totals = totals(vec![week(48, "claude-opus-5-5", AgentKind::Main, 30, 2)]);
    totals.insert(
        "no-dist".to_string(),
        RuleTotals {
            version: "b2".to_string(),
            weeks: vec![week(48, "claude-opus-5-5", AgentKind::Main, 12, 0)],
            other: Default::default(),
        },
    );
    render(&parse(TWO_RULES).unwrap().rules, &totals, style)
}

const TWO_RULES_TEXT: &str = "\
All saved weeks: 2026-W48

BROKEN                                           main agent     subagents
  2  Never use npx                               2 of 30        no check
       claude-opus-5-5 (1 of 1 week counts)      2 of 30        no check

FOLLOWED
  1  Do not edit dist (common check)             0 of 12        no check
       claude-opus-5-5 (0 of 1 week counts)      0 of 12        no check

2 of 30 means 2 breaks in 30 checks.
A common check is not in your rule files. Claude was never told it.
A week counts for a comparison when it has at least 20 checks.
";

#[test]
fn the_rules_have_their_numbers_and_the_sections_of_the_report() {
    assert_eq!(two_rules(PLAIN), TWO_RULES_TEXT);
}

#[test]
fn the_totals_in_color() {
    let red = |t: &str| format!("\x1b[1;31m{t}\x1b[0m");
    let green = |t: &str| format!("\x1b[1;32m{t}\x1b[0m");
    let yellow = |t: &str| format!("\x1b[33m{t}\x1b[0m");
    let dim = |t: &str| format!("\x1b[2m{t}\x1b[0m");
    let gap = |n: usize| " ".repeat(n);
    let expected = [
        "All saved weeks: 2026-W48".to_string(),
        String::new(),
        format!(
            "{}{}{}{}{}",
            red("BROKEN"),
            gap(43),
            dim("main agent"),
            gap(5),
            dim("subagents")
        ),
        format!(
            "  {}  Never use npx{}{}{}{}",
            yellow("2"),
            gap(31),
            red("2 of 30"),
            gap(8),
            dim("no check")
        ),
        format!(
            "       {}{}{}{}{}",
            dim("claude-opus-5-5 (1 of 1 week counts)"),
            gap(6),
            red("2 of 30"),
            gap(8),
            dim("no check")
        ),
        String::new(),
        green("FOLLOWED"),
        format!(
            "  {}  Do not edit dist (common check){}{}{}{}",
            yellow("1"),
            gap(13),
            green("0 of 12"),
            gap(8),
            dim("no check")
        ),
        format!(
            "       {}{}0 of 12{}{}",
            dim("claude-opus-5-5 (0 of 1 week counts)"),
            gap(6),
            gap(8),
            dim("no check")
        ),
        String::new(),
        dim("2 of 30 means 2 breaks in 30 checks."),
        "A common check is not in your rule files. Claude was never told it.".to_string(),
        "A week counts for a comparison when it has at least 20 checks.".to_string(),
    ]
    .map(|line| line + "\n")
    .concat();
    let color = two_rules(Style { color: true });
    assert_eq!(color, expected);
    assert_eq!(crate::layout::strip(&color), TWO_RULES_TEXT);
}
