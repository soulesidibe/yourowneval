//! `yourowneval report`: which rules were followed and which were broken in
//! the period. The report holds counts, labels and model names only, never a
//! path or a part of a log, so it is safe to share.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use yourowneval_core::check::{RuleResult, check, check_merged};
use yourowneval_core::init::COMMON;
use yourowneval_core::logs::{self, Event};
use yourowneval_core::paths;
use yourowneval_core::rules::{self, Check, Rule};
use yourowneval_core::text::{changes_direction, clean};

use crate::{Style, card, json, number, plural};

/// Fewer checks than this, with no break, say nothing yet.
pub const ENOUGH: usize = 10;

/// Where the columns start, so that the report fits in 80 columns.
pub const LABEL: usize = 46;
pub const MAIN: usize = 18;

const NO_LOG: &str = "No Claude Code log was found.\n\
                      If your logs are in another folder, use --logs <folder>.\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Format {
    Text,
    Markdown,
    Json,
    /// A picture in this file, written without a question when `yes` is set.
    Card {
        file: PathBuf,
        design: card::Design,
        light: bool,
        yes: bool,
    },
}

pub fn run(
    days: u32,
    root: &Path,
    save: bool,
    tool_home: &Path,
    style: Style,
    format: Format,
    with_text: bool,
) -> Result<String, String> {
    let now = SystemTime::now();
    // The rules are read first, as they tell what to read in the logs. A
    // missing file is told after the logs, with the number of sessions.
    let file = rules::read(tool_home);
    let used: &[Rule] = file.as_ref().map_or(&[], |file| &file.rules);
    let logs = match crate::read_logs(root, days, now, used) {
        Ok(logs) if logs.stats.files > 0 => logs,
        // A tool that reads the Markdown or the JSON expects a report, so
        // no report is an error there.
        Ok(_) | Err(logs::Error::MissingFolder) if format == Format::Text => {
            return Ok(NO_LOG.to_string());
        }
        Ok(_) | Err(logs::Error::MissingFolder) => return Err(NO_LOG.trim_end().to_string()),
        Err(error) => return Err(error.to_string()),
    };
    // The JSON tells the skipped lines in its own fields.
    if !logs.warnings.is_empty() && format != Format::Json {
        eprintln!(
            "Skipped {} log lines or files that could not be read.",
            logs.warnings.len()
        );
    }
    let sessions = sessions(&logs.events);
    let file = match file {
        Ok(file) => file,
        Err(rules::Error::Missing) if format != Format::Text => {
            return Err(format!(
                "{}\nRun yourowneval init first.",
                rules::Error::Missing
            ));
        }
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
    if save {
        crate::totals::save(tool_home, &file.rules, &logs.events);
    }
    match format {
        Format::Json => {
            // One entry for each rule of rules.toml, so that a tool finds
            // each id, also when two rules check the same thing.
            let results = check(&file.rules, &logs.events, paths::home_folder().as_deref());
            let input = json::Input {
                days,
                sessions,
                judgment: file.unchecked().len(),
                stats: &logs.stats,
                now,
            };
            return json::render(&results, &input, with_text);
        }
        Format::Card { .. } if file.rules.is_empty() => {
            return Err("No rule in rules.toml can be checked by a script.".to_string());
        }
        Format::Card {
            file: png,
            design,
            light,
            yes,
        } => {
            let results = check_merged(&file.rules, &logs.events, paths::home_folder().as_deref());
            let card = card::Card::new(&results, days)?;
            return card::run(
                &card,
                design,
                light,
                &png,
                yes,
                &mut std::io::stdin().lock(),
                &mut std::io::stdout().lock(),
            );
        }
        Format::Markdown if file.rules.is_empty() => {
            return Ok(
                header(days, sessions) + "No rule in rules.toml can be checked by a script.\n"
            );
        }
        Format::Markdown => {
            let results = check_merged(&file.rules, &logs.events, paths::home_folder().as_deref());
            let lines: Vec<Line> = results.iter().map(Line::new).collect();
            return Ok(markdown(
                &lines,
                file.unchecked().len(),
                days,
                sessions,
                with_text,
            ));
        }
        Format::Text => {}
    }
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
    let results = check_merged(&file.rules, &logs.events, paths::home_folder().as_deref());
    let lines: Vec<Line> = results.iter().map(Line::new).collect();
    out.push_str(&render(&lines, file.unchecked().len(), days, style));
    Ok(out)
}

/// The sentence about the rules that are not checked, without its end.
fn not_checked(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 rule is not checked, because a script cannot check it".to_string()),
        n => Some(format!(
            "{} rules are not checked, because a script cannot check them",
            number(n)
        )),
    }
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
    /// The texts of the rules in the rule files, none for a common check.
    pub texts: Vec<String>,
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
        // Each edit of an agent_files rule counts for the main agent, so the
        // subagents never have a check, whatever they loaded.
        let by_main = matches!(result.rule.check, Check::AgentFiles(_));
        let mut subagents = Cell::empty(empty(result.loaded_subagent || by_main));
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
                Check::ForbiddenCommand(_) | Check::ProtectedFiles(_) | Check::CodeText(_)
            ),
            main,
            subagents,
            // One model says nothing more than the line of the rule.
            models: if models.len() > 1 { models } else { Vec::new() },
            texts: std::iter::once(result.rule)
                .chain(result.merged.iter().copied())
                .filter_map(|rule| rule.text.clone())
                .collect(),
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
    pub fn empty(empty: &'static str) -> Cell {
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

/// The broken lines, the followed lines and the lines with too few checks.
fn sections(lines: &[Line]) -> (Vec<&Line>, Vec<&Line>, Vec<&Line>) {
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
    (broken, followed, few)
}

/// The report as a Markdown table, to paste in an issue or a post. It holds
/// the rule texts only when `with_text` is set.
pub fn markdown(
    lines: &[Line],
    judgment: usize,
    days: u32,
    sessions: usize,
    with_text: bool,
) -> String {
    let (broken, followed, few) = sections(lines);
    let mut out = header(days, sessions);
    let mut titles = vec!["Result", "Rule"];
    if with_text {
        titles.push("Rule text");
    }
    titles.extend(["Model", "Main agent", "Subagents"]);
    out.push_str(&table_row(titles.iter().map(|t| t.to_string())));
    out.push_str(&table_row(titles.iter().map(|_| "---".to_string())));
    for (result, lines) in [
        ("Broken", &broken),
        ("Followed", &followed),
        ("Not enough data", &few),
    ] {
        for line in lines.iter() {
            let mark = if line.common { " (common check)" } else { "" };
            let mut cells = vec![
                result.to_string(),
                format!("{}{mark}", markdown_text(&line.label)),
            ];
            if with_text {
                let texts: Vec<String> = line.texts.iter().map(|t| markdown_text(t)).collect();
                cells.push(texts.join(" / "));
            }
            cells.extend([
                "All models".to_string(),
                markdown_cell(line.main),
                markdown_cell(line.subagents),
            ]);
            out.push_str(&table_row(cells.into_iter()));
            for (model, main, sub) in &line.models {
                let mut cells = vec![String::new(); if with_text { 3 } else { 2 }];
                cells.extend([
                    markdown_text(model),
                    markdown_cell(*main),
                    markdown_cell(*sub),
                ]);
                out.push_str(&table_row(cells.into_iter()));
            }
        }
    }
    out.push('\n');
    if lines.iter().any(|l| l.checks() > 0) {
        out.push_str("2 of 50 means 2 breaks in 50 checks.\n");
    }
    if lines.iter().any(|l| l.common) {
        out.push_str("A common check is not in your rule files. Claude was never told it.\n");
    }
    if let Some(sentence) = not_checked(judgment) {
        out.push_str(&format!("{sentence}.\n"));
    }
    out.push_str(&format!(
        "\nMade with yourowneval {}.\n",
        env!("CARGO_PKG_VERSION")
    ));
    out
}

fn table_row(cells: impl Iterator<Item = String>) -> String {
    let mut row = String::from("|");
    for cell in cells {
        if cell.is_empty() {
            row.push_str(" |");
        } else {
            row.push_str(&format!(" {cell} |"));
        }
    }
    row.push('\n');
    row
}

fn markdown_cell(cell: Cell) -> String {
    if cell.breaks > 0 {
        format!("**{}**", cell.text())
    } else {
        cell.text()
    }
}

/// A text of the user or of a log on one line, so that it stays in its
/// cell: a new line would end the row, a `|` would end the cell and `<`
/// could start an HTML comment that hides the rest of the table. A
/// character that changes the direction could make the table lie.
fn markdown_text(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out = String::new();
    for c in words.join(" ").chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '|' => out.push_str("\\|"),
            '<' => out.push_str("&lt;"),
            c if c.is_control() || changes_direction(c) => {}
            c => out.push(c),
        }
    }
    out
}

/// The sections of the report and the next step.
pub fn render(lines: &[Line], judgment: usize, days: u32, style: Style) -> String {
    let (broken, followed, few) = sections(lines);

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
    if let Some(sentence) = not_checked(judgment) {
        let line = format!("{sentence}: yourowneval rules");
        // From 1,000 rules, the line would not fit in 80 columns.
        if line.chars().count() <= 80 {
            out.push_str(&format!("{line}\n"));
        } else {
            out.push_str(&format!("{sentence}.\nSee them: yourowneval rules\n"));
        }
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

pub fn row(
    indent: usize,
    label: &str,
    common: bool,
    main: Cell,
    sub: Cell,
    style: Style,
) -> String {
    let mark = if common { " (common check)" } else { "" };
    let room = LABEL - indent - 1 - mark.chars().count();
    // Cleaned before it is measured, so that the columns stay in place.
    let label = format!("{}{mark}", cut(&clean(label), room));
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

pub fn pad(text: &str, width: usize) -> String {
    format!("{text:<width$}")
}

/// At most `max` characters, with `...` when the text was cut.
pub fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let short: String = text.chars().take(max.saturating_sub(3)).collect();
    format!("{}...", short.trim_end())
}

#[cfg(test)]
mod tests;
