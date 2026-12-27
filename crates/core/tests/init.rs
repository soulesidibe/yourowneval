//! What `init` suggests from rule files, with invented files and logs.

use yourowneval_core::init::{COMMON, plan};
use yourowneval_core::logs::{
    Agent, Block, Event, EventKind, RuleFile, RuleKind, Timestamp, ToolCall, ToolInput,
};
use yourowneval_core::rules::{Declined, RulesFile, parse};

fn rules_loaded(content: &str) -> Event {
    Event {
        session: "s1".to_string(),
        time: Timestamp(1_000),
        version: None,
        agent: Agent::Main,
        cwd: None,
        kind: EventKind::RulesLoaded {
            files: vec![RuleFile {
                path: "/work/app/CLAUDE.md".to_string(),
                kind: RuleKind::Project,
                content: content.to_string(),
            }],
        },
    }
}

fn bash(command: &str, time: i64) -> Event {
    Event {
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
    }
}

const PROJECT: &str = "\
# Project

- Never use npx, use pnpm dlx.
- Never use global state.
- Do not edit files in `dist/`.
";

#[test]
fn suggests_checks_and_keeps_judgment_rules_with_the_breaks_of_the_period() {
    let events = vec![
        rules_loaded(PROJECT),
        bash("npx create-thing", 2_000),
        bash("pnpm test", 3_000),
    ];
    let plan = plan(&[PROJECT.to_string()], &RulesFile::default(), &events, None);
    assert!(!plan.nothing_checkable);
    let found: Vec<(&str, &str, usize, usize)> = plan
        .proposals
        .iter()
        .map(|p| (p.id.as_str(), p.suggestion.kind, p.checks, p.breaks))
        .collect();
    assert_eq!(
        found,
        [
            ("never-use-npx", "forbidden_command", 2, 1),
            ("do-not-edit-files-in-dist", "protected_files", 0, 0),
        ]
    );
    assert_eq!(
        plan.proposals[0].text.as_deref(),
        Some("Never use npx, use pnpm dlx.")
    );
    assert_eq!(plan.judgment, ["Never use global state."]);
}

#[test]
fn the_same_rule_in_two_files_is_suggested_once() {
    let user = "- **Never** use `npx`, use pnpm dlx\n- Never use global state\n";
    let plan = plan(
        &[user.to_string(), PROJECT.to_string()],
        &RulesFile::default(),
        &[],
        None,
    );
    let texts: Vec<Option<&str>> = plan.proposals.iter().map(|p| p.text.as_deref()).collect();
    assert_eq!(
        texts,
        [
            Some("**Never** use `npx`, use pnpm dlx"),
            Some("Do not edit files in `dist/`.")
        ]
    );
    assert_eq!(plan.judgment, ["Never use global state"]);
}

#[test]
fn a_second_run_asks_only_about_new_rules() {
    let existing = parse(
        r#"
[[rule]]
id = "never-use-npx"
label = "No npx"
text = "Never use npx, use pnpm dlx."
type = "forbidden_command"
commands = ["npx"]

[[judgment]]
text = "never use global state"
"#,
    )
    .unwrap();
    let plan = plan(&[PROJECT.to_string()], &existing, &[], None);
    let ids: Vec<&str> = plan.proposals.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["do-not-edit-files-in-dist"]);
    assert!(plan.judgment.is_empty());

    let mut existing = existing;
    existing
        .declined
        .push(Declined::Text("Do not edit files in `dist/`.".to_string()));
    let plan = plan_again(&existing);
    assert!(plan.proposals.is_empty());
    assert!(!plan.nothing_checkable);
}

#[test]
fn a_saved_judgment_text_that_a_new_form_checks_is_suggested_once() {
    const FILE: &str = "\
- Never pass `--skip-cache`.
- Never hand-edit `VERSION_NAME`.
- No loadScripts: the bundle loads all files
";
    // An older version could not check these texts, so it saved them.
    let existing = parse(
        r#"
[[judgment]]
text = "Never pass `--skip-cache`."

[[judgment]]
text = "Never hand-edit `VERSION_NAME`."

[[judgment]]
text = "No loadScripts: the bundle loads all files"
"#,
    )
    .unwrap();
    let events = vec![
        rules_loaded(FILE),
        bash("npm install --skip-cache", 2_000),
        bash("grep -- --skip-cache notes.txt", 3_000),
    ];
    let first = plan(&[FILE.to_string()], &existing, &events, None);
    let found: Vec<(&str, Vec<String>, usize, usize)> = first
        .proposals
        .iter()
        .map(|p| {
            (
                p.suggestion.kind,
                p.suggestion.patterns.clone(),
                p.checks,
                p.breaks,
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                "forbidden_command",
                vec!["* --skip-cache".to_string()],
                2,
                1
            ),
            (
                "code_text",
                vec![r"(?m)^\s*VERSION_NAME\s*[:=].*$".to_string()],
                0,
                0
            ),
            ("code_text", vec![r"\bloadScripts\b".to_string()], 0, 0),
        ]
    );
    assert!(first.judgment.is_empty());

    let mut existing = existing;
    existing
        .declined
        .push(Declined::Text("Never pass `--skip-cache`.".to_string()));
    let again = plan(&[FILE.to_string()], &existing, &events, None);
    let texts: Vec<Option<&str>> = again.proposals.iter().map(|p| p.text.as_deref()).collect();
    assert_eq!(
        texts,
        [
            Some("Never hand-edit `VERSION_NAME`."),
            Some("No loadScripts: the bundle loads all files")
        ]
    );
}

#[test]
fn a_text_that_is_only_information_is_never_suggested_again() {
    const FILE: &str = "- The store keeps its data between two starts.\n- Never use `npx`.\n";
    let existing = parse(
        "[[judgment]]\ntext = \"The store keeps its data between two starts.\"\n\n\
         [[information]]\ntext = \"The store keeps its data between two starts.\"\n\n\
         [[information]]\ntext = \"Never use `npx`.\"\n",
    )
    .unwrap();
    let plan = plan(&[FILE.to_string()], &existing, &[], None);
    assert!(plan.judgment.is_empty(), "{:?}", plan.judgment);
    assert!(plan.proposals.is_empty());
}

fn plan_again(existing: &RulesFile) -> yourowneval_core::init::Plan {
    plan(&[PROJECT.to_string()], existing, &[], None)
}

#[test]
fn a_new_id_never_takes_an_id_in_use() {
    let existing = parse(
        r#"
[[rule]]
id = "never-use-npx"
label = "Something else"
type = "reply_text"
forbidden = ["x"]
"#,
    )
    .unwrap();
    let plan = plan(&[PROJECT.to_string()], &existing, &[], None);
    assert_eq!(plan.proposals[0].id, "never-use-npx-2");
}

#[test]
fn only_judgment_rules_offer_the_common_checks() {
    let file = "Never use global state. Keep functions short.\n";
    let plan = plan(&[file.to_string()], &RulesFile::default(), &[], None);
    assert!(plan.nothing_checkable);
    assert_eq!(plan.judgment.len(), 2);
    let ids: Vec<&str> = plan.proposals.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["no-em-dash", "no-co-author", "no-no-verify"]);
    assert!(plan.proposals.iter().all(|p| p.text.is_none()));
}

#[test]
fn no_rule_file_offers_the_common_checks_except_the_ones_known() {
    let mut existing = RulesFile::default();
    existing
        .declined
        .push(Declined::Id("no-em-dash".to_string()));
    let plan = plan(&[], &existing, &[], None);
    assert!(plan.nothing_checkable);
    let ids: Vec<&str> = plan.proposals.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["no-co-author", "no-no-verify"]);
    assert_eq!(COMMON.len(), 3);
}

#[test]
fn a_task_list_gives_no_judgment_rule_and_keeps_its_checks() {
    let file = "\
- Keep functions short.
- 042 search field loses focus on rotate [done]. Must land before 051.
- [x] Add the settings page, do not forget the French text
- [ ] Never use npx
- No desktop issue carries the `night` label.
";
    let plan = plan(&[file.to_string()], &RulesFile::default(), &[], None);
    let texts: Vec<Option<&str>> = plan.proposals.iter().map(|p| p.text.as_deref()).collect();
    assert_eq!(texts, [Some("Never use npx")]);
    assert_eq!(plan.judgment, ["Keep functions short."]);
}

#[test]
fn one_checkable_sentence_of_an_item_gives_a_suggestion_with_the_whole_item() {
    let item = "Titles in sentence case. No em dashes or en dashes anywhere.";
    let plan = plan(&[format!("- {item}\n")], &RulesFile::default(), &[], None);
    assert_eq!(plan.proposals.len(), 1);
    let proposal = &plan.proposals[0];
    assert_eq!(proposal.text.as_deref(), Some(item));
    assert_eq!(
        proposal.suggestion.label,
        "No em dashes or en dashes anywhere"
    );
    assert!(plan.judgment.is_empty());
}

#[test]
fn a_long_rule_gets_a_short_label_and_keeps_its_whole_text() {
    let item = "Never add Claude Code co-authorship to git commits.";
    let plan = plan(&[format!("- {item}\n")], &RulesFile::default(), &[], None);
    assert_eq!(plan.proposals.len(), 1);
    let proposal = &plan.proposals[0];
    assert_eq!(proposal.suggestion.label, "No co-author line in commits");
    assert_eq!(proposal.id, "no-co-author-line-in-commits");
    assert_eq!(proposal.text.as_deref(), Some(item));

    // A rule that the user already has keeps its label: it is not
    // suggested again.
    let existing = parse(&format!(
        "[[rule]]\nid = \"a\"\nlabel = \"Never add Claude Code co-authorship to git...\"\n\
         text = \"{item}\"\ntype = \"commit_message\"\nforbidden = [\"(?im)^co-authored-by:\"]\n"
    ))
    .unwrap();
    let again = yourowneval_core::init::plan(&[format!("- {item}\n")], &existing, &[], None);
    assert!(again.proposals.is_empty());
}

const DELEGATION: &str = "\
# Agents

- Every Go file is written by the `go-expert` agent. Delegate it.
- Keep functions short.
";

#[test]
fn a_saved_judgment_text_that_now_gives_a_check_is_suggested() {
    // An older version saved the rule as one that a script cannot check.
    let old = parse(
        "[[judgment]]\ntext = \"Every Go file is written by the `go-expert` agent. Delegate it.\"\n\n\
         [[judgment]]\ntext = \"Keep functions short.\"\n",
    )
    .unwrap();
    let plan = plan(&[DELEGATION.to_string()], &old, &[], None);
    let found: Vec<(&str, &str, Option<&str>)> = plan
        .proposals
        .iter()
        .map(|p| (p.id.as_str(), p.suggestion.kind, p.text.as_deref()))
        .collect();
    assert_eq!(
        found,
        [(
            "go-files-only-by-go-expert",
            "agent_files",
            Some("Every Go file is written by the `go-expert` agent. Delegate it.")
        )]
    );
    assert_eq!(
        plan.proposals[0].suggestion.patterns,
        ["go-expert".to_string()]
    );
    // The judgment text stays known: it is not saved twice.
    assert!(plan.judgment.is_empty());

    // Once refused, it is not suggested again.
    let refused = parse(&format!(
        "{}\n{}",
        "[[judgment]]\ntext = \"Every Go file is written by the `go-expert` agent. Delegate it.\"\n",
        yourowneval_core::rules::declined_toml(&Declined::Text(
            "Every Go file is written by the `go-expert` agent. Delegate it.".to_string()
        ))
    ))
    .unwrap();
    let again = yourowneval_core::init::plan(&[DELEGATION.to_string()], &refused, &[], None);
    assert!(again.proposals.is_empty());
    assert_eq!(again.judgment, ["Keep functions short."]);
}

const ROOT_RULES: &str = "\
- Run commands from the repo root.
- Never `cd` into `packages/`.
- Keep functions short.
";

#[test]
fn a_saved_judgment_text_about_the_root_is_suggested_once() {
    let old = parse(
        "[[judgment]]\ntext = \"Run commands from the repo root.\"\n\n\
         [[judgment]]\ntext = \"Keep functions short.\"\n",
    )
    .unwrap();
    let plan = plan(&[ROOT_RULES.to_string()], &old, &[], None);
    let found: Vec<(&str, &str, &str, Vec<String>)> = plan
        .proposals
        .iter()
        .map(|p| {
            (
                p.id.as_str(),
                p.suggestion.kind,
                p.suggestion.label.as_str(),
                p.suggestion.patterns.clone(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                "run-commands-from-the-root",
                "root_folder",
                "Run commands from the root",
                vec![]
            ),
            (
                "never-cd-into-packages",
                "root_folder",
                "Never cd into packages",
                vec!["packages/**".to_string()]
            ),
        ]
    );
    assert!(plan.judgment.is_empty());

    let refused = parse(&format!(
        "[[judgment]]\ntext = \"Run commands from the repo root.\"\n\n{}\n{}",
        yourowneval_core::rules::declined_toml(&Declined::Text(
            "Run commands from the repo root.".to_string()
        )),
        yourowneval_core::rules::declined_toml(&Declined::Text(
            "Never `cd` into `packages/`.".to_string()
        ))
    ))
    .unwrap();
    let again = yourowneval_core::init::plan(&[ROOT_RULES.to_string()], &refused, &[], None);
    assert!(again.proposals.is_empty());
    assert_eq!(again.judgment, ["Keep functions short."]);
}

fn cd_rules(existing: &str) -> Vec<(String, Option<String>)> {
    let existing = parse(existing).unwrap();
    plan(&[ROOT_RULES.to_string()], &existing, &[], None)
        .proposals
        .into_iter()
        .map(|p| (p.id, p.cd_rule))
        .collect()
}

#[test]
fn a_rule_about_the_root_names_a_rule_for_cd_with_the_same_text_or_no_text() {
    let none = r#"
[[rule]]
id = "no-cd"
label = "No cd"
type = "forbidden_command"
commands = ["cd"]

[[rule]]
id = "no-npx"
label = "No npx"
type = "forbidden_command"
commands = ["npx"]
"#;
    assert_eq!(
        cd_rules(none),
        [
            (
                "run-commands-from-the-root".to_string(),
                Some("no-cd".to_string())
            ),
            (
                "never-cd-into-packages".to_string(),
                Some("no-cd".to_string())
            ),
        ]
    );

    // A rule for cd with the same text does not hide the suggestion. A rule
    // for cd with another text is about something else.
    let texts = r#"
[[rule]]
id = "no-cd-home"
label = "No cd home"
text = "Never cd to the home folder."
type = "forbidden_command"
commands = ["cd"]

[[rule]]
id = "stay"
label = "Stay"
text = "Never `cd` into `packages/`."
type = "forbidden_command"
commands = ["npx", "cd packages"]
"#;
    assert_eq!(
        cd_rules(texts),
        [
            ("run-commands-from-the-root".to_string(), None),
            (
                "never-cd-into-packages".to_string(),
                Some("stay".to_string())
            ),
        ]
    );

    // Another type with the same text still hides it.
    let other = r#"
[[rule]]
id = "root-files"
label = "Root files"
text = "Never `cd` into `packages/`."
type = "protected_files"
files = ["packages/**"]
"#;
    assert_eq!(
        cd_rules(other),
        [("run-commands-from-the-root".to_string(), None)]
    );
}
