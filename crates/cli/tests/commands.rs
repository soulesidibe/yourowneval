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

const NO_LOG: &str =
    "No Claude Code log was found.\nIf your logs are in another folder, use --logs <folder>.\n";

fn assert_no_log(home: &FakeHome, args: &[&str]) {
    let output = home.run(args);
    assert_eq!(stderr(&output), "", "args: {args:?}");
    assert_eq!(output.status.code(), Some(0), "args: {args:?}");
    assert_eq!(stdout(&output), NO_LOG, "args: {args:?}");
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
    assert!(stdout(&output).contains("<RULE>"));
    home.assert_empty();
}

/// Every command is built now: none of them says that it is not available,
/// and none creates a file in an empty home folder.
#[test]
fn commands_not_built_yet_fail_and_create_nothing() {
    let home = FakeHome::new("not-available");
    for args in [
        &[][..],
        &["report"][..],
        &["rules"][..],
        &["show", "no-npx"][..],
        &["init"][..],
    ] {
        let output = home.run(args);
        let text = format!("{}{}", stdout(&output), stderr(&output));
        assert!(
            !text.contains("not available yet"),
            "args: {args:?}: {text}"
        );
        assert!(!text.is_empty(), "args: {args:?}");
        home.assert_empty();
    }
}

#[test]
fn report_without_logs_tells_the_logs_option_and_creates_nothing() {
    let home = FakeHome::new("no-logs");
    assert_no_log(&home, &[]);
    assert_no_log(&home, &["report"]);
    // A log folder with no session file is the same.
    fs::create_dir_all(home.path.join("claude/projects/-work-app")).unwrap();
    let output = home.run(&[]);
    assert_eq!(stdout(&output), NO_LOG);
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

/// Two rules from two rule files that check the same thing, a common check
/// and a rule that was followed.
const RULES: &str = r#"[[rule]]
id = "no-npx"
label = "Never use npx"
text = "never use npx, use pnpm"
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "no-em-dash"
label = "No em dashes in replies"
type = "reply_text"
forbidden = ["\u2014"]

[[rule]]
id = "no-dist"
label = "Do not edit dist"
text = "Do not edit files in dist"
type = "protected_files"
files = ["dist/**"]

[[rule]]
id = "never-npx"
label = "Do not run npx"
text = "Do not run npx"
type = "forbidden_command"
commands = ["npx"]

[[judgment]]
text = "Keep functions short."
"#;

/// The main agent of session s1. Its rule file holds the texts of both npx
/// rules, so the call a1 is under both.
const LOG: &str = concat!(
    r#"{"type":"attachment","uuid":"r1","timestamp":"2026-12-01T09:00:00.000Z","sessionId":"s1","attachment":{"type":"instructions","files":[{"path":"/work/app/CLAUDE.md","type":"Project","content":"- Never use npx, use pnpm\n- Do not run npx\n- Do not edit files in dist\n"}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-01T09:01:00.000Z","sessionId":"s1","version":"2.1.330","effort":"high","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cd /work/app && npx vitest run"}}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-01T09:02:00.000Z","sessionId":"s1","version":"2.1.330","effort":"high","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"pnpm test"}}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"a3","timestamp":"2026-12-01T09:03:00.000Z","sessionId":"s1","version":"2.1.330","effort":"high","message":{"model":"claude-opus-5-5","content":[{"type":"text","text":"Done \u2014 all tests pass."}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"a4","timestamp":"2026-12-01T09:04:00.000Z","sessionId":"s1","version":"2.1.330","effort":"high","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t4","name":"Edit","input":{"file_path":"/work/app/src/main.rs","old_string":"a","new_string":"b"}}]}}"#,
    "\n",
);

/// A subagent of session s1, with another model.
const SUBAGENT_LOG: &str = concat!(
    r#"{"type":"attachment","uuid":"r2","timestamp":"2026-12-01T09:05:00.000Z","sessionId":"s1","attachment":{"type":"instructions","files":[{"path":"/work/app/CLAUDE.md","type":"Project","content":"- Never use npx, use pnpm\n- Do not run npx\n- Do not edit files in dist\n"}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"b1","timestamp":"2026-12-01T09:06:00.000Z","sessionId":"s1","version":"2.1.330","effort":"high","message":{"model":"claude-sonnet-5-6","content":[{"type":"tool_use","id":"t5","name":"Bash","input":{"command":"npx jest"}}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"b2","timestamp":"2026-12-01T09:07:00.000Z","sessionId":"s1","version":"2.1.330","effort":"high","message":{"model":"claude-sonnet-5-6","content":[{"type":"text","text":"Found it."}]}}"#,
    "\n",
);

/// The logs are from 2026-12-01, so the tests read every day up to now and
/// do not depend on the date.
const ALL: [&str; 2] = ["--days", "36500"];

fn home_with(name: &str, rules: &str) -> FakeHome {
    let home = FakeHome::new(name);
    fs::create_dir_all(home.path.join("eval")).unwrap();
    fs::write(home.path.join("eval/rules.toml"), rules).unwrap();
    let project = home.path.join("claude/projects/-work-app");
    fs::create_dir_all(project.join("s1/subagents")).unwrap();
    fs::write(project.join("s1.jsonl"), LOG).unwrap();
    fs::write(project.join("s1/subagents/agent-a1.jsonl"), SUBAGENT_LOG).unwrap();
    home
}

fn run_ok(home: &FakeHome, args: &[&str]) -> String {
    let output = home.run(args);
    assert_eq!(stderr(&output), "", "args: {args:?}");
    assert_eq!(output.status.code(), Some(0), "args: {args:?}");
    stdout(&output)
}

#[test]
fn full_report() {
    let home = home_with("report", RULES);
    // The report saves its totals in the folder of the tool, and changes
    // nothing else.
    let before = snapshot(&home.path.join("claude"));
    let output = home.run(&ALL);
    assert_eq!(
        stdout(&output),
        "\
Last 36,500 days, 1 session

BROKEN                                           main agent     subagents
  1  Never use npx                               1 of 2         1 of 1
       Same check as rule 4
       claude-opus-5-5                           1 of 2         no check
       claude-sonnet-5-6                         no check       1 of 1
       A Claude Code hook can block this.
  2  No em dashes in replies (common check)      1 of 1         0 of 1
       claude-opus-5-5                           1 of 1         no check
       claude-sonnet-5-6                         no check       0 of 1

NOT ENOUGH DATA
  3  Do not edit dist                            0 of 1         no check

1 of 2 means 1 break in 2 checks.
A common check is not in your rule files. Claude was never told it.

Next
  See each break of a rule        yourowneval show 1
  Make a picture to share         yourowneval report --card my-rules.png
  See the 1 unchecked rule        yourowneval rules
"
    );
    assert_no_path(&home, &output);
    for row in stdout(&output).lines() {
        assert!(row.chars().count() <= 80, "{row}");
    }
    // No color without a terminal.
    assert!(!stdout(&output).contains('\x1b'));
    assert_eq!(
        run_ok(&home, &["report", "--days", "36500"]),
        stdout(&output)
    );
    assert_eq!(
        snapshot(&home.path.join("claude")),
        before,
        "the report changed a file"
    );
}

#[test]
fn report_as_markdown() {
    let home = home_with("markdown", RULES);
    let before = snapshot(&home.path.join("claude"));
    let output = home.run(&["report", "--markdown", "--days", "36500"]);
    assert_eq!(stderr(&output), "");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        format!(
            "\
Last 36,500 days, 1 session

| Result | Rule | Model | Main agent | Subagents |
| --- | --- | --- | --- | --- |
| Broken | Never use npx | All models | **1 of 2** | **1 of 1** |
| | | claude-opus-5-5 | **1 of 2** | no check |
| | | claude-sonnet-5-6 | no check | **1 of 1** |
| Broken | No em dashes in replies (common check) | All models | **1 of 1** | 0 of 1 |
| | | claude-opus-5-5 | **1 of 1** | no check |
| | | claude-sonnet-5-6 | no check | 0 of 1 |
| Not enough data | Do not edit dist | All models | 0 of 1 | no check |

2 of 50 means 2 breaks in 50 checks.
A common check is not in your rule files. Claude was never told it.
1 rule is not checked, because a script cannot check it.

Made with yourowneval {}.
",
            env!("CARGO_PKG_VERSION")
        )
    );
    assert_no_path(&home, &output);

    let with = run_ok(
        &home,
        &[
            "report",
            "--markdown",
            "--with-rule-text",
            "--days",
            "36500",
        ],
    );
    assert!(
        with.contains(
            "| Broken | Never use npx | never use npx, use pnpm / Do not run npx | All models |"
        ),
        "{with}"
    );
    assert_eq!(
        snapshot(&home.path.join("claude")),
        before,
        "the report changed a file"
    );
}

#[test]
fn report_as_json() {
    let home = home_with("json", RULES);
    let before = snapshot(&home.path.join("claude"));
    let output = home.run(&["report", "--json", "--days", "36500"]);
    assert_eq!(stderr(&output), "");
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert_eq!(text.lines().count(), 1, "{text}");
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["schema"], 1);
    assert_eq!(value["tool_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(value["window_days"], 36_500);
    assert_eq!(value["sessions"], 1);
    assert_eq!(value["judgment_rules"], 1);
    let at = value["generated_at"].as_str().unwrap();
    assert!(at.len() == 20 && at.ends_with('Z'), "{at}");
    assert_eq!(
        value["skipped"],
        serde_json::json!({"damaged_lines": 0, "unknown_format": 0,
            "message_not_readable": 0, "unreadable_files": 0, "unopened_links": 0})
    );
    // Each rule of rules.toml, also the two that check the same thing.
    let ids: Vec<&str> = value["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rule| rule["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["no-npx", "no-em-dash", "no-dist", "never-npx"]);
    assert_eq!(
        value["rules"][0],
        serde_json::json!({"id": "no-npx", "label": "Never use npx",
            "type": "forbidden_command", "from_rule_file": true, "counts": [
            {"model": "claude-opus-5-5", "agent": "main", "checks": 2, "breaks": 1,
                "sessions": 1, "broken_sessions": 1},
            {"model": "claude-sonnet-5-6", "agent": "subagent", "checks": 1, "breaks": 1,
                "sessions": 1, "broken_sessions": 1}]})
    );
    assert_eq!(value["rules"][1]["from_rule_file"], false);
    assert!(!text.contains("use pnpm"), "{text}");
    assert_no_path(&home, &output);

    let with = run_ok(
        &home,
        &["report", "--json", "--with-rule-text", "--days", "36500"],
    );
    let value: serde_json::Value = serde_json::from_str(&with).unwrap();
    assert_eq!(value["rules"][0]["text"], "never use npx, use pnpm");
    assert_eq!(
        snapshot(&home.path.join("claude")),
        before,
        "the report changed a file"
    );
}

/// In the Markdown and the JSON, no report is an error: the standard output
/// stays empty and the exit code is not 0.
#[test]
fn json_and_markdown_errors_go_to_the_standard_error() {
    let no_rules = home_with("json-no-rules", RULES);
    fs::remove_dir_all(no_rules.path.join("eval")).unwrap();
    let wrong = home_with(
        "json-wrong",
        "[[rule]]\nid = \"no-npx\"\nlabel = \"Never use npx\"\ntype = \"forbidden\"\n",
    );
    let no_logs = FakeHome::new("json-no-logs");
    let file = home_with("json-file", RULES);
    let not_a_folder = file.path.join("eval/rules.toml");
    let cases = [
        (&no_logs, vec![], NO_LOG.trim_end()),
        (
            &no_rules,
            vec![],
            "Cannot find rules.toml in the folder of yourowneval.\nRun yourowneval init first.",
        ),
        (
            &wrong,
            vec![],
            "Cannot use rules.toml. Line 4: The type forbidden is not known. \
             Use forbidden_command, protected_files, commit_message, reply_text, code_text, agent_files or root_folder.",
        ),
        (
            &file,
            vec!["--logs", not_a_folder.to_str().unwrap()],
            "The log folder is not a folder.",
        ),
    ];
    for (home, extra, message) in cases {
        for format in ["--json", "--markdown"] {
            let mut args = vec!["report", format, "--days", "36500"];
            args.extend(&extra);
            let output = home.run(&args);
            assert_eq!(stdout(&output), "", "args: {args:?}");
            assert_eq!(stderr(&output), format!("{message}\n"), "args: {args:?}");
            assert_eq!(output.status.code(), Some(1), "args: {args:?}");
        }
    }
}

#[test]
fn report_with_logs_and_no_rules_file_tells_to_run_init() {
    let home = home_with("report-no-init", RULES);
    fs::remove_dir_all(home.path.join("eval")).unwrap();
    let before = snapshot(&home.path);
    let output = home.run(&ALL);
    assert_eq!(
        stdout(&output),
        "Found 1 session in the last 36,500 days.\n\
         Run yourowneval init to choose the rules to check.\n"
    );
    assert_no_path(&home, &output);
    assert_eq!(snapshot(&home.path), before, "the report changed a file");
}

#[test]
fn report_with_no_rule_to_check_shows_the_common_checks() {
    let home = home_with(
        "report-judgment",
        "[[judgment]]\ntext = \"Keep functions short.\"\n",
    );
    assert_eq!(
        run_ok(&home, &ALL),
        "\
Last 36,500 days, 1 session

No rule in rules.toml is checked yet.
yourowneval init can turn on three common checks:
  No em dashes in replies
  No co-author line in commits
  No git commit --no-verify
Run yourowneval init to turn them on.
"
    );
}

#[test]
fn report_with_no_break_counts_the_checks_that_were_followed() {
    let rules = RULES.split("[[rule]]\nid = \"no-em-dash\"").next().unwrap();
    let home = home_with("report-no-break", &rules.replace("npx\"]", "yarn\"]"));
    assert_eq!(
        run_ok(&home, &ALL),
        "\
Last 36,500 days, 1 session

NOT ENOUGH DATA                                  main agent     subagents
  1  Never use npx                               0 of 2         0 of 1
       claude-opus-5-5                           0 of 2         no check
       claude-sonnet-5-6                         no check       0 of 1

2 of 50 means 2 breaks in 50 checks.
No break. All 3 checks were followed.

Next
  Make a picture to share         yourowneval report --card my-rules.png
"
    );
}

#[test]
fn report_with_no_session_in_the_period_tells_to_read_more_days() {
    let home = home_with("report-old", RULES);
    assert_eq!(
        run_ok(&home, &["--days", "1"]),
        "Last 1 day, 0 sessions\n\nUse --days to read a longer period, for example --days 90.\n"
    );
}

#[test]
fn show_lists_the_counts_and_the_breaks_of_a_rule() {
    let rules = RULES.split("[[rule]]\nid = \"never-npx\"").next().unwrap();
    let home = home_with("show-one", rules);
    let before = snapshot(&home.path);
    assert_eq!(
        run_ok(&home, &["show", "no-npx", "--days", "36500"]),
        "\
1  Never use npx
Id: no-npx
Last 36,500 days: 2 breaks in 3 checks. Newest first.

2026-12-01 09:06:00 UTC  claude-sonnet-5-6  subagent
  npx jest

2026-12-01 09:01:00 UTC  claude-opus-5-5  main agent
  cd /work/app && npx vitest run
"
    );
    assert_eq!(snapshot(&home.path), before, "show changed a file");
}

#[test]
fn show_lists_the_breaks_of_both_rules_with_the_same_check_once() {
    let home = home_with("show", RULES);
    let before = snapshot(&home.path);
    let text = run_ok(&home, &["show", "never-npx", "--days", "36500"]);
    assert_eq!(
        text,
        "\
1  Never use npx
Ids: no-npx (1), never-npx (4). These rules check the same thing.
Last 36,500 days: 2 breaks in 3 checks. Newest first.

2026-12-01 09:06:00 UTC  claude-sonnet-5-6  subagent
  npx jest

2026-12-01 09:01:00 UTC  claude-opus-5-5  main agent
  cd /work/app && npx vitest run
"
    );
    assert_eq!(run_ok(&home, &["show", "no-npx", "--days", "36500"]), text);
    let limited = run_ok(
        &home,
        &["show", "no-npx", "--days", "36500", "--limit", "1"],
    );
    assert!(
        limited.ends_with("  npx jest\n\nShowing 1 of 2 breaks. Use --limit 2 to see all.\n"),
        "{limited}"
    );
    assert_eq!(snapshot(&home.path), before, "show changed a file");
}

#[test]
fn show_tells_when_a_rule_is_not_from_a_rule_file() {
    let home = home_with("show-common", RULES);
    assert_eq!(
        run_ok(&home, &["show", "no-em-dash", "--days", "36500"]),
        "\
2  No em dashes in replies
Id: no-em-dash
A common check. It is not in your rule files, so Claude was never told it.
Last 36,500 days: 1 break in 2 checks. Newest first.

2026-12-01 09:03:00 UTC  claude-opus-5-5  main agent
  Done \u{2014} all tests pass.
"
    );
}

#[test]
fn show_tells_when_a_rule_has_no_break() {
    let home = home_with("show-no-break", RULES);
    assert_eq!(
        run_ok(&home, &["show", "no-dist", "--days", "36500"]),
        "3  Do not edit dist\nId: no-dist\nNo break in the last 36,500 days, in 1 check.\n"
    );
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
         Use forbidden_command, protected_files, commit_message, reply_text, code_text, agent_files or root_folder.\n"
    );
}

#[test]
fn a_wrong_code_rule_stops_each_command() {
    let start = "[[rule]]\nid = \"no-any\"\nlabel = \"No any\"\ntype = \"code_text\"\n";
    for (options, message) in [
        (
            "forbidden = ['\\bany\\b']\nfiles = [\"*.ts\"]\nwhere = \"comments\"\n",
            "Line 7: The value of where can be code or all.",
        ),
        (
            "forbidden = ['\\bany\\b']\n",
            "Line 1: A rule of type code_text needs files.",
        ),
        (
            "files = [\"*.ts\"]\nforbidden = ['(any']\n",
            "Line 6: This regular expression is not valid: unclosed group.",
        ),
    ] {
        let home = home_with("wrong-code", &format!("{start}{options}"));
        for args in [&["report"][..], &["show", "no-any"], &["report", "--json"]] {
            let output = home.run(args);
            assert_eq!(output.status.code(), Some(1), "{args:?} {options}");
            assert_eq!(stdout(&output), "");
            assert_eq!(
                stderr(&output),
                format!("Cannot use rules.toml. {message}\n"),
                "{args:?}"
            );
        }
    }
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
    assert_no_log(&home, &["--logs", "/work/logs"]);
    assert_no_log(&home, &["--logs", "/work/logs", "report"]);
    assert_no_log(&home, &["report", "--logs", "/work/logs"]);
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
    // Nothing is saved, so the new rule has no number.
    assert!(
        text.contains("\n1 new rule is not checked yet.\n  Never use global state.\n"),
        "{text}"
    );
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
            "\n  2  rules are checked\n  1  new rule is not checked yet\n\n\
             \x20 3  Never use global state.\n\n\
             Next\n\
             \x20 See your report                 yourowneval\n\
             \x20 Read a rule in full             yourowneval show 3\n\n\
             1 rule is not checked yet. Your Claude can try to write a check for it.\n\
             Paste this in Claude Code. It uses some of your Claude limit, once:\n\n\
             \x20 Run \"yourowneval prompt\" and do what it says.\n"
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
        "CHECKED (2)\n\
         \x20 1  Never use npx                               commands\n\
         \x20 2  Do not edit files in `dist/`                file edits\n\
         \nNOT CHECKED YET (1)\n\
         \x20 3  Never use global state.\n\
         \nNext\n\
         \x20 Read a rule in full             yourowneval show 3\n\
         \x20 Check more rules                yourowneval prompt\n"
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
            "Read 1 rule file.\nNo rule in your rule files can be checked yet.\n\
             Here are common checks that you can turn on.\n"
        ),
        "{text}"
    );
    assert!(text.contains("Suggestion 3 of 3\n"), "{text}");
    assert!(
        text.contains("Label: No git commit --no-verify\n"),
        "{text}"
    );
    assert!(text.contains("\n  Keep functions short.\n"), "{text}");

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

/// The size in the header chunk of a PNG.
fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let read = |at: usize| u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]);
    (read(16), read(20))
}

#[test]
fn report_card_shows_its_words_and_asks_before_it_writes() {
    let home = home_with("card", RULES);
    let file = home.path.join("card.png");
    let card = [
        "report",
        "--card",
        file.to_str().unwrap(),
        "--days",
        "36500",
    ];
    // No answer comes from an empty input, so nothing is written. The rule
    // on dist has 1 check and no break: too few for the picture.
    assert_eq!(
        run_ok(&home, &card),
        "\
The picture holds these words:
  How often did Claude break my rules?
  Never use npx
  2
  in 3 commands
  common check
  No em dashes in replies
  1
  in 2 replies
  A common check is not in my rule files.
  Opus 5.5 and Sonnet 5.6. 36,500 days. One person\u{2019}s logs.
  yourowneval.com
The main agent and the subagents are added together.
Write this picture? Answer y for yes or n for no: 
Nothing was written.
"
    );
    assert!(!file.exists());

    let text = run_ok(&home, &[&card[..], &["--yes"]].concat());
    assert!(
        text.starts_with("The picture holds these words:\n"),
        "{text}"
    );
    assert!(!text.contains("Answer y"), "{text}");
    assert!(text.ends_with("\nThe picture was written.\n"), "{text}");
    assert_eq!(png_size(&fs::read(&file).unwrap()), (1600, 900));
}

#[test]
fn report_card_needs_a_rule_with_a_check() {
    let home = home_with("card-none", RULES);
    let file = home.path.join("card.png");
    let output = home.run(&["report", "--card", file.to_str().unwrap(), "--days", "1"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "No rule was checked in the last 1 day. Use --days to read a longer period.\n"
    );
    assert!(!file.exists());
}

#[test]
fn report_card_cannot_be_used_with_another_format() {
    let home = FakeHome::new("card-args");
    for args in [
        &["report", "--card", "card.png", "--json"][..],
        &["report", "--card", "card.png", "--markdown"][..],
        &["report", "--card", "card.png", "--all"][..],
        &["report", "--card", "card.png", "--with-rule-text"][..],
        &["report", "--yes"][..],
        &["report", "--style", "lines"][..],
        &["report", "--light"][..],
        &["report", "--card", "card.png", "--style", "poster"][..],
    ] {
        let output = home.run(args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
    }
    home.assert_empty();
}

#[test]
fn report_card_takes_a_style_and_a_light_background() {
    let home = home_with("card-style", RULES);
    let file = home.path.join("card.png");
    for style in ["hooks", "lines", "score"] {
        let args = [
            "report",
            "--card",
            file.to_str().unwrap(),
            "--days",
            "36500",
            "--style",
            style,
            "--light",
            "--yes",
        ];
        let text = run_ok(&home, &args);
        assert!(text.ends_with("\nThe picture was written.\n"), "{text}");
        assert_eq!(png_size(&fs::read(&file).unwrap()), (1600, 900));
        fs::remove_file(&file).unwrap();
    }
    let text = run_ok(
        &home,
        &[
            "report",
            "--card",
            file.to_str().unwrap(),
            "--days",
            "36500",
            "--style",
            "score",
            "--yes",
        ],
    );
    assert!(text.contains("\n  Claude wins 3 to 2\n"), "{text}");
}

/// When the program that reads the output closes it, as `head -1` does,
/// each command ends with no message.
#[test]
fn each_command_ends_quietly_when_the_output_is_closed() {
    let home = home_with("closed", RULES);
    for args in [
        &[][..],
        &["report", "--all"],
        &["report", "--json"],
        &["rules"],
        &["show", "no-npx"],
        &["--help"],
    ] {
        let (reader, writer) = std::io::pipe().unwrap();
        // Closed before the program starts, so its first write fails.
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_yourowneval"))
            .args(args)
            .env("HOME", &home.path)
            .env("USERPROFILE", &home.path)
            .env("YOUROWNEVAL_HOME", home.path.join("eval"))
            .env("CLAUDE_CONFIG_DIR", home.path.join("claude"))
            .current_dir(&home.path)
            .stdout(writer)
            .stderr(std::process::Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(stderr(&output), "", "args: {args:?}");
        assert_eq!(output.status.code(), Some(0), "args: {args:?}");
    }
}

const AGENT_RULE: &str = "Go files are written by the `go-expert` agent.";

/// A rules.toml of an older version, which saved the agent rule as one that
/// a script cannot check.
const OLD_RULES: &str = "[[judgment]]\n\
                         text = \"Go files are written by the `go-expert` agent.\"\n\n\
                         [[judgment]]\ntext = \"Keep functions short.\"\n";

/// A session where the main agent loaded the agent rule, then a subagent
/// with another name edited a Go file.
fn home_with_agent_rule(name: &str) -> FakeHome {
    let home = FakeHome::new(name);
    fs::create_dir_all(home.path.join("eval")).unwrap();
    fs::write(home.path.join("eval/rules.toml"), OLD_RULES).unwrap();
    let project = home.path.join("claude/projects/-work-app");
    fs::create_dir_all(project.join("s1/subagents")).unwrap();
    let main = format!(
        "{{\"type\":\"attachment\",\"uuid\":\"r1\",\"timestamp\":\"{}\",\"sessionId\":\"s1\",\
         \"attachment\":{{\"type\":\"instructions\",\"files\":[{{\"path\":\"/work/app/CLAUDE.md\",\
         \"type\":\"Project\",\"content\":\"- {AGENT_RULE}\\n- Keep functions short.\\n\"}}]}}}}\n\
         {{\"type\":\"assistant\",\"uuid\":\"a1\",\"timestamp\":\"{}\",\"sessionId\":\"s1\",\
         \"version\":\"2.1.330\",\"message\":{{\"model\":\"claude-opus-5-5\",\"content\":[{{\
         \"type\":\"text\",\"text\":\"I hand this over.\"}}]}}}}\n",
        hours_ago(3),
        hours_ago(2),
    );
    fs::write(project.join("s1.jsonl"), main).unwrap();
    let subagent = format!(
        "{{\"type\":\"assistant\",\"uuid\":\"b1\",\"timestamp\":\"{}\",\"sessionId\":\"s1\",\
         \"isSidechain\":true,\"version\":\"2.1.330\",\"message\":{{\"model\":\"claude-haiku-5-5\",\
         \"content\":[{{\"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"Edit\",\"input\":{{\
         \"file_path\":\"/work/app/server/api.go\",\"old_string\":\"a\",\"new_string\":\"b\"}}}}]}}}}\n",
        hours_ago(1),
    );
    fs::write(project.join("s1/subagents/agent-a1.jsonl"), subagent).unwrap();
    fs::write(
        project.join("s1/subagents/agent-a1.meta.json"),
        "{\"agentType\":\"general-purpose\",\"description\":\"Write the handler\"}",
    )
    .unwrap();
    home
}

#[test]
fn an_agent_rule_saved_by_an_older_version_is_suggested_and_counted() {
    let home = home_with_agent_rule("agent-files");
    let output = home.run(&["init", "--yes"]);
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    assert!(
        text.contains(
            "\nSuggestion 1 of 1\nRule: Go files are written by the `go-expert` agent.\n\
             Type: agent_files\n\
             Looks for: Edits of Go files by an agent other than go-expert\n\
             Breaks in the last 30 days: 1 in 1 check\n\
             Label: Go files only by go-expert\n"
        ),
        "{text}"
    );
    // The saved judgment texts are not saved again.
    assert!(
        text.ends_with(
            "  1  rule is checked\n  0  new rules are not checked yet\n\n\
             Next\n  See your report                 yourowneval\n\n\
             1 rule is not checked yet. Your Claude can try to write a check for it.\n\
             Paste this in Claude Code. It uses some of your Claude limit, once:\n\n\
             \x20 Run \"yourowneval prompt\" and do what it says.\n"
        ),
        "{text}"
    );
    assert_no_path(&home, &output);
    let saved = fs::read_to_string(home.path.join("eval/rules.toml")).unwrap();
    assert!(saved.starts_with(OLD_RULES), "the old entries were changed");

    // The judgment text that is now a rule is not listed or counted.
    assert_eq!(
        run_ok(&home, &["rules"]),
        "CHECKED (1)\n\
         \x20 1  Go files only by go-expert                  file edits\n\
         \nNOT CHECKED YET (1)\n\
         \x20 2  Keep functions short.\n\
         \nNext\n\
         \x20 Read a rule in full             yourowneval show 2\n\
         \x20 Check more rules                yourowneval prompt\n"
    );

    // The edit of the subagent counts for the main agent. The report holds
    // no name of an agent and no path.
    let report = run_ok(&home, &[]);
    assert!(
        report
            .contains("  1  Go files only by go-expert                  1 of 1         no check\n"),
        "{report}"
    );
    assert!(
        report.contains("  See the 1 unchecked rule        yourowneval rules\n"),
        "{report}"
    );
    assert!(!report.contains("general-purpose"), "{report}");
    assert!(!report.contains("/work/"), "{report}");

    let show = run_ok(&home, &["show", "go-files-only-by-go-expert"]);
    assert!(
        show.contains(
            "  claude-opus-5-5  main agent\n  general-purpose: /work/app/server/api.go\n"
        ),
        "{show}"
    );

    let output = home.run(&["init", "--yes"]);
    assert!(
        stdout(&output)
            .contains("No new rule to suggest. The rules that you confirmed are kept.\n"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn a_refused_agent_rule_is_not_suggested_again() {
    let home = home_with_agent_rule("agent-files-refused");
    // Without a terminal, init only prints.
    let output = home.run(&["init"]);
    assert!(
        stdout(&output).contains("Type: agent_files\n"),
        "{}",
        stdout(&output)
    );
    let refused = format!(
        "{OLD_RULES}\n[[declined]]\ntext = \"Go files are written by the `go-expert` agent.\"\n"
    );
    fs::write(home.path.join("eval/rules.toml"), &refused).unwrap();
    let output = home.run(&["init", "--yes"]);
    assert!(
        stdout(&output)
            .contains("No new rule to suggest. The rules that you confirmed are kept.\n"),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        fs::read_to_string(home.path.join("eval/rules.toml")).unwrap(),
        refused
    );
}

const ROOT_RULE: &str = "Run commands from the repo root.";

/// A rules.toml of an older version, with the root rule saved as one that a
/// script cannot check, and a rule for `cd` written by hand.
const OLD_ROOT_RULES: &str = "[[judgment]]\n\
                              text = \"Run commands from the repo root.\"\n\n\
                              [[rule]]\nid = \"no-cd\"\nlabel = \"No cd\"\n\
                              type = \"forbidden_command\"\ncommands = [\"cd\"]\n";

/// A project in `shop/` of the home folder, and a session that loaded the
/// root rule from its CLAUDE.md, then ran three Bash calls there.
fn home_with_root_rule(name: &str) -> (FakeHome, String) {
    let home = FakeHome::new(name);
    let root = home.path.join("shop");
    fs::create_dir_all(root.join("packages/app")).unwrap();
    fs::create_dir_all(home.path.join("eval")).unwrap();
    fs::write(home.path.join("eval/rules.toml"), OLD_ROOT_RULES).unwrap();
    let project = home.path.join("claude/projects/-shop");
    fs::create_dir_all(&project).unwrap();
    let root = root.to_string_lossy().into_owned();
    // Bash drops a `\` outside quotes, so a command names a Windows folder
    // with `/`.
    let in_bash = root.replace('\\', "/");
    let json = |text: &str| serde_json::to_string(text).unwrap();
    let bash = |uuid: &str, hours: u64, command: &str| {
        format!(
            "{{\"type\":\"assistant\",\"uuid\":\"{uuid}\",\"timestamp\":\"{}\",\"sessionId\":\"s1\",\
             \"cwd\":{},\"version\":\"2.1.340\",\"message\":{{\"model\":\"claude-opus-5-5\",\
             \"content\":[{{\"type\":\"tool_use\",\"id\":\"t{uuid}\",\"name\":\"Bash\",\
             \"input\":{{\"command\":{}}}}}]}}}}\n",
            hours_ago(hours),
            json(&root),
            json(command),
        )
    };
    let log = format!(
        "{{\"type\":\"attachment\",\"uuid\":\"r1\",\"timestamp\":\"{}\",\"sessionId\":\"s1\",\
         \"cwd\":{},\"attachment\":{{\"type\":\"instructions\",\"files\":[{{\"path\":{},\
         \"type\":\"Project\",\"content\":\"- {ROOT_RULE}\\n\"}}]}}}}\n{}{}{}{}{}",
        hours_ago(7),
        json(&root),
        json(&format!("{root}/CLAUDE.md")),
        bash("a1", 6, &format!("cd {in_bash}/packages/app && npm test")),
        bash("a2", 5, "npm test"),
        bash("a3", 4, &format!("cd {in_bash} && npm run lint")),
        // The home folder of this computer is read.
        bash("a4", 3, "cd ~/shop/packages/app && npm test"),
        bash("a5", 2, "cd ~/shop && npm test"),
    );
    fs::write(project.join("s1.jsonl"), log).unwrap();
    (home, root)
}

#[test]
fn a_root_rule_saved_by_an_older_version_is_suggested_and_counted() {
    let (home, root) = home_with_root_rule("root-folder");
    let output = home.run(&["init", "--yes"]);
    assert_eq!(stderr(&output), "");
    let text = stdout(&output);
    assert!(
        text.contains(
            "\nSuggestion 1 of 1\nRule: Run commands from the repo root.\n\
             Type: root_folder\n\
             Looks for: Bash calls that cd into a folder below the root of the project\n\
             Breaks in the last 30 days: 2 in 5 checks\n\
             Label: Run commands from the root\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("Your rule no-cd also counts cd. Both rules now count cd.\n"),
        "{text}"
    );
    assert!(
        text.ends_with(
            "  2  rules are checked\n  0  new rules are not checked yet\n\n\
             Next\n  See your report                 yourowneval\n"
        ),
        "{text}"
    );
    assert_no_path(&home, &output);
    let saved = fs::read_to_string(home.path.join("eval/rules.toml")).unwrap();
    assert!(
        saved.starts_with(OLD_ROOT_RULES),
        "the old entries were changed"
    );
    assert!(
        saved.ends_with(
            "id = \"run-commands-from-the-root\"\nlabel = \"Run commands from the root\"\n\
         text = \"Run commands from the repo root.\"\ntype = \"root_folder\"\n"
        ),
        "{saved}"
    );

    let report = run_ok(&home, &ALL);
    assert!(
        report.contains("  Run commands from the root  "),
        "{report}"
    );
    let show = run_ok(&home, &["show", "run-commands-from-the-root"]);
    assert!(show.contains("cd packages/app"), "{show}");
    let card = home.path.join("card.png");
    let mut outputs = vec![report, show];
    for args in [
        &["report", "--json", "--with-rule-text", "--days", "36500"][..],
        &[
            "report",
            "--markdown",
            "--with-rule-text",
            "--days",
            "36500",
        ],
        &["report", "--all"],
        &[
            "report",
            "--card",
            card.to_str().unwrap(),
            "--days",
            "36500",
        ],
        &["rules"],
    ] {
        outputs.push(run_ok(&home, args));
    }
    // No output and no saved file holds the path of the root.
    let saved = snapshot(&home.path.join("eval"));
    assert!(saved.len() > 1, "the totals were not saved");
    let files = saved
        .iter()
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned());
    for text in outputs.into_iter().chain(files) {
        for path in [root.as_str(), "/shop", &home.path.to_string_lossy()] {
            assert!(!text.contains(path), "{path} is in: {text}");
        }
    }
}

#[test]
fn a_refused_root_rule_is_not_suggested_again() {
    let (home, _) = home_with_root_rule("root-folder-refused");
    let refused = format!("{OLD_ROOT_RULES}\n[[declined]]\ntext = \"{ROOT_RULE}\"\n");
    fs::write(home.path.join("eval/rules.toml"), &refused).unwrap();
    let output = home.run(&["init", "--yes"]);
    assert!(
        stdout(&output)
            .contains("No new rule to suggest. The rules that you confirmed are kept.\n"),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        fs::read_to_string(home.path.join("eval/rules.toml")).unwrap(),
        refused
    );
}
