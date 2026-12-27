//! Reads the checks that Claude proposes in `proposals.toml`, with invented
//! rules and logs.

use yourowneval_core::logs::{
    Agent, Block, Event, EventKind, RuleFile, RuleKind, Timestamp, ToolCall, ToolInput,
};
use yourowneval_core::proposals::{self, Proposals};
use yourowneval_core::rules::{RulesFile, parse};

const RULES: &str = r#"
[[rule]]
id = "never-use-npx"
label = "Never use npx"
text = "Never use npx."
type = "forbidden_command"
commands = ["npx"]

[[judgment]]
text = "Never open the store database directly."

[[judgment]]
text = "The store keeps its data between two starts."

[[judgment]]
text = "Keep functions short."

[[judgment]]
text = "Write clear names."
person = true

[[judgment]]
text = "Avoid the old cache."

[[declined]]
text = "Avoid the old cache."
"#;

fn existing() -> RulesFile {
    parse(RULES).unwrap()
}

fn read(text: &str) -> Proposals {
    proposals::parse(text, &existing(), &[])
}

const RIGHT: &str = r#"
[[rule]]
text = "Never open the store database directly."
label = "Never open the store database directly"
type = "forbidden_command"
commands = ["sqlite3 store.db"]

[[information]]
text = "The store keeps its data between two starts."

[[person]]
text = "Keep functions short."
"#;

#[test]
fn right_entries_give_a_check_information_and_a_text_for_a_person() {
    let found = read(RIGHT);
    assert_eq!(found.errors, Vec::<String>::new());
    assert_eq!(found.rules.len(), 1);
    let rule = &found.rules[0];
    assert_eq!(rule.text, "Never open the store database directly.");
    assert_eq!(rule.suggestion.kind, "forbidden_command");
    assert_eq!(rule.suggestion.patterns, ["sqlite3 store.db"]);
    assert_eq!(
        rule.suggestion.label,
        "Never open the store database directly"
    );
    assert_eq!(
        rule.suggestion.looks_for,
        "Bash commands that run sqlite3 store.db"
    );
    assert_eq!(
        found.information,
        ["The store keeps its data between two starts."]
    );
    assert_eq!(found.person, ["Keep functions short."]);
    assert_eq!(found.waiting(), 3);
}

#[test]
fn the_saved_text_is_used_when_the_entry_writes_it_another_way() {
    let found = read("[[person]]\ntext = \"keep functions short\"\n");
    assert_eq!(found.person, ["Keep functions short."]);
}

#[test]
fn each_wrong_entry_gives_its_number_and_reason_and_the_others_still_work() {
    let text = r#"
[[rule]]
text = "Never use the moon."
label = "Never use the moon"
type = "forbidden_command"
commands = ["moon"]

[[rule]]
text = "Never open the store database directly."
label = "Never open the store database directly"
type = "database_check"
commands = ["sqlite3"]

[[information]]
text = "The store keeps its data between two starts."

[[rule]]
text = "Keep functions short."
label = "Keep functions short"
type = "code_text"
forbidden = ["(unclosed"]
files = ["*.rs"]

[[rule]]
id = "my-id"
text = "Never open the store database directly."
label = "Never open"
type = "forbidden_command"
commands = ["sqlite3"]

[[person]]
text = "Keep functions short."
extra = 1

[[rule]]
text = "Never open the store database directly."
label = "Never open"
type = "forbidden_command"
commands = "sqlite3"
"#;
    let found = read(text);
    assert_eq!(
        found.errors,
        [
            "Entry 1, line 2: The text is not a rule of rules.toml that is not checked.",
            "Entry 2, line 8: The type database_check is not known. Use forbidden_command, \
             protected_files, commit_message, reply_text, code_text, agent_files or root_folder.",
            "Entry 4, line 17: This regular expression is not valid: unclosed group.",
            "Entry 5, line 24: Leave out id: yourowneval makes it.",
            "Entry 6, line 31: An entry of this kind can only have text.",
            "Entry 7, line 35: The value of commands must be a list of texts.",
        ]
    );
    assert_eq!(
        found.information,
        ["The store keeps its data between two starts."]
    );
    assert!(found.rules.is_empty());
}

#[test]
fn a_damaged_file_gives_one_error_and_no_entry() {
    let found = read("[[rule]\ntext = \"Never open the store database directly.\"\n");
    assert_eq!(found.waiting(), 0);
    assert_eq!(found.errors.len(), 1);
    assert!(
        found.errors[0].starts_with("Cannot use proposals.toml. Line 1: "),
        "{:?}",
        found.errors
    );
    // The message never quotes a text of the file.
    assert!(!found.errors[0].contains("store"), "{:?}", found.errors);
    let found = read("[[other]]\ntext = \"x\"\n");
    assert_eq!(found.errors.len(), 1);
}

#[test]
fn an_entry_already_answered_is_left_out_without_an_error() {
    let text = r#"
[[rule]]
text = "Never use npx."
label = "Never use npx"
type = "forbidden_command"
commands = ["npx"]

[[rule]]
text = "Avoid the old cache."
label = "Avoid the old cache"
type = "forbidden_command"
commands = ["cache-tool"]

[[person]]
text = "Write clear names."
"#;
    let found = read(text);
    assert_eq!(found.errors, Vec::<String>::new());
    assert_eq!(found.waiting(), 0);
}

#[test]
fn an_entry_for_a_text_that_init_suggests_itself_is_left_out_without_an_error() {
    let found = proposals::parse(
        RIGHT,
        &existing(),
        &["never open the store database directly", "Never pass `-x`."],
    );
    assert_eq!(found.errors, Vec::<String>::new());
    assert!(found.rules.is_empty());
    assert_eq!(found.waiting(), 2);
}

#[test]
fn a_check_for_any_program_tells_the_option_and_not_a_star() {
    let text = r#"
[[rule]]
text = "Never open the store database directly."
label = "Never run * --skip-cache"
type = "forbidden_command"
commands = ["* --skip-cache"]
"#;
    let found = read(text);
    assert_eq!(found.errors, Vec::<String>::new());
    let rule = &found.rules[0].suggestion;
    assert_eq!(rule.label, "Never pass --skip-cache");
    assert_eq!(
        rule.looks_for,
        "Bash commands that pass --skip-cache to any program"
    );
}

#[test]
fn two_entries_with_the_same_text_give_an_error_for_the_second() {
    let text = "[[person]]\ntext = \"Keep functions short.\"\n\n\
                [[information]]\ntext = \"Keep functions short.\"\n";
    let found = read(text);
    assert_eq!(
        found.errors,
        ["Entry 2, line 4: Another entry has the same text."]
    );
    assert_eq!(found.person, ["Keep functions short."]);
}

#[test]
fn a_text_with_control_characters_is_matched_and_kept_exact() {
    let bad = "Keep \u{1b}]0;x\u{7}functions\u{202e} short.";
    // The TOML escapes hold these characters.
    let rules =
        parse("[[judgment]]\ntext = \"Keep \\u001B]0;x\\u0007functions\\u202E short.\"\n").unwrap();
    let text = "[[rule]]\ntext = \"Keep \\u001B]0;x\\u0007functions\\u202E short.\"\n\
                label = \"Short \\u001B[2J\"\ntype = \"reply_text\"\nforbidden = [\"x\"]\n";
    let found = proposals::parse(text, &rules, &[]);
    assert_eq!(found.errors, Vec::<String>::new());
    assert_eq!(found.rules[0].text, bad);
    // The label is printed, so it never holds a character that drives the
    // terminal.
    assert_eq!(found.rules[0].suggestion.label, "Short ?[2J");
}

#[test]
fn a_proposed_check_counts_its_breaks_in_the_logs() {
    let call = |command: &str, time: i64| Event {
        session: "s1".to_string(),
        time: Timestamp(time),
        version: None,
        agent: Agent::Main,
        cwd: None,
        kind: EventKind::Assistant {
            model: "claude-opus-5-5".to_string(),
            effort: None,
            block: Block::ToolCall(ToolCall {
                id: format!("t{time}"),
                name: "Bash".to_string(),
                input: ToolInput::Bash {
                    command: command.to_string(),
                },
            }),
        },
    };
    let loaded = Event {
        session: "s1".to_string(),
        time: Timestamp(500),
        version: None,
        agent: Agent::Main,
        cwd: None,
        kind: EventKind::RulesLoaded {
            files: vec![RuleFile {
                path: "/work/app/CLAUDE.md".to_string(),
                kind: RuleKind::Project,
                content: "- Never open the store database directly.\n".to_string(),
            }],
        },
    };
    let events = [
        loaded,
        call("sqlite3 store.db .tables", 1_000),
        call("ls", 2_000),
    ];
    let mut found = read(RIGHT);
    proposals::count(&mut found.rules, &events, None);
    assert_eq!((found.rules[0].checks, found.rules[0].breaks), (2, 1));
}
