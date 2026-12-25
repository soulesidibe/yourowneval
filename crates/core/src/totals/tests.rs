use std::fs;
use std::path::PathBuf;
use std::thread;

use super::*;
use crate::check::check;
use crate::logs::read;
use crate::rules::parse;

fn week(week: &str, checks: usize, breaks: usize) -> Week {
    Week {
        week: week.to_string(),
        model: "claude-opus-5-5".to_string(),
        agent: AgentKind::Main,
        checks,
        breaks,
        sessions: 1,
        sessions_with_break: usize::from(breaks > 0),
        claude_code_versions: vec!["2.1.330".to_string()],
        effort_levels: vec!["high".to_string()],
        other: Map::new(),
    }
}

fn rule(weeks: Vec<Week>) -> RuleTotals {
    RuleTotals {
        version: "a1".to_string(),
        weeks,
        other: Map::new(),
    }
}

#[test]
fn a_second_run_adds_nothing() {
    let mut totals = rule(vec![week("2026-W48", 30, 2)]);
    merge(&mut totals, vec![week("2026-W48", 30, 2)]);
    assert_eq!(totals, rule(vec![week("2026-W48", 30, 2)]));
}

#[test]
fn a_deleted_week_keeps_its_totals() {
    let mut totals = rule(vec![week("2026-W40", 30, 2), week("2026-W48", 5, 0)]);
    merge(&mut totals, vec![week("2026-W48", 9, 1)]);
    assert_eq!(
        totals,
        rule(vec![week("2026-W40", 30, 2), week("2026-W48", 9, 1)])
    );
}

#[test]
fn a_week_with_half_of_its_logs_keeps_the_larger_count() {
    let mut totals = rule(vec![week("2026-W48", 40, 1)]);
    // The other half had more breaks, but its count is smaller.
    merge(&mut totals, vec![week("2026-W48", 20, 6)]);
    assert_eq!(totals, rule(vec![week("2026-W48", 40, 1)]));

    // The breaks always come with their own checks, never added.
    merge(&mut totals, vec![week("2026-W48", 41, 0)]);
    assert_eq!(totals, rule(vec![week("2026-W48", 41, 0)]));
}

#[test]
fn each_model_and_agent_has_its_own_entry() {
    let mut totals = rule(vec![week("2026-W48", 10, 1)]);
    let mut sonnet = week("2026-W48", 3, 0);
    sonnet.model = "claude-sonnet-5-6".to_string();
    let mut subagent = week("2026-W48", 4, 0);
    subagent.agent = AgentKind::Subagent;
    merge(&mut totals, vec![sonnet.clone(), subagent.clone()]);
    assert_eq!(
        totals,
        rule(vec![week("2026-W48", 10, 1), subagent, sonnet])
    );
}

/// A tool folder in the temporary folder, removed at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, rules: &str) -> Folder {
        let path =
            std::env::temp_dir().join(format!("yourowneval-totals-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("rules.toml"), rules).unwrap();
        Folder(path)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }

    fn totals(&self) -> Totals {
        serde_json::from_str(&self.read(FILE)).unwrap()
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const RULES: &str = "# My rules\n[[rule]]\nid = \"no-npx\" # the first one\nlabel = \"Never use npx\"\n\
    type = \"forbidden_command\"\ncommands = [\"npx\"]\n";

fn version(folder: &Folder) -> String {
    let file = rules::read(&folder.0).unwrap();
    file.rules[0].version.clone().unwrap()
}

#[test]
fn a_rule_gets_a_version_and_keeps_it() {
    let folder = Folder::new("version", RULES);
    let saved = save(&folder.0, &[]).unwrap();
    let first = version(&folder);
    assert_eq!(first.len(), 16);
    assert_eq!(saved.totals.rules["no-npx"].version, first);
    // The comments of the user are kept.
    assert!(
        folder
            .read("rules.toml")
            .starts_with("# My rules\n[[rule]]\nid = \"no-npx\"\nversion = \"")
    );
    assert!(folder.read("rules.toml").contains("\" # the first one\n"));

    save(&folder.0, &[]).unwrap();
    assert_eq!(version(&folder), first);

    // A new label does not change what the rule looks for.
    let text = folder.read("rules.toml").replace("Never use npx", "No npx");
    fs::write(folder.0.join("rules.toml"), text).unwrap();
    save(&folder.0, &[]).unwrap();
    assert_eq!(version(&folder), first);
}

#[test]
fn a_rule_in_an_inline_table_gets_a_version() {
    let rules = "rule = [{ id = \"no-npx\", label = \"No npx\", type = \"forbidden_command\", \
                 commands = [\"npx\"] }]\n";
    let folder = Folder::new("inline", rules);
    save(&folder.0, &[]).unwrap();
    assert_eq!(version(&folder).len(), 16);
}

const LOG: &str = concat!(
    r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-01T09:00:00.000Z","sessionId":"s1","version":"2.1.330","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"npx vite"}}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-01T09:01:00.000Z","sessionId":"s1","version":"2.1.330","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"ls"}}]}}"#,
    "\n",
);

/// The weeks of the log, checked with `rules`.
fn run(folder: &Folder, rules: &str) -> Result<Saved, Error> {
    let logs_dir = folder.0.join("logs/-work-app");
    fs::create_dir_all(&logs_dir).unwrap();
    fs::write(logs_dir.join("s1.jsonl"), LOG).unwrap();
    let logs = read(&folder.0.join("logs"), 36_500, std::time::SystemTime::now()).unwrap();
    let file = parse(rules).unwrap();
    save(&folder.0, &check(&file.rules, &logs.events, None))
}

#[test]
fn the_weeks_of_a_run_are_saved() {
    let folder = Folder::new("weeks", RULES);
    run(&folder, RULES).unwrap();
    let totals = folder.totals();
    let weeks = &totals.rules["no-npx"].weeks;
    assert_eq!(weeks.len(), 1);
    assert_eq!(weeks[0].week, "2026-W49");
    assert_eq!((weeks[0].checks, weeks[0].breaks), (2, 1));
    assert_eq!((weeks[0].sessions, weeks[0].sessions_with_break), (1, 1));
    assert_eq!(weeks[0].claude_code_versions, ["2.1.330"]);
    assert_eq!(
        folder.names(),
        ["logs", "rule-options.json", "rules.toml", "totals.json"]
    );
}

#[test]
fn a_new_version_starts_the_rule_again() {
    let folder = Folder::new("changed", RULES);
    run(&folder, RULES).unwrap();
    let old = version(&folder);
    let text = folder.read("rules.toml").replace(&old, "b2");
    fs::write(folder.0.join("rules.toml"), text).unwrap();
    let saved = save(&folder.0, &[]).unwrap();
    assert_eq!(version(&folder), "b2");
    assert_eq!(saved.totals.rules["no-npx"], rule_with("b2", vec![]));
    assert_eq!(folder.totals().rules["no-npx"], rule_with("b2", vec![]));
}

fn rule_with(version: &str, weeks: Vec<Week>) -> RuleTotals {
    RuleTotals {
        version: version.to_string(),
        weeks,
        other: Map::new(),
    }
}

#[test]
fn a_rule_changed_by_hand_gets_a_new_version_and_starts_again() {
    let folder = Folder::new("by-hand", RULES);
    run(&folder, RULES).unwrap();
    let old = version(&folder);
    assert_eq!(folder.totals().rules["no-npx"].weeks.len(), 1);

    // The user adds a command and leaves the version as it is.
    let text = folder
        .read("rules.toml")
        .replace("[\"npx\"]", "[\"npx\", \"yarn\"]");
    fs::write(folder.0.join("rules.toml"), &text).unwrap();
    let saved = run(&folder, &text).unwrap();
    let new = version(&folder);
    assert_ne!(new, old);
    let totals = folder.totals();
    assert_eq!(totals.rules["no-npx"].version, new);
    // Only the weeks of the new check are left.
    assert_eq!(totals.rules["no-npx"].weeks.len(), 1);
    assert_eq!(saved.totals, totals);
    assert!(!folder.read(FILE).contains(&old));
}

#[test]
fn counts_of_a_check_that_changed_during_the_run_are_not_saved() {
    let folder = Folder::new("during", RULES);
    let other = RULES.replace("[\"npx\"]", "[\"yarn\"]");
    run(&folder, &other).unwrap();
    assert!(folder.totals().rules["no-npx"].weeks.is_empty());
}

#[test]
fn a_damaged_file_is_kept_with_another_name() {
    let folder = Folder::new("damaged", RULES);
    fs::write(folder.0.join(FILE), "{\"rules\": {").unwrap();
    let saved = run(&folder, RULES).unwrap();
    assert_eq!(saved.damaged.as_deref(), Some("totals.damaged.json"));
    assert_eq!(folder.read("totals.damaged.json"), "{\"rules\": {");
    assert_eq!(folder.totals().rules["no-npx"].weeks.len(), 1);

    fs::write(folder.0.join(FILE), "[]").unwrap();
    let saved = run(&folder, RULES).unwrap();
    assert_eq!(saved.damaged.as_deref(), Some("totals.damaged-2.json"));
    assert_eq!(folder.read("totals.damaged.json"), "{\"rules\": {");
}

#[test]
fn two_runs_at_the_same_time_lose_no_week() {
    let folder = Folder::new("same-time", RULES);
    // Each run reads a log of its own week. Without the lock, a run would
    // write over the week of another.
    let threads: Vec<_> = (1..=8)
        .map(|day| {
            let path = folder.0.clone();
            thread::spawn(move || {
                let logs_dir = path.join(format!("logs-{day}/-work-app"));
                fs::create_dir_all(&logs_dir).unwrap();
                let log = LOG.replace("2026-12-01", &format!("2026-{:02}-01", day + 1));
                fs::write(logs_dir.join("s1.jsonl"), log).unwrap();
                let logs = read(
                    logs_dir.parent().unwrap(),
                    36_500,
                    std::time::SystemTime::now(),
                )
                .unwrap();
                let file = parse(RULES).unwrap();
                save(&path, &check(&file.rules, &logs.events, None)).unwrap();
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let weeks: Vec<String> = folder.totals().rules["no-npx"]
        .weeks
        .iter()
        .map(|w| w.week.clone())
        .collect();
    assert_eq!(weeks.len(), 8, "{weeks:?}");
    let names = folder.names();
    assert!(
        !names
            .iter()
            .any(|n| n.contains("lock") || n.contains(".new-")),
        "{names:?}"
    );
}

#[test]
fn the_file_starts_with_its_schema() {
    let folder = Folder::new("schema", RULES);
    run(&folder, RULES).unwrap();
    assert!(
        folder.read(FILE).starts_with("{\n  \"schema\": 1,\n"),
        "{}",
        folder.read(FILE)
    );
}

#[test]
fn a_file_of_a_newer_schema_is_not_changed() {
    let folder = Folder::new("newer", RULES);
    let newer = "{\"schema\": 2, \"rules\": [\"a new form\"]}";
    fs::write(folder.0.join(FILE), newer).unwrap();
    let saved = run(&folder, RULES).unwrap();
    assert!(saved.newer);
    assert_eq!(saved.damaged, None);
    assert_eq!(folder.read(FILE), newer);
    assert!(!folder.names().iter().any(|n| n.contains("damaged")));
    // The report still has the weeks of the logs that are there.
    assert_eq!(saved.totals.rules["no-npx"].weeks.len(), 1);
}

#[test]
fn unknown_fields_of_schema_1_are_kept() {
    let folder = Folder::new("unknown", RULES);
    run(&folder, RULES).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&folder.read(FILE)).unwrap();
    value["later"] = serde_json::json!({"a": 1});
    value["rules"]["no-npx"]["later"] = serde_json::json!(2);
    value["rules"]["no-npx"]["weeks"][0]["later"] = serde_json::json!([3]);
    // An old week and a new log, so that the file is written again.
    value["rules"]["no-npx"]["weeks"]
        .as_array_mut()
        .unwrap()
        .insert(0, serde_json::to_value(week("2026-W40", 7, 0)).unwrap());
    fs::write(folder.0.join(FILE), value.to_string()).unwrap();
    fs::write(
        folder.0.join("logs/-work-app/s2.jsonl"),
        LOG.replace("12-01", "12-08")
            .replace("s1", "s2")
            .replace("\"uuid\":\"a", "\"uuid\":\"b"),
    )
    .unwrap();
    let saved = run(&folder, RULES).unwrap();
    assert_eq!(saved.damaged, None);
    assert!(!saved.newer);
    let after: serde_json::Value = serde_json::from_str(&folder.read(FILE)).unwrap();
    assert_eq!(after["schema"], 1);
    assert_eq!(after["later"], serde_json::json!({"a": 1}));
    assert_eq!(after["rules"]["no-npx"]["later"], 2);
    let weeks = after["rules"]["no-npx"]["weeks"].as_array().unwrap();
    assert_eq!(weeks.len(), 3, "{after}");
    assert_eq!(weeks[1]["week"], "2026-W49");
    assert_eq!(weeks[1]["later"], serde_json::json!([3]));
}

#[test]
fn a_file_without_schema_is_read_as_schema_1() {
    let folder = Folder::new("no-schema", RULES);
    run(&folder, RULES).unwrap();
    let text = folder.read(FILE).replace("\"schema\": 1,", "");
    fs::write(folder.0.join(FILE), text).unwrap();
    let saved = save(&folder.0, &[]).unwrap();
    assert_eq!(saved.damaged, None);
    assert_eq!(saved.totals.rules["no-npx"].weeks.len(), 1);
}

#[test]
fn a_file_with_a_wrong_schema_is_damaged() {
    for (n, schema) in ["0", "\"1\"", "-1"].iter().enumerate() {
        let folder = Folder::new(&format!("wrong-schema-{n}"), RULES);
        fs::write(
            folder.0.join(FILE),
            format!("{{\"schema\": {schema}, \"rules\": {{}}}}"),
        )
        .unwrap();
        let saved = save(&folder.0, &[]).unwrap();
        assert_eq!(
            saved.damaged.as_deref(),
            Some("totals.damaged.json"),
            "{schema}"
        );
        assert!(!saved.newer);
    }
}
