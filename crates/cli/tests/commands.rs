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
    assert_not_available(&home, &["--logs", "/work/logs", "report"]);
    assert_not_available(&home, &["report", "--logs", "/work/logs"]);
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

/// A time in the format of the logs, `hours` before now, so that the record
/// is always inside the period that `init` reads.
fn hours_ago(hours: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let secs = now - hours * 3600;
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil date from days since 1970-01-01, after Howard Hinnant.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

/// A session of the project `/work/app` that loaded `rules` and ran
/// `command`.
fn session(rules: &str, command: &str) -> String {
    let json = |text: &str| {
        let mut out = String::from("\"");
        for c in text.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                c => out.push(c),
            }
        }
        out + "\""
    };
    let (loaded, called) = (hours_ago(2), hours_ago(1));
    let (rules, command) = (json(rules), json(command));
    format!(
        "{{\"type\":\"attachment\",\"uuid\":\"r1\",\"timestamp\":\"{loaded}\",\"sessionId\":\"s1\",\
         \"attachment\":{{\"type\":\"instructions\",\"files\":[{{\"path\":\"/work/app/CLAUDE.md\",\
         \"type\":\"Project\",\"content\":{rules}}}]}}}}\n\
         {{\"type\":\"assistant\",\"uuid\":\"a1\",\"timestamp\":\"{called}\",\"sessionId\":\"s1\",\
         \"version\":\"2.1.330\",\"message\":{{\"model\":\"claude-opus-5-5\",\"content\":[{{\
         \"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"Bash\",\"input\":{{\"command\":{command}}}}}]}}}}\n"
    )
}

const USER_RULES: &str = "# My rules\n\n- Never use npx, use pnpm.\n- Never use global state.\n";
const PROJECT_RULES: &str =
    "- Never use npx, use pnpm.\n- Do not edit files in `dist/`.\n\n```sh\nnpx never-a-rule\n```\n";

fn home_with_rule_files(name: &str) -> FakeHome {
    let home = FakeHome::new(name);
    fs::create_dir_all(home.path.join("claude/projects/-work-app")).unwrap();
    fs::write(home.path.join("claude/CLAUDE.md"), USER_RULES).unwrap();
    fs::write(
        home.path.join("claude/projects/-work-app/s1.jsonl"),
        session(PROJECT_RULES, "npx create-thing"),
    )
    .unwrap();
    home
}

/// No output may show the path of a project or of the home folder.
fn assert_no_path(home: &FakeHome, output: &Output) {
    let text = format!("{}{}", stdout(output), stderr(output));
    for path in ["/work/", "work-app", &home.path.to_string_lossy()] {
        assert!(!text.contains(path), "the output shows {path}: {text}");
    }
}

#[test]
fn init_without_a_terminal_prints_the_suggestions_and_changes_nothing() {
    let home = home_with_rule_files("init-print");
    let before = snapshot(&home.path);
    let output = home.run(&["init"]);
    assert_eq!(stderr(&output), "");
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(text.starts_with("Read 2 rule files.\n"), "{text}");
    // The rule is in both files and is suggested once.
    assert!(
        text.contains(
            "\nSuggestion 1 of 2\nRule: Never use npx, use pnpm.\nType: forbidden_command\n\
             Looks for: Bash commands that run npx\nBreaks in the last 30 days: 1 in 1 check\n\
             Label: Never use npx\n"
        ),
        "{text}"
    );
    assert!(text.contains("\nSuggestion 2 of 2\n"), "{text}");
    assert!(text.contains("- Never use global state.\n"), "{text}");
    assert!(!text.contains("never-a-rule"), "{text}");
    assert!(
        text.ends_with("or add --yes to accept all suggestions.\n"),
        "{text}"
    );
    assert_no_path(&home, &output);
    assert_eq!(snapshot(&home.path), before, "init changed a file");
}

#[test]
fn init_yes_saves_everything_and_a_second_run_asks_only_about_new_rules() {
    let home = home_with_rule_files("init-yes");
    let output = home.run(&["init", "--yes"]);
    assert_eq!(stderr(&output), "");
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).ends_with(
            "Saved in rules.toml: 2 rules to check, 1 rule that needs human judgment.\n"
        ),
        "{}",
        stdout(&output)
    );
    assert_no_path(&home, &output);
    assert_eq!(
        fs::read_to_string(home.path.join("claude/CLAUDE.md")).unwrap(),
        USER_RULES,
        "init changed a rule file"
    );

    let output = home.run(&["rules"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "Rules to check (2):\n\
         \x20 never-use-npx  Never use npx  (forbidden_command)\n\
         \x20 do-not-edit-files-in-dist  Do not edit files in `dist/`  (protected_files)\n\
         \nRules that need human judgment (1):\n\
         \x20 Never use global state.\n"
    );

    let saved = fs::read_to_string(home.path.join("eval/rules.toml")).unwrap();
    let output = home.run(&["init", "--yes"]);
    assert!(
        stdout(&output)
            .contains("No new rule to suggest. The rules that you confirmed are kept.\n"),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        fs::read_to_string(home.path.join("eval/rules.toml")).unwrap(),
        saved
    );

    let more = format!("{USER_RULES}- Never run `terraform apply`.\n");
    fs::write(home.path.join("claude/CLAUDE.md"), more).unwrap();
    let output = home.run(&["init"]);
    let text = stdout(&output);
    assert!(
        text.contains("Suggestion 1 of 1\nRule: Never run `terraform apply`.\n"),
        "{text}"
    );
    assert!(!text.contains("global state"), "{text}");
}

#[test]
fn init_with_only_judgment_rules_offers_the_common_checks() {
    let home = FakeHome::new("init-judgment");
    fs::create_dir_all(home.path.join("claude")).unwrap();
    fs::write(
        home.path.join("claude/CLAUDE.md"),
        "Never use global state.\n\n- Keep functions short.\n",
    )
    .unwrap();
    let output = home.run(&["init"]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(
        text.starts_with(
            "Read 1 rule file.\nNo rule in your rule files can be checked by a script.\n\
             Here are common checks that you can turn on.\n"
        ),
        "{text}"
    );
    assert!(text.contains("Suggestion 3 of 3\n"), "{text}");
    assert!(
        text.contains("Label: No git commit --no-verify\n"),
        "{text}"
    );
    assert!(text.contains("- Keep functions short.\n"), "{text}");

    let output = home.run(&["init", "--yes"]);
    assert_eq!(output.status.code(), Some(0));
    let saved = fs::read_to_string(home.path.join("eval/rules.toml")).unwrap();
    assert!(saved.contains("id = \"no-em-dash\"\n"), "{saved}");
    // A common check is not from a rule file, so it has no text.
    assert_eq!(saved.matches("\ntext = ").count(), 2, "{saved}");
}

#[test]
fn init_with_no_rule_file_says_so_and_creates_nothing() {
    let home = FakeHome::new("init-none");
    let output = home.run(&["init"]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(
        text.starts_with("No rule file was found.\nHere are common checks that you can turn on.\n"),
        "{text}"
    );
    assert!(
        text.contains("Rule: A common check, not from a rule file\n"),
        "{text}"
    );
    home.assert_empty();
}

#[test]
fn rules_without_a_rules_file_tells_to_run_init() {
    let home = FakeHome::new("rules-missing");
    let output = home.run(&["rules"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "Cannot find rules.toml in the folder of yourowneval.\nRun yourowneval init first.\n"
    );
    home.assert_empty();
}
