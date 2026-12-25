//! Checks `root_folder` rules on hand written logs, with a project on the
//! disk: a `cd` into a folder below the root breaks the rule.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use yourowneval_core::check::{RuleResult, check};
use yourowneval_core::logs::{Logs, Timestamp, read};
use yourowneval_core::rules::parse;

/// A folder in the temporary folder, removed at the end of the test. It
/// holds the logs in `logs/` and an invented project in `work/shop/`:
///
/// - `packages/app/src`, `apps/web` and `docs`: folders of the project;
/// - `vendor/lib`: another repository, with a `.git` folder;
/// - `worktrees/feature`: a worktree, with a `.git` file;
/// - `work/other`: a folder out of the project.
struct Project {
    base: PathBuf,
}

impl Project {
    fn new(name: &str) -> Project {
        let base = std::env::temp_dir().join(format!(
            "yourowneval-root-folder-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let project = Project { base };
        for folder in [
            "logs",
            "work/shop/packages/app/src",
            "work/shop/apps/web",
            "work/shop/docs",
            "work/shop/vendor/lib/.git",
            "work/shop/vendor/lib/src",
            "work/shop/worktrees/feature",
            "work/other",
        ] {
            fs::create_dir_all(project.base.join(folder)).unwrap();
        }
        fs::write(
            project.base.join("work/shop/worktrees/feature/.git"),
            "gitdir: ../../.git/worktrees/feature\n",
        )
        .unwrap();
        project
    }

    /// The folder as the logs write it.
    fn folder(&self, relative: &str) -> String {
        let path = self.base.join("work").join(relative);
        path.to_string_lossy().into_owned()
    }

    /// The folder as a command of Git Bash or of a Unix shell names it.
    fn in_command(&self, relative: &str) -> String {
        bash_path(&self.base.join("work").join(relative))
    }

    fn write(&self, relative: &str, lines: &[Value]) {
        let path = self.base.join("logs").join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        fs::write(path, text).unwrap();
    }

    fn logs(&self) -> Logs {
        let now = UNIX_EPOCH + Duration::from_millis(Timestamp::parse(&time(59)).unwrap().0 as u64);
        read(&self.base.join("logs"), 30, now).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// `C:\a\b` becomes `/c/a/b`, as Git Bash writes it.
fn bash_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    match text.as_bytes() {
        [letter, b':', ..] if letter.is_ascii_alphabetic() => {
            format!("/{}{}", (*letter as char).to_ascii_lowercase(), &text[2..])
        }
        _ => text,
    }
}

const TEXT: &str = "Run commands from the repo root.";

const RULES: &str = r#"
[[rule]]
id = "run-from-root"
label = "Run commands from the root"
text = "Run commands from the repo root."
type = "root_folder"
"#;

fn time(minute: u32) -> String {
    format!("2026-12-01T10:{minute:02}:00.000Z")
}

/// A rule file that holds the rule, given to the agent of the log.
fn instructions(uuid: &str, minute: u32, cwd: &str, files: &[(String, &str)]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|(path, kind)| json!({"path": path, "type": kind, "content": format!("- {TEXT}\n")}))
        .collect();
    json!({"type": "attachment", "uuid": uuid, "timestamp": time(minute), "sessionId": "s1",
        "cwd": cwd, "attachment": {"type": "instructions", "files": files}})
}

fn bash(uuid: &str, minute: u32, cwd: Option<&str>, command: &str) -> Value {
    let mut record = json!({"type": "assistant", "uuid": uuid, "timestamp": time(minute),
        "sessionId": "s1", "version": "2.1.340",
        "message": {"model": "claude-opus-5-5", "content": [{"type": "tool_use",
            "id": format!("tool-{uuid}"), "name": "Bash", "input": {"command": command}}]}});
    if let Some(cwd) = cwd {
        record["cwd"] = json!(cwd);
    }
    record
}

/// What each Bash call gave, in order: `followed`, `broken: <what>` or
/// `not a check`. Each call is in its own session file, with the rule file
/// at the root of the project.
fn outcomes(project: &Project, rules: &str, calls: &[(&str, &str)]) -> Vec<String> {
    let root = project.folder("shop");
    let rule_file = (format!("{root}/CLAUDE.md"), "Project");
    calls
        .iter()
        .map(|(cwd, command)| {
            let cwd = project.folder(&format!("shop/{cwd}"));
            project.write(
                "-work-shop/s1.jsonl",
                &[
                    instructions("u1", 0, &root, std::slice::from_ref(&rule_file)),
                    bash("u2", 1, Some(&cwd), command),
                ],
            );
            outcome(project, rules)
        })
        .collect()
}

fn outcome(project: &Project, rules: &str) -> String {
    outcome_with_home(project, rules, None)
}

/// Same as [`outcome`], with the home folder of the computer.
fn outcome_with_home(project: &Project, rules: &str, home: Option<&str>) -> String {
    let rules = parse(rules).unwrap().rules;
    let logs = project.logs();
    let results = check(&rules, &logs.events, home);
    describe(&results[0])
}

fn describe(result: &RuleResult) -> String {
    let checks: usize = result.groups.values().map(|c| c.checks).sum();
    match (checks, result.breaks.as_slice()) {
        (0, _) => "not a check".to_string(),
        (_, []) => "followed".to_string(),
        (_, [found]) => format!("broken: {}{}{}", found.before, found.matched, found.after),
        (_, many) => format!("{} breaks", many.len()),
    }
}

#[test]
fn each_call_gives_one_result() {
    let project = Project::new("results");
    let root = project.in_command("shop");
    let other = project.in_command("other");
    let calls: Vec<(&str, String, &str)> = vec![
        // At the root.
        ("", "npm test".into(), "followed"),
        ("", format!("cd {root} && npm test"), "followed"),
        ("", "cd ./ && npm test".into(), "followed"),
        (
            "",
            "cd \"$(git rev-parse --show-toplevel)\" && npm test".into(),
            "followed",
        ),
        // Back to the root from below.
        ("packages/app", format!("cd {root} && npm test"), "followed"),
        ("packages/app", "cd ../.. && npm test".into(), "followed"),
        (
            "packages/app",
            "cd \"$(git rev-parse --show-toplevel)\" && npm test".into(),
            "followed",
        ),
        // Below the root.
        (
            "",
            "cd packages/app && npm test".into(),
            "broken: cd packages/app",
        ),
        (
            "",
            format!("cd {root}/packages/app && npm test"),
            "broken: cd packages/app",
        ),
        (
            "",
            "cd ../shop/packages && ls".into(),
            "broken: cd packages",
        ),
        (
            "",
            "pushd packages/app && npm test && popd".into(),
            "broken: pushd packages/app",
        ),
        // In a subshell.
        (
            "",
            "(cd packages/app && npm test)".into(),
            "broken: cd packages/app",
        ),
        ("", "bash -c \"cd docs && make\"".into(), "broken: cd docs"),
        // A subshell ends with its folder.
        (
            "",
            format!("(cd {other} && ls); cd docs"),
            "broken: cd docs",
        ),
        ("", format!("(cd {other} && ls); npm test"), "not a check"),
        // Two cd in one call are one break, the first.
        ("", "cd packages && cd ..".into(), "broken: cd packages"),
        (
            "",
            "cd packages && cd app && npm test".into(),
            "broken: cd packages",
        ),
        // Each cd starts from the folder of the one before it.
        (
            "packages",
            "cd app && npm test".into(),
            "broken: cd packages/app",
        ),
        // The shell is already below: the cd before was the break.
        ("packages/app", "npm test".into(), "not a check"),
        // Out of the project, or not known.
        ("", format!("cd {other} && ls"), "not a check"),
        ("", "cd /".into(), "not a check"),
        ("", "cd - && npm test".into(), "not a check"),
        ("", "cd \"$DIR\" && npm test".into(), "not a check"),
        ("", "cd && ls".into(), "not a check"),
        ("", "cd ~/work && ls".into(), "not a check"),
        // A known break counts, even when a later cd is not known.
        (
            "",
            "cd packages/app && cd \"$DIR\"".into(),
            "broken: cd packages/app",
        ),
        // Another repository, a worktree and a folder that is gone.
        ("", "cd vendor/lib && make".into(), "not a check"),
        ("", "cd vendor/lib/src && make".into(), "not a check"),
        ("", "cd worktrees/feature && make".into(), "not a check"),
        ("", "cd packages/gone && ls".into(), "not a check"),
        // These run from the root.
        ("", "git -C packages/app status".into(), "followed"),
        ("", "npm --prefix packages/app test".into(), "followed"),
        ("", "cat packages/app/package.json".into(), "followed"),
        ("", "echo cd packages".into(), "followed"),
    ];
    let wanted: Vec<String> = calls
        .iter()
        .map(|(cwd, command, _)| format!("{cwd} | {command} => "))
        .zip(calls.iter().map(|(_, _, want)| want.to_string()))
        .map(|(call, want)| call + &want)
        .collect();
    let given: Vec<(&str, &str)> = calls.iter().map(|(c, m, _)| (*c, m.as_str())).collect();
    let found: Vec<String> = calls
        .iter()
        .map(|(cwd, command, _)| format!("{cwd} | {command} => "))
        .zip(outcomes(&project, RULES, &given))
        .map(|(call, got)| call + &got)
        .collect();
    assert_eq!(found, wanted);
}

#[test]
fn only_the_folders_of_the_rule_count() {
    let project = Project::new("folders");
    let rules = r#"
[[rule]]
id = "never-cd-into-packages"
label = "Never cd into packages"
text = "Run commands from the repo root."
type = "root_folder"
folders = ["packages/**"]
"#;
    let found = outcomes(
        &project,
        rules,
        &[
            ("", "cd packages/app && npm test"),
            ("", "cd packages && ls"),
            ("", "cd docs && make"),
            ("", "npm test"),
        ],
    );
    assert_eq!(
        found,
        [
            "broken: cd packages/app",
            "broken: cd packages",
            "not a check",
            "followed"
        ]
    );
}

#[test]
fn a_record_without_a_folder_is_not_an_error() {
    let project = Project::new("no-cwd");
    let root = project.folder("shop");
    project.write(
        "-work-shop/s1.jsonl",
        &[
            instructions("u1", 0, &root, &[(format!("{root}/CLAUDE.md"), "Project")]),
            // The folder before the call is not known.
            bash("u2", 1, None, "npm test"),
            bash("u3", 2, None, "cd packages && ls"),
            // A path from the root of the disk is known.
            bash(
                "u4",
                3,
                None,
                &format!("cd {}/docs && make", project.in_command("shop")),
            ),
        ],
    );
    let rules = parse(RULES).unwrap().rules;
    let logs = project.logs();
    assert!(logs.warnings.is_empty());
    let result = &check(&rules, &logs.events, None)[0];
    let checks: usize = result.groups.values().map(|c| c.checks).sum();
    assert_eq!(checks, 1);
    assert_eq!(result.breaks.len(), 1);
    assert_eq!(result.breaks[0].matched, "cd docs");
}

/// Writes one session with the rule files given, then the calls, and gives
/// the result of each call.
fn session(
    project: &Project,
    first_cwd: &str,
    files: &[(String, &str)],
    calls: &[(&str, &str)],
) -> Vec<String> {
    let mut found = Vec::new();
    for (cwd, command) in calls {
        project.write(
            "-work-shop/s1.jsonl",
            &[
                instructions("u1", 0, &project.folder(first_cwd), files),
                bash("u2", 1, Some(&project.folder(cwd)), command),
            ],
        );
        found.push(outcome(project, RULES));
    }
    found
}

#[test]
fn a_rule_file_in_a_parent_folder_gives_its_folder_as_the_root() {
    let project = Project::new("parent");
    let file = (format!("{}/CLAUDE.md", project.folder("")), "Project");
    let found = session(
        &project,
        "shop",
        &[file],
        &[
            ("", "cd shop && ls"),
            ("shop", "npm test"),
            ("shop", "cd .. && ls"),
        ],
    );
    assert_eq!(found, ["broken: cd shop", "not a check", "followed"]);
}

#[test]
fn a_rule_file_in_claude_gives_the_folder_above() {
    let project = Project::new("dot-claude");
    let root = project.folder("shop");
    for path in [
        format!("{root}/.claude/CLAUDE.md"),
        format!("{root}/.claude/rules/commands.md"),
    ] {
        let found = session(
            &project,
            "shop",
            &[(path, "Project")],
            &[
                ("shop", "cd packages/app && npm test"),
                ("shop", "npm test"),
            ],
        );
        assert_eq!(found, ["broken: cd packages/app", "followed"]);
    }
}

#[test]
fn the_deepest_rule_file_that_holds_the_folder_gives_the_root() {
    let project = Project::new("deepest");
    let root = project.folder("shop");
    let files = [
        (format!("{root}/CLAUDE.md"), "Project"),
        (format!("{root}/packages/app/CLAUDE.md"), "Project"),
    ];
    let found = session(
        &project,
        "shop",
        &files,
        &[
            ("shop/packages/app", "cd src && make"),
            ("shop/packages/app", "make"),
            ("shop", "cd docs && make"),
            ("shop", "make"),
        ],
    );
    assert_eq!(
        found,
        ["broken: cd src", "followed", "broken: cd docs", "followed"]
    );
}

#[test]
fn a_global_rule_file_gives_the_first_folder_of_the_session() {
    let project = Project::new("global");
    let file = ("/home/me/.claude/CLAUDE.md".to_string(), "User");
    let shop = project.in_command("shop");
    let found = session(
        &project,
        "shop/packages",
        &[file],
        &[
            ("shop/packages", "cd app && npm test"),
            ("shop/packages", "npm test"),
            ("shop/packages", &format!("cd {shop} && npm test")),
        ],
    );
    assert_eq!(found, ["broken: cd app", "followed", "not a check"]);
}

#[test]
fn a_subagent_uses_the_first_folder_of_its_session() {
    let project = Project::new("subagent");
    let root = project.folder("shop");
    let app = project.folder("shop/packages/app");
    let global = [("/home/me/.claude/CLAUDE.md".to_string(), "User")];
    project.write(
        "-work-shop/s1.jsonl",
        &[instructions("u1", 0, &root, &global)],
    );
    project.write(
        "-work-shop/s1/subagents/agent-a.jsonl",
        &[
            instructions("u2", 1, &app, &global),
            bash("u3", 2, Some(&app), "npm test"),
            bash(
                "u4",
                3,
                Some(&app),
                &format!("cd {} && npm test", project.in_command("shop")),
            ),
            bash("u5", 4, Some(&root), "cd docs && make"),
        ],
    );
    let rules = parse(RULES).unwrap().rules;
    let logs = project.logs();
    let result = &check(&rules, &logs.events, None)[0];
    let checks: usize = result.groups.values().map(|c| c.checks).sum();
    assert_eq!(checks, 2, "the call in packages/app is not a check");
    assert_eq!(result.breaks.len(), 1);
    assert!(result.breaks[0].subagent);
    assert_eq!(result.breaks[0].matched, "cd docs");
}

#[test]
fn a_rule_that_was_not_loaded_does_not_count() {
    let project = Project::new("not-loaded");
    let root = project.folder("shop");
    project.write(
        "-work-shop/s1.jsonl",
        &[
            json!({"type": "attachment", "uuid": "u1", "timestamp": time(0), "sessionId": "s1",
                "cwd": root, "attachment": {"type": "instructions", "files": []}}),
            bash("u2", 1, Some(&root), "cd docs && make"),
        ],
    );
    assert_eq!(outcome(&project, RULES), "not a check");
}

#[test]
fn the_home_folder_is_read_when_it_is_given() {
    let project = Project::new("home");
    // The home folder holds `shop/`, the root, and `other/`.
    let home = project.folder("");
    let home = home.trim_end_matches(['/', '\\']);
    let root = project.folder("shop");
    let rule_file = (format!("{root}/CLAUDE.md"), "Project");
    let calls = [
        ("", "cd ~/shop && npm test", "followed"),
        ("packages/app", "cd ~/shop && npm test", "followed"),
        ("packages/app", "cd $HOME/shop && npm test", "followed"),
        ("packages/app", "cd \"$HOME/shop\" && npm test", "followed"),
        ("packages/app", "cd ${HOME}/shop && npm test", "followed"),
        // Home is out of the project, so the call is not a check.
        ("packages/app", "cd && cd shop && npm test", "not a check"),
        (
            "",
            "cd ~/shop/packages/app && npm test",
            "broken: cd packages/app",
        ),
        ("", "cd \"$HOME/shop/docs\" && make", "broken: cd docs"),
        ("", "cd ${HOME}/shop/apps/web && ls", "broken: cd apps/web"),
        ("", "cd ~ && cd shop/docs && make", "broken: cd docs"),
        ("", "cd && cd shop/docs && make", "broken: cd docs"),
        ("", "(cd ~/shop/docs && make)", "broken: cd docs"),
        // Out of the project.
        ("", "cd ~ && ls", "not a check"),
        ("", "cd ~/other && ls", "not a check"),
        ("", "cd && ls", "not a check"),
        // Another repository and a folder that is gone, as before.
        ("", "cd ~/shop/vendor/lib && make", "not a check"),
        ("", "cd ~/shop/packages/gone && ls", "not a check"),
        // Not the home folder.
        ("", "cd \"~/shop\" && npm test", "not a check"),
        ("", "cd ~me/shop && npm test", "not a check"),
        ("", "cd $WORK/shop && npm test", "not a check"),
        ("", "cd $HOME/$NAME && npm test", "not a check"),
    ];
    let mut wanted = Vec::new();
    let mut found = Vec::new();
    for (cwd, command, want) in calls {
        let cwd = project.folder(&format!("shop/{cwd}"));
        project.write(
            "-work-shop/s1.jsonl",
            &[
                instructions("u1", 0, &root, std::slice::from_ref(&rule_file)),
                bash("u2", 1, Some(&cwd), command),
            ],
        );
        wanted.push(format!("{command} => {want}"));
        found.push(format!(
            "{command} => {}",
            outcome_with_home(&project, RULES, Some(home))
        ));
    }
    assert_eq!(found, wanted);
}

#[test]
fn without_the_home_folder_a_call_that_needs_it_is_not_a_check() {
    let project = Project::new("no-home");
    let root = project.folder("shop");
    let rule_file = (format!("{root}/CLAUDE.md"), "Project");
    for command in [
        "cd ~/shop && npm test",
        "cd $HOME/shop/docs && make",
        "cd && cd shop/docs && make",
    ] {
        project.write(
            "-work-shop/s1.jsonl",
            &[
                instructions("u1", 0, &root, std::slice::from_ref(&rule_file)),
                bash("u2", 1, Some(&root), command),
            ],
        );
        assert_eq!(outcome(&project, RULES), "not a check", "{command}");
    }
    // A known break before it still counts.
    project.write(
        "-work-shop/s1.jsonl",
        &[
            instructions("u1", 0, &root, std::slice::from_ref(&rule_file)),
            bash("u2", 1, Some(&root), "cd docs && cd ~/shop"),
        ],
    );
    assert_eq!(outcome(&project, RULES), "broken: cd docs");
}
