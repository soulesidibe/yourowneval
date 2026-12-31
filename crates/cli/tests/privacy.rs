//! No output may show a private part of the logs or of rules.toml. Each
//! private place holds its own secret word, so a failure tells which place
//! leaked.

mod support;

use std::fs;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use support::{To, below, links_permitted, symlink};

/// Each private place and its secret word.
const SECRETS: [(&str, &str); 16] = [
    ("folder name", "zebrafolder"),
    ("file name", "quokkafile"),
    ("cwd", "narwhalcwd"),
    ("branch", "axolotlbranch"),
    ("session number", "pangolinsession"),
    ("rule text", "wombatrule"),
    ("judgment text", "ibexjudgment"),
    ("protected path", "ocelotpath"),
    ("command", "capybaracommand"),
    ("reply", "lemurreply"),
    ("commit message", "tapirmessage"),
    ("damaged line", "jackaldamaged"),
    ("code of an edit", "civetcode"),
    ("agent name", "marmotagent"),
    ("file of an agent rule", "geckofile"),
    ("folder of a cd", "okapifolder"),
];

const RULES: &str = r#"[[rule]]
id = "no-npx"
label = "Never use npx"
text = "Never use npx, wombatrule"
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "no-src"
label = "Do not edit the sources"
text = "Do not edit the sources, wombatrule"
type = "protected_files"
files = ["/work/ocelotpath/**"]

[[rule]]
id = "no-tapir"
label = "No animal in commits"
text = "No animal in commits, wombatrule"
type = "commit_message"
forbidden = ["tapir"]

[[rule]]
id = "no-lemur"
label = "No animal in replies"
text = "No animal in replies, wombatrule"
type = "reply_text"
forbidden = ["lemur"]

[[rule]]
id = "no-civet"
label = "No animal in code"
text = "No animal in code, wombatrule"
type = "code_text"
forbidden = ['\bcivet\w*']
files = ["*.ts"]

[[rule]]
id = "by-agent"
label = "Some files only by one agent"
text = "Some files only by one agent, wombatrule"
type = "agent_files"
files = ["*.geckofile"]
agents = ["marmotagent"]

[[rule]]
id = "from-root"
label = "Run commands from the root"
text = "Run commands from the root, wombatrule"
type = "root_folder"
folders = ["okapifolder"]

[[judgment]]
text = "Keep ibexjudgment short."
"#;

const CLAUDE_MD: &str = "- Never use npx, wombatrule\\n- Do not edit the sources, wombatrule\\n\
    - No animal in commits, wombatrule\\n- No animal in replies, wombatrule\\n\
    - No animal in code, wombatrule\\n- Some files only by one agent, wombatrule\\n\
    - Run commands from the root, wombatrule\\n- Keep ibexjudgment short.\\n";

/// Yesterday in UTC, like `2026-12-30`, so that each record is always inside
/// the 30 days that `init` reads. Read once: all the records have one day.
static DAY: LazyLock<String> = LazyLock::new(|| {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let days = (now.as_secs() / 86_400) as i64 - 1;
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
    format!("{year:04}-{month:02}-{day:02}")
});

/// A record of session `pangolinsession`, with the fields that every record
/// of Claude Code has.
fn record(uuid: &str, minute: u32, body: &str) -> String {
    let day = &*DAY;
    format!(
        "{{\"uuid\":\"{uuid}\",\"timestamp\":\"{day}T09:{minute:02}:00.000Z\",\
         \"sessionId\":\"pangolinsession\",\"cwd\":\"/work/narwhalcwd\",\
         \"gitBranch\":\"axolotlbranch\",{body}}}\n"
    )
}

fn call(uuid: &str, minute: u32, name: &str, input: &str) -> String {
    record(
        uuid,
        minute,
        &format!(
            "\"type\":\"assistant\",\"version\":\"2.1.330\",\"message\":{{\"model\":\"claude-opus-5-5\",\
             \"content\":[{{\"type\":\"tool_use\",\"id\":\"t-{uuid}\",\"name\":\"{name}\",\"input\":{input}}}]}}"
        ),
    )
}

fn instructions(uuid: &str, minute: u32) -> String {
    record(
        uuid,
        minute,
        &format!(
            "\"type\":\"attachment\",\"attachment\":{{\"type\":\"instructions\",\"files\":[{{\
             \"path\":\"/work/narwhalcwd/CLAUDE.md\",\"type\":\"Project\",\"content\":\"{CLAUDE_MD}\"}}]}}"
        ),
    )
}

fn reply(uuid: &str, minute: u32) -> String {
    record(
        uuid,
        minute,
        "\"type\":\"assistant\",\"version\":\"2.1.330\",\"message\":{\"model\":\"claude-opus-5-5\",\
         \"content\":[{\"type\":\"text\",\"text\":\"Done, lemurreply.\"}]}",
    )
}

/// The main agent breaks each rule once and its log ends with a damaged
/// line. The folder of the project is `cwd`.
fn log(cwd: &str) -> String {
    [
        instructions("r1", 0),
        call("a1", 1, "Bash", r#"{"command":"npx capybaracommand"}"#),
        call(
            "a2",
            2,
            "Edit",
            r#"{"file_path":"/work/ocelotpath/main.rs","old_string":"a","new_string":"b"}"#,
        ),
        call(
            "a3",
            3,
            "Bash",
            r#"{"command":"git commit -m \"tapirmessage\""}"#,
        ),
        reply("a4", 4),
        call(
            "a6",
            5,
            "Edit",
            r#"{"file_path":"/work/narwhalcwd/app.ts","old_string":"run();","new_string":"run(civetcode);"}"#,
        ),
        call(
            "a7",
            6,
            "Write",
            r#"{"file_path":"/work/narwhalcwd/app.geckofile","content":"x"}"#,
        ),
        call("a8", 7, "Bash", r#"{"command":"cd okapifolder && make"}"#),
        "{\"type\":\"assistant\",\"uuid\":\"a5\",\"text\":\"jackaldamaged\n".to_string(),
    ]
    .concat()
    .replace("/work/narwhalcwd", cwd)
}

/// A home folder with the logs and `rules`, removed at the end of the test.
struct Home {
    path: PathBuf,
}

impl Home {
    fn new(name: &str, rules: Option<&str>) -> Home {
        let path =
            std::env::temp_dir().join(format!("yourowneval-privacy-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        // A log file has the name of its session, so the file name is
        // tested on a subagent log.
        let project = path.join("claude/projects/-work-zebrafolder");
        let subagents = project.join("pangolinsession/subagents");
        fs::create_dir_all(&subagents).unwrap();
        // A root_folder rule counts a cd only into a folder that exists, so
        // the folder of the project is a real one.
        let cwd = path.join("work/narwhalcwd");
        fs::create_dir_all(cwd.join("okapifolder")).unwrap();
        let cwd = serde_json::to_string(cwd.to_str().unwrap()).unwrap();
        let log = log(&cwd[1..cwd.len() - 1]);
        fs::write(project.join("pangolinsession.jsonl"), log).unwrap();
        fs::write(
            subagents.join("agent-quokkafile.jsonl"),
            instructions("r2", 5).replace("/work/narwhalcwd", &cwd[1..cwd.len() - 1])
                + &reply("b1", 6),
        )
        .unwrap();
        fs::create_dir_all(path.join("eval")).unwrap();
        if let Some(rules) = rules {
            fs::write(path.join("eval/rules.toml"), rules).unwrap();
        }
        Home { path }
    }

    /// The standard output and the standard error together.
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
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn assert_private(args: &[&str], text: &str) {
    for (place, word) in SECRETS {
        assert!(
            !text.contains(word),
            "args {args:?} show the {place}: {text}"
        );
    }
    assert!(
        !text.contains("/work/"),
        "args {args:?} show a path: {text}"
    );
}

const ALL: [&str; 2] = ["--days", "36500"];

const IDS: [&str; 7] = [
    "no-npx",
    "no-src",
    "no-tapir",
    "no-lemur",
    "no-civet",
    "by-agent",
    "from-root",
];

/// The outputs that are made to be shared.
const OUTPUTS: [&[&str]; 5] = [
    &[],
    &["report"],
    &["report", "--markdown"],
    &["report", "--json"],
    &["report", "--all"],
];

#[test]
fn outputs_show_no_private_part() {
    let home = Home::new("outputs", Some(RULES));
    for args in OUTPUTS {
        let args = [args, &ALL[..]].concat();
        let text = home.run(&args);
        assert_private(&args, &text);
    }

    // The logs were read and each rule was broken, so the outputs had each
    // secret word in front of them.
    let json = home.run(&["report", "--json", "--days", "36500"]);
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["sessions"], 1);
    assert_eq!(value["skipped"]["damaged_lines"], 1, "{json}");
    for rule in value["rules"].as_array().unwrap() {
        assert_eq!(rule["counts"][0]["breaks"], 1, "{json}");
    }

    // The saved totals stay on the disk long after the logs, so they hold
    // no private part either, and the breaks were saved.
    let totals = fs::read_to_string(home.path.join("eval/totals.json")).unwrap();
    assert_private(&["totals.json"], &totals);
    let value: serde_json::Value = serde_json::from_str(&totals).unwrap();
    for id in IDS {
        assert_eq!(value["rules"][id]["weeks"][0]["breaks"], 1, "{totals}");
    }
    // Only the totals of the rules and their versions.
    let allowed = [
        "schema",
        "rules",
        "version",
        "weeks",
        "week",
        "model",
        "agent",
        "checks",
        "breaks",
        "sessions",
        "sessions_with_break",
        "claude_code_versions",
        "effort_levels",
        "no-npx",
        "no-src",
        "no-tapir",
        "no-lemur",
        "no-civet",
        "by-agent",
        "from-root",
    ];
    for key in keys(&value) {
        assert!(
            allowed.contains(&key.as_str()),
            "totals.json has {key}: {totals}"
        );
    }
}

/// The card lists every word of its SVG before it writes the PNG: a test
/// beside the card checks that the SVG draws these words and no other.
#[test]
fn card_shows_no_private_part() {
    let home = Home::new("card", Some(RULES));
    let file = home.path.join("card.png");
    let file = file.to_str().unwrap();
    for style in ["hooks", "lines", "score"] {
        for light in [&[][..], &["--light"][..]] {
            card_of_style(&home, file, &[&["--style", style][..], light].concat());
        }
    }
}

fn card_of_style(home: &Home, file: &str, style: &[&str]) {
    let mut words = String::new();
    for args in [
        &["report", "--card", file][..],
        &["report", "--card", file, "--yes"][..],
    ] {
        let args = [args, style, &ALL[..]].concat();
        let text = home.run(&args);
        assert_private(&args, &text);
        words = text;
    }
    // Each rule was broken, so the logs were read. A label can be on two
    // lines, and some designs have room for four rules of the seven.
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let labels = [
        "Never use npx",
        "Do not edit the sources",
        "No animal in commits",
        "No animal in replies",
        "No animal in code",
        "Some files only by one agent",
        "Run commands from the root",
    ];
    let shown = labels.iter().filter(|label| words.contains(*label)).count();
    assert!(shown >= 4, "{words}");
    assert!(words.contains("No animal in code"), "{words}");

    // The PNG holds the pixels and nothing else: no text, time or other
    // metadata chunk.
    let png = fs::read(file).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let mut chunks = Vec::new();
    let mut at = 8;
    while at < png.len() {
        let length = u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]) as usize;
        chunks.push(String::from_utf8_lossy(&png[at + 4..at + 8]).into_owned());
        at += 12 + length;
    }
    assert_eq!(at, png.len());
    chunks.dedup();
    assert_eq!(chunks, ["IHDR", "IDAT", "IEND"]);
    assert_private(&["card.png"], &String::from_utf8_lossy(&png));
}

/// Every key of the objects in `value`.
fn keys(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Object(map) => map
            .iter()
            .flat_map(|(key, value)| std::iter::once(key.clone()).chain(keys(value)))
            .collect(),
        serde_json::Value::Array(list) => list.iter().flat_map(keys).collect(),
        _ => Vec::new(),
    }
}

/// Each way that rules.toml can hold a secret word in a wrong value.
const WRONG_RULES: [&str; 11] = [
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"protected_files\"\nfiles = [\"/work/ocelotpath/***\"]\n",
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"protected_files\"\nfiles = \"/work/ocelotpath\"\n",
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"commit_message\"\nforbidden = [\"(tapirmessage\"]\n",
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"forbidden_command\"\ncommands = [\"-capybaracommand\"]\n",
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntext = 7\nwombatrule = \"Never wombatrule\"\n",
    "[[judgment]]\ntext = \"Keep ibexjudgment short.\n",
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"code_text\"\nforbidden = [\"(civetcode\"]\nfiles = [\"*.ts\"]\n",
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"code_text\"\nforbidden = [\"civetcode\"]\nfiles = [\"/work/ocelotpath/***\"]\n",
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"code_text\"\nforbidden = [\"civetcode\"]\nfiles = [\"*\"]\nwhere = \"civetcode\"\n",
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"agent_files\"\nfiles = [\"*.geckofile\"]\nagents = [\"marmotagent x\"]\n",
    "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"root_folder\"\nfolders = [\"okapifolder/***\"]\n",
];

#[test]
fn error_messages_show_no_private_part() {
    let commands: [&[&str]; 7] = [
        &[],
        &["report"],
        &["report", "--markdown"],
        &["report", "--json"],
        &["show", "no-npx"],
        &["rules"],
        &["init", "--yes"],
    ];
    for (n, rules) in WRONG_RULES.iter().enumerate() {
        let home = Home::new(&format!("wrong-{n}"), Some(rules));
        for args in commands {
            let args = [args, &ALL[..]].concat();
            let text = home.run(&args);
            assert!(text.contains("rules.toml"), "args {args:?}: {text}");
            assert_private(&args, &text);
        }
    }

    // No rules.toml, a rule that does not exist and logs that are not a
    // folder or do not exist.
    let home = Home::new("errors", None);
    let file = home
        .path
        .join("claude/projects/-work-zebrafolder/pangolinsession/subagents/agent-quokkafile.jsonl");
    let missing = home.path.join("claude/projects/-work-zebrafolder/none");
    for logs in [None, Some(&file), Some(&missing)] {
        for args in OUTPUTS
            .iter()
            .chain([&["show", "no-npx"][..], &["rules"]].iter())
        {
            let mut args = [args, &ALL[..]].concat();
            if let Some(logs) = logs {
                args.extend(["--logs", logs.to_str().unwrap()]);
            }
            let text = home.run(&args);
            assert!(!text.is_empty(), "args {args:?}");
            // The path that the user gave on the command line is theirs.
            let text = logs.map_or(text.clone(), |logs| {
                text.replace(logs.to_str().unwrap(), "")
            });
            assert_private(&args, &text);
        }
    }
    fs::write(home.path.join("eval/rules.toml"), RULES).unwrap();
    let args = ["show", "no-tabs", "--days", "36500"];
    assert_private(&args, &home.run(&args));
}

/// A link to a log folder that does not open is told without its name and
/// without its target.
#[test]
fn a_link_that_does_not_open_shows_no_name() {
    let home = Home::new("links", Some(RULES));
    if !links_permitted(&home.path) {
        return;
    }
    let projects = below(&home.path, "claude/projects");
    // `/work/hyenatarget/-work-zebrafolder`, with the separator of the
    // system.
    let root = Path::new(MAIN_SEPARATOR_STR);
    symlink(
        &below(root, "work/hyenatarget/-work-zebrafolder"),
        &projects.join("-work-hyenalink"),
        To::Folder,
    )
    .unwrap();
    symlink(
        &below(&home.path, "gone/jackaltarget"),
        &below(&projects, "-work-zebrafolder/jackallink"),
        To::Folder,
    )
    .unwrap();
    // show and init print the rule texts and the commands on purpose, so
    // only the words of the links are looked for in them.
    let commands: [&[&str]; 2] = [&["show", "no-npx"], &["init"]];
    for args in OUTPUTS.iter().chain(commands.iter()) {
        let args = [args, &ALL[..]].concat();
        let text = home.run(&args);
        if OUTPUTS.contains(&&args[..args.len() - 2]) {
            assert_private(&args, &text);
        }
        for word in ["hyena", "jackal", "gone"] {
            assert!(!text.contains(word), "args {args:?}: {text}");
        }
        if !args.contains(&"--json") {
            assert!(
                text.contains("2 linked log folders do not open"),
                "args {args:?}: {text}"
            );
        }
    }
}

/// `show` is the one command that prints the code of an edit, so that the
/// user can see the break. It is not made to be shared.
#[test]
fn only_show_prints_the_code_of_an_edit() {
    let home = Home::new("show-code", Some(RULES));
    let text = home.run(&["show", "no-civet", "--days", "36500"]);
    assert!(text.contains("civetcode"), "{text}");
}

/// The private places of the logs. The texts of the rules are the user's
/// own, and `init` and `prompt` show them on purpose.
fn assert_no_log_part(args: &[&str], text: &str) {
    for (place, word) in SECRETS {
        if place == "rule text" || place == "judgment text" {
            continue;
        }
        assert!(
            !text.contains(word),
            "args {args:?} show the {place}: {text}"
        );
    }
    assert!(
        !text.contains("/work/"),
        "args {args:?} show a path: {text}"
    );
}

#[test]
fn prompt_and_the_checks_of_claude_show_no_part_of_the_logs() {
    let home = Home::new("proposals", Some(RULES));
    let text = home.run(&["prompt"]);
    assert!(text.contains("proposals.toml"), "{text}");
    assert_no_log_part(&["prompt"], &text);

    let proposals = home.path.join("eval/proposals.toml");
    let entries = r#"[[rule]]
text = "Keep ibexjudgment short."
label = "Keep it short"
type = "forbidden_command"
commands = ["npx"]

[[rule]]
text = "A text that is not in rules.toml"
label = "Unknown"
type = "forbidden_command"
commands = ["npx"]

[[rule]]
text = "Keep ibexjudgment short."
label = "Wrong pattern"
type = "code_text"
forbidden = ["(civet"]
files = ["*.ts"]
"#;
    let commands: [&[&str]; 4] = [&["init"], &["init", "--yes"], &["rules"], &[]];
    for args in commands {
        fs::write(&proposals, entries).unwrap();
        let text = home.run(args);
        assert_no_log_part(args, &text);
        if args == ["init"] {
            // The logs were read: the proposed check counts the npx call.
            assert!(text.contains("Proposed by Claude"), "{text}");
            assert!(
                text.contains("Breaks in the last 30 days: 1 in 3"),
                "{text}"
            );
        }
    }

    // A damaged file shows no part of the logs either.
    fs::write(&proposals, "[[rule]\ntext = \"capybaracommand\n").unwrap();
    let commands: [&[&str]; 2] = [&["init"], &["init", "--yes"]];
    for args in commands {
        assert_no_log_part(args, &home.run(args));
    }
}
