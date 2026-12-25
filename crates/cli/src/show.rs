//! `yourowneval show <rule-id>`: the breaks of one rule, newest first, with
//! the text around each one. This is the only command that shows a part of
//! the logs, for the screen of the user.

use std::path::Path;
use std::time::SystemTime;

use yourowneval_core::check::{Break, RuleResult, check_merged};
use yourowneval_core::paths;
use yourowneval_core::rules;

use crate::{Style, number, plural};

/// The width of the text of a break, so that a line fits in 80 columns.
const WIDTH: usize = 76;

pub fn run(
    rule_id: &str,
    days: u32,
    limit: usize,
    root: &Path,
    tool_home: &Path,
    style: Style,
) -> Result<String, String> {
    let rules = rules::read(tool_home).map_err(|e| e.to_string())?.rules;
    if !rules.iter().any(|rule| rule.id == rule_id) {
        return Err(format!("No rule has the id {rule_id} in rules.toml."));
    }
    let logs =
        crate::read_logs(root, days, SystemTime::now(), &rules).map_err(|e| e.to_string())?;
    if !logs.warnings.is_empty() {
        eprintln!(
            "Skipped {} log lines or files that could not be read.",
            logs.warnings.len()
        );
    }
    let results = check_merged(&rules, &logs.events, paths::home_folder().as_deref());
    let result = results
        .iter()
        .find(|result| ids(result).contains(&rule_id))
        .ok_or_else(|| format!("No rule has the id {rule_id} in rules.toml."))?;
    Ok(render(result, days, limit, style))
}

fn ids<'a>(result: &RuleResult<'a>) -> Vec<&'a str> {
    std::iter::once(result.rule)
        .chain(result.merged.iter().copied())
        .map(|rule| rule.id.as_str())
        .collect()
}

pub fn render(result: &RuleResult, days: u32, limit: usize, style: Style) -> String {
    let ids = ids(result);
    let mut out = format!("{}\n", style.bold(&result.rule.label));
    if ids.len() == 1 {
        out.push_str(&format!("Id: {}\n", ids[0]));
    } else {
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
            found.model,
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
    let matched = cut_end(&flat(&found.matched), WIDTH);
    let room = WIDTH - matched.chars().count();
    // The text after the match gets at least a third of the room.
    let before = flat(&found.before);
    let after = flat(&found.after);
    let after_room = (room / 3).max(room.saturating_sub(before.chars().count()));
    let after = cut_end(&after, after_room);
    let before = cut_start(&before, room - after.chars().count());
    format!("{before}{}{after}", style.red(&matched))
}

/// A break of a rule about files: who made the edit, always whole, then the
/// path. The end of a path tells the most, so a long path loses its start.
fn path_snippet(found: &Break, style: Style) -> String {
    // Even after a long name, some of the path is shown.
    const MIN_PATH: usize = 24;
    let before = flat(&found.before);
    let path = flat(&found.matched);
    let room = WIDTH.saturating_sub(before.chars().count()).max(MIN_PATH);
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

/// One line: each run of white space becomes one space, and each other
/// control character is replaced, so that a log cannot drive the terminal.
fn flat(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(if c.is_control() { '?' } else { c });
    }
    if space && !out.is_empty() {
        out.push(' ');
    }
    // A space at the start is kept, it separates the text from the match.
    if text.starts_with(char::is_whitespace) && !out.is_empty() {
        out.insert(0, ' ');
    }
    out
}

fn cut_end(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    if max <= 3 {
        return String::new();
    }
    let kept: String = text.chars().take(max.saturating_sub(3)).collect();
    format!("{kept}...")
}

fn cut_start(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    if max <= 3 {
        return String::new();
    }
    let kept: String = text.chars().skip(count - max.saturating_sub(3)).collect();
    format!("...{kept}")
}

#[cfg(test)]
mod tests;
