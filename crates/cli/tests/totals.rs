//! The weekly totals that each report saves in `totals.json`, so that a week
//! keeps its counts when Claude Code deletes its logs.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value;

const RULES: &str = "[[rule]]\nid = \"no-npx\"\nlabel = \"Never use npx\"\n\
    type = \"forbidden_command\"\ncommands = [\"npx\"]\n";

/// A home folder with a tool folder and logs, removed at the end of the
/// test.
struct Home {
    path: PathBuf,
}

impl Home {
    fn new(name: &str) -> Home {
        let path =
            std::env::temp_dir().join(format!("yourowneval-totals-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("eval")).unwrap();
        fs::write(path.join("eval/rules.toml"), RULES).unwrap();
        Home { path }
    }

    /// A session of `model` on `day` of December 2026, with one call that
    /// runs npx and `followed` calls that do not.
    fn session(&self, id: &str, day: u32, model: &str, followed: usize) {
        let call = |n: usize, command: &str| {
            format!(
                "{{\"type\":\"assistant\",\"uuid\":\"{id}-{n}\",\"timestamp\":\"2026-12-{day:02}T09:{n:02}:00.000Z\",\
                 \"sessionId\":\"{id}\",\"version\":\"2.1.330\",\"effort\":\"high\",\"message\":{{\"model\":\"{model}\",\
                 \"content\":[{{\"type\":\"tool_use\",\"id\":\"t{n}\",\"name\":\"Bash\",\"input\":{{\"command\":\"{command}\"}}}}]}}}}\n"
            )
        };
        let mut log = call(0, "npx vite");
        for n in 1..=followed {
            log.push_str(&call(n, "pnpm test"));
        }
        let folder = self.path.join("claude/projects/-work-app");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("{id}.jsonl")), log).unwrap();
    }

    fn delete_session(&self, id: &str) {
        fs::remove_file(
            self.path
                .join(format!("claude/projects/-work-app/{id}.jsonl")),
        )
        .unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_yourowneval"));
        command
            .args(args)
            .args(["--days", "36500"])
            .env("HOME", &self.path)
            .env("USERPROFILE", &self.path)
            .env("YOUROWNEVAL_HOME", self.path.join("eval"))
            .env("CLAUDE_CONFIG_DIR", self.path.join("claude"))
            .env_remove("NO_COLOR")
            .current_dir(&self.path);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// Runs and checks that nothing was written on the standard error.
    fn run_ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(stderr(&output), "", "args: {args:?}");
        assert_eq!(output.status.code(), Some(0), "args: {args:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path.join("eval").join(name)).unwrap()
    }

    fn totals(&self) -> Value {
        serde_json::from_str(&self.read("totals.json")).unwrap()
    }

    /// The checks and breaks of each saved week of `no-npx`.
    fn weeks(&self) -> Vec<(String, u64, u64)> {
        self.totals()["rules"]["no-npx"]["weeks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    format!(
                        "{} {} {}",
                        w["week"].as_str().unwrap(),
                        w["model"].as_str().unwrap(),
                        w["agent"].as_str().unwrap()
                    ),
                    w["checks"].as_u64().unwrap(),
                    w["breaks"].as_u64().unwrap(),
                )
            })
            .collect()
    }

    fn version(&self) -> String {
        let rules = self.read("rules.toml");
        let start = rules.find("version = \"").unwrap() + "version = \"".len();
        rules[start..start + 16].to_string()
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.path.join("eval"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn week(name: &str, checks: u64, breaks: u64) -> (String, u64, u64) {
    (name.to_string(), checks, breaks)
}

const W49: &str = "2026-W49 claude-opus-5-5 main";
const W50: &str = "2026-W50 claude-opus-5-5 main";

#[test]
fn each_report_saves_its_weeks() {
    let home = Home::new("saves");
    home.session("s1", 1, "claude-opus-5-5", 3);
    home.session("s2", 8, "claude-opus-5-5", 1);
    for args in [
        &["report"][..],
        &["report", "--markdown"],
        &["report", "--json"],
    ] {
        fs::remove_file(home.path.join("eval/totals.json")).ok();
        home.run_ok(args);
        assert_eq!(
            home.weeks(),
            [week(W49, 4, 1), week(W50, 2, 1)],
            "args: {args:?}"
        );
    }
    let totals = home.totals();
    let first = &totals["rules"]["no-npx"]["weeks"][0];
    assert_eq!(first["sessions"], 1);
    assert_eq!(first["sessions_with_break"], 1);
    assert_eq!(first["claude_code_versions"][0], "2.1.330");
    assert_eq!(first["effort_levels"][0], "high");
    assert_eq!(totals["rules"]["no-npx"]["version"], home.version());
    assert_eq!(
        home.files(),
        ["rule-options.json", "rules.toml", "totals.json"]
    );
}

#[test]
fn a_second_run_adds_nothing() {
    let home = Home::new("second");
    home.session("s1", 1, "claude-opus-5-5", 3);
    home.run_ok(&["report"]);
    let first = home.read("totals.json");
    home.run_ok(&["report"]);
    assert_eq!(home.read("totals.json"), first);
    assert_eq!(home.weeks(), [week(W49, 4, 1)]);
}

#[test]
fn a_deleted_log_keeps_its_week() {
    let home = Home::new("deleted");
    home.session("s1", 1, "claude-opus-5-5", 3);
    home.session("s2", 8, "claude-opus-5-5", 1);
    home.run_ok(&["report"]);
    home.delete_session("s1");
    home.run_ok(&["report"]);
    assert_eq!(home.weeks(), [week(W49, 4, 1), week(W50, 2, 1)]);

    // With no log at all, the saved weeks are still shown.
    home.delete_session("s2");
    let text = home.run_ok(&["report", "--all"]);
    assert!(
        text.starts_with("All saved weeks: 2026-W49 to 2026-W50\n\n"),
        "{text}"
    );
    assert!(
        text.contains("       claude-opus-5-5 (0 of 2 weeks count)      2 of 6         no check\n"),
        "{text}"
    );
}

#[test]
fn a_week_with_half_of_its_logs_keeps_its_full_count() {
    let home = Home::new("half");
    home.session("s1", 1, "claude-opus-5-5", 3);
    home.session("s2", 2, "claude-opus-5-5", 5);
    home.run_ok(&["report"]);
    assert_eq!(home.weeks(), [week(W49, 10, 2)]);
    home.delete_session("s1");
    home.run_ok(&["report"]);
    assert_eq!(home.weeks(), [week(W49, 10, 2)]);
    let totals = home.totals();
    assert_eq!(totals["rules"]["no-npx"]["weeks"][0]["sessions"], 2);
}

#[test]
fn a_new_version_starts_the_rule_again() {
    let home = Home::new("version");
    home.session("s1", 1, "claude-opus-5-5", 3);
    home.run_ok(&["report"]);
    let old = home.version();
    home.delete_session("s1");
    home.session("s2", 8, "claude-opus-5-5", 1);
    let rules = home.read("rules.toml").replace(&old, "0123456789abcdef");
    fs::write(home.path.join("eval/rules.toml"), rules).unwrap();
    home.run_ok(&["report"]);
    assert_eq!(home.weeks(), [week(W50, 2, 1)]);
    assert_eq!(home.version(), "0123456789abcdef");
}

#[test]
fn a_rule_changed_by_hand_starts_again() {
    let home = Home::new("by-hand");
    home.session("s1", 1, "claude-opus-5-5", 3);
    home.run_ok(&["report"]);
    let old = home.version();
    home.delete_session("s1");
    home.session("s2", 8, "claude-opus-5-5", 1);

    // A new label is not a new check.
    let rules = home.read("rules.toml").replace("Never use npx", "No npx");
    fs::write(home.path.join("eval/rules.toml"), rules).unwrap();
    home.run_ok(&["report"]);
    assert_eq!(home.version(), old);
    assert_eq!(home.weeks(), [week(W49, 4, 1), week(W50, 2, 1)]);

    // The user adds a command, and leaves the version as it is.
    let rules = home
        .read("rules.toml")
        .replace("[\"npx\"]", "[\"npx\", \"yarn\"]");
    fs::write(home.path.join("eval/rules.toml"), rules).unwrap();
    home.run_ok(&["report"]);
    assert_ne!(home.version(), old);
    assert_eq!(home.weeks(), [week(W50, 2, 1)]);
    assert!(!home.read("totals.json").contains(&old));
    assert!(
        home.read("rules.toml")
            .contains("commands = [\"npx\", \"yarn\"]")
    );
}

#[test]
fn two_runs_at_the_same_time_leave_a_whole_file() {
    let home = Home::new("same-time");
    for (n, day) in [1, 8, 15, 22].iter().enumerate() {
        home.session(&format!("s{n}"), *day, "claude-opus-5-5", n);
    }
    let children: Vec<_> = (0..6)
        .map(|n| {
            let args: &[&str] = if n % 2 == 0 {
                &["report"]
            } else {
                &["report", "--all"]
            };
            home.command(args)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert_eq!(stderr(&output), "");
        assert_eq!(output.status.code(), Some(0));
    }
    assert_eq!(home.weeks().len(), 4);
    // One version only: the runs did not each give their own.
    assert_eq!(home.read("rules.toml").matches("version = ").count(), 1);
    assert_eq!(home.totals()["rules"]["no-npx"]["version"], home.version());
    assert_eq!(
        home.files(),
        ["rule-options.json", "rules.toml", "totals.json"]
    );
}

#[test]
fn a_damaged_file_is_kept_and_the_user_is_told() {
    let home = Home::new("damaged");
    home.session("s1", 1, "claude-opus-5-5", 3);
    fs::write(
        home.path.join("eval/totals.json"),
        "{\"rules\": {\"no-npx\"",
    )
    .unwrap();
    let output = home.run(&["report"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stderr(&output),
        "totals.json could not be read. It was kept as totals.damaged.json, \
         and new totals were started.\n"
    );
    assert_eq!(home.read("totals.damaged.json"), "{\"rules\": {\"no-npx\"");
    assert_eq!(home.weeks(), [week(W49, 4, 1)]);
    home.run_ok(&["report"]);
}

#[test]
fn all_shows_each_model_and_the_weeks_it_still_needs() {
    let home = Home::new("models");
    home.session("s1", 1, "claude-opus-5-5", 20);
    home.session("s2", 8, "claude-sonnet-5-6", 2);
    let text = home.run_ok(&["report", "--all"]);
    assert_eq!(
        text,
        "All saved weeks: 2026-W49 to 2026-W50\n\n\
         BROKEN                                           main agent     subagents\n\
         \x20 1  Never use npx (common check)                2 of 24        no check\n\
         \x20      claude-opus-5-5 (1 of 1 week counts)      1 of 21        no check\n\
         \x20      claude-sonnet-5-6 (0 of 1 week counts)    1 of 3         no check\n\
         \x20      Needs 4 more weeks on claude-opus-5-5 before a comparison.\n\
         \x20      Needs 5 more weeks on claude-sonnet-5-6 before a comparison.\n\
         \n2 of 24 means 2 breaks in 24 checks.\n\
         A common check is not in your rule files. Claude was never told it.\n\
         A week counts for a comparison when it has at least 20 checks.\n"
    );
}

#[test]
fn logs_of_another_folder_are_never_saved() {
    let home = Home::new("other-logs");
    home.session("s1", 1, "claude-opus-5-5", 3);
    let other = home.path.join("other");
    fs::rename(home.path.join("claude/projects"), &other).unwrap();
    let logs = other.to_str().unwrap();
    let rules = home.read("rules.toml");
    for args in [
        &["report", "--logs", logs][..],
        &["report", "--markdown", "--logs", logs],
        &["report", "--json", "--logs", logs],
        &["--logs", logs],
    ] {
        let text = home.run_ok(args);
        assert!(text.contains("npx"), "args: {args:?}: {text}");
        assert_eq!(home.files(), ["rules.toml"], "args: {args:?}");
        assert_eq!(home.read("rules.toml"), rules, "args: {args:?}");
    }
}

#[test]
fn all_cannot_be_given_with_logs() {
    let home = Home::new("all-logs");
    home.session("s1", 1, "claude-opus-5-5", 3);
    for args in [
        &["report", "--all", "--logs", "/work/logs"][..],
        &["--logs", "/work/logs", "report", "--all"],
    ] {
        let output = home.run(args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        let error = stderr(&output);
        assert!(
            error.contains("--all") && error.contains("--logs"),
            "{error}"
        );
        assert_eq!(home.files(), ["rules.toml"]);
    }
}

#[test]
fn the_help_of_logs_tells_about_claude_config_dir() {
    let home = Home::new("help-logs");
    let help = home.run_ok(&["report", "--help"]);
    assert!(help.contains("CLAUDE_CONFIG_DIR"), "{help}");
    assert!(help.contains("not saved"), "{help}");
}

#[test]
fn a_file_of_a_newer_version_is_not_changed() {
    let home = Home::new("newer");
    home.session("s1", 1, "claude-opus-5-5", 3);
    let newer = "{\"schema\": 2, \"weeks\": {}}";
    fs::write(home.path.join("eval/totals.json"), newer).unwrap();
    for args in [&["report"][..], &["report", "--all"]] {
        let output = home.run(args);
        assert_eq!(output.status.code(), Some(0), "args: {args:?}");
        assert_eq!(
            stderr(&output),
            "totals.json was written by a newer version of yourowneval, so it was \
             not changed.\nUpdate yourowneval to save the weekly totals again.\n"
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains("4 checks") || text.contains("1 of 4"),
            "{text}"
        );
        assert_eq!(home.read("totals.json"), newer);
        assert_eq!(
            home.files(),
            ["rule-options.json", "rules.toml", "totals.json"]
        );
    }
}

#[test]
fn all_cannot_be_given_with_another_format() {
    let home = Home::new("formats");
    for format in ["--json", "--markdown"] {
        let output = home.run(&["report", "--all", format]);
        assert_eq!(output.status.code(), Some(2), "{format}");
    }
}
