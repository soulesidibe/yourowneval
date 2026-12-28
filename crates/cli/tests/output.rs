//! The output of each command for invented logs: the numbers of the rules,
//! the sections, the steps of "Next", and the width of each line.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use unicode_width::UnicodeWidthStr;

struct FakeHome {
    path: PathBuf,
}

impl FakeHome {
    fn new(name: &str) -> FakeHome {
        let path = std::env::temp_dir().join(format!(
            "yourowneval-output-{}-{}",
            std::process::id(),
            name
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("eval")).unwrap();
        FakeHome { path }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_yourowneval"))
            .args(args)
            .env("HOME", &self.path)
            .env("USERPROFILE", &self.path)
            .env("YOUROWNEVAL_HOME", self.path.join("eval"))
            .env("CLAUDE_CONFIG_DIR", self.path.join("claude"))
            .env_remove("NO_COLOR")
            .current_dir(&self.path)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{args:?}");
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn error(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert_eq!(output.stdout, b"", "{args:?}");
        String::from_utf8(output.stderr).unwrap()
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.path.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for FakeHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Two rules with the same check, a common check, a rule with an id made of
/// digits, and twelve rules that are not checked.
fn rules_toml() -> String {
    let mut text = String::from(
        r#"[[rule]]
id = "no-npx"
label = "Never use npx"
text = "Never use npx, use pnpm."
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "no-em-dash"
label = "No em dashes in replies"
type = "reply_text"
forbidden = ["\u2014"]

[[rule]]
id = "2"
label = "Do not edit dist"
text = "Do not edit files in dist."
type = "protected_files"
files = ["dist/**"]

[[rule]]
id = "never-npx"
label = "Do not run npx"
text = "Do not run npx."
type = "forbidden_command"
commands = ["npx"]

[[judgment]]
text = "Keep functions short."

[[judgment]]
text = "Write the name of a `component` as a noun, and put the file in the components folder of the page."
"#,
    );
    for n in 7..=16 {
        text.push_str(&format!(
            "\n[[judgment]]\ntext = \"**Rule** number {n}.\"\n"
        ));
    }
    text
}

const CLAUDE_MD: &str =
    "- Never use npx, use pnpm.\\n- Do not run npx.\\n- Do not edit files in dist.\\n";

/// The logs of one session and of its subagent, at `time(minute)`.
fn write_logs(home: &FakeHome, time: impl Fn(u64) -> String) {
    let record = |minute: u64, model: &str, uuid: &str, content: &str| {
        format!(
            "{{\"type\":\"assistant\",\"uuid\":\"{uuid}\",\"timestamp\":\"{}\",\"sessionId\":\"s1\",\
             \"version\":\"2.1.330\",\"message\":{{\"model\":\"{model}\",\"content\":[{content}]}}}}\n",
            time(minute)
        )
    };
    let rules = |minute: u64, uuid: &str| {
        format!(
            "{{\"type\":\"attachment\",\"uuid\":\"{uuid}\",\"timestamp\":\"{}\",\"sessionId\":\"s1\",\
             \"attachment\":{{\"type\":\"instructions\",\"files\":[{{\"path\":\"/work/app/CLAUDE.md\",\
             \"type\":\"Project\",\"content\":\"{CLAUDE_MD}\"}}]}}}}\n",
            time(minute)
        )
    };
    let bash = |id: &str, command: &str| {
        format!(
            "{{\"type\":\"tool_use\",\"id\":\"{id}\",\"name\":\"Bash\",\"input\":{{\"command\":\"{command}\"}}}}"
        )
    };
    let opus = "claude-opus-5-5";
    let main = [
        rules(0, "r1"),
        record(1, opus, "a1", &bash("t1", "cd /work/app && npx vitest run")),
        record(2, opus, "a2", &bash("t2", "pnpm test")),
        record(
            3,
            opus,
            "a3",
            "{\"type\":\"text\",\"text\":\"Done \u{2014} all tests pass.\"}",
        ),
        record(
            4,
            opus,
            "a4",
            "{\"type\":\"tool_use\",\"id\":\"t4\",\"name\":\"Edit\",\"input\":\
             {\"file_path\":\"/work/app/src/main.rs\",\"old_string\":\"a\",\"new_string\":\"b\"}}",
        ),
    ]
    .concat();
    let sonnet = "claude-sonnet-5-6";
    let sub = [
        rules(5, "r2"),
        record(6, sonnet, "b1", &bash("t5", "npx jest")),
        record(
            7,
            sonnet,
            "b2",
            "{\"type\":\"text\",\"text\":\"Found it.\"}",
        ),
    ]
    .concat();
    home.write("claude/projects/-work-app/s1.jsonl", &main);
    home.write(
        "claude/projects/-work-app/s1/subagents/agent-a1.jsonl",
        &sub,
    );
}

/// The logs are from 2026-12-01, so the tests read every day up to now and
/// do not depend on the date.
const ALL: [&str; 2] = ["--days", "36500"];

fn home(name: &str) -> FakeHome {
    let home = FakeHome::new(name);
    home.write("eval/rules.toml", &rules_toml());
    write_logs(&home, |minute| format!("2026-12-01T09:{minute:02}:00.000Z"));
    home
}

fn with_days<'a>(args: &[&'a str]) -> Vec<&'a str> {
    args.iter().copied().chain(ALL).collect()
}

const REPORT: &str = "\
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
  See the 12 unchecked rules      yourowneval rules
";

const TOTALS: &str = "\
All saved weeks: 2026-W49

BROKEN                                           main agent     subagents
  1  Never use npx                               1 of 2         1 of 1
       Same check as rule 4
       claude-opus-5-5 (0 of 1 week counts)      1 of 2         no check
       claude-sonnet-5-6 (0 of 1 week counts)    no check       1 of 1
       Needs 5 more weeks on claude-opus-5-5 before a comparison.
       Needs 5 more weeks on claude-sonnet-5-6 before a comparison.
  4  Do not run npx                              1 of 2         1 of 1
       Same check as rule 1
       claude-opus-5-5 (0 of 1 week counts)      1 of 2         no check
       claude-sonnet-5-6 (0 of 1 week counts)    no check       1 of 1
       Needs 5 more weeks on claude-opus-5-5 before a comparison.
       Needs 5 more weeks on claude-sonnet-5-6 before a comparison.
  2  No em dashes in replies (common check)      1 of 1         0 of 1
       claude-opus-5-5 (0 of 1 week counts)      1 of 1         no check
       claude-sonnet-5-6 (0 of 1 week counts)    no check       0 of 1
       Needs 5 more weeks on claude-opus-5-5 before a comparison.
       Needs 5 more weeks on claude-sonnet-5-6 before a comparison.

NOT ENOUGH DATA
  3  Do not edit dist                            0 of 1         no check
       claude-opus-5-5 (0 of 1 week counts)      0 of 1         no check

1 of 2 means 1 break in 2 checks.
A common check is not in your rule files. Claude was never told it.
A week counts for a comparison when it has at least 20 checks.
";

const RULES: &str = "\
CHECKED (4)
  1  Never use npx                               commands
  2  No em dashes in replies                     replies
  3  Do not edit dist                            file edits
  4  Do not run npx                              commands

NOT CHECKED YET (12)
   5  Keep functions short.
   6  Write the name of a component as a noun, and put the file in the...
   7  Rule number 7.
   8  Rule number 8.
   9  Rule number 9.
  10  Rule number 10.
  11  Rule number 11.
  12  Rule number 12.
  13  Rule number 13.
  14  Rule number 14.

Next
  List all of them                yourowneval rules --all
  Read a rule in full             yourowneval show 6
  Check more rules                yourowneval prompt
";

const RULES_ALL: &str = "\
CHECKED (4)
  1  Never use npx                               commands
  2  No em dashes in replies                     replies
  3  Do not edit dist                            file edits
  4  Do not run npx                              commands

NOT CHECKED YET (12)
   5  Keep functions short.
   6  Write the name of a component as a noun, and put the file in the...
   7  Rule number 7.
   8  Rule number 8.
   9  Rule number 9.
  10  Rule number 10.
  11  Rule number 11.
  12  Rule number 12.
  13  Rule number 13.
  14  Rule number 14.
  15  Rule number 15.
  16  Rule number 16.

Next
  Read a rule in full             yourowneval show 6
  Check more rules                yourowneval prompt
";

const RULES_FULL: &str = "\
CHECKED (4)
  1  Never use npx                               commands
       Id: no-npx
       Never use npx, use pnpm.
  2  No em dashes in replies                     replies
       Id: no-em-dash
       A common check, not from a rule file.
  3  Do not edit dist                            file edits
       Id: 2
       Do not edit files in dist.
  4  Do not run npx                              commands
       Id: never-npx
       Do not run npx.

NOT CHECKED YET (12)
   5  Keep functions short.
   6  Write the name of a `component` as a noun, and put the file in the components folder of the page.
   7  **Rule** number 7.
   8  **Rule** number 8.
   9  **Rule** number 9.
  10  **Rule** number 10.
  11  **Rule** number 11.
  12  **Rule** number 12.
  13  **Rule** number 13.
  14  **Rule** number 14.
  15  **Rule** number 15.
  16  **Rule** number 16.
";

const SHOW_NPX: &str = "\
1  Never use npx
Ids: no-npx (1), never-npx (4). These rules check the same thing.
Last 36,500 days: 2 breaks in 3 checks. Newest first.

2026-12-01 09:06:00 UTC  claude-sonnet-5-6  subagent
  npx jest

2026-12-01 09:01:00 UTC  claude-opus-5-5  main agent
  cd /work/app && npx vitest run
";

const SHOW_UNCHECKED: &str = "\
Rule 6 is not checked yet. Here is its full text:

Write the name of a `component` as a noun, and put the file in the components folder of the page.
";

#[test]
fn the_full_output_of_each_command() {
    let home = home("full");
    assert_eq!(home.ok(&ALL), REPORT);
    assert_eq!(home.ok(&with_days(&["report"])), REPORT);
    assert_eq!(home.ok(&["report", "--all"]), TOTALS);
    assert_eq!(home.ok(&["rules"]), RULES);
    assert_eq!(home.ok(&["rules", "--all"]), RULES_ALL);
    assert_eq!(home.ok(&["rules", "--full"]), RULES_FULL);
    assert_eq!(home.ok(&with_days(&["show", "1"])), SHOW_NPX);
    assert_eq!(home.ok(&["show", "6"]), SHOW_UNCHECKED);
    assert_eq!(
        home.ok(&with_days(&["show", "3"])),
        "3  Do not edit dist\nId: 2\nNo break in the last 36,500 days, in 1 check.\n"
    );
}

#[test]
fn a_rule_has_the_same_number_in_each_command() {
    let home = home("numbers");
    let report = home.ok(&ALL);
    let rules = home.ok(&["rules"]);
    let totals = home.ok(&["report", "--all"]);
    for (number, label) in [
        (1, "Never use npx"),
        (2, "No em dashes in replies"),
        (3, "Do not edit dist"),
    ] {
        let line = format!("\n  {number}  {label}");
        assert!(report.contains(&line), "{report}");
        assert!(rules.contains(&line), "{rules}");
        assert!(totals.contains(&line), "{totals}");
        // The rule with the id 2 wins over the number 2, so its id is used.
        let wanted = if number == 2 {
            "no-em-dash".to_string()
        } else {
            number.to_string()
        };
        assert!(
            home.ok(&with_days(&["show", &wanted]))
                .starts_with(&format!("{number}  {label}\n")),
            "{number}"
        );
    }
    // The report joins the rules 1 and 4, and shows the number of the first.
    assert!(!report.contains("Do not run npx"), "{report}");
    assert!(rules.contains("\n  4  Do not run npx"), "{rules}");
    // Each number and each id of a joined rule shows the same breaks.
    for wanted in ["4", "no-npx", "never-npx"] {
        assert_eq!(home.ok(&with_days(&["show", wanted])), SHOW_NPX, "{wanted}");
    }
    // The number does not depend on the period.
    let short = home.ok(&["--days", "1"]);
    assert!(short.starts_with("Last 1 day, 0 sessions\n"), "{short}");
    assert_eq!(home.ok(&["rules"]), rules);
}

#[test]
fn show_finds_a_rule_by_its_number_or_its_id() {
    let home = home("show");
    // The id 2 wins over the number 2.
    let rule_3 = home.ok(&with_days(&["show", "3"]));
    assert_eq!(home.ok(&with_days(&["show", "2"])), rule_3);
    assert_eq!(
        home.ok(&with_days(&["show", "no-em-dash"])).lines().next(),
        Some("2  No em dashes in replies")
    );
    assert_eq!(
        home.ok(&["show", "5"]),
        "Rule 5 is not checked yet. Here is its full text:\n\nKeep functions short.\n"
    );
    for number in ["0", "17", "90"] {
        assert_eq!(
            home.error(&["show", number]),
            format!("No rule has the number {number}. See the numbers: yourowneval rules\n")
        );
    }
    assert_eq!(
        home.error(&["show", "no-tabs"]),
        "No rule has the id no-tabs in rules.toml.\n"
    );
}

#[test]
fn a_rule_that_is_not_checked_is_shown_without_reading_the_logs() {
    let home = home("unchecked");
    // A log that cannot be read stops each command that reads the logs.
    let projects = home.path.join("claude/projects");
    fs::remove_dir_all(&projects).unwrap();
    fs::write(&projects, "not a folder").unwrap();
    home.error(&["show", "1"]);
    assert_eq!(home.ok(&["show", "6"]), SHOW_UNCHECKED);
}

/// A time in the format of the logs, `minutes` before now.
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

/// The commands of the section "Next", as printed.
fn steps(text: &str) -> Vec<String> {
    let Some((_, next)) = text.split_once("\nNext\n") else {
        return Vec::new();
    };
    // The section ends at the first empty line.
    next.lines()
        .take_while(|line| !line.is_empty())
        .map(|line| {
            assert!(line.len() > 34, "{line}");
            line[34..].to_string()
        })
        .collect()
}

#[test]
fn each_step_of_next_works_as_printed() {
    let home = FakeHome::new("next");
    home.write("claude/CLAUDE.md", "- Never use npx, use pnpm.\n- Do not run npx.\n- Do not edit files in dist.\n- Keep functions short.\n- Write the name of a `component` as a noun, and put the file in the components folder of the page.\n");
    // Logs of the last hour, so that the default period finds them.
    write_logs(&home, |minute| minutes_ago(60 - minute));
    let init = home.ok(&["init", "--yes"]);
    let mut commands = steps(&init);
    assert_eq!(commands, ["yourowneval", "yourowneval show 5"], "{init}");
    let report = home.ok(&[]);
    let rules = home.ok(&["rules"]);
    commands.extend(steps(&report));
    commands.extend(steps(&rules));
    assert_eq!(commands.len(), 7, "{report}{rules}");
    for command in &commands {
        let args: Vec<&str> = command.split(' ').collect();
        assert_eq!(args[0], "yourowneval");
        let text = home.ok(&args[1..]);
        assert!(!text.is_empty(), "{command}");
        if command.contains("--card") {
            // With no answer, the picture is not written.
            assert!(text.ends_with("Nothing was written.\n"), "{text}");
        }
    }
    // The rule that init points to is the one that was cut.
    assert!(
        home.ok(&["show", "5"])
            .contains("the components folder of the page.\n")
    );
}

#[test]
fn no_line_is_longer_than_80_columns() {
    let labels = [
        "A very long label that goes on and on and does not stop anywhere soon at all",
        "لا تستخدم npx أبدا في أي مشروع من مشاريع الشركة لأن الأوامر تختلف كثيرا بين الأجهزة",
        "不要在生产环境中直接修改数据库的结构也不要删除任何表格或者任何数据和索引",
    ];
    let mut text = String::new();
    for n in 0..600 {
        let label = labels[n % 3];
        text.push_str(&format!(
            "[[rule]]\nid = \"rule-{n}\"\nlabel = \"{label}\"\ntext = \"{label} {n}\"\n\
             type = \"forbidden_command\"\ncommands = [\"npx{n}\"]\n\n\
             [[judgment]]\ntext = \"{label} {n} again\"\n\n"
        ));
    }
    let home = home("wide");
    home.write("eval/rules.toml", &text);
    for args in [
        &ALL[..],
        &["report", "--all"],
        &["rules"],
        &["rules", "--all"],
        &with_days(&["show", "1"]),
        &with_days(&["show", "600"]),
    ] {
        let out = home.ok(args);
        for line in out.lines() {
            assert!(line.width() <= 80, "{args:?}: {line}");
        }
    }
    assert!(home.ok(&["rules", "--all"]).contains("\n  1200  "));
}
