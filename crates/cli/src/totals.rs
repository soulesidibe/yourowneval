//! `yourowneval report --all`: the saved totals of all weeks, by model.
//! Each report also saves its weeks in `totals.json`.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

use yourowneval_core::check::check;
use yourowneval_core::logs::{self, Event};
use yourowneval_core::paths;
use yourowneval_core::rules::{self, Rule};
use yourowneval_core::text::clean;
use yourowneval_core::totals::{self, AgentKind, RuleTotals, Saved};

use crate::Style;
use crate::layout::{digits, fit, rule_number};
use crate::report::{Cell, LABEL, Label, counts_sentence, row, same_check, sections, title};

/// A model needs this many weeks with enough checks before a comparison.
const WEEKS: usize = 5;
/// The checks of a week that count for a comparison.
const WEEK_CHECKS: usize = 20;

/// Adds the weeks of `events` to `totals.json`. The report is still right
/// when the totals cannot be saved, so a problem is only told.
pub fn save(tool_home: &Path, rules: &[Rule], events: &[Event]) {
    match totals::save(
        tool_home,
        &check(rules, events, paths::home_folder().as_deref()),
    ) {
        Ok(saved) => tell(&saved),
        Err(error) => eprintln!("{error}"),
    }
}

fn tell(saved: &Saved) {
    if saved.newer {
        eprintln!(
            "{} was written by a newer version of yourowneval, so it was not changed.\n\
             Update yourowneval to save the weekly totals again.",
            totals::FILE
        );
    }
    if let Some(name) = &saved.damaged {
        eprintln!(
            "{} could not be read. It was kept as {name}, and new totals were started.",
            totals::FILE
        );
    }
}

pub fn run(days: u32, root: &Path, tool_home: &Path, style: Style) -> Result<String, String> {
    let file = match rules::read(tool_home) {
        Ok(file) => file,
        Err(rules::Error::Missing) => {
            return Err(format!(
                "{}\nRun yourowneval init first.",
                rules::Error::Missing
            ));
        }
        Err(error) => return Err(error.to_string()),
    };
    // The saved weeks are shown also when Claude Code deleted all its logs.
    let events =
        match crate::reading(|| crate::read_logs(root, days, SystemTime::now(), &file.rules)) {
            Ok(logs) => {
                // The saved weeks keep their higher counts, so only the weeks of
                // the logs that are read miss these logs.
                if let Some(line) = crate::unopened_links(logs.stats.unopened_links) {
                    eprintln!("{line}");
                }
                logs.events
            }
            Err(logs::Error::MissingFolder) => Vec::new(),
            Err(error) => return Err(error.to_string()),
        };
    let saved = totals::save(
        tool_home,
        &check(&file.rules, &events, paths::home_folder().as_deref()),
    )
    .map_err(|e| e.to_string())?;
    tell(&saved);
    Ok(render(&file.rules, &saved.totals.rules, style))
}

pub fn render(rules: &[Rule], totals: &BTreeMap<String, RuleTotals>, style: Style) -> String {
    let weeks: Vec<&str> = totals
        .values()
        .flat_map(|rule| rule.weeks.iter().map(|w| w.week.as_str()))
        .collect();
    let (Some(first), Some(last)) = (weeks.iter().min(), weeks.iter().max()) else {
        return "No week is saved yet.\n".to_string();
    };
    let mut out = if first == last {
        format!("All saved weeks: {first}\n")
    } else {
        format!("All saved weeks: {first} to {last}\n")
    };
    // Only the rules of rules.toml are shown, as the totals hold no label.
    let empty = RuleTotals::default();
    let entries: Vec<Entry> = rules
        .iter()
        .enumerate()
        .map(|(i, rule)| {
            let models = models(totals.get(&rule.id).unwrap_or(&empty));
            let all = |main: bool| {
                models
                    .values()
                    .map(|m| if main { m.main } else { m.subagents })
                    .fold(Cell::empty("no check"), add)
            };
            Entry {
                number: i + 1,
                rule,
                main: all(true),
                subagents: all(false),
                models,
            }
        })
        .collect();
    let sections = sections(&entries, Entry::counts);
    let digits = digits(rules.len());
    let indent = " ".repeat(digits + 6);
    for (index, section) in sections.iter().enumerate() {
        if section.is_empty() {
            continue;
        }
        out.push('\n');
        out.push_str(&title(index, index == first_section(&sections), style));
        for entry in section {
            let start = format!("  {}  ", rule_number(entry.number, digits, style));
            let label = Label::Rule {
                text: &entry.rule.label,
                common: entry.rule.text.is_none(),
                followed: index == 1,
            };
            out.push_str(&row(
                &start,
                digits + 4,
                label,
                [entry.main, entry.subagents],
                style,
            ));
            // Each rule has its own line here, so each names the others.
            let same: Vec<usize> = rules
                .iter()
                .enumerate()
                .filter(|(i, rule)| i + 1 != entry.number && rule.check.same_as(&entry.rule.check))
                .map(|(i, _)| i + 1)
                .collect();
            if let Some(sentence) = same_check(&same) {
                out.push_str(&format!("{indent}{}\n", style.dim(&sentence)));
            }
            for (name, model) in &entry.models {
                // The weeks that count, so that a reader sees why more are
                // needed.
                let weeks = format!(
                    "({} of {})",
                    crate::number(model.full()),
                    crate::plural(model.weeks.len(), "week counts", "weeks count")
                );
                let room = (LABEL - digits - 7).saturating_sub(weeks.len() + 1);
                let label = format!("{} {weeks}", fit(&clean(name), room));
                out.push_str(&row(
                    &indent,
                    digits + 6,
                    Label::Model(&label),
                    [model.main, model.subagents],
                    style,
                ));
            }
            if entry.models.len() > 1 {
                let mut short = false;
                for (name, model) in &entry.models {
                    let full = model.full();
                    if full < WEEKS {
                        short = true;
                        out.push_str(&format!(
                            "{indent}Needs {} on {} before a comparison.\n",
                            crate::plural(WEEKS - full, "more week", "more weeks"),
                            fit(&clean(name), 30)
                        ));
                    }
                }
                if !short {
                    out.push_str(&format!(
                        "{indent}Enough weeks to compare. The comparison comes in a later version.\n"
                    ));
                }
            }
        }
    }
    let first_break = sections[0].first().map(|entry| entry.first_break());
    out.push_str(&format!("\n{}\n", style.dim(&counts_sentence(first_break))));
    if rules.iter().any(|rule| rule.text.is_none()) {
        out.push_str("A common check is not in your rule files. Claude was never told it.\n");
    }
    out.push_str(&format!(
        "A week counts for a comparison when it has at least {WEEK_CHECKS} checks.\n"
    ));
    out
}

/// The index of the first section that is not empty, which gets the titles
/// of the columns.
fn first_section<T>(sections: &[Vec<T>; 3]) -> usize {
    sections.iter().position(|s| !s.is_empty()).unwrap_or(0)
}

/// A rule of rules.toml with its saved totals.
struct Entry<'a> {
    number: usize,
    rule: &'a Rule,
    main: Cell,
    subagents: Cell,
    models: BTreeMap<String, Model>,
}

impl Entry<'_> {
    fn counts(&self) -> (usize, usize) {
        (
            self.main.breaks + self.subagents.breaks,
            self.main.checks + self.subagents.checks,
        )
    }

    fn first_break(&self) -> Cell {
        if self.main.breaks > 0 {
            self.main
        } else {
            self.subagents
        }
    }
}

struct Model {
    main: Cell,
    subagents: Cell,
    /// The checks of each week, main agent and subagents together.
    weeks: BTreeMap<String, usize>,
}

/// The weeks of a rule, by model.
fn models(totals: &RuleTotals) -> BTreeMap<String, Model> {
    let mut models: BTreeMap<String, Model> = BTreeMap::new();
    for week in &totals.weeks {
        let model = models.entry(week.model.clone()).or_insert(Model {
            main: Cell::empty("no check"),
            subagents: Cell::empty("no check"),
            weeks: BTreeMap::new(),
        });
        let cell = match week.agent {
            AgentKind::Main => &mut model.main,
            AgentKind::Subagent => &mut model.subagents,
        };
        cell.checks += week.checks;
        cell.breaks += week.breaks;
        *model.weeks.entry(week.week.clone()).or_default() += week.checks;
    }
    models
}

impl Model {
    /// The weeks with enough checks for a comparison.
    fn full(&self) -> usize {
        self.weeks.values().filter(|&&c| c >= WEEK_CHECKS).count()
    }
}

fn add(a: Cell, b: Cell) -> Cell {
    Cell {
        checks: a.checks + b.checks,
        breaks: a.breaks + b.breaks,
        empty: a.empty,
    }
}

#[cfg(test)]
mod tests;
