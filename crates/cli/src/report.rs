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

use crate::layout::{COLUMNS, digits, fit, next, rule_number, width};
use crate::{Style, card, json, number, plural};

/// Fewer checks than this, with no break, say nothing yet.
pub const ENOUGH: usize = 10;

/// Where the columns start, so that the report fits in 80 columns.
pub const LABEL: usize = 49;
pub const MAIN: usize = 15;

const TITLES: [&str; 3] = ["BROKEN", "FOLLOWED", "NOT ENOUGH DATA"];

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
    let read = || crate::read_logs(root, days, now, used);
    // A tool that reads the Markdown or the JSON wants no other line.
    let read = if format == Format::Text {
        crate::reading(read)
    } else {
        read()
    };
    let logs = match read {
        Ok(logs) if logs.stats.files > 0 => logs,
        // All the logs are behind links that do not open: the logs exist,
        // so the line about the links replaces the one about no log.
        Ok(logs) if logs.stats.unopened_links > 0 => {
            let line = crate::unopened_links(logs.stats.unopened_links).unwrap_or_default();
            return match format {
                Format::Text => Ok(line + "\n"),
                _ => Err(line),
            };
        }
        // A tool that reads the Markdown or the JSON expects a report, so
        // no report is an error there.
        Ok(_) | Err(logs::Error::MissingFolder) if format == Format::Text => {
            return Ok(NO_LOG.to_string());
        }
        Ok(_) | Err(logs::Error::MissingFolder) => return Err(NO_LOG.trim_end().to_string()),
        Err(error) => return Err(error.to_string()),
    };
    // The JSON tells the skipped lines in its own fields.
    if format != Format::Json {
        crate::tell_skipped(&logs);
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
                judgment: file.not_checked().len(),
                stats: &logs.stats,
                now,
            };
            return json::render(&results, &input, with_text);
        }
        Format::Card { .. } if file.rules.is_empty() => {
            return Err("No rule in rules.toml is checked yet.".to_string());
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
            let lines = lines(&results, &file.rules);
            return Ok(markdown(
                &lines,
                file.not_checked().len(),
                days,
                sessions,
                with_text,
            ));
        }
        Format::Text => {}
    }
    let mut out = header(days, sessions);
    if file.rules.is_empty() {
        out.push_str("No rule in rules.toml is checked yet.\n");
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
    let lines = lines(&results, &file.rules);
    out.push_str(&render(&lines, file.not_checked().len(), days, style));
    Ok(out)
}

/// The number of a rule: its place in rules.toml, from 1. The rules that
/// are not checked come after the checked ones.
pub fn number_of(rules: &[Rule], id: &str) -> usize {
    rules
        .iter()
        .position(|rule| rule.id == id)
        .map_or(0, |i| i + 1)
}

fn lines(results: &[RuleResult], rules: &[Rule]) -> Vec<Line> {
    results
        .iter()
        .map(|result| {
            let mut line = Line::new(result, number_of(rules, &result.rule.id));
            line.merged = result
                .merged
                .iter()
                .map(|rule| number_of(rules, &rule.id))
                .collect();
            line
        })
        .collect()
}

/// The sentence of the Markdown about the rules that are not checked.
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
    /// The number of the first rule of the line.
    pub number: usize,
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
    /// The numbers of the other rules with the same check.
    pub merged: Vec<usize>,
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
    fn new(result: &RuleResult, number: usize) -> Line {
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
            number,
            label: result.rule.label.clone(),
            id: result.rule.id.clone(),
            common,
            hook: matches!(
                result.rule.check,
                Check::ForbiddenCommand(_) | Check::ProtectedFiles(_) | Check::CodeText(_)
            ),
            main,
            subagents,
            merged: Vec::new(),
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

    fn counts(&self) -> (usize, usize) {
        (self.breaks(), self.checks())
    }

    /// The cell that has a break, the main agent first.
    fn first_break(&self) -> Cell {
        if self.main.breaks > 0 {
            self.main
        } else {
            self.subagents
        }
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

/// The broken items, the followed items and the items with too few checks.
/// `counts` gives the breaks and the checks of an item.
pub fn sections<T>(items: &[T], counts: impl Fn(&T) -> (usize, usize)) -> [Vec<&T>; 3] {
    let mut broken: Vec<&T> = items.iter().filter(|i| counts(i).0 > 0).collect();
    // The highest share of breaks first. Stable, so equal items keep the
    // order of rules.toml.
    broken.sort_by(|a, b| {
        let ((a_breaks, a_checks), (b_breaks, b_checks)) = (counts(a), counts(b));
        (b_breaks * a_checks)
            .cmp(&(a_breaks * b_checks))
            .then(b_breaks.cmp(&a_breaks))
    });
    let (followed, few): (Vec<&T>, Vec<&T>) = items
        .iter()
        .filter(|i| counts(i).0 == 0)
        .partition(|i| counts(i).1 >= ENOUGH);
    [broken, followed, few]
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
    let [broken, followed, few] = sections(lines, Line::counts);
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

/// The sections of the report, a few sentences, and the next steps.
pub fn render(lines: &[Line], judgment: usize, days: u32, style: Style) -> String {
    let sections = sections(lines, Line::counts);
    let digits = lines.iter().map(|l| digits(l.number)).max().unwrap_or(1);
    let mut out = String::new();
    for (index, section) in sections.iter().enumerate() {
        if section.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&title(index, out.is_empty(), style));
        for line in section {
            let start = format!("  {}  ", rule_number(line.number, digits, style));
            let label = Label::Rule {
                text: &line.label,
                common: line.common,
                followed: index == 1,
            };
            out.push_str(&row(
                &start,
                digits + 4,
                label,
                [line.main, line.subagents],
                style,
            ));
            let indent = " ".repeat(digits + 6);
            if let Some(sentence) = same_check(&line.merged) {
                out.push_str(&format!("{indent}{}\n", style.dim(&sentence)));
            }
            for (model, main, sub) in &line.models {
                out.push_str(&row(
                    &indent,
                    digits + 6,
                    Label::Model(model),
                    [*main, *sub],
                    style,
                ));
            }
            if line.hook && line.breaks() > 0 {
                out.push_str(&format!("{indent}A Claude Code hook can block this.\n"));
            }
        }
    }

    let broken = &sections[0];
    let checks: usize = lines.iter().map(Line::checks).sum();
    out.push('\n');
    if checks > 0 {
        let first = broken.first().map(|line| line.first_break());
        out.push_str(&format!("{}\n", style.dim(&counts_sentence(first))));
    }
    if lines.iter().any(|l| l.common) {
        out.push_str("A common check is not in your rule files. Claude was never told it.\n");
    }
    if broken.is_empty() {
        if checks == 0 {
            out.push_str(&format!(
                "No rule was checked in the last {}. Use --days to read a longer period.\n",
                plural(days as usize, "day", "days")
            ));
        } else {
            out.push_str(&style.green(&format!(
                "No break. {} followed.",
                match checks {
                    1 => "The 1 check was".to_string(),
                    n => format!("All {} checks were", number(n)),
                }
            )));
            out.push('\n');
        }
    }

    let unchecked = format!(
        "See the {}",
        plural(judgment, "unchecked rule", "unchecked rules")
    );
    let mut steps = Vec::new();
    if let Some(line) = broken.first() {
        steps.push((
            "See each break of a rule",
            format!("yourowneval show {}", line.number),
        ));
    }
    if checks > 0 {
        steps.push((
            "Make a picture to share",
            "yourowneval report --card my-rules.png".to_string(),
        ));
    }
    if judgment > 0 {
        steps.push((unchecked.as_str(), "yourowneval rules".to_string()));
    }
    out.push_str(&next(&steps, style));
    out
}

/// The sentence under a line that holds several rules with the same check,
/// with the numbers of the other rules.
pub fn same_check(numbers: &[usize]) -> Option<String> {
    let join = |numbers: &[usize]| {
        let texts: Vec<String> = numbers.iter().map(|n| n.to_string()).collect();
        texts.join(", ")
    };
    let list = match numbers {
        [] => return None,
        [one] => return Some(format!("Same check as rule {one}")),
        [first @ .., last] if numbers.len() <= 5 => format!("{} and {last}", join(first)),
        _ => format!("{} and {} more", join(&numbers[..4]), numbers.len() - 4),
    };
    Some(format!("Same check as rules {list}"))
}

/// The sentence that explains the counts, with the counts of the first
/// broken line when there is one.
pub fn counts_sentence(cell: Option<Cell>) -> String {
    let (breaks, checks) = cell.map_or((2, 50), |cell| (cell.breaks, cell.checks));
    format!(
        "{} of {} means {} in {}.",
        number(breaks),
        number(checks),
        plural(breaks, "break", "breaks"),
        plural(checks, "check", "checks")
    )
}

/// The title of a section. The first one also has the titles of the
/// columns.
pub fn title(index: usize, first: bool, style: Style) -> String {
    let title = TITLES[index];
    let painted = match index {
        0 => style.red(title),
        1 => style.green(title),
        _ => style.bold(title),
    };
    if !first {
        return format!("{painted}\n");
    }
    format!(
        "{painted}{}{}{}{}\n",
        " ".repeat(LABEL - title.len()),
        style.dim("main agent"),
        " ".repeat(MAIN - "main agent".len()),
        style.dim("subagents")
    )
}

/// What a row of the report is about.
pub enum Label<'a> {
    Rule {
        text: &'a str,
        common: bool,
        /// In the section of the followed rules, so its counts are green.
        followed: bool,
    },
    Model(&'a str),
}

/// One row: `start`, which takes `indent` columns, the label, and the counts
/// of the main agent and of the subagents. The label is cut so that the row
/// fits in 80 columns, also with very large counts.
pub fn row(start: &str, indent: usize, label: Label, cells: [Cell; 2], style: Style) -> String {
    let model = matches!(label, Label::Model(_));
    let (text, mark, followed) = match label {
        Label::Rule {
            text,
            common,
            followed,
        } => (text, if common { " (common check)" } else { "" }, followed),
        Label::Model(text) => (text, "", false),
    };
    let [main, sub] = cells.map(|cell| cell.text());
    let main_width = MAIN.max(width(&main) + 1);
    let end = LABEL.min(COLUMNS.saturating_sub(main_width + width(&sub)));
    let room = end.saturating_sub(indent + 1 + width(mark));
    // Cleaned and measured before the color is added.
    let label = format!("{}{mark}", fit(&clean(text), room));
    let space = " ".repeat(end.saturating_sub(indent + width(&label)));
    let label = if model { style.dim(&label) } else { label };
    let paint = |cell: Cell, text: &str| {
        if cell.breaks > 0 {
            style.red(text)
        } else if cell.checks == 0 {
            style.dim(text)
        } else if followed {
            style.green(text)
        } else {
            text.to_string()
        }
    };
    format!(
        "{start}{label}{space}{}{}{}\n",
        paint(cells[0], &main),
        " ".repeat(main_width - width(&main)),
        paint(cells[1], &sub),
    )
}

#[cfg(test)]
mod tests;
