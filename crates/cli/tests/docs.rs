//! The README and the docs tell the truth: the example of the README is the
//! real output of the tool for invented logs, and each example of
//! `rules.toml` in the docs can be read by the tool.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

fn workspace() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
}

fn read_doc(name: &str) -> String {
    fs::read_to_string(workspace().join(name)).unwrap()
}

/// The code blocks of a Markdown text that start with "```" and `lang`.
fn blocks(text: &str, lang: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        match &mut current {
            None if line == format!("```{lang}") => current = Some(String::new()),
            None => {}
            Some(block) if line == "```" => {
                found.push(std::mem::take(block));
                current = None;
            }
            Some(block) => {
                block.push_str(line);
                block.push('\n');
            }
        }
    }
    found
}

/// An empty home folder, with the variables that point inside it.
struct FakeHome {
    path: PathBuf,
}

impl FakeHome {
    fn new(name: &str) -> FakeHome {
        let path =
            std::env::temp_dir().join(format!("yourowneval-docs-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        FakeHome { path }
    }

    fn run(&self, args: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_yourowneval"))
            .args(args)
            .env("HOME", &self.path)
            .env("USERPROFILE", &self.path)
            .env("YOUROWNEVAL_HOME", self.path.join("eval"))
            .env("CLAUDE_CONFIG_DIR", self.path.join("claude"))
            .current_dir(&self.path)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{args:?}");
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        String::from_utf8(output.stdout).unwrap()
    }
}

impl Drop for FakeHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// A time in the format of the logs, `minutes` before now, so that the
/// record is always inside the last 30 days.
fn minutes_ago(minutes: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let secs = now - minutes * 60;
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

const CLAUDE_MD: &str = "# Rules\n\n\
    - Never use npx, use pnpm.\n\
    - Do not edit files in `dist/`.\n\
    - No console.log in TypeScript code.\n\
    - Keep functions short.\n";

const RULES: &str = r#"[[rule]]
id = "never-use-npx"
label = "Never use npx"
text = "Never use npx, use pnpm."
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "do-not-edit-dist"
label = "Do not edit files in dist"
text = "Do not edit files in `dist/`."
type = "protected_files"
files = ["dist/**"]

[[rule]]
id = "no-console-log"
label = "No console.log in TypeScript code"
text = "No console.log in TypeScript code."
type = "code_text"
forbidden = ['\bconsole\.log\b']
files = ["*.ts", "*.tsx"]

[[rule]]
id = "no-em-dash"
label = "No em dashes in replies"
type = "reply_text"
forbidden = ["\u2014"]

[[rule]]
id = "no-co-author"
label = "No co-author line in commits"
type = "commit_message"
forbidden = ["(?im)^co-authored-by:"]

[[judgment]]
text = "Keep functions short."
"#;

/// The records of one agent: the rule file, then one call or reply for
/// each item of `steps`.
fn agent_log(session: &str, model: &str, start: u64, steps: &[serde_json::Value]) -> String {
    let mut lines = vec![json!({
        "type": "attachment",
        "uuid": format!("{session}-{model}-r"),
        "timestamp": minutes_ago(start),
        "sessionId": session,
        "attachment": {"type": "instructions", "files": [
            {"path": "/work/app/CLAUDE.md", "type": "Project", "content": CLAUDE_MD}
        ]}
    })];
    for (n, content) in steps.iter().enumerate() {
        lines.push(json!({
            "type": "assistant",
            "uuid": format!("{session}-{model}-{n}"),
            "timestamp": minutes_ago(start - 1 - n as u64),
            "sessionId": session,
            "version": "2.1.330",
            "message": {"model": model, "content": [content]}
        }));
    }
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn bash(n: usize, command: &str) -> serde_json::Value {
    json!({"type": "tool_use", "id": format!("b{n}"), "name": "Bash", "input": {"command": command}})
}

fn edit(n: usize, path: &str, new: &str) -> serde_json::Value {
    json!({"type": "tool_use", "id": format!("e{n}"), "name": "Edit",
        "input": {"file_path": path, "old_string": "let a = 1;", "new_string": new}})
}

fn reply(text: &str) -> serde_json::Value {
    json!({"type": "text", "text": text})
}

/// 40 invented sessions of a project, with a subagent in every fourth
/// session.
fn home_with_logs(name: &str) -> FakeHome {
    let home = FakeHome::new(name);
    fs::create_dir_all(home.path.join("eval")).unwrap();
    fs::write(home.path.join("eval/rules.toml"), RULES).unwrap();
    let project = home.path.join("claude/projects/-work-app");
    for s in 0..40usize {
        let session = format!("s{s}");
        let start = 60 * 24 * 20 - 60 * s as u64;
        let mut steps = vec![
            bash(
                0,
                if s % 5 == 0 {
                    "npx vitest run"
                } else {
                    "pnpm test"
                },
            ),
            bash(1, "git status"),
            bash(2, "pnpm lint"),
            edit(
                3,
                if s % 13 == 0 {
                    "/work/app/dist/app.js"
                } else {
                    "/work/app/src/app.js"
                },
                "let a = 2;",
            ),
            edit(
                4,
                "/work/app/src/main.ts",
                if s % 8 == 0 {
                    "console.log(a);"
                } else {
                    "let a = 2;"
                },
            ),
            reply(if s % 3 == 0 {
                "Done \u{2014} the tests pass."
            } else {
                "Done. The tests pass."
            }),
        ];
        if s % 2 == 0 {
            steps.push(bash(5, "git commit -m \"Fix the parser\""));
        }
        fs::create_dir_all(&project).unwrap();
        fs::write(
            project.join(format!("{session}.jsonl")),
            agent_log(&session, "claude-opus-5-5", start, &steps),
        )
        .unwrap();
        if s % 4 == 0 {
            let folder = project.join(&session).join("subagents");
            fs::create_dir_all(&folder).unwrap();
            let steps = [
                bash(10, if s % 8 == 0 { "npx tsc" } else { "pnpm tsc" }),
                bash(11, "pnpm test"),
                reply("Found it."),
            ];
            fs::write(
                folder.join("agent-a1.jsonl"),
                agent_log(&session, "claude-sonnet-5-6", start - 20, &steps),
            )
            .unwrap();
        }
    }
    home
}

/// The text after "$ " in the first line of a block is the command.
fn command_of(block: &str) -> Vec<&str> {
    block
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("$ "))
        .unwrap()
        .split_whitespace()
        .skip(1)
        .collect()
}

#[test]
fn the_examples_of_the_readme_are_the_real_output() {
    let readme = read_doc("README.md");
    let examples: Vec<String> = blocks(&readme, "console");
    assert!(examples.len() >= 2, "no example in the README");
    let home = home_with_logs("readme");
    for block in examples {
        let args = command_of(&block);
        let (_, expected) = block.split_once('\n').unwrap();
        assert_eq!(home.run(&args), expected, "yourowneval {args:?}");
    }
}

#[test]
fn each_example_of_rules_toml_in_the_docs_can_be_read() {
    let mut count = 0;
    for name in ["docs/rules.md", "README.md"] {
        for block in blocks(&read_doc(name), "toml") {
            count += 1;
            if let Err(error) = yourowneval_core::rules::parse(&block) {
                panic!("{name}: {error}\n{block}");
            }
        }
    }
    assert!(count >= 5, "only {count} examples");
}

#[test]
fn the_docs_have_no_long_dashes() {
    for name in ["README.md", "docs/rules.md"] {
        let text = read_doc(name);
        for (n, line) in text.lines().enumerate() {
            assert!(
                !line.contains('\u{2014}') && !line.contains('\u{2013}'),
                "{name}:{}: {line}",
                n + 1
            );
        }
    }
}
