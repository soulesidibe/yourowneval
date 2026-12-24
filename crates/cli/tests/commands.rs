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
    assert_not_available(&home, &["show", "no-em-dash"]);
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
