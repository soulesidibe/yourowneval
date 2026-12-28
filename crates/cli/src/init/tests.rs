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
    let entries = decide(
        &sample(),
        None,
        1,
        mode,
        &mut Cursor::new(input),
        &mut out,
        PLAIN,
    )
    .unwrap();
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
    let color = describe(&Shown::of(&plan.proposals[0]), 1, 2, COLOR);
    assert_eq!(
        color,
        "\x1b[1mSuggestion 1 of 2\x1b[0m\n\
         Rule: Never use npx.\n\
         Type: forbidden_command\n\
         Looks for: Bash commands that run npx\n\
         Breaks in the last 30 days: \x1b[1;32m0\x1b[0m in 0 checks\n\
         Label: \x1b[1mNever use npx\x1b[0m\n"
    );
    assert_eq!(
        strip(&color),
        describe(&Shown::of(&plan.proposals[0]), 1, 2, PLAIN)
    );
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
    let entries = decide(&plan, None, 1, mode, &mut Cursor::new(""), &mut out, PLAIN).unwrap();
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

/// A folder of the tool for one test, removed at the end.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str, rules_toml: &str, proposals_toml: Option<&str>) -> Folder {
        let path =
            std::env::temp_dir().join(format!("yourowneval-init-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("rules.toml"), rules_toml).unwrap();
        if let Some(text) = proposals_toml {
            fs::write(path.join("proposals.toml"), text).unwrap();
        }
        Folder(path)
    }

    fn rules(&self) -> String {
        fs::read_to_string(self.0.join("rules.toml")).unwrap()
    }

    fn proposals(&self) -> Option<String> {
        fs::read_to_string(self.0.join("proposals.toml")).ok()
    }

    /// Runs init on the rule `files` and the `events`, with this input.
    fn init(
        &self,
        files: &[&str],
        events: &[yourowneval_core::logs::Event],
        mode: Mode,
        input: &str,
    ) -> String {
        let existing = match rules::read(&self.0) {
            Err(rules::Error::Missing) => RulesFile::default(),
            other => other.unwrap(),
        };
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        let plan = plan(&files, &existing, events, None);
        let mut claude = claude_entries(&self.0, &existing, &plan).unwrap();
        if let Some(claude) = &mut claude {
            proposals::count(&mut claude.rules, events, None);
        }
        let mut out = Vec::new();
        answer(
            &self.0,
            &plan,
            claude.as_ref(),
            files.len(),
            mode,
            &mut Cursor::new(input),
            &mut out,
            PLAIN,
        )
        .unwrap();
        String::from_utf8(out).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const RULE_FILE: &str = "\
- Never use npx.
- Never open the store database directly.
- Never touch the old cache folder.
- The store must keep its data between two starts.
- The bundle has one file for each page.
- Keep functions short.
";

/// What init saved before: the first rule is checked, and the others are
/// not.
const BEFORE: &str = r#"[[rule]]
id = "never-use-npx"
label = "Never use npx"
text = "Never use npx."
type = "forbidden_command"
commands = ["npx"]

[[judgment]]
text = "Never open the store database directly."

[[judgment]]
text = "Never touch the old cache folder."

[[judgment]]
text = "The store must keep its data between two starts."

[[judgment]]
text = "The bundle has one file for each page."

[[judgment]]
text = "Keep functions short."
"#;

const PROPOSALS: &str = r#"[[rule]]
text = "Never open the store database directly."
label = "Never open the store database directly"
type = "forbidden_command"
commands = ["sqlite3 store.db"]

[[rule]]
text = "Never touch the old cache folder."
label = "Never touch the old cache folder"
type = "protected_files"
files = ["old-cache/**"]

[[information]]
text = "The store must keep its data between two starts."

[[information]]
text = "The bundle has one file for each page."

[[person]]
text = "Keep functions short."
"#;

#[test]
fn the_checks_of_claude_are_asked_like_the_suggestions_and_the_file_goes() {
    let folder = Folder::new("right", BEFORE, Some(PROPOSALS));
    let out = folder.init(&[RULE_FILE], &[], Mode::Ask, "y\nn\ny\n");
    assert!(
        out.contains(
            "\nSuggestion 1 of 2\nProposed by Claude\n\
             Rule: Never open the store database directly.\n\
             Type: forbidden_command\n\
             Looks for: Bash commands that run sqlite3 store.db\n\
             Breaks in the last 30 days: 0 in 0 checks\n\
             Label: Never open the store database directly\n"
        ),
        "{out}"
    );
    assert!(
        out.contains(
            "\n  The store must keep its data between two starts.\n  \
             The bundle has one file for each page.\n\
             2 texts are only information. Take them out of the list? y/n "
        ),
        "{out}"
    );
    assert!(
        out.ends_with(
            "\n  1  new rule is checked\n  \
             2  rules need a person to judge\n  \
             2  texts are only information, removed from the list\n  \
             1  check refused\n\n\
             Next\n  See your report                 yourowneval\n  \
             See the rules                   yourowneval rules\n"
        ),
        "{out}"
    );
    assert_eq!(folder.proposals(), None, "the file is removed");
    let file = rules::read(&folder.0).unwrap();
    assert_eq!(file.rules.len(), 2);
    let rule = &file.rules[1];
    assert_eq!(rule.id, "never-open-the-store-database-directly");
    assert_eq!(
        rule.text.as_deref(),
        Some("Never open the store database directly.")
    );
    assert!(file.unchecked().is_empty());
    // The refused check needs a person, and is not asked again.
    assert_eq!(
        file.for_person(),
        ["Never touch the old cache folder.", "Keep functions short."]
    );
    // The list has as many rules for a person as the summary.
    let list = crate::list::render(&file, crate::list::Mode::Short, PLAIN);
    assert!(list.contains("\nA PERSON MUST JUDGE (2)\n"), "{list}");
    assert_eq!(file.information.len(), 2);
    let again = folder.init(&[RULE_FILE], &[], Mode::Ask, "");
    assert!(again.contains("No new rule to suggest."), "{again}");
    assert!(!again.contains("Paste this"), "{again}");
}

#[test]
fn a_text_that_init_suggests_itself_is_asked_once() {
    const RULES: &str = "- Never pass `--skip-cache`.\n- Keep functions short.\n";
    const CLAUDE: &str = r#"[[rule]]
text = "Never pass `--skip-cache`."
label = "No skip cache"
type = "forbidden_command"
commands = ["* --skip-cache"]

[[person]]
text = "Keep functions short."
"#;
    let saved = "[[judgment]]\ntext = \"Never pass `--skip-cache`.\"\n\n\
                 [[judgment]]\ntext = \"Keep functions short.\"\n";
    let only_rule = CLAUDE.split("\n\n").next().unwrap();
    // The text is saved as not checked, or it is not saved yet.
    for (name, before, claude) in [("once-saved", saved, CLAUDE), ("once-new", "", only_rule)] {
        let folder = Folder::new(name, before, Some(claude));
        let out = folder.init(&[RULES], &[], Mode::Ask, "y\n");
        assert!(out.contains("\nSuggestion 1 of 1\nRule: "), "{out}");
        assert!(!out.contains("Proposed by Claude"), "{out}");
        assert!(!out.contains("cannot be used"), "{out}");
        assert_eq!(folder.proposals(), None, "{name}");
        let file = rules::read(&folder.0).unwrap();
        assert_eq!(file.rules.len(), 1, "{name}");
        assert_eq!(file.rules[0].label, "Never pass --skip-cache");
        let person: &[&str] = if claude == CLAUDE {
            &["Keep functions short."]
        } else {
            &[]
        };
        assert_eq!(file.for_person(), person, "{name}");
    }
}

#[test]
fn each_wrong_entry_gives_one_line_and_the_others_still_work() {
    let wrong = format!(
        "{PROPOSALS}\n[[rule]]\ntext = \"Never use the moon.\"\nlabel = \"Moon\"\n\
         type = \"forbidden_command\"\ncommands = [\"moon\"]\n\n\
         [[rule]]\ntext = \"Write clear names.\"\nlabel = \"Short\"\ntype = \"size_check\"\n\n\
         [[rule]]\ntext = \"Use short lines.\"\nlabel = \"Short\"\ntype = \"code_text\"\n\
         forbidden = [\"(\"]\nfiles = [\"*.rs\"]\n"
    );
    let before = format!(
        "{BEFORE}\n[[judgment]]\ntext = \"Write clear names.\"\n\n\
         [[judgment]]\ntext = \"Use short lines.\"\n"
    );
    let folder = Folder::new("wrong", &before, Some(&wrong));
    let out = folder.init(&[RULE_FILE], &[], Mode::Ask, "y\ny\ny\n");
    assert!(
        out.contains(
            "\n3 entries of proposals.toml cannot be used. They stay in the file:\n\
             \x20 Entry 6, line 22: The text is not a rule of rules.toml that is not checked.\n\
             \x20 Entry 7, line 28: The type size_check is not known."
        ),
        "{out}"
    );
    assert!(
        out.contains("\n  Entry 8, line 33: This regular expression is not valid: "),
        "{out}"
    );
    // The right entries are still asked and saved.
    assert!(out.contains("2  new rules are checked"), "{out}");
    assert_eq!(rules::read(&folder.0).unwrap().rules.len(), 3);
    assert_eq!(folder.proposals(), Some(wrong), "the file is kept");
}

#[test]
fn a_damaged_file_gives_its_error_and_init_still_works() {
    let folder = Folder::new("damaged", BEFORE, Some("[[rule]\ntext = 1\n"));
    let out = folder.init(&[RULE_FILE], &[], Mode::Ask, "");
    assert!(
        out.contains(
            "\n1 entry of proposals.toml cannot be used. It stays in the file:\n  \
             Cannot use proposals.toml. Line 1: "
        ),
        "{out}"
    );
    assert_eq!(folder.rules(), BEFORE);
    assert!(folder.proposals().is_some());
    // The entries wait for a fix, so there is nothing to paste.
    assert!(!out.contains("Paste this"), "{out}");
}

#[test]
fn a_text_with_control_characters_is_never_printed_as_it_is() {
    let bad = "\u{1b}]0;x\u{7}\u{9b}2J\u{202e}";
    let before = format!(
        "[[declined]]\nid = \"no-em-dash\"\n\n[[declined]]\nid = \"no-co-author\"\n\n\
         [[declined]]\nid = \"no-no-verify\"\n\n\
         [[judgment]]\ntext = \"Never open {} the store.\"\n",
        bad.chars()
            .map(|c| format!("\\u{:04X}", u32::from(c)))
            .collect::<String>()
    );
    let proposals = before[before.find("[[judgment]]").unwrap()..]
        .replace("[[judgment]]", "[[rule]]")
        + "label = \"Never open \\u001B[2J the store\"\ntype = \"forbidden_command\"\n\
           commands = [\"sqlite3 store.db\"]\n";
    let folder = Folder::new("control", &before, Some(&proposals));
    let out = folder.init(&[], &[], Mode::Ask, "y\n");
    assert!(
        !out.chars()
            .any(|c| (c.is_control() && c != '\n') || c == '\u{202e}'),
        "{out:?}"
    );
    assert!(
        out.contains("Rule: Never open ?]0;x??2J? the store."),
        "{out}"
    );
    let file = rules::read(&folder.0).unwrap();
    assert_eq!(
        file.rules[0].text.as_deref(),
        Some(format!("Never open {bad} the store.").as_str()),
        "the text stays exact, to find the rule loaded"
    );
    assert_eq!(file.rules[0].label, "Never open ?[2J the store");
}

#[test]
fn the_end_of_the_input_keeps_the_answers_and_the_file() {
    let folder = Folder::new("stop", BEFORE, Some(PROPOSALS));
    let out = folder.init(&[RULE_FILE], &[], Mode::Ask, "y\n");
    assert!(out.contains("Suggestion 2 of 2\n"), "{out}");
    // The information is not asked once the input ended.
    assert!(!out.contains("Take them out"), "{out}");
    assert_eq!(folder.proposals().as_deref(), Some(PROPOSALS));
    let file = rules::read(&folder.0).unwrap();
    assert_eq!(file.rules.len(), 2);
    // The texts for a person need no question, so they are saved.
    assert_eq!(file.for_person(), ["Keep functions short."]);
    assert!(!out.contains("Paste this"), "{out}");

    // Next time, the answered entries are left out with no error.
    let out = folder.init(&[RULE_FILE], &[], Mode::Ask, "y\ny\n");
    assert!(
        out.contains("Suggestion 1 of 1\nProposed by Claude\nRule: Never touch"),
        "{out}"
    );
    assert!(!out.contains("cannot be used"), "{out}");
    assert_eq!(folder.proposals(), None);
}

#[test]
fn yes_never_accepts_an_entry_of_claude() {
    let folder = Folder::new("yes", BEFORE, Some(PROPOSALS));
    let out = folder.init(&[RULE_FILE], &[], Mode::AcceptAll, "");
    assert!(!out.contains("Proposed by Claude"), "{out}");
    assert!(
        out.contains(
            "\n--yes never accepts the entries of proposals.toml. \
             Run yourowneval init in a terminal to answer them.\n"
        ),
        "{out}"
    );
    assert_eq!(folder.rules(), BEFORE);
    assert_eq!(folder.proposals().as_deref(), Some(PROPOSALS));
    assert!(!out.contains("Paste this"), "{out}");
}

#[test]
fn without_a_terminal_the_checks_of_claude_are_printed_with_their_breaks() {
    let folder = Folder::new("print", BEFORE, Some(PROPOSALS));
    let out = folder.init(&[RULE_FILE], &[], Mode::PrintOnly, "");
    assert!(out.contains("Proposed by Claude\n"), "{out}");
    assert!(
        out.contains("Breaks in the last 30 days: 0 in 0 checks\n"),
        "{out}"
    );
    assert!(
        out.contains("2 texts are only information. Take them out of the list? y/n\n"),
        "{out}"
    );
    assert!(
        out.contains("\n1 rule is for a person to judge.\n"),
        "{out}"
    );
    assert!(
        out.ends_with("or add --yes to accept all suggestions.\n"),
        "{out}"
    );
    assert_eq!(folder.rules(), BEFORE);
    assert_eq!(folder.proposals().as_deref(), Some(PROPOSALS));
}

#[test]
fn texts_kept_as_rules_after_a_no_are_still_answered() {
    let only = "[[information]]\ntext = \"The bundle has one file for each page.\"\n";
    let folder = Folder::new("keep", BEFORE, Some(only));
    let out = folder.init(&[RULE_FILE], &[], Mode::Ask, "maybe\nn\n");
    assert!(out.contains("Please answer y or n."), "{out}");
    assert!(
        out.contains("1 text is only information. Take it out of the list? y/n "),
        "{out}"
    );
    assert_eq!(folder.rules(), BEFORE);
    assert_eq!(folder.proposals(), None);
    // The texts are not checked yet, so Claude can read them.
    assert!(
        out.ends_with(
            "\n5 rules are not checked yet. Your Claude can write checks for some of them.\n\
             Paste this in Claude Code. It uses some of your Claude limit, once:\n\n  \
             Run \"yourowneval prompt\" and do what it says.\n"
        ),
        "{out}"
    );
}

/// A time in the format of the logs, `minutes` before now.
fn minutes_ago(minutes: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let time = yourowneval_core::logs::Timestamp(now - minutes * 60_000).to_string();
    time.replace(' ', "T").replace("TUTC", ".000Z")
}

#[test]
fn a_new_user_goes_from_init_to_the_report_with_the_checks_of_claude() {
    const CLAUDE_MD: &str = "\
# Rules

- Never use npx.
- Never open the store database directly.
- The store must keep its data between two starts.
- Keep functions short.
";
    let logs = Folder::new("new-user-logs", "", None);
    let project = logs.0.join("-work-app");
    fs::create_dir_all(&project).unwrap();
    let mut lines = vec![serde_json::json!({
        "type": "attachment", "uuid": "r1", "timestamp": minutes_ago(30), "sessionId": "s1",
        "attachment": {"type": "instructions", "files": [
            {"path": "/work/app/CLAUDE.md", "type": "Project", "content": CLAUDE_MD}]}
    })];
    for (n, command) in ["sqlite3 store.db .tables", "ls", "npx thing"]
        .iter()
        .enumerate()
    {
        lines.push(serde_json::json!({
            "type": "assistant", "uuid": format!("a{n}"), "timestamp": minutes_ago(20 - n as i64),
            "sessionId": "s1", "version": "2.1.330", "cwd": "/work/app",
            "message": {"id": format!("m{n}"), "model": "claude-opus-5-5", "content": [
                {"type": "tool_use", "id": format!("t{n}"), "name": "Bash",
                 "input": {"command": command}}]}
        }));
    }
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    fs::write(project.join("s1.jsonl"), text).unwrap();
    let events = yourowneval_core::logs::read(&logs.0, 30, std::time::SystemTime::now())
        .unwrap()
        .events;

    // A new user, with no rules.toml yet.
    let folder = Folder::new("new-user", "", None);
    fs::remove_file(folder.0.join("rules.toml")).unwrap();
    let out = folder.init(&[CLAUDE_MD], &events, Mode::Ask, "y\n");
    let paste = "\n3 rules are not checked yet. Your Claude can write checks for some of them.\n\
                 Paste this in Claude Code. It uses some of your Claude limit, once:\n\n  \
                 Run \"yourowneval prompt\" and do what it says.\n";
    assert!(out.ends_with(paste), "{out}");

    // The text of the prompt names the files that Claude reads and writes.
    let prompt = crate::prompt::text(&folder.0.to_string_lossy());
    assert!(prompt.contains("rules.toml"), "{prompt}");
    assert!(prompt.contains("proposals.toml"), "{prompt}");

    // What Claude writes after it reads the rules.
    fs::write(
        folder.0.join("proposals.toml"),
        r#"[[rule]]
text = "Never open the store database directly."
label = "Never open the store database directly"
type = "forbidden_command"
commands = ["sqlite3 store.db"]

[[information]]
text = "The store must keep its data between two starts."

[[person]]
text = "Keep functions short."
"#,
    )
    .unwrap();
    let out = folder.init(&[CLAUDE_MD], &events, Mode::Ask, "y\ny\n");
    assert!(
        out.contains("Breaks in the last 30 days: 1 in 3 checks\n"),
        "{out}"
    );
    assert!(
        out.ends_with(
            "\n  1  new rule is checked\n  \
             1  rule needs a person to judge\n  \
             1  text is only information, removed from the list\n\n\
             Next\n  See your report                 yourowneval\n  \
             See the rules                   yourowneval rules\n"
        ),
        "{out}"
    );
    assert_eq!(folder.proposals(), None);

    let report = crate::report::run(
        30,
        &logs.0,
        false,
        &folder.0,
        PLAIN,
        crate::report::Format::Text,
        false,
    )
    .unwrap();
    assert!(
        report.contains("Never open the store database directly      1 of 3"),
        "{report}"
    );
    assert!(report.contains("Never use npx"), "{report}");

    let file = rules::read(&folder.0).unwrap();
    let rules = crate::list::render(&file, crate::list::Mode::Short, PLAIN);
    assert!(
        rules.contains(
            "\nA PERSON MUST JUDGE (1)\n\
             yourowneval cannot tell if Claude follows these rules.\n  \
             3  Keep functions short.\n"
        ),
        "{rules}"
    );
    assert!(!rules.contains("NOT CHECKED YET"), "{rules}");
    assert!(!rules.contains("yourowneval prompt"), "{rules}");

    // Claude read every rule, so there is nothing more to paste.
    let out = folder.init(&[CLAUDE_MD], &events, Mode::Ask, "");
    assert!(!out.contains("Paste this"), "{out}");
}

#[test]
fn a_refused_text_is_not_counted_in_the_invitation() {
    const RULES: &str = "- Never pass `--skip-cache`.\n";
    let saved = "[[judgment]]\ntext = \"Never pass `--skip-cache`.\"\n";
    let folder = Folder::new("refused-invitation", saved, None);
    let out = folder.init(&[RULES], &[], Mode::Ask, "n\n");
    assert!(!out.contains("Paste this"), "{out}");
    let again = folder.init(&[RULES], &[], Mode::Ask, "");
    assert!(!again.contains("Paste this"), "{again}");
    // The other lists do not change: the text is still not checked.
    let file = rules::read(&folder.0).unwrap();
    assert_eq!(file.unchecked(), ["Never pass `--skip-cache`."]);
    let list = crate::list::render(&file, crate::list::Mode::Short, PLAIN);
    assert!(list.contains("NOT CHECKED YET (1)\n"), "{list}");
    assert!(!list.contains("Check more rules"), "{list}");

    // Another rule that is not checked is still counted, alone.
    const MORE: &str = "- Never pass `--skip-cache`.\n- Keep functions short.\n";
    let out = folder.init(&[MORE], &[], Mode::Ask, "");
    assert!(
        out.ends_with(
            "\n2 rules are not checked yet. You refused a check for 1 of them.\n\
             Your Claude can try to write a check for the other one.\n\
             Paste this in Claude Code. It uses some of your Claude limit, once:\n\n  \
             Run \"yourowneval prompt\" and do what it says.\n"
        ),
        "{out}"
    );
}

/// A `rules.toml` with `count` rules that are not checked, and a refused
/// check for the first `refused` of them.
fn with_refused(count: usize, refused: usize) -> RulesFile {
    let mut toml = String::new();
    for n in 1..=count {
        toml.push_str(&format!(
            "[[judgment]]\ntext = \"Keep rule {n} short.\"\n\n"
        ));
    }
    for n in 1..=refused {
        toml.push_str(&format!(
            "[[declined]]\ntext = \"Keep rule {n} short.\"\n\n"
        ));
    }
    let folder = Folder::new(&format!("refused-{count}-{refused}"), &toml, None);
    let file = rules::read(&folder.0).unwrap();
    assert_eq!(file.unchecked().len(), count);
    file
}

#[test]
fn the_invitation_says_how_many_checks_were_refused() {
    const PASTE: &str = "Paste this in Claude Code. It uses some of your Claude limit, once:\n\n  \
                         Run \"yourowneval prompt\" and do what it says.\n";
    // No refused check: the text of before.
    assert_eq!(
        paste(&with_refused(52, 0), false),
        format!(
            "\n52 rules are not checked yet. Your Claude can write checks for some of them.\n{PASTE}"
        )
    );
    assert_eq!(
        paste(&with_refused(1, 0), false),
        format!(
            "\n1 rule is not checked yet. Your Claude can try to write a check for it.\n{PASTE}"
        )
    );
    // The first number is the number of rules not checked yet in `rules`.
    assert_eq!(
        paste(&with_refused(52, 1), false),
        format!(
            "\n52 rules are not checked yet. You refused a check for 1 of them.\n\
             Your Claude can write checks for some of the others.\n{PASTE}"
        )
    );
    assert_eq!(
        paste(&with_refused(52, 3), false),
        format!(
            "\n52 rules are not checked yet. You refused a check for 3 of them.\n\
             Your Claude can write checks for some of the others.\n{PASTE}"
        )
    );
    assert_eq!(
        paste(&with_refused(4, 3), false),
        format!(
            "\n4 rules are not checked yet. You refused a check for 3 of them.\n\
             Your Claude can try to write a check for the other one.\n{PASTE}"
        )
    );
    // Only refused checks: no invitation.
    assert_eq!(paste(&with_refused(3, 3), false), "");
    assert_eq!(paste(&with_refused(0, 0), false), "");
}

#[test]
fn the_summary_counts_a_refused_suggestion_of_init() {
    const RULES: &str = "- Never pass `--skip-cache`.\n- Keep functions short.\n";
    const CLAUDE: &str = "[[person]]\ntext = \"Keep functions short.\"\n";
    let saved = "[[judgment]]\ntext = \"Never pass `--skip-cache`.\"\n\n\
                 [[judgment]]\ntext = \"Keep functions short.\"\n";
    let folder = Folder::new("refused-own", saved, Some(CLAUDE));
    let out = folder.init(&[RULES], &[], Mode::Ask, "n\n");
    assert!(
        out.contains(
            "\n  1  rule needs a person to judge\n  \
             1  check refused\n\nNext\n"
        ),
        "{out}"
    );
    assert_eq!(folder.proposals(), None);
}
