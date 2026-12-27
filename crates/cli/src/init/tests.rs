use std::io::Cursor;

use yourowneval_core::rules::{RulesFile, parse};

use super::*;
use crate::layout::{strip, width};

const PLAIN: Style = Style { color: false };
const COLOR: Style = Style { color: true };

const FILE: &str = "- Never use npx.\n- Do not edit `dist/`.\n- Never use global state.\n";

fn sample() -> Plan {
    plan(&[FILE.to_string()], &RulesFile::default(), &[], None)
}

/// The rules, the rules that are not checked and the refused suggestions
/// that the entries add.
fn counts(entries: &Entries) -> (usize, usize, usize) {
    let file = parse(&entries.toml.concat()).unwrap();
    (file.rules.len(), file.judgment.len(), file.declined.len())
}

fn run_decide(mode: Mode, input: &str) -> (Option<Entries>, String) {
    let mut out = Vec::new();
    let entries = decide(&sample(), 1, mode, &mut Cursor::new(input), &mut out, PLAIN).unwrap();
    (entries, String::from_utf8(out).unwrap())
}

#[test]
fn ask_reads_yes_no_and_a_new_label() {
    let answer = |input: &str| {
        let mut out = Vec::new();
        let answer = ask(&mut Cursor::new(input), &mut out, "Never use npx").unwrap();
        (answer, String::from_utf8(out).unwrap())
    };
    assert_eq!(answer("y\n").0, Answer::Yes("Never use npx".to_string()));
    assert_eq!(
        answer(" YES \n").0,
        Answer::Yes("Never use npx".to_string())
    );
    assert_eq!(answer("n\n").0, Answer::No);
    assert_eq!(answer("").0, Answer::Stop);
    let (got, out) = answer("maybe\ne\n\nNo npx please\n");
    assert_eq!(got, Answer::Yes("No npx please".to_string()));
    assert!(out.contains("Please answer y, n or e."), "{out}");
    assert!(out.contains("The label cannot be empty."), "{out}");
}

#[test]
fn the_answers_become_entries_of_rules_toml() {
    let (entries, out) = run_decide(Mode::Ask, "e\nNo npx\nn\n");
    let entries = entries.unwrap();
    assert_eq!(counts(&entries), (1, 1, 1));
    let file = parse(&entries.toml.concat()).unwrap();
    assert_eq!(file.rules[0].label, "No npx");
    assert_eq!(file.rules[0].text.as_deref(), Some("Never use npx."));
    assert_eq!(file.judgment, ["Never use global state."]);
    assert_eq!(
        file.declined,
        [Declined::Text("Do not edit `dist/`.".to_string())]
    );
    assert!(out.contains("Suggestion 2 of 2\n"), "{out}");
    // The rules that are not checked are listed after the save, with
    // their numbers.
    assert!(!out.contains("global state"), "{out}");
}

#[test]
fn the_end_of_the_input_keeps_the_answers_given_so_far() {
    let (entries, _) = run_decide(Mode::Ask, "y\n");
    let entries = entries.unwrap();
    assert_eq!(counts(&entries), (1, 1, 0));
}

#[test]
fn print_only_shows_everything_and_saves_nothing() {
    let (entries, out) = run_decide(Mode::PrintOnly, "");
    assert_eq!(entries, None);
    assert!(
        out.contains(
            "Suggestion 1 of 2\n\
             Rule: Never use npx.\n\
             Type: forbidden_command\n\
             Looks for: Bash commands that run npx\n\
             Breaks in the last 30 days: 0 in 0 checks\n\
             Label: Never use npx\n"
        ),
        "{out}"
    );
    // Nothing is saved, so the new rule has no number.
    assert!(
        out.contains("\n1 new rule is not checked yet.\n  Never use global state.\n"),
        "{out}"
    );
    assert!(
        out.ends_with("or add --yes to accept all suggestions.\n"),
        "{out}"
    );
}

#[test]
fn accept_all_takes_every_suggestion() {
    let (entries, _) = run_decide(Mode::AcceptAll, "");
    let entries = entries.unwrap();
    assert_eq!(counts(&entries), (2, 1, 0));
}

#[test]
fn a_suggestion_in_color() {
    let plan = sample();
    let color = describe(&plan.proposals[0], 1, 2, COLOR);
    assert_eq!(
        color,
        "\x1b[1mSuggestion 1 of 2\x1b[0m\n\
         Rule: Never use npx.\n\
         Type: forbidden_command\n\
         Looks for: Bash commands that run npx\n\
         Breaks in the last 30 days: \x1b[1;32m0\x1b[0m in 0 checks\n\
         Label: \x1b[1mNever use npx\x1b[0m\n"
    );
    assert_eq!(strip(&color), describe(&plan.proposals[0], 1, 2, PLAIN));
}

const SAVED: &str = "[[rule]]\nid = \"no-npx\"\nlabel = \"Never use npx\"\ntype = \"forbidden_command\"\n\
    commands = [\"npx\"]\n\n[[judgment]]\ntext = \"Keep functions short.\"\n";

fn saved_file(new: &[String]) -> RulesFile {
    let mut text = SAVED.to_string();
    for one in new {
        text.push_str(&rules::judgment_toml(one));
    }
    parse(&text).unwrap()
}

#[test]
fn after_the_save_the_new_rules_have_their_numbers() {
    let new = vec![
        "Write the name of a `component` as a noun, and put the file in the components folder."
            .to_string(),
        "Never use global state.".to_string(),
    ];
    let expected = "\
\n  1  rule is checked
  2  new rules are not checked yet

  3  Write the name of a component as a noun, and put the file in the...
  4  Never use global state.

Next
  See your report                 yourowneval
  Read a rule in full             yourowneval show 3
";
    assert_eq!(saved(&saved_file(&new), &new, PLAIN), expected);
    let color = saved(&saved_file(&new), &new, COLOR);
    assert!(
        color.contains("\n  \x1b[33m4\x1b[0m  Never use global state.\n"),
        "{color}"
    );
    assert!(
        color.contains("\x1b[36myourowneval show 3\x1b[0m"),
        "{color}"
    );
    assert_eq!(strip(&color), expected);
}

#[test]
fn after_the_save_at_most_ten_new_rules_are_listed() {
    let new: Vec<String> = (1..=14)
        .map(|n| format!("Never use global state number {n}."))
        .collect();
    let text = saved(&saved_file(&new), &new, PLAIN);
    assert!(
        text.starts_with("\n   1  rule is checked\n  14  new rules are not checked yet\n\n"),
        "{text}"
    );
    assert!(
        text.contains("\n  12  Never use global state number 10.\n"),
        "{text}"
    );
    assert!(!text.contains("number 11."), "{text}");
    assert!(
        text.contains("number 10.\n  4 more: yourowneval rules --all\n\nNext\n"),
        "{text}"
    );
    assert!(text.ends_with("yourowneval show 3\n"), "{text}");
    for line in text.lines() {
        assert!(width(line) <= 80, "{line}");
    }
}

/// What init prints for 12 rules that are not checked, after the save when
/// the rules are saved.
fn judgment_output(mode: Mode) -> String {
    let file: String = (1..=12)
        .map(|n| format!("- Never use global state number {n}.\n"))
        .collect();
    let plan = plan(&[file], &RulesFile::default(), &[], None);
    let mut out = Vec::new();
    let entries = decide(&plan, 1, mode, &mut Cursor::new(""), &mut out, PLAIN).unwrap();
    let mut out = String::from_utf8(out).unwrap();
    if let Some(entries) = entries {
        let file = parse(&entries.toml.concat()).unwrap();
        out.push_str(&saved(&file, &entries.judgment, PLAIN));
    }
    out
}

#[test]
fn a_terminal_shows_the_first_ten_judgment_rules() {
    let out = judgment_output(Mode::AcceptAll);
    assert!(out.contains("12  new rules are not checked yet\n"), "{out}");
    assert!(
        out.contains("\n  13  Never use global state number 10.\n"),
        "{out}"
    );
    assert!(!out.contains("number 11."), "{out}");
    assert!(
        out.contains("number 10.\n  2 more: yourowneval rules --all\n"),
        "{out}"
    );
}

#[test]
fn without_a_terminal_every_judgment_rule_is_printed() {
    let out = judgment_output(Mode::PrintOnly);
    assert!(
        out.contains("\n12 new rules are not checked yet.\n"),
        "{out}"
    );
    // Nothing is saved, so the rules have no number.
    assert!(
        out.contains("\n  Never use global state number 1.\n"),
        "{out}"
    );
    assert!(
        out.contains("\n  Never use global state number 12.\n"),
        "{out}"
    );
    assert!(out.contains("Nothing was changed."), "{out}");
}

#[test]
fn after_the_save_with_no_new_rule_only_the_report_is_next() {
    let text = saved(&saved_file(&[]), &[], PLAIN);
    assert_eq!(
        text,
        "\n  1  rule is checked\n  0  new rules are not checked yet\n\n\
         Next\n  See your report                 yourowneval\n"
    );
}
