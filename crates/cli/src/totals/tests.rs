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
         \x20                                             main agent        subagents\n\
         Never use npx                                 2 of 30           0 of 5\n\
         \x20 claude-opus-5-5 (1 of 2 weeks count)        2 of 30           0 of 5\n\
         \n2 of 50 means 2 breaks in 50 checks.\n\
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
        text.contains("  claude-opus-5-5 (5 of 5 weeks count)        5 of 100          no check\n"),
        "{text}"
    );
    assert!(
        text.contains("  claude-sonnet-5-6 (3 of 4 weeks count)      0 of 74           0 of 10\n"),
        "{text}"
    );
    assert!(
        text.contains("  Needs 2 more weeks on claude-sonnet-5-6 before a comparison.\n"),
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
        text.contains("  Needs 1 more week on claude-sonnet-5-6 before a comparison.\n"),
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
        .find(|line| line.starts_with("  claude-haiku-4-5"))
        .unwrap();
    assert!(
        line.contains("... (12 of 52 weeks count) 52 of 2,600"),
        "{text}"
    );
    for line in text.lines() {
        assert!(line.chars().count() <= 80, "{line}");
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
        text.contains("  Enough weeks to compare. The comparison comes in a later version.\n"),
        "{text}"
    );
    assert!(!text.contains("Needs"), "{text}");
    assert_neutral(&text);
}
