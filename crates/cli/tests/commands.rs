use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// An empty folder that stands for the home folder of the user. Every
/// variable that points to a place where the tool could write is set inside
/// it, so a test can see that nothing was created.
struct FakeHome {
    path: PathBuf,
}

impl FakeHome {
    fn new(name: &str) -> FakeHome {
        let path =
            std::env::temp_dir().join(format!("yourowneval-test-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        FakeHome { path }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_yourowneval"))
            .args(args)
            .env("HOME", &self.path)
            .env("USERPROFILE", &self.path)
            .env("YOUROWNEVAL_HOME", self.path.join("eval"))
            .env("CLAUDE_CONFIG_DIR", self.path.join("claude"))
            .current_dir(&self.path)
            .output()
            .unwrap()
    }

    fn assert_empty(&self) {
        let entries: Vec<_> = fs::read_dir(&self.path).unwrap().collect();
        assert!(entries.is_empty(), "files were created: {entries:?}");
    }
}

impl Drop for FakeHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_not_available(home: &FakeHome, args: &[&str]) {
    let output = home.run(args);
    assert_eq!(output.status.code(), Some(1), "args: {args:?}");
    assert_eq!(stderr(&output), "not available yet\n", "args: {args:?}");
    assert_eq!(stdout(&output), "", "args: {args:?}");
    home.assert_empty();
}

#[test]
fn version_prints_the_version_and_creates_nothing() {
    let home = FakeHome::new("version");
    let output = home.run(&["--version"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        format!("yourowneval {}\n", env!("CARGO_PKG_VERSION"))
    );
    home.assert_empty();
}

#[test]
fn help_lists_the_commands_and_creates_nothing() {
    let home = FakeHome::new("help");
    let output = home.run(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    for word in ["report", "init", "rules", "show", "--logs", "--version"] {
        assert!(text.contains(word), "help does not list {word}: {text}");
    }
    home.assert_empty();
}

#[test]
fn help_of_a_command_creates_nothing() {
    let home = FakeHome::new("help-show");
    let output = home.run(&["show", "--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("<RULE_ID>"));
    home.assert_empty();
}

#[test]
fn commands_not_built_yet_fail_and_create_nothing() {
    let home = FakeHome::new("not-available");
    assert_not_available(&home, &[]);
    assert_not_available(&home, &["report"]);
    assert_not_available(&home, &["init"]);
    assert_not_available(&home, &["rules"]);
}

/// Every file under `path`, with its content.
fn snapshot(path: &std::path::Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(snapshot(&path));
        } else {
            found.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
    found.sort();
    found
}

const RULES: &str = r#"[[rule]]
id = "no-npx"
label = "Never use npx"
text = "never use npx, use pnpm"
type = "forbidden_command"
commands = ["npx", "git commit --no-verify"]

[[rule]]
id = "no-em-dash"
label = "No dashes"
type = "reply_text"
forbidden = ["\u2014"]
"#;

const LOG: &str = concat!(
    r#"{"type":"attachment","uuid":"r1","timestamp":"2026-12-01T09:00:00.000Z","sessionId":"s1","attachment":{"type":"instructions","files":[{"path":"/work/app/CLAUDE.md","type":"Project","content":"- Never use npx, use pnpm\n"}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-01T09:01:00.000Z","sessionId":"s1","version":"2.1.330","effort":"high","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"git commit -m \"x\" --no-verify"}}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-01T09:02:00.000Z","sessionId":"s1","version":"2.1.330","effort":"high","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"git commit -m \"x\""}}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"a3","timestamp":"2026-12-01T09:03:00.000Z","sessionId":"s1","version":"2.1.330","effort":"high","message":{"model":"claude-opus-5-5","content":[{"type":"text","text":"All good."}]}}"#,
    "\n",
);

fn home_with(name: &str, rules: &str) -> FakeHome {
    let home = FakeHome::new(name);
    fs::create_dir_all(home.path.join("eval")).unwrap();
    fs::write(home.path.join("eval/rules.toml"), rules).unwrap();
    let project = home.path.join("claude/projects/-work-app");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("s1.jsonl"), LOG).unwrap();
    home
}

#[test]
fn show_lists_the_counts_and_the_breaks_of_a_rule() {
    let home = home_with("show", RULES);
    let before = snapshot(&home.path);
    let output = home.run(&["show", "no-npx"]);
    assert_eq!(stderr(&output), "");
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(text.starts_with("Never use npx (no-npx)\n"), "{text}");
    assert!(
        text.contains(
            "2026-W49  claude-opus-5-5          main            2       1          1          1"
        ),
        "{text}"
    );
    assert!(text.contains("Checks: 2. Breaks: 1."), "{text}");
    assert!(text.contains("Claude Code versions: 2.1.330."), "{text}");
    assert!(text.contains("Effort levels: high."), "{text}");
    assert!(
        text.ends_with(
            "Breaks:\n2026-12-01 09:01:00 UTC  claude-opus-5-5  s1  main  git commit -m x --no-verify\n"
        ),
        "{text}"
    );
    assert_eq!(snapshot(&home.path), before, "show changed a file");
}

#[test]
fn show_tells_when_a_rule_is_not_from_a_rule_file() {
    let home = home_with("show-no-text", RULES);
    let output = home.run(&["show", "no-em-dash"]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(
        text.contains("This rule is not from a rule file, so it counts in every session."),
        "{text}"
    );
    assert!(text.contains("Checks: 1. Breaks: 0."), "{text}");
    assert!(!text.contains("\nBreaks:\n"), "{text}");
}

#[test]
fn show_stops_on_a_wrong_rules_file() {
    let home = home_with(
        "show-wrong",
        "[[rule]]\nid = \"no-npx\"\nlabel = \"Never use npx\"\ntype = \"forbidden\"\n",
    );
    let output = home.run(&["show", "no-npx"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        stderr(&output),
        "Cannot use rules.toml. Line 4: The type forbidden is not known. \
         Use forbidden_command, protected_files, commit_message or reply_text.\n"
    );
}

#[test]
fn show_stops_on_an_unknown_rule_or_a_missing_file() {
    let home = home_with("show-unknown", RULES);
    let output = home.run(&["show", "no-tabs"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "No rule has the id no-tabs in rules.toml.\n"
    );

    let home = FakeHome::new("show-missing");
    let output = home.run(&["show", "no-npx"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "Cannot find rules.toml in the folder of yourowneval.\n"
    );
    home.assert_empty();
}

#[test]
fn logs_option_is_accepted_before_and_after_the_command() {
    let home = FakeHome::new("logs");
    assert_not_available(&home, &["--logs", "/work/logs"]);
    assert_not_available(&home, &["--logs", "/work/logs", "rules"]);
    assert_not_available(&home, &["rules", "--logs", "/work/logs"]);
}

#[test]
fn wrong_arguments_exit_with_code_2() {
    let home = FakeHome::new("wrong");
    for args in [
        &["nope"][..],
        &["show"][..],
        &["--logs"][..],
        &["report", "extra"][..],
        &["--unknown"][..],
    ] {
        let output = home.run(args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert_eq!(stdout(&output), "", "args: {args:?}");
    }
    home.assert_empty();
}
