use std::io::Cursor;

use yourowneval_core::rules::{RulesFile, parse};

use super::*;

const FILE: &str = "- Never use npx.\n- Do not edit `dist/`.\n- Never use global state.\n";

fn sample() -> Plan {
    plan(&[FILE.to_string()], &RulesFile::default(), &[], None)
}

fn run_decide(mode: Mode, input: &str) -> (Option<Entries>, String) {
    let mut out = Vec::new();
    let entries = decide(&sample(), 1, mode, false, &mut Cursor::new(input), &mut out).unwrap();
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
    assert_eq!(
        (entries.rules, entries.judgment, entries.declined),
        (1, 1, 1)
    );
    let file = parse(&entries.toml.concat()).unwrap();
    assert_eq!(file.rules[0].label, "No npx");
    assert_eq!(file.rules[0].text.as_deref(), Some("Never use npx."));
    assert_eq!(file.judgment, ["Never use global state."]);
    assert_eq!(
        file.declined,
        [Declined::Text("Do not edit `dist/`.".to_string())]
    );
    assert!(out.contains("Suggestion 2 of 2\n"), "{out}");
    assert_eq!(
        entries.summary(),
        "Saved in rules.toml: 1 rule to check, 1 rule that is not checked, 1 refused suggestion."
    );
}

#[test]
fn the_end_of_the_input_keeps_the_answers_given_so_far() {
    let (entries, _) = run_decide(Mode::Ask, "y\n");
    let entries = entries.unwrap();
    assert_eq!(
        (entries.rules, entries.judgment, entries.declined),
        (1, 1, 0)
    );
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
    assert!(out.contains("- Never use global state.\n"), "{out}");
    assert!(
        out.ends_with("or add --yes to accept all suggestions.\n"),
        "{out}"
    );
}

#[test]
fn accept_all_takes_every_suggestion() {
    let (entries, _) = run_decide(Mode::AcceptAll, "");
    let entries = entries.unwrap();
    assert_eq!(
        (entries.rules, entries.judgment, entries.declined),
        (2, 1, 0)
    );
}

fn judgment_output(short_list: bool) -> String {
    let file: String = (1..=12)
        .map(|n| format!("- Never use global state number {n}.\n"))
        .collect();
    let plan = plan(&[file], &RulesFile::default(), &[], None);
    let mut out = Vec::new();
    decide(
        &plan,
        1,
        Mode::AcceptAll,
        short_list,
        &mut Cursor::new(""),
        &mut out,
    )
    .unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn a_terminal_shows_the_first_ten_judgment_rules() {
    let out = judgment_output(true);
    assert!(
        out.contains("12 rules cannot be checked by a script. They are kept in a list."),
        "{out}"
    );
    assert!(
        out.contains("- Never use global state number 10.\n"),
        "{out}"
    );
    assert!(!out.contains("number 11."), "{out}");
    assert!(out.contains("yourowneval rules lists all of them"), "{out}");
}

#[test]
fn without_a_terminal_every_judgment_rule_is_printed() {
    let out = judgment_output(false);
    assert!(
        out.contains("12 rules cannot be checked by a script. They are kept in a list."),
        "{out}"
    );
    assert!(
        out.contains("- Never use global state number 12.\n"),
        "{out}"
    );
}
