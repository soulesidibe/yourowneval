//! Reads the real logs of this computer and prints only counts and the time,
//! never a path or a part of a line. Run it with:
//!
//! ```text
//! cargo test --release -p yourowneval_core --test real_logs -- --ignored --nocapture
//! ```
//!
//! The second test checks five rules about code and fails when it takes
//! more than two seconds.

use std::time::{Instant, SystemTime};

use yourowneval_core::check::check;
use yourowneval_core::logs::read;
use yourowneval_core::paths::log_root;
use yourowneval_core::rules::parse;

#[test]
#[ignore = "reads the real Claude Code logs of this computer"]
fn reads_the_real_logs() {
    let root = log_root().unwrap();
    let start = Instant::now();
    let logs = read(&root, 36_500, SystemTime::now()).unwrap();
    let seconds = start.elapsed().as_secs_f64();
    println!("Read {} files in {seconds:.1} s.", logs.stats.files);
    println!("Events: {}.", logs.events.len());
    println!("{:?}", logs.stats);
    for warning in logs.warnings.iter().take(20) {
        println!("{warning}");
    }
}

/// Five rules about code, with no rule text so that they count in every
/// session, and with files that match every edit.
const CODE_RULES: &str = r#"
[[rule]]
id = "a"
label = "A"
type = "code_text"
forbidden = ['\bconsole\.log\b']
files = ["*"]

[[rule]]
id = "b"
label = "B"
type = "code_text"
forbidden = ['(?:[:<,|&]|\bas)\s*any\b']
files = ["*"]

[[rule]]
id = "c"
label = "C"
type = "code_text"
forbidden = ['\.unwrap\(\)']
files = ["*"]

[[rule]]
id = "d"
label = "D"
type = "code_text"
forbidden = ['(?:^|[^.\w])print\s*\(']
files = ["*"]

[[rule]]
id = "e"
label = "E"
type = "code_text"
forbidden = ['\p{Emoji_Presentation}']
files = ["*"]
where = "all"
"#;

#[test]
#[ignore = "reads the real Claude Code logs of this computer"]
fn checks_five_code_rules_on_the_real_logs() {
    let root = log_root().unwrap();
    let logs = read(&root, 36_500, SystemTime::now()).unwrap();
    let rules = parse(CODE_RULES).unwrap().rules;
    let start = Instant::now();
    let results = check(&rules, &logs.events, None);
    let seconds = start.elapsed().as_secs_f64();
    let checks: usize = results
        .iter()
        .flat_map(|r| r.groups.values())
        .map(|n| n.checks)
        .sum();
    println!("Checked five code rules in {seconds:.2} s, {checks} checks.");
    assert!(seconds < 2.0, "took {seconds:.2} s");
}
