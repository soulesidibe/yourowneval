//! Checks an option or a value that must not be passed, and a value that
//! must not be edited by hand, on invented logs.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use yourowneval_core::check::check;
use yourowneval_core::logs::{Timestamp, read};
use yourowneval_core::rules::parse;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        // Tests run at the same time, so each call has its own folder.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "yourowneval-values-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("-work-app")).unwrap();
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tool(name: &str, input: Value) -> Value {
    json!({"type": "assistant", "uuid": "c1", "timestamp": "2026-12-01T09:05:00.000Z",
        "sessionId": "s1", "version": "2.1.330", "cwd": "/work/app",
        "message": {"id": "c1", "model": "claude-opus-5-5", "content": [
            {"type": "tool_use", "id": "tool-c1", "name": name, "input": input}]}})
}

/// The checks and the breaks of one call, for a rule given by its options.
/// The rule has no text, so it counts in every session.
fn outcome(options: &str, name: &str, input: Value) -> (usize, usize) {
    let dir = TempDir::new();
    fs::write(
        dir.0.join("-work-app/s1.jsonl"),
        format!("{}\n", tool(name, input)),
    )
    .unwrap();
    let toml = format!("[[rule]]\nid = \"x\"\nlabel = \"X\"\n{options}\n");
    let rules = parse(&toml).unwrap().rules;
    let now = Timestamp::parse("2026-12-10T12:00:00.000Z").unwrap();
    let logs = read(&dir.0, 30, UNIX_EPOCH + Duration::from_millis(now.0 as u64)).unwrap();
    let results = check(&rules, &logs.events, None);
    results[0]
        .groups
        .values()
        .fold((0, 0), |(c, b), n| (c + n.checks, b + n.breaks))
}

fn bash(options: &str, command: &str) -> (usize, usize) {
    outcome(options, "Bash", json!({"command": command}))
}

const SIGNING: &str = "type = \"forbidden_command\"\ncommands = [\"* SIGNING=off\"]";
const SKIP_CACHE: &str = "type = \"forbidden_command\"\ncommands = [\"* --skip-cache\"]";
const BUILDTOOL: &str = "type = \"forbidden_command\"\ncommands = [\"buildtool SIGNING=off\"]";

#[test]
fn a_value_in_each_place_of_a_command_breaks_the_rule() {
    for command in [
        "buildtool SIGNING=off",
        "buildtool SIGNING=off -scheme App",
        "buildtool -scheme App SIGNING=off build",
        "buildtool -scheme App build SIGNING=off",
        "SIGNING=off buildtool -scheme App",
        "env SIGNING=off buildtool",
        "cd /work/app && buildtool SIGNING=off",
        "bash -c 'buildtool SIGNING=off'",
    ] {
        assert_eq!(bash(SIGNING, command), (1, 1), "{command}");
        assert_eq!(bash(BUILDTOOL, command), (1, 1), "{command}");
    }
}

#[test]
fn another_value_or_no_value_does_not_break_the_rule() {
    for command in [
        "buildtool SIGNING=on",
        "buildtool -scheme App",
        "buildtool SIGNING=offline",
        "SIGNING=off",
    ] {
        assert_eq!(bash(SIGNING, command), (1, 0), "{command}");
    }
    // A rule that names its program counts only this program.
    assert_eq!(bash(BUILDTOOL, "make SIGNING=off"), (1, 0));
}

#[test]
fn an_option_with_any_program_breaks_the_rule() {
    for command in [
        "npm install --skip-cache",
        "./build.sh --skip-cache -v",
        "/usr/local/bin/buildtool --skip-cache",
    ] {
        assert_eq!(bash(SKIP_CACHE, command), (1, 1), "{command}");
    }
    assert_eq!(bash(SKIP_CACHE, "npm install --cache"), (1, 0));
}

#[test]
fn a_program_that_reads_text_never_breaks_a_rule_for_any_program() {
    for command in [
        "grep -rn -- --skip-cache docs",
        "rg --skip-cache",
        "echo --skip-cache",
        "cat notes.txt | grep SIGNING=off",
        "printf '%s' --skip-cache",
    ] {
        assert_eq!(bash(SKIP_CACHE, command), (1, 0), "{command}");
        assert_eq!(bash(SIGNING, command), (1, 0), "{command}");
    }
}

#[test]
fn a_value_in_a_commit_message_does_not_break_the_rule() {
    for command in [
        "git commit -m \"Stop passing SIGNING=off\"",
        "git commit -m \"--skip-cache\"",
        "git commit -m 'SIGNING=off'",
        "git commit -F - <<'EOF'\nDrop SIGNING=off and --skip-cache\nEOF",
        "git commit -m \"$(cat <<'EOF'\n--skip-cache\nEOF\n)\"",
    ] {
        assert_eq!(bash(SKIP_CACHE, command), (1, 0), "{command}");
        assert_eq!(bash(SIGNING, command), (1, 0), "{command}");
    }
}

const VERSION: &str = "type = \"code_text\"\nforbidden = ['(?m)^\\s*VERSION_NAME\\s*[:=].*$']\n\
     files = [\"*.yml\"]\nwhere = \"all\"\ncount = \"changes\"";

fn edit(old: &str, new: &str) -> (usize, usize) {
    outcome(
        VERSION,
        "Edit",
        json!({"file_path": "/work/app/app.yml", "old_string": old, "new_string": new}),
    )
}

#[test]
fn a_changed_value_breaks_the_rule() {
    assert_eq!(edit("VERSION_NAME: 1.2", "VERSION_NAME: 1.3"), (1, 1));
    assert_eq!(
        edit("name: app\n", "name: app\nVERSION_NAME: 1.3\n"),
        (1, 1)
    );
}

#[test]
fn without_count_a_changed_value_is_not_a_break() {
    let options = VERSION.replace("\ncount = \"changes\"", "");
    let input = json!({"file_path": "/work/app/app.yml", "old_string": "VERSION_NAME: 1.2", "new_string": "VERSION_NAME: 1.3"});
    assert_eq!(outcome(&options, "Edit", input), (1, 0));
}

#[test]
fn an_unchanged_value_in_a_larger_edit_does_not_break_the_rule() {
    assert_eq!(
        edit(
            "name: app\nVERSION_NAME: 1.2\ncolor: red\n",
            "name: shop\nVERSION_NAME: 1.2\ncolor: blue\nsize: 3\n",
        ),
        (1, 0)
    );
}

#[test]
fn a_removed_value_does_not_break_the_rule() {
    assert_eq!(
        edit("name: app\nVERSION_NAME: 1.2\n", "name: app\n"),
        (1, 0)
    );
}

#[test]
fn a_write_is_not_a_check() {
    let input = json!({"file_path": "/work/app/app.yml", "content": "VERSION_NAME: 1.3\n"});
    assert_eq!(outcome(VERSION, "Write", input), (0, 0));
}

#[test]
fn each_edit_of_a_multi_edit_is_compared_with_its_own_old_text() {
    let input = json!({"file_path": "/work/app/app.yml", "edits": [
        {"old_string": "color: red", "new_string": "color: blue"},
        {"old_string": "VERSION_NAME: 1.2", "new_string": "VERSION_NAME: 1.3"}]});
    assert_eq!(outcome(VERSION, "MultiEdit", input), (1, 1));
}
