//! `yourowneval report --json`: the report for other tools. The fields are
//! described in `docs/json.md`. Like the report, it holds counts, ids,
//! labels and model names only.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use yourowneval_core::check::RuleResult;
use yourowneval_core::logs::Stats;

/// Changes when a field changes or goes away, not when a field is added.
const SCHEMA: u32 = 1;

/// What the JSON tells besides the rules.
pub struct Input<'a> {
    pub days: u32,
    pub sessions: usize,
    /// Rules that need human judgment.
    pub judgment: usize,
    pub stats: &'a Stats,
    pub now: SystemTime,
}

#[derive(Serialize)]
struct Report<'a> {
    schema: u32,
    tool_version: &'static str,
    generated_at: String,
    window_days: u32,
    sessions: usize,
    rules: Vec<Rule<'a>>,
    judgment_rules: usize,
    skipped: Skipped,
}

#[derive(Serialize)]
struct Rule<'a> {
    id: &'a str,
    label: &'a str,
    #[serde(rename = "type")]
    kind: &'static str,
    from_rule_file: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a str>,
    counts: Vec<Count<'a>>,
}

#[derive(Serialize)]
struct Count<'a> {
    model: &'a str,
    agent: &'static str,
    checks: usize,
    breaks: usize,
    sessions: usize,
    broken_sessions: usize,
}

#[derive(Serialize)]
struct Skipped {
    damaged_lines: usize,
    unknown_format: usize,
    message_not_readable: usize,
    unreadable_files: usize,
}

/// One JSON object on one line. `results` has one result for each rule.
pub fn render(results: &[RuleResult], input: &Input, with_text: bool) -> Result<String, String> {
    let rules = results
        .iter()
        .map(|result| Rule {
            id: &result.rule.id,
            label: &result.rule.label,
            kind: result.rule.check.kind(),
            from_rule_file: result.rule.text.is_some(),
            text: result.rule.text.as_deref().filter(|_| with_text),
            counts: result
                .totals
                .iter()
                .map(|(key, counts)| Count {
                    model: &key.model,
                    agent: if key.subagent { "subagent" } else { "main" },
                    checks: counts.checks,
                    breaks: counts.breaks,
                    sessions: counts.sessions_checked,
                    broken_sessions: counts.sessions_broken,
                })
                .collect(),
        })
        .collect();
    let report = Report {
        schema: SCHEMA,
        tool_version: env!("CARGO_PKG_VERSION"),
        generated_at: utc(input.now),
        window_days: input.days,
        sessions: input.sessions,
        rules,
        judgment_rules: input.judgment,
        skipped: Skipped {
            damaged_lines: input.stats.damaged_lines,
            unknown_format: input.stats.unknown_format,
            message_not_readable: results
                .iter()
                .flat_map(|result| result.totals.values())
                .map(|counts| counts.message_not_readable)
                .sum(),
            unreadable_files: input.stats.unreadable,
        },
    };
    match serde_json::to_string(&report) {
        Ok(text) => Ok(text + "\n"),
        Err(_) => Err("Cannot write the report as JSON.".to_string()),
    }
}

/// A time like `2026-12-26T10:00:00Z`, to the second.
fn utc(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil date from days since 1970-01-01. Algorithm from Howard Hinnant,
    // "chrono-Compatible Low-Level Date Algorithms".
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
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests;
