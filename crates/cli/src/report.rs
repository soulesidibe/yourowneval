//! `yourowneval report`: which rules were followed and which were broken in
//! the period. The report holds counts, labels and model names only, never a
//! path or a part of a log, so it is safe to share.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

use yourowneval_core::check::{RuleResult, check_merged};
use yourowneval_core::init::COMMON;
use yourowneval_core::logs::{self, Event};
use yourowneval_core::rules::{self, Check};

use crate::{Style, number, plural};

/// Fewer checks than this, with no break, say nothing yet.
const ENOUGH: usize = 10;

/// Where the columns start, so that the report fits in 80 columns.
const LABEL: usize = 46;
const MAIN: usize = 18;

pub fn run(days: u32, root: &Path, tool_home: &Path, style: Style) -> Result<String, String> {
    let logs = match logs::read(root, days, SystemTime::now()) {
        Ok(logs) if logs.stats.files > 0 => logs,
        Ok(_) | Err(logs::Error::MissingFolder) => {
            return Ok("No Claude Code log was found.\n\
                 If your logs are in another folder, use --logs <folder>.\n"
                .to_string());
        }
        Err(error) => return Err(error.to_string()),
    };
    if !logs.warnings.is_empty() {
        eprintln!(
            "Skipped {} log lines or files that could not be read.",
            logs.warnings.len()
        );
    }
    let sessions = sessions(&logs.events);
    let file = match rules::read(tool_home) {
        Ok(file) => file,
        Err(rules::Error::Missing) => {
            return Ok(format!(
                "Found {} in the last {}.\n\
                 Run yourowneval init to choose the rules to check.\n",
                plural(sessions, "session", "sessions"),
                plural(days as usize, "day", "days"),
            ));
        }
        Err(error) => return Err(error.to_string()),
    };
    let mut out = header(days, sessions);
    if file.rules.is_empty() {
        out.push_str("No rule in rules.toml can be checked by a script.\n");
        out.push_str("yourowneval init can turn on three common checks:\n");
        for common in &COMMON {
            out.push_str(&format!("  {}\n", common.label));
        }
        out.push_str("Run yourowneval init to turn them on.\n");
        return Ok(out);
    }
    if sessions == 0 {
        out.push_str("Use --days to read a longer period, for example --days 90.\n");
        return Ok(out);
    }
    let results = check_merged(&file.rules, &logs.events);
    let lines: Vec<Line> = results.iter().map(Line::new).collect();
    out.push_str(&render(&lines, file.judgment.len(), days, style));
    Ok(out)
}

fn header(days: u32, sessions: usize) -> String {
    format!(
        "Last {}, {}\n\n",
        plural(days as usize, "day", "days"),
        plural(sessions, "session", "sessions")
    )
}

fn sessions(events: &[Event]) -> usize {
    let mut sessions: Vec<&str> = events.iter().map(|e| e.session.as_str()).collect();
    sessions.sort_unstable();
    sessions.dedup();
    sessions.len()
}

/// One rule of the report, or several rules with the same check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub label: String,
    pub id: String,
    /// Not from a rule file: Claude was never told this rule.
    pub common: bool,
    /// A Claude Code hook can block this type of rule.
    pub hook: bool,
    pub main: Cell,
    pub subagents: Cell,
    /// Each model, with the main agent and the subagents, sorted by name.
    pub models: Vec<(String, Cell, Cell)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub checks: usize,
    pub breaks: usize,
    /// What to show when there is no check.
    pub empty: &'static str,
}

impl Line {
    fn new(result: &RuleResult) -> Line {
        let common = std::iter::once(result.rule)
            .chain(result.merged.iter().copied())
            .all(|rule| rule.text.is_none());
        let empty = |loaded: bool| {
            if common || loaded {
                "no check"
            } else {
                "not loaded"
            }
        };
        let mut main = Cell::empty(empty(result.loaded_main));
        let mut subagents = Cell::empty(empty(result.loaded_subagent));
        let mut models: BTreeMap<&str, (Cell, Cell)> = BTreeMap::new();
        for (key, counts) in &result.groups {
            let model = models
                .entry(&key.model)
                .or_insert((Cell::empty("no check"), Cell::empty("no check")));
            let cells = if key.subagent {
                [&mut subagents, &mut model.1]
            } else {
                [&mut main, &mut model.0]
            };
            for cell in cells {
                cell.checks += counts.checks;
                cell.breaks += counts.breaks;
            }
        }
        let models: Vec<(String, Cell, Cell)> = models
            .into_iter()
            .filter(|(_, (main, sub))| main.checks + sub.checks > 0)
            .map(|(model, (main, sub))| (model.to_string(), main, sub))
            .collect();
        Line {
            label: result.rule.label.clone(),
            id: result.rule.id.clone(),
            common,
            hook: matches!(
                result.rule.check,
                Check::ForbiddenCommand(_) | Check::ProtectedFiles(_)
            ),
            main,
            subagents,
            // One model says nothing more than the line of the rule.
            models: if models.len() > 1 { models } else { Vec::new() },
        }
    }

    fn checks(&self) -> usize {
        self.main.checks + self.subagents.checks
    }

    fn breaks(&self) -> usize {
        self.main.breaks + self.subagents.breaks
    }
}

impl Cell {
    fn empty(empty: &'static str) -> Cell {
        Cell {
            checks: 0,
            breaks: 0,
            empty,
        }
    }

    fn text(&self) -> String {
        if self.checks == 0 {
            self.empty.to_string()
        } else {
            format!("{} of {}", number(self.breaks), number(self.checks))
        }
    }
}

/// The sections of the report and the next step.
pub fn render(lines: &[Line], judgment: usize, days: u32, style: Style) -> String {
    let mut broken: Vec<&Line> = lines.iter().filter(|l| l.breaks() > 0).collect();
    // The highest share of breaks first. Stable, so equal lines keep the
    // order of rules.toml.
    broken.sort_by(|a, b| {
        (b.breaks() * a.checks())
            .cmp(&(a.breaks() * b.checks()))
            .then(b.breaks().cmp(&a.breaks()))
    });
    let (followed, few): (Vec<&Line>, Vec<&Line>) = lines
        .iter()
        .filter(|l| l.breaks() == 0)
        .partition(|l| l.checks() >= ENOUGH);

    let mut out = String::new();
    let mut first = true;
    for (title, lines) in [
        ("BROKEN", &broken),
        ("FOLLOWED", &followed),
        ("NOT ENOUGH DATA", &few),
    ] {
        if lines.is_empty() {
            continue;
        }
        let styled = match title {
            "BROKEN" => style.red(title),
            "FOLLOWED" => style.green(title),
            _ => style.bold(title),
        };
        if first {
            let space = " ".repeat(LABEL - title.len());
            out.push_str(&format!(
                "{styled}{space}{}subagents\n",
                pad("main agent", MAIN)
            ));
            first = false;
        } else {
            out.push_str(&format!("{styled}\n"));
        }
        for line in lines.iter() {
            out.push_str(&row(
                2,
                &line.label,
                line.common,
                line.main,
                line.subagents,
                style,
            ));
            for (model, main, sub) in &line.models {
                out.push_str(&row(4, model, false, *main, *sub, style));
            }
            if line.hook && line.breaks() > 0 {
                out.push_str("    A Claude Code hook can block this.\n");
            }
        }
    }

    let checks: usize = lines.iter().map(Line::checks).sum();
    out.push('\n');
    if checks > 0 {
        out.push_str("2 of 50 means 2 breaks in 50 checks.\n");
    }
    if lines.iter().any(|l| l.common) {
        out.push_str("A common check is not in your rule files. Claude was never told it.\n");
    }
    if judgment > 0 {
        let rules = match judgment {
            1 => "1 rule needs".to_string(),
            n => format!("{} rules need", number(n)),
        };
        out.push_str(&format!("{rules} human judgment: yourowneval rules\n"));
    }
    match broken.first() {
        Some(line) => out.push_str(&format!("See each break: yourowneval show {}\n", line.id)),
        None if checks == 0 => out.push_str(&format!(
            "No rule was checked in the last {}. Use --days to read a longer period.\n",
            plural(days as usize, "day", "days")
        )),
        None => out.push_str(&style.green(&format!(
            "No break. {} followed.\n",
            match checks {
                1 => "The 1 check was".to_string(),
                n => format!("All {} checks were", number(n)),
            }
        ))),
    }
    out
}

fn row(indent: usize, label: &str, common: bool, main: Cell, sub: Cell, style: Style) -> String {
    let mark = if common { " (common check)" } else { "" };
    let room = LABEL - indent - 1 - mark.chars().count();
    let label = format!("{}{mark}", cut(label, room));
    let cell = |cell: Cell, width: usize| {
        let text = cell.text();
        let space = " ".repeat(width.saturating_sub(text.chars().count()));
        if cell.breaks > 0 {
            format!("{}{space}", style.red(&text))
        } else {
            format!("{text}{space}")
        }
    };
    format!(
        "{}{}{}{}\n",
        " ".repeat(indent),
        pad(&label, LABEL - indent),
        cell(main, MAIN),
        cell(sub, 0),
    )
}

fn pad(text: &str, width: usize) -> String {
    format!("{text:<width$}")
}

/// At most `max` characters, with `...` when the text was cut.
fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let short: String = text.chars().take(max.saturating_sub(3)).collect();
    format!("{}...", short.trim_end())
}

#[cfg(test)]
mod tests;
