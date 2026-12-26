//! On macOS and Linux, only the user can read the files of the tool.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const LOG: &str = "{\"uuid\":\"a1\",\"timestamp\":\"2026-12-01T09:00:00.000Z\",\"sessionId\":\"s1\",\
    \"cwd\":\"/work/app\",\"type\":\"assistant\",\"version\":\"2.1.330\",\"message\":\
    {\"model\":\"claude-opus-5-5\",\"content\":[{\"type\":\"tool_use\",\"id\":\"t1\",\
    \"name\":\"Bash\",\"input\":{\"command\":\"git commit --no-verify -m x\"}}]}}\n";

struct Home {
    path: PathBuf,
}

impl Home {
    fn new(name: &str) -> Home {
        let path =
            std::env::temp_dir().join(format!("yourowneval-rights-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        let project = path.join(".claude/projects/-work-app");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("s1.jsonl"), LOG).unwrap();
        Home { path }
    }

    /// Runs the tool with `tool_home` as `YOUROWNEVAL_HOME`, or with
    /// `~/.yourowneval` when it is `None`.
    fn run(&self, tool_home: Option<&Path>, args: &[&str]) -> String {
        let mut command = Command::new(env!("CARGO_BIN_EXE_yourowneval"));
        command
            .args(args)
            .env("HOME", &self.path)
            .env_remove("YOUROWNEVAL_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .current_dir(&self.path)
            .stdin(Stdio::null());
        if let Some(tool_home) = tool_home {
            command.env("YOUROWNEVAL_HOME", tool_home);
        }
        let output = command.output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        text
    }

    /// Saves rules.toml with init, then the totals with a report.
    fn save(&self, tool_home: Option<&Path>) {
        let text = self.run(tool_home, &["init", "--yes"]);
        assert!(text.contains("Saved in rules.toml"), "{text}");
        let text = self.run(tool_home, &["--days", "36500"]);
        assert!(text.contains("No git commit --no-verify"), "{text}");
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Each file of `folder` is private, and nothing else stays there.
fn assert_private_files(folder: &Path) {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        assert_eq!(mode(&path), 0o600, "{path:?}");
        names.push(path.file_name().unwrap().to_string_lossy().into_owned());
    }
    names.sort_unstable();
    assert_eq!(names, ["rule-options.json", "rules.toml", "totals.json"]);
}

#[test]
fn a_folder_that_the_tool_creates_and_its_files_are_private() {
    let home = Home::new("new");
    let tool_home = home.path.join("data/eval");
    home.save(Some(&tool_home));
    assert_eq!(mode(&home.path.join("data")), 0o700);
    assert_eq!(mode(&tool_home), 0o700);
    assert_private_files(&tool_home);
}

#[test]
fn an_open_default_folder_becomes_private_at_the_next_save() {
    let home = Home::new("default");
    let tool_home = home.path.join(".yourowneval");
    fs::create_dir(&tool_home).unwrap();
    set_mode(&tool_home, 0o755);
    // A command that saves nothing changes nothing.
    home.run(None, &["rules"]);
    assert_eq!(mode(&tool_home), 0o755);
    home.save(None);
    assert_eq!(mode(&tool_home), 0o700);
    assert_private_files(&tool_home);

    // The report also makes it private.
    set_mode(&tool_home, 0o755);
    home.run(None, &["--days", "36500"]);
    assert_eq!(mode(&tool_home), 0o700);
}

#[test]
fn a_folder_that_the_user_named_keeps_its_rights() {
    let home = Home::new("named");
    let tool_home = home.path.join("mine");
    fs::create_dir(&tool_home).unwrap();
    set_mode(&tool_home, 0o755);
    home.save(Some(&tool_home));
    assert_eq!(mode(&tool_home), 0o755);
    assert_private_files(&tool_home);

    // Also when it is the default folder.
    let tool_home = home.path.join(".yourowneval");
    fs::create_dir(&tool_home).unwrap();
    set_mode(&tool_home, 0o755);
    home.save(Some(&tool_home));
    assert_eq!(mode(&tool_home), 0o755);
}

#[test]
fn the_picture_keeps_the_normal_rights() {
    let home = Home::new("card");
    let tool_home = home.path.join("eval");
    home.save(Some(&tool_home));
    let card = home.path.join("card.png");
    let other = home.path.join("other.png");
    fs::write(&other, "").unwrap();
    let text = home.run(
        Some(&tool_home),
        &[
            "report",
            "--card",
            card.to_str().unwrap(),
            "--yes",
            "--days",
            "36500",
        ],
    );
    assert!(text.contains("The picture was written"), "{text}");
    assert_eq!(mode(&card), mode(&other));
}
