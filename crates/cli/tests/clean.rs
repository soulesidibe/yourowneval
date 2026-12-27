//! A text from a log, a rule file or `rules.toml` can hold characters that
//! drive the terminal. No output prints them, the JSON keeps the exact
//! text, and `rules.toml` keeps the exact rule text.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use serde_json::json;

/// Escape, bell, delete, a C1 control, and two characters that change the
/// direction of the text.
const BAD: &str = "\u{1b}]0;x\u{7}\u{7f}\u{9b}2J\u{202e}\u{2066}";

fn bad(c: char) -> bool {
    (c.is_control() && c != '\n') || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn rule_text() -> String {
    format!("Never use npx ({BAD}).")
}

fn judgment_text() -> String {
    format!("Keep {BAD}functions short and clear.")
}

fn model() -> String {
    format!("claude-opus-5-5{BAD}")
}

fn reply_rule() -> String {
    format!("Never write \"{BAD}\" in replies.")
}

fn claude_md() -> String {
    format!(
        "# Rules\n\n- {}\n- {}\n- {}\n",
        rule_text(),
        reply_rule(),
        judgment_text()
    )
}

fn record(uuid: &str, minute: u32, body: serde_json::Value) -> String {
    let mut value = json!({
        "uuid": uuid,
        "timestamp": format!("2026-12-01T09:{minute:02}:00.000Z"),
        "sessionId": "s1",
        "cwd": "/work/app",
    });
    for (key, field) in body.as_object().unwrap() {
        value[key] = field.clone();
    }
    value.to_string() + "\n"
}

fn log() -> String {
    let mut out = record(
        "r1",
        0,
        json!({"type": "attachment", "attachment": {"type": "instructions", "files": [
            {"path": "/work/app/CLAUDE.md", "type": "Project", "content": claude_md()}
        ]}}),
    );
    for n in 0..3 {
        out += &record(
            &format!("a{n}"),
            n + 1,
            json!({"type": "assistant", "version": "2.1.330", "message": {"model": model(),
                "content": [{"type": "tool_use", "id": format!("t{n}"), "name": "Bash",
                    "input": {"command": format!("npx tool{n}")}}]}}),
        );
    }
    out += &record(
        "a9",
        9,
        json!({"type": "assistant", "version": "2.1.330", "message": {"model": model(),
            "content": [{"type": "text", "text": format!("Done {BAD} here.")}]}}),
    );
    out
}

struct Home {
    path: PathBuf,
}

impl Home {
    fn new(name: &str) -> Home {
        let path =
            std::env::temp_dir().join(format!("yourowneval-clean-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        let project = path.join("claude/projects/-work-app");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("s1.jsonl"), log()).unwrap();
        fs::write(path.join("claude/CLAUDE.md"), claude_md()).unwrap();
        Home { path }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_yourowneval"))
            .args(args)
            .env("HOME", &self.path)
            .env("USERPROFILE", &self.path)
            .env("YOUROWNEVAL_HOME", self.path.join("eval"))
            .env("CLAUDE_CONFIG_DIR", self.path.join("claude"))
            .current_dir(&self.path)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    /// The standard output and the standard error, with no bad character.
    fn clean_run(&self, args: &[&str]) -> String {
        let output = self.run(args);
        let text = format!(
            "{}{}",
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap()
        );
        assert!(!text.chars().any(bad), "args {args:?} print {text:?}");
        text
    }

    fn rules(&self) -> String {
        fs::read_to_string(self.path.join("eval/rules.toml")).unwrap()
    }

    /// Runs `init --yes`, then adds a rule with a label written by hand.
    fn save_rules(&self) {
        let output = self.run(&["init", "--yes"]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let rules = self.rules()
            + &format!(
                "\n[[rule]]\nid = \"no-tabs\"\nlabel = {}\ntype = \"reply_text\"\nforbidden = [\"\\t\"]\n",
                // TOML has no raw DEL in a string.
                json!(hand_label()).to_string().replace('\u{7f}', "\\u007F")
            );
        fs::write(self.path.join("eval/rules.toml"), rules).unwrap();
    }

    /// The ids of `rules.toml`.
    fn ids(&self) -> Vec<String> {
        self.rules()
            .lines()
            .filter_map(|line| line.strip_prefix("id = \""))
            .map(|id| id.trim_end_matches('"').to_string())
            .collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn hand_label() -> String {
    format!("No {BAD}tabs")
}

#[test]
fn no_output_prints_a_character_that_drives_the_terminal() {
    let home = Home::new("outputs");
    let text = home.clean_run(&["init"]);
    assert!(text.contains("Rule: Never use npx (?]0;x"), "{text}");
    assert!(text.contains("Label: Never write \"?]0;x"), "{text}");
    assert!(text.contains("\n  Keep ?]0;x"), "{text}");
    assert!(!home.path.join("eval/rules.toml").exists());

    let text = home.clean_run(&["init", "--yes"]);
    assert!(text.contains(" checked\n"), "{text}");
    home.save_rules();

    let days = ["--days", "36500"];
    let mut commands: Vec<Vec<String>> = [
        &[][..],
        &["report", "--all"],
        &["report", "--markdown"],
        &["report", "--markdown", "--with-rule-text"],
        &["rules"],
        &["rules", "--all"],
        &["rules", "--full"],
    ]
    .iter()
    .map(|args| args.iter().map(|a| a.to_string()).collect())
    .collect();
    let ids = home.ids();
    // The numbers after the ids are the rules that are not checked.
    for number in 1..=ids.len() + 1 {
        commands.push(vec!["show".to_string(), number.to_string()]);
    }
    for id in ids {
        commands.push(vec!["show".to_string(), id]);
    }
    for args in commands {
        let args: Vec<&str> = args.iter().map(String::as_str).chain(days).collect();
        let text = home.clean_run(&args);
        assert!(text.contains("?]0;x"), "{args:?}: {text}");
    }
    let card = home.path.join("card.png");
    let text = home.clean_run(&[&["report", "--card", card.to_str().unwrap()][..], &days].concat());
    assert!(text.contains("The picture holds these words"), "{text}");
    assert!(text.contains("claude-opus-5-5?]0;x"), "{text}");

    // An error message that holds a text of rules.toml.
    fs::write(
        home.path.join("eval/rules.toml"),
        format!("[[rule]]\nid = \"a\"\nlabel = \"A\"\n{BAD} = 1\n"),
    )
    .unwrap();
    for args in [&["rules"][..], &["report"], &["init", "--yes"]] {
        let text = home.clean_run(args);
        assert!(text.contains("rules.toml"), "{args:?}: {text}");
    }
}

#[test]
fn the_json_keeps_the_exact_texts_and_holds_no_bad_character() {
    let home = Home::new("json");
    home.save_rules();
    let output = home.run(&["report", "--json", "--with-rule-text", "--days", "36500"]);
    let raw = String::from_utf8(output.stdout).unwrap();
    assert!(!raw.chars().any(bad), "{raw:?}");
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let rules = value["rules"].as_array().unwrap();
    let npx = rules
        .iter()
        .find(|rule| rule["type"] == "forbidden_command")
        .unwrap();
    // The rule was saved with its exact text, so it was loaded in the
    // session and counts there.
    assert_eq!(npx["text"], rule_text(), "{raw}");
    assert_eq!(npx["from_rule_file"], true);
    assert_eq!(npx["counts"][0]["model"], model(), "{raw}");
    assert_eq!(npx["counts"][0]["checks"], 3, "{raw}");
    assert_eq!(npx["counts"][0]["breaks"], 3, "{raw}");
    let reply = rules
        .iter()
        .find(|rule| rule["type"] == "reply_text" && rule["id"] != "no-tabs")
        .unwrap();
    assert_eq!(reply["text"], reply_rule(), "{raw}");
    assert_eq!(reply["counts"][0]["breaks"], 1, "{raw}");
    let tabs = rules.iter().find(|rule| rule["id"] == "no-tabs").unwrap();
    assert_eq!(tabs["label"], hand_label());
}

#[test]
fn init_saves_the_exact_rule_text_and_a_clean_label() {
    let home = Home::new("saved");
    let output = home.run(&["init", "--yes"]);
    assert_eq!(output.status.code(), Some(0));
    let rules = home.rules();
    // The texts are written with escapes, so the file holds no bad
    // character.
    assert!(!rules.chars().any(bad), "{rules:?}");
    let escaped = "\\u001B]0;x\\u0007\\u007F\\u009B2J\\u202E\\u2066";
    for line in [
        format!("text = \"Never use npx ({escaped}).\""),
        format!("text = \"Never write \\\"{escaped}\\\" in replies.\""),
        format!("text = \"Keep {escaped}functions short and clear.\""),
        "label = \"Never write \\\"?]0;x???2J??\\\" in replies\"".to_string(),
    ] {
        assert!(rules.lines().any(|l| l == line), "{line}\n{rules}");
    }

    // A second init finds the saved rules and suggests nothing.
    let output = home.run(&["init", "--yes"]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("No new rule to suggest"), "{text}");
}
