//! Runs of `init` and of the report that save at the same time never lose a
//! rule or leave a damaged file.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use yourowneval_core::rules;

const COMMANDS: [&str; 8] = ["npx", "yarn", "bunx", "pip", "curl", "wget", "npm", "brew"];

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn spawn(base: &Path, claude: &str, args: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_yourowneval"))
        .args(args)
        .env("HOME", base)
        .env("USERPROFILE", base)
        .env("YOUROWNEVAL_HOME", base.join("eval"))
        .env("CLAUDE_CONFIG_DIR", base.join(claude))
        .current_dir(base)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn log() -> String {
    let mut out = String::new();
    for (n, command) in COMMANDS.iter().enumerate() {
        out += &format!(
            "{{\"uuid\":\"a{n}\",\"timestamp\":\"2026-12-01T09:{n:02}:00.000Z\",\"sessionId\":\"s1\",\
             \"cwd\":\"/work/app\",\"type\":\"assistant\",\"version\":\"2.1.330\",\"message\":\
             {{\"model\":\"claude-opus-5-5\",\"content\":[{{\"type\":\"tool_use\",\"id\":\"t{n}\",\
             \"name\":\"Bash\",\"input\":{{\"command\":\"{command} run\"}}}}]}}}}\n"
        );
    }
    out
}

#[test]
fn saves_of_init_and_of_the_report_at_the_same_time_lose_no_rule() {
    // A lost rule depends on the timing, so it is tried more than once.
    for round in 0..3 {
        saves_at_the_same_time(round);
    }
}

fn saves_at_the_same_time(round: usize) {
    let base =
        std::env::temp_dir().join(format!("yourowneval-saves-{}-{round}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let folder = Folder(base.clone());
    for command in COMMANDS {
        let claude = base.join(format!("claude-{command}"));
        fs::create_dir_all(&claude).unwrap();
        fs::write(
            claude.join("CLAUDE.md"),
            format!("- Never use {command}.\n"),
        )
        .unwrap();
    }
    let project = base.join("claude-report/projects/-work-app");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("s1.jsonl"), log()).unwrap();
    fs::create_dir_all(base.join("eval")).unwrap();

    // The file can be read each time, while the runs save.
    let done = Arc::new(AtomicBool::new(false));
    let reader = {
        let done = done.clone();
        let eval = base.join("eval");
        thread::spawn(move || {
            let mut reads = 0;
            while !done.load(Ordering::Relaxed) {
                match rules::read(&eval) {
                    Ok(_) => reads += 1,
                    Err(rules::Error::Missing) => {}
                    Err(error) => panic!("rules.toml cannot be read: {error}"),
                }
            }
            reads
        })
    };

    let mut children = Vec::new();
    for command in COMMANDS {
        children.push((
            "init",
            spawn(&base, &format!("claude-{command}"), &["init", "--yes"]),
        ));
        children.push((
            "report",
            spawn(&base, "claude-report", &["--days", "36500"]),
        ));
    }
    for (name, child) in children {
        let output = child.wait_with_output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.status.code(), Some(0), "{name}: {text}");
        if name == "init" {
            assert!(text.contains("Saved in rules.toml: 1 rule"), "{text}");
        }
    }
    done.store(true, Ordering::Relaxed);
    assert!(reader.join().unwrap() > 0);

    let file = rules::read(&base.join("eval")).unwrap();
    let mut ids: Vec<&str> = file.rules.iter().map(|rule| rule.id.as_str()).collect();
    ids.sort_unstable();
    let mut expected: Vec<String> = COMMANDS.iter().map(|c| format!("never-use-{c}")).collect();
    expected.sort_unstable();
    assert_eq!(ids, expected);

    // One more report gives each rule its version and saves its weeks.
    let output = spawn(&base, "claude-report", &["--days", "36500"])
        .wait_with_output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let file = rules::read(&base.join("eval")).unwrap();
    assert!(file.rules.iter().all(|rule| rule.version.is_some()));

    let mut names: Vec<String> = fs::read_dir(base.join("eval"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["rule-options.json", "rules.toml", "totals.json"]);
    drop(folder);
}

#[test]
#[ignore = "waits 30 seconds for the lock of another run"]
fn init_saves_nothing_while_another_run_holds_the_lock() {
    let base = std::env::temp_dir().join(format!("yourowneval-busy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let folder = Folder(base.clone());
    fs::create_dir_all(base.join("claude-npx")).unwrap();
    fs::write(base.join("claude-npx/CLAUDE.md"), "- Never use npx.\n").unwrap();
    fs::create_dir_all(base.join("eval")).unwrap();
    fs::write(base.join("eval/yourowneval.lock"), "").unwrap();
    let output = spawn(&base, "claude-npx", &["init", "--yes"])
        .wait_with_output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "Another yourowneval is still running, so nothing was saved. Try again when it ends.\n"
    );
    assert!(!base.join("eval/rules.toml").exists());
    drop(folder);
}
