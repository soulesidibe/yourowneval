//! `yourowneval show <rule>`: the breaks of one rule, newest first, with
//! the text around each one. This is the only command that shows a part of
//! the logs, for the screen of the user. A rule that is not checked shows
//! its full text.

use std::path::Path;
use std::time::SystemTime;

use yourowneval_core::check::{Break, RuleResult, check_merged};
use yourowneval_core::paths;
use yourowneval_core::rules::{self, Rule, RulesFile};
use yourowneval_core::text::clean;

use crate::layout::{fit, width};
use crate::report::number_of;
use crate::{Style, number, plural};

/// The width of the text of a break, so that a line fits in 80 columns.
const WIDTH: usize = 76;

/// The room of the model in the title of a break, after the time and
/// before "main agent".
const MODEL: usize = 43;

/// The rule that the user asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Target<'a> {
    /// A checked rule, by its id.
    Checked(&'a str),
    /// A rule that is not checked, with its number and its text.
    Unchecked(usize, &'a str),
}

/// Finds a rule by its id, or else by its number. An id wins, so that a
/// rule with the id `2` is still found.
pub fn find<'a>(file: &'a RulesFile, wanted: &str) -> Result<Target<'a>, String> {
    if let Some(rule) = file.rules.iter().find(|rule| rule.id == wanted) {
        return Ok(Target::Checked(&rule.id));
    }
    if wanted.is_empty() || !wanted.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("No rule has the id {wanted} in rules.toml."));
    }
    let unchecked = file.not_checked();
    let target = match wanted.parse::<usize>() {
        Ok(0) | Err(_) => None,
        Ok(n) if n <= file.rules.len() => Some(Target::Checked(file.rules[n - 1].id.as_str())),
        Ok(n) => unchecked
            .get(n - file.rules.len() - 1)
            .map(|text| Target::Unchecked(n, text)),
    };
    target.ok_or_else(|| {
        format!("No rule has the number {wanted}. See the numbers: yourowneval rules")
    })
}

pub fn run(
    wanted: &str,
    days: u32,
    limit: usize,
    root: &Path,
    tool_home: &Path,
    style: Style,
) -> Result<String, String> {
    let file = rules::read(tool_home).map_err(|e| e.to_string())?;
    let rule_id = match find(&file, wanted)? {
        Target::Checked(id) => id,
        // The logs are not read: they say nothing about this rule.
        Target::Unchecked(n, text) => return Ok(unchecked(n, text, style)),
    };
    let rules = &file.rules;
    let logs = crate::read_logs(root, days, SystemTime::now(), rules).map_err(|e| e.to_string())?;
    if !logs.warnings.is_empty() {
        eprintln!(
            "Skipped {} log lines or files that could not be read.",
            logs.warnings.len()
        );
    }
    let results = check_merged(rules, &logs.events, paths::home_folder().as_deref());
    let result = results
        .iter()
        .find(|result| ids(result).contains(&rule_id))
        .ok_or_else(|| format!("No rule has the id {rule_id} in rules.toml."))?;
    Ok(render(result, rules, days, limit, style))
}

/// A rule that is not checked: its number and its full text.
pub fn unchecked(number: usize, text: &str, style: Style) -> String {
    let mut out = format!(
        "Rule {} is not checked yet. Here is its full text:\n\n",
        style.yellow(&number.to_string())
    );
    for line in text.trim().lines() {
        out.push_str(&clean(line.trim()));
        out.push('\n');
    }
    out
}

fn ids<'a>(result: &RuleResult<'a>) -> Vec<&'a str> {
    std::iter::once(result.rule)
        .chain(result.merged.iter().copied())
        .map(|rule| rule.id.as_str())
        .collect()
}

pub fn render(
    result: &RuleResult,
    rules: &[Rule],
    days: u32,
    limit: usize,
    style: Style,
) -> String {
    let ids = ids(result);
    let first = number_of(rules, ids[0]).to_string();
    let label = fit(&clean(&result.rule.label), 78 - first.len());
    let mut out = format!("{}  {}\n", style.yellow(&first), style.bold(&label));
    if ids.len() == 1 {
        out.push_str(&format!("Id: {}\n", ids[0]));
    } else {
        let ids: Vec<String> = ids
            .iter()
            .map(|id| {
                let number = number_of(rules, id).to_string();
                format!("{id} ({})", style.yellow(&number))
            })
            .collect();
        out.push_str(&format!(
            "Ids: {}. These rules check the same thing.\n",
            ids.join(", ")
        ));
    }
    let common = std::iter::once(result.rule)
        .chain(result.merged.iter().copied())
        .all(|rule| rule.text.is_none());
    if common {
        out.push_str(
            "A common check. It is not in your rule files, so Claude was never told it.\n",
        );
    }
    let checks: usize = result.groups.values().map(|c| c.checks).sum();
    let breaks = result.breaks.len();
    let period = plural(days as usize, "day", "days");
    if breaks == 0 {
        out.push_str(&format!(
            "No break in the last {period}, in {}.\n",
            plural(checks, "check", "checks")
        ));
        return out;
    }
    out.push_str(&format!(
        "Last {period}: {} in {}. Newest first.\n",
        plural(breaks, "break", "breaks"),
        plural(checks, "check", "checks")
    ));
    let about_files = matches!(
        result.rule.check,
        rules::Check::AgentFiles(_) | rules::Check::ProtectedFiles(_)
    );
    for found in result.breaks.iter().rev().take(limit) {
        out.push_str(&format!(
            "\n{}  {}  {}\n  {}\n",
            found.time,
            style.dim(&fit(&clean(&found.model), MODEL)),
            if found.subagent {
                "subagent"
            } else {
                "main agent"
            },
            if about_files {
                path_snippet(found, style)
            } else {
                snippet(found, style)
            },
        ));
    }
    if limit < breaks {
        out.push_str(&format!(
            "\nShowing {} of {} breaks. Use --limit {} to see all.\n",
            number(limit),
            number(breaks),
            breaks
        ));
    }
    out
}

/// The matched part on one line, with as much text around it as fits.
fn snippet(found: &Break, style: Style) -> String {
    let matched = cut_end(&clean(&found.matched), WIDTH);
    let room = WIDTH - width(&matched);
    // The text after the match gets at least a third of the room.
    let before = clean(&found.before);
    let after = clean(&found.after);
    let after_room = (room / 3).max(room.saturating_sub(width(&before)));
    let after = cut_end(&after, after_room);
    let before = cut_start(&before, room - width(&after));
    format!("{before}{}{after}", style.red(&matched))
}

/// A break of a rule about files: who made the edit, always whole, then the
/// path. The end of a path tells the most, so a long path loses its start.
fn path_snippet(found: &Break, style: Style) -> String {
    // Even after a long name, some of the path is shown.
    const MIN_PATH: usize = 24;
    let before = clean(&found.before);
    let path = clean(&found.matched);
    let room = WIDTH.saturating_sub(width(&before)).max(MIN_PATH);
    format!("{before}{}", style.red(&cut_path(&path, room)))
}

/// Keeps the end of a path in `max` characters, from a `/` when one fits.
fn cut_path(path: &str, max: usize) -> String {
    let cut = cut_start(path, max);
    let Some(kept) = cut.strip_prefix("...") else {
        return cut;
    };
    match kept.find('/') {
        Some(at) if at > 0 && kept[at..].len() > 1 => format!("...{}", &kept[at..]),
        _ => cut,
    }
}

/// At most `max` columns, from the start, with `...` when it was cut.
fn cut_end(text: &str, max: usize) -> String {
    if width(text) <= max {
        return text.to_string();
    }
    if max <= 3 {
        return String::new();
    }
    let mut kept = String::new();
    for c in text.chars() {
        kept.push(c);
        if width(&kept) > max - 3 {
            kept.pop();
            break;
        }
    }
    format!("{kept}...")
}

/// At most `max` columns, from the end, with `...` when it was cut.
fn cut_start(text: &str, max: usize) -> String {
    if width(text) <= max {
        return text.to_string();
    }
    if max <= 3 {
        return String::new();
    }
    let mut kept: Vec<char> = Vec::new();
    for c in text.chars().rev() {
        kept.insert(0, c);
        if width(&kept.iter().collect::<String>()) > max - 3 {
            kept.remove(0);
            break;
        }
    }
    format!("...{}", kept.iter().collect::<String>())
}

#[cfg(test)]
mod tests;
