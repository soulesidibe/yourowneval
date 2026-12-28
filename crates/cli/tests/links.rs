//! Logs behind links, as when old log folders were moved to another disk.

mod support;

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use support::{To, below, links_permitted, symlink};

struct FakeHome {
    path: PathBuf,
}

impl FakeHome {
    fn new(name: &str) -> FakeHome {
        let path =
            std::env::temp_dir().join(format!("yourowneval-links-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("eval")).unwrap();
        fs::create_dir_all(path.join("claude/projects")).unwrap();
        fs::write(path.join("eval/rules.toml"), RULES).unwrap();
        FakeHome { path }
    }

    /// The home, or `None` when this computer does not permit symbolic
    /// links.
    fn with_links(name: &str) -> Option<FakeHome> {
        let home = FakeHome::new(name);
        links_permitted(&home.path).then_some(home)
    }

    fn write(&self, name: &str, text: &str) {
        let path = below(&self.path, name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A link to a folder. All the links of these tests are.
    fn link(&self, target: &str, link: &str) {
        let link = below(&self.path, link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&below(&self.path, target), &link, To::Folder).unwrap();
    }

    /// A junction at `link` to `target`. The stable library cannot make
    /// one, so cmd makes it.
    #[cfg(windows)]
    fn junction(&self, target: &str, link: &str) {
        let link = below(&self.path, link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        let output = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(below(&self.path, target))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_yourowneval"))
            .args(args)
            .env("HOME", &self.path)
            .env("USERPROFILE", &self.path)
            .env("YOUROWNEVAL_HOME", self.path.join("eval"))
            .env("CLAUDE_CONFIG_DIR", self.path.join("claude"))
            .env("NO_COLOR", "1")
            .current_dir(&self.path)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

impl Drop for FakeHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const RULES: &str = r#"[[rule]]
id = "no-npx"
label = "Never use npx"
text = "Never use npx."
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "go-by-expert"
label = "Go files only by go-expert"
text = "Go files are written by the go-expert agent."
type = "agent_files"
files = ["*.go"]
agents = ["go-expert"]
"#;

const ALL: [&str; 2] = ["--days", "36500"];

const PROJECT: &str = "claude/projects/-work-app";
const SUBAGENTS: &str = "claude/projects/-work-app/s1/subagents";

fn line(uuid: &str, minute: u32, body: &str) -> String {
    format!(
        "{{\"uuid\":\"{uuid}\",\"timestamp\":\"2026-12-01T09:{minute:02}:00.000Z\",\
         \"sessionId\":\"s1\",\"version\":\"2.1.330\",{body}}}\n"
    )
}

fn rules(uuid: &str, minute: u32) -> String {
    line(
        uuid,
        minute,
        "\"type\":\"attachment\",\"attachment\":{\"type\":\"instructions\",\"files\":[{\
         \"path\":\"/work/app/CLAUDE.md\",\"type\":\"Project\",\
         \"content\":\"- Never use npx.\\n- Go files are written by the go-expert agent.\\n\"}]}",
    )
}

fn call(uuid: &str, minute: u32, model: &str, name: &str, input: &str) -> String {
    line(
        uuid,
        minute,
        &format!(
            "\"type\":\"assistant\",\"message\":{{\"model\":\"{model}\",\"content\":[{{\
             \"type\":\"tool_use\",\"id\":\"t-{uuid}\",\"name\":\"{name}\",\"input\":{input}}}]}}"
        ),
    )
}

const GO_EDIT: &str = r#"{"file_path":"/work/app/main.go","old_string":"a","new_string":"b"}"#;

/// The files of a session with two subagents. The main agent
/// and one subagent edit a Go file, and the other subagent is go-expert.
fn write_session(home: &FakeHome, project: &str, subs: &str) {
    let opus = "claude-opus-5-5";
    let sonnet = "claude-sonnet-5-6";
    home.write(
        &format!("{project}/s1.jsonl"),
        &[
            rules("r1", 0),
            call("a1", 1, opus, "Bash", r#"{"command":"npx vitest"}"#),
            call("a2", 2, opus, "Edit", GO_EDIT),
        ]
        .concat(),
    );
    home.write(
        &format!("{subs}/agent-x.jsonl"),
        &[
            rules("r2", 3),
            call("b1", 4, sonnet, "Edit", GO_EDIT),
            call("b2", 5, sonnet, "Bash", r#"{"command":"pnpm test"}"#),
        ]
        .concat(),
    );
    home.write(
        &format!("{subs}/agent-x.meta.json"),
        r#"{"agentType":"go-expert"}"#,
    );
    home.write(
        &format!("{subs}/agent-y.jsonl"),
        &[rules("r3", 6), call("c1", 7, sonnet, "Edit", GO_EDIT)].concat(),
    );
    home.write(
        &format!("{subs}/agent-y.meta.json"),
        r#"{"agentType":"helper"}"#,
    );
}

/// The outputs that hold counts, without the time of the JSON.
fn outputs(home: &FakeHome) -> Vec<String> {
    let mut all = Vec::new();
    for args in [
        &["report"][..],
        &["report", "--markdown"],
        &["report", "--json"],
        &["show", "2"],
    ] {
        let output = home.run(&[args, &ALL[..]].concat());
        assert_eq!(text(&output.stderr), "", "{args:?}");
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        let mut out = text(&output.stdout);
        if let Some(at) = out.find("\"generated_at\"") {
            out.replace_range(at..at + 38, "");
        }
        all.push(out);
    }
    all
}

#[test]
fn logs_behind_links_give_the_same_output_as_the_same_logs_without_a_link() {
    let plain = FakeHome::new("plain");
    write_session(&plain, PROJECT, SUBAGENTS);

    // The project folder is on another disk, and its subagents on a third.
    let Some(linked) = FakeHome::with_links("linked") else {
        return;
    };
    write_session(&linked, "disk/-work-app", "disk/subs");
    linked.link("disk/-work-app", "claude/projects/-work-app");
    linked.link("disk/subs", "disk/-work-app/s1/subagents");

    let expected = outputs(&plain);
    // The names of the subagents were read: go-expert follows the rule.
    assert!(expected[0].contains("2 of 3"), "{}", expected[0]);
    assert_eq!(outputs(&linked), expected);
}

const ONE: &str =
    "1 linked log folder does not open, so its logs are not counted. Is the disk connected?\n";
const TWO: &str =
    "2 linked log folders do not open, so their logs are not counted. Is the disk connected?\n";

/// `None` when this computer does not permit symbolic links.
fn with_links(name: &str, links: usize) -> Option<FakeHome> {
    let home = FakeHome::with_links(name)?;
    write_session(&home, PROJECT, SUBAGENTS);
    for n in 0..links {
        home.link(
            &format!("other-disk/-work-old-{n}"),
            &format!("claude/projects/-work-old-{n}"),
        );
    }
    Some(home)
}

#[test]
fn a_link_that_does_not_open_is_told_by_each_command() {
    let Some(plain) = with_links("unopened-none", 0) else {
        return;
    };
    for (links, line) in [(1, ONE), (2, TWO)] {
        let home = with_links(&format!("unopened-{links}"), links).unwrap();
        for args in [
            &["report"][..],
            &["report", "--markdown"],
            &["show", "1"],
            &["report", "--all"],
        ] {
            let args = if args == ["report", "--all"] {
                args.to_vec()
            } else {
                [args, &ALL[..]].concat()
            };
            let output = home.run(&args);
            assert_eq!(text(&output.stderr), line, "{args:?}");
            assert_eq!(output.status.code(), Some(0), "{args:?}");
            // The counts do not change.
            assert_eq!(output.stdout, plain.run(&args).stdout, "{args:?}");
        }

        // init counts the breaks of its suggestions in the logs too.
        let output = home.run(&["init"]);
        assert_eq!(text(&output.stderr), line);

        // The JSON tells it in its own field, and nothing goes to the
        // error output.
        let output = home.run(&["report", "--json", "--days", "36500"]);
        assert_eq!(text(&output.stderr), "");
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["skipped"]["unopened_links"], links);
        assert_eq!(value["skipped"]["unreadable_files"], 0);
        assert_eq!(value["sessions"], 1);
    }
}

#[test]
fn with_only_links_that_do_not_open_the_report_tells_it_and_not_that_there_is_no_log() {
    for (links, line) in [(1, ONE), (2, TWO)] {
        let Some(home) = FakeHome::with_links(&format!("only-{links}")) else {
            return;
        };
        for n in 0..links {
            home.link(
                &format!("other-disk/-work-old-{n}"),
                &format!("claude/projects/-work-old-{n}"),
            );
        }
        let output = home.run(&["report"]);
        assert_eq!(text(&output.stdout), line);
        assert_eq!(text(&output.stderr), "");
        assert_eq!(output.status.code(), Some(0));

        // A tool expects a report, so it is an error.
        for format in ["--markdown", "--json"] {
            let output = home.run(&["report", format]);
            assert_eq!(text(&output.stdout), "", "{format}");
            assert_eq!(text(&output.stderr), line, "{format}");
            assert_eq!(output.status.code(), Some(1), "{format}");
        }

        for args in [&["show", "1"][..], &["init"]] {
            let output = home.run(args);
            assert!(text(&output.stderr).contains(line), "{args:?}");
            assert!(!text(&output.stdout).contains("No Claude Code log"));
        }
    }
}

#[test]
fn the_logs_of_a_link_with_logs_option_are_read() {
    let Some(home) = FakeHome::with_links("logs-option") else {
        return;
    };
    write_session(&home, "disk/-work-app", "disk/subs");
    home.link("disk/-work-app", "elsewhere/-work-app");
    home.link("disk/subs", "disk/-work-app/s1/subagents");
    home.link("other-disk/gone", "elsewhere/-work-old");
    let folder = home.path.join("elsewhere");
    let output = home.run(&[
        "report",
        "--logs",
        folder.to_str().unwrap(),
        "--days",
        "36500",
    ]);
    assert_eq!(text(&output.stderr), ONE);
    assert!(text(&output.stdout).starts_with("Last 36,500 days, 1 session\n"));
}

#[test]
fn the_saved_weeks_keep_their_counts_when_the_disk_is_not_connected() {
    let Some(home) = FakeHome::with_links("totals") else {
        return;
    };
    write_session(&home, "disk/-work-app", "disk/subs");
    home.link("disk/-work-app", "claude/projects/-work-app");
    home.link("disk/subs", "disk/-work-app/s1/subagents");
    home.run(&["report", "--days", "36500"]);
    let totals = home.path.join("eval/totals.json");
    let saved = fs::read_to_string(&totals).unwrap();
    assert!(saved.contains("\"breaks\": 1"), "{saved}");

    fs::rename(home.path.join("disk"), home.path.join("unplugged")).unwrap();
    let output = home.run(&["report", "--all"]);
    assert_eq!(text(&output.stderr), ONE);
    assert_eq!(fs::read_to_string(&totals).unwrap(), saved);
    assert!(
        text(&output.stdout).contains("1 of 1"),
        "{}",
        text(&output.stdout)
    );
}

/// A junction is the other folder link of Windows. When its target was
/// deleted, the report tells it as for a symbolic link.
#[cfg(windows)]
#[test]
fn a_junction_that_does_not_open_is_told_as_a_link() {
    let home = FakeHome::new("junction");
    write_session(&home, PROJECT, SUBAGENTS);
    home.write("other-disk/-work-old/s2.jsonl", "");
    home.junction("other-disk/-work-old", "claude/projects/-work-old");
    fs::remove_dir_all(below(&home.path, "other-disk/-work-old")).unwrap();
    let output = home.run(&["report", "--days", "36500"]);
    assert_eq!(text(&output.stderr), ONE);
    assert_eq!(output.status.code(), Some(0));
}
