//! Logs behind links: Claude Code follows them, so the tool does too, without
//! a loop and without reading a file twice.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use support::{To, below, links_permitted, symlink};
use yourowneval_core::logs::{Agent, Block, EventKind, Logs, Stats, Timestamp, read};

fn at(text: &str) -> SystemTime {
    let millis = Timestamp::parse(text).unwrap().0;
    UNIX_EPOCH + Duration::from_millis(millis as u64)
}

/// A folder with `logs/` as the log folder and `disk/` as another disk.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path =
            std::env::temp_dir().join(format!("yourowneval-links-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("logs")).unwrap();
        fs::create_dir_all(path.join("disk")).unwrap();
        TempDir(path)
    }

    fn logs(&self) -> PathBuf {
        self.0.join("logs")
    }

    /// The folder, or `None` when this computer does not permit symbolic
    /// links.
    fn with_links(name: &str) -> Option<TempDir> {
        let dir = TempDir::new(name);
        links_permitted(&dir.0).then_some(dir)
    }

    fn write(&self, relative: &str, content: &str) {
        let path = below(&self.0, relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn link_folder(&self, target: &str, link: &str) {
        self.link(target, link, To::Folder);
    }

    fn link_file(&self, target: &str, link: &str) {
        self.link(target, link, To::File);
    }

    /// A link at `link` to `target`, both below the temporary folder.
    fn link(&self, target: &str, link: &str, to: To) {
        let link = below(&self.0, link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&below(&self.0, target), &link, to).unwrap();
    }

    /// A junction at `link` to `target`. The stable library cannot make
    /// one, so cmd makes it.
    #[cfg(windows)]
    fn junction(&self, target: &str, link: &str) {
        let link = below(&self.0, link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        let output = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(below(&self.0, target))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn read(&self) -> Logs {
        read(&self.logs(), 30, at("2026-12-24T00:00:00Z")).unwrap()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// One reply with the text `text`, of session `session`.
fn reply(session: &str, uuid: &str, text: &str) -> String {
    format!(
        "{{\"type\":\"assistant\",\"uuid\":\"{uuid}\",\"timestamp\":\"2026-12-20T10:00:00.000Z\",\
         \"sessionId\":\"{session}\",\"message\":{{\"model\":\"claude-opus-5-5\",\
         \"content\":[{{\"type\":\"text\",\"text\":\"{text}\"}}]}}}}\n"
    )
}

fn texts(logs: &Logs) -> Vec<&str> {
    let mut texts: Vec<&str> = logs
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Assistant {
                block: Block::Text(text),
                ..
            } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    texts.sort_unstable();
    texts
}

fn files(n: usize) -> Stats {
    Stats {
        files: n,
        ..Stats::default()
    }
}

#[test]
fn a_link_to_a_project_folder_is_read() {
    let Some(dir) = TempDir::with_links("project") else {
        return;
    };
    dir.write("logs/-work-here/s1.jsonl", &reply("s1", "u1", "Here."));
    dir.write("disk/-work-old/s2.jsonl", &reply("s2", "u2", "Old."));
    dir.link_folder("disk/-work-old", "logs/-work-old");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Here.", "Old."]);
    assert_eq!(logs.stats, files(2));
    assert!(logs.warnings.is_empty());
}

#[test]
fn a_link_to_a_session_file_is_read() {
    let Some(dir) = TempDir::with_links("session") else {
        return;
    };
    dir.write("disk/s2.jsonl", &reply("s2", "u2", "Old."));
    dir.link_file("disk/s2.jsonl", "logs/-work-app/s2.jsonl");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Old."]);
    assert_eq!(logs.stats, files(1));
}

#[test]
fn a_link_below_a_session_keeps_the_place_of_the_subagent() {
    let Some(dir) = TempDir::with_links("below") else {
        return;
    };
    dir.write("logs/-work-app/s1.jsonl", &reply("s1", "u1", "Main."));
    dir.write("disk/subs/agent-a.jsonl", &reply("s1", "u2", "Sub."));
    dir.link_folder("disk/subs", "logs/-work-app/s1/subagents");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Main.", "Sub."]);
    let sub = logs
        .events
        .iter()
        .find(|e| matches!(e.agent, Agent::Subagent(_)));
    assert!(sub.is_some(), "{:?}", logs.events);
    assert_eq!(logs.stats, files(2));
}

#[test]
fn two_links_to_one_folder_read_it_once() {
    let Some(dir) = TempDir::with_links("two") else {
        return;
    };
    dir.write("disk/-work-old/s2.jsonl", &reply("s2", "u2", "Old."));
    dir.link_folder("disk/-work-old", "logs/-work-old");
    dir.link_folder("disk/-work-old", "logs/-work-old-again");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Old."]);
    assert_eq!(logs.stats, files(1));
}

#[test]
fn a_link_to_a_folder_of_the_log_folder_reads_it_once() {
    let Some(dir) = TempDir::with_links("inside") else {
        return;
    };
    dir.write("logs/-work-app/s1.jsonl", &reply("s1", "u1", "Here."));
    dir.link_folder("logs/-work-app", "logs/-work-alias");
    dir.link_file("logs/-work-app/s1.jsonl", "logs/-work-other/s1.jsonl");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Here."]);
    assert_eq!(logs.stats, files(1));
}

#[test]
fn a_link_to_a_folder_above_makes_no_loop() {
    let Some(dir) = TempDir::with_links("above") else {
        return;
    };
    dir.write("logs/-work-app/s1.jsonl", &reply("s1", "u1", "Here."));
    dir.link_folder("logs/-work-app", "logs/-work-app/s1/subagents/up");
    dir.link_folder("logs", "logs/-work-app/root");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Here."]);
    assert_eq!(logs.stats, files(1));
}

#[test]
fn a_link_to_itself_makes_no_loop_and_does_not_open() {
    let Some(dir) = TempDir::with_links("itself") else {
        return;
    };
    dir.write("logs/-work-app/s1.jsonl", &reply("s1", "u1", "Here."));
    // A link to the folder that holds it, and a link to itself, which has
    // no target.
    symlink(
        Path::new("."),
        &below(&dir.logs(), "-work-app/here"),
        To::Folder,
    )
    .unwrap();
    dir.link_folder("logs/-work-app/me", "logs/-work-app/me");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Here."]);
    assert_eq!(
        logs.stats,
        Stats {
            files: 1,
            unopened_links: 1,
            ..Stats::default()
        }
    );
}

#[test]
fn a_chain_of_two_links_is_read() {
    let Some(dir) = TempDir::with_links("chain") else {
        return;
    };
    dir.write("disk/real/s2.jsonl", &reply("s2", "u2", "Old."));
    dir.link_folder("disk/real", "disk/step");
    dir.link_folder("disk/step", "logs/-work-old");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Old."]);
    assert_eq!(logs.stats, files(1));
}

#[test]
fn at_most_ten_folders_are_read_below_the_log_folder() {
    let Some(dir) = TempDir::with_links("deep") else {
        return;
    };
    let ten = (1..=10)
        .map(|n| format!("d{n}"))
        .collect::<Vec<_>>()
        .join("/");
    dir.write(&format!("logs/{ten}/a.jsonl"), &reply("a", "u1", "Ten."));
    dir.write(
        &format!("logs/{ten}/d11/b.jsonl"),
        &reply("b", "u2", "Eleven."),
    );
    // Behind a link, the folders of the link count.
    dir.write(
        &format!("disk/{ten}/c.jsonl"),
        &reply("c", "u3", "Too deep."),
    );
    dir.link_folder("disk/d1", "logs/d1/d2/e3");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Ten."]);
    assert_eq!(logs.stats, files(1));
}

#[test]
fn the_log_folder_can_be_a_link() {
    let Some(dir) = TempDir::with_links("root") else {
        return;
    };
    dir.write(
        "disk/projects/-work-app/s1.jsonl",
        &reply("s1", "u1", "Here."),
    );
    let link = dir.0.join("projects");
    symlink(&below(&dir.0, "disk/projects"), &link, To::Folder).unwrap();
    let logs = read(&link, 30, at("2026-12-24T00:00:00Z")).unwrap();
    assert_eq!(texts(&logs), ["Here."]);
    assert_eq!(logs.stats, files(1));
}

#[test]
fn a_link_with_no_target_is_counted_without_a_warning() {
    let Some(dir) = TempDir::with_links("missing") else {
        return;
    };
    dir.write("logs/-work-app/s1.jsonl", &reply("s1", "u1", "Here."));
    dir.link_folder("disk/gone-one", "logs/-work-one");
    dir.link_folder("disk/gone-two", "logs/-work-two/s9");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Here."]);
    assert_eq!(
        logs.stats,
        Stats {
            files: 1,
            unopened_links: 2,
            ..Stats::default()
        }
    );
    assert!(logs.warnings.is_empty(), "{:?}", logs.warnings);
}

#[test]
fn a_missing_log_file_behind_a_link_is_a_file_that_cannot_be_read() {
    let Some(dir) = TempDir::with_links("missing-file") else {
        return;
    };
    dir.link_file("disk/gone.jsonl", "logs/-work-app/s2.jsonl");
    let logs = dir.read();
    assert_eq!(
        logs.stats,
        Stats {
            unreadable: 1,
            ..Stats::default()
        }
    );
    assert_eq!(logs.warnings.len(), 1);
}

#[test]
fn only_links_with_no_target_find_no_file() {
    let Some(dir) = TempDir::with_links("only-missing") else {
        return;
    };
    dir.link_folder("disk/gone", "logs/-work-old");
    let logs = dir.read();
    assert_eq!(
        logs.stats,
        Stats {
            unopened_links: 1,
            ..Stats::default()
        }
    );
}

/// Unix permissions only.
#[cfg(unix)]
#[test]
fn a_linked_folder_that_cannot_be_read_does_not_open() {
    use std::os::unix::fs::PermissionsExt;

    let Some(dir) = TempDir::with_links("locked") else {
        return;
    };
    dir.write("disk/-work-old/s2.jsonl", &reply("s2", "u2", "Old."));
    dir.link_folder("disk/-work-old", "logs/-work-old");
    let folder = below(&dir.0, "disk/-work-old");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
    let logs = dir.read();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    // A process with full rights, such as root, can read anything.
    if logs.stats.files == 1 {
        return;
    }
    assert_eq!(
        logs.stats,
        Stats {
            unopened_links: 1,
            ..Stats::default()
        }
    );
    assert!(logs.warnings.is_empty());
}

#[test]
fn the_result_does_not_depend_on_the_names_of_the_links() {
    // The same files, with the links made in the other order and with
    // other names: the events are the same.
    let (Some(one), Some(two)) = (
        TempDir::with_links("names-one"),
        TempDir::with_links("names-two"),
    ) else {
        return;
    };
    for (dir, names) in [
        (&one, ["-work-a", "-work-z"]),
        (&two, ["-work-z", "-work-a"]),
    ] {
        dir.write("disk/p/s2.jsonl", &reply("s2", "u2", "Old."));
        dir.write(
            "disk/p/s2/subagents/agent-x.jsonl",
            &reply("s2", "u3", "Sub."),
        );
        for name in names {
            dir.link_folder("disk/p", &format!("logs/{name}"));
        }
    }
    assert_eq!(one.read().events, two.read().events);
}

// A junction is the other folder link of Windows. It needs no permission, so
// many people use it to move a folder to another disk.

#[cfg(windows)]
#[test]
fn a_junction_to_a_project_folder_is_read() {
    let dir = TempDir::new("junction-project");
    dir.write("logs/-work-here/s1.jsonl", &reply("s1", "u1", "Here."));
    dir.write("disk/-work-old/s2.jsonl", &reply("s2", "u2", "Old."));
    dir.junction("disk/-work-old", "logs/-work-old");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Here.", "Old."]);
    assert_eq!(logs.stats, files(2));
    assert!(logs.warnings.is_empty());
}

#[cfg(windows)]
#[test]
fn two_junctions_to_one_folder_read_it_once() {
    let dir = TempDir::new("junction-two");
    dir.write("disk/-work-old/s2.jsonl", &reply("s2", "u2", "Old."));
    dir.junction("disk/-work-old", "logs/-work-old");
    dir.junction("disk/-work-old", "logs/-work-old-again");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Old."]);
    assert_eq!(logs.stats, files(1));
}

#[cfg(windows)]
#[test]
fn a_junction_to_a_folder_above_makes_no_loop() {
    let dir = TempDir::new("junction-above");
    dir.write("logs/-work-app/s1.jsonl", &reply("s1", "u1", "Here."));
    dir.junction("logs/-work-app", "logs/-work-app/s1/subagents/up");
    dir.junction("logs", "logs/-work-app/root");
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Here."]);
    assert_eq!(logs.stats, files(1));
}

#[cfg(windows)]
#[test]
fn a_junction_whose_target_was_deleted_is_counted_without_a_warning() {
    let dir = TempDir::new("junction-missing");
    dir.write("logs/-work-app/s1.jsonl", &reply("s1", "u1", "Here."));
    dir.write("disk/-work-old/s2.jsonl", &reply("s2", "u2", "Old."));
    dir.junction("disk/-work-old", "logs/-work-old");
    fs::remove_dir_all(below(&dir.0, "disk/-work-old")).unwrap();
    let logs = dir.read();
    assert_eq!(texts(&logs), ["Here."]);
    assert_eq!(
        logs.stats,
        Stats {
            files: 1,
            unopened_links: 1,
            ..Stats::default()
        }
    );
    assert!(logs.warnings.is_empty(), "{:?}", logs.warnings);
}

fn path(dir: &TempDir, relative: &str) -> PathBuf {
    below(&dir.0, relative)
}

#[test]
fn an_old_session_is_not_read_but_its_file_is_counted() {
    let dir = TempDir::new("old");
    dir.write("logs/-work-app/old.jsonl", "{\"type\":\"assistant\",\n");
    dir.write("logs/-work-app/new.jsonl", "{\"type\":\"assistant\",\n");
    let old = SystemTime::now() - Duration::from_secs(400 * 86_400);
    set_modified(&path(&dir, "logs/-work-app/old.jsonl"), old);
    let logs = read(&dir.logs(), 30, SystemTime::now()).unwrap();
    // The damaged line of the old file is not counted.
    assert_eq!(
        logs.stats,
        Stats {
            files: 2,
            damaged_lines: 1,
            ..Stats::default()
        }
    );
}

#[test]
fn a_session_with_one_recent_file_is_read_in_full() {
    let dir = TempDir::new("mixed");
    let rules = concat!(
        r#"{"type":"attachment","uuid":"r1","timestamp":"2025-10-01T10:00:00.000Z","sessionId":"s1","#,
        r#""attachment":{"type":"instructions","files":[{"path":"/home/me/.claude/CLAUDE.md","#,
        r#""type":"User","content":"- Never use npx."}]}}"#,
        "\n"
    );
    let now = SystemTime::now();
    let recent = Timestamp(
        i64::try_from(now.duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap() - 86_400_000,
    );
    let iso = |t: Timestamp| {
        let text = t.to_string();
        format!("{}T{}.000Z", &text[..10], &text[11..19])
    };
    let call = format!(
        "{{\"type\":\"assistant\",\"uuid\":\"a1\",\"timestamp\":\"{}\",\"sessionId\":\"s1\",\
         \"message\":{{\"model\":\"claude-opus-5-5\",\"content\":[{{\"type\":\"tool_use\",\
         \"id\":\"t1\",\"name\":\"Bash\",\"input\":{{\"command\":\"npx jest\"}}}}]}}}}\n",
        iso(recent)
    );
    // The rules were loaded in the main file a year ago, and the subagent
    // broke the rule yesterday.
    dir.write("logs/-work-app/s1.jsonl", rules);
    dir.write("logs/-work-app/s1/subagents/agent-a.jsonl", &call);
    let old = now - Duration::from_secs(400 * 86_400);
    set_modified(&path(&dir, "logs/-work-app/s1.jsonl"), old);
    let logs = read(&dir.logs(), 30, now).unwrap();
    let kinds: Vec<bool> = logs
        .events
        .iter()
        .map(|e| matches!(e.kind, EventKind::RulesLoaded { .. }))
        .collect();
    assert_eq!(kinds, [true, false]);

    // The same, with the rules in another project folder.
    let dir = TempDir::new("mixed-other");
    dir.write("logs/-work-one/s1.jsonl", rules);
    dir.write("logs/-work-two/s1/subagents/agent-a.jsonl", &call);
    set_modified(&path(&dir, "logs/-work-one/s1.jsonl"), old);
    let logs = read(&dir.logs(), 30, now).unwrap();
    assert_eq!(logs.events.len(), 2);
}

fn set_modified(path: &Path, time: SystemTime) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}
