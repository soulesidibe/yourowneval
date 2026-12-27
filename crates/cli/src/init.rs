//! `yourowneval init`: suggests the rules of the rule files that a script can
//! check, and saves the ones that the user confirms. It never changes a
//! rule file, and it never prints a path.

use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::time::SystemTime;

use yourowneval_core::init::{Plan, Proposal, plan};
use yourowneval_core::loaded::Loaded;
use yourowneval_core::rules::{self, Declined, RulesFile};
use yourowneval_core::text::clean;
use yourowneval_core::{logs, paths, suggest};

use crate::layout::{COLUMNS, digits, fit, next, plain};
use crate::list::{SHORT_LIST, short_lines};
use crate::{Style, number};

/// The rule files of this many days are read.
const DAYS: u32 = 30;

pub fn run(yes: bool, logs: Option<PathBuf>, style: Style) -> Result<(), String> {
    let home = paths::tool_home().map_err(|e| e.to_string())?;
    let existing = match rules::read(&home) {
        Ok(file) => file,
        Err(rules::Error::Missing) => rules::RulesFile::default(),
        Err(error) => return Err(error.to_string()),
    };

    let mut files = Vec::new();
    let user_file = paths::user_rules().map_err(|e| e.to_string())?;
    match fs::read_to_string(user_file) {
        Ok(text) => files.push(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        // The kind of an IO error never holds a path.
        Err(error) => eprintln!("Cannot read your user CLAUDE.md: {}.", error.kind()),
    }
    let root = match logs {
        Some(root) => root,
        None => paths::log_root().map_err(|e| e.to_string())?,
    };
    let events = match logs::read(&root, DAYS, SystemTime::now()) {
        Ok(read) => read.events,
        Err(logs::Error::MissingFolder) => Vec::new(),
        Err(error) => return Err(error.to_string()),
    };
    for source in Loaded::new(&events).files() {
        if !files.contains(&source.content) {
            files.push(source.content.clone());
        }
    }

    let home_folder = paths::home_folder();
    let mut plan = plan(&files, &existing, &events, home_folder.as_deref());
    // The names of the subagents are in other files, read only when a
    // suggestion needs them to count its breaks.
    if plan
        .proposals
        .iter()
        .any(|p| p.suggestion.kind == suggest::AGENT_FILES)
    {
        if let Ok(read) = logs::read_with_agent_types(&root, DAYS, SystemTime::now()) {
            plan = yourowneval_core::init::plan(
                &files,
                &existing,
                &read.events,
                home_folder.as_deref(),
            );
        }
    }
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mode = if yes {
        Mode::AcceptAll
    } else if io::stdin().is_terminal() {
        Mode::Ask
    } else {
        Mode::PrintOnly
    };
    let entries = decide(
        &plan,
        files.len(),
        mode,
        &mut io::stdin().lock(),
        &mut out,
        style,
    )
    .map_err(crate::write_error)?;
    let Some(entries) = entries else {
        return Ok(());
    };
    if entries.toml.is_empty() {
        let _ = writeln!(out, "Nothing was changed.");
        return Ok(());
    }
    // The lock is taken only now, never while init waits for an answer.
    rules::append(&home, &entries.toml).map_err(|error| error.to_string())?;
    // Read again, for the counts and the numbers after the save.
    let file = rules::read(&home).map_err(|error| error.to_string())?;
    let _ = write!(out, "{}", saved(&file, &entries.judgment, style));
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    AcceptAll,
    Ask,
    PrintOnly,
}

/// What to add to `rules.toml`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Entries {
    toml: Vec<String>,
    /// The texts of the new rules that are not checked.
    judgment: Vec<String>,
}

/// The counts and the new rules that are not checked, with their numbers
/// in the saved `rules.toml`, then the next steps.
fn saved(file: &RulesFile, new: &[String], style: Style) -> String {
    let checked = file.rules.len();
    let keys: Vec<String> = new.iter().map(|text| suggest::key(text)).collect();
    let items: Vec<(usize, &str)> = file
        .unchecked()
        .into_iter()
        .enumerate()
        .filter(|(_, text)| keys.contains(&suggest::key(text)))
        .map(|(i, text)| (checked + 1 + i, text))
        .collect();
    let width = digits(checked.max(items.len()));
    let mut out = format!(
        "\n  {checked:>width$}  {}\n  {:>width$}  {}\n",
        if checked == 1 {
            "rule is checked"
        } else {
            "rules are checked"
        },
        items.len(),
        if items.len() == 1 {
            "new rule is not checked yet"
        } else {
            "new rules are not checked yet"
        },
    );
    let mut steps = vec![("See your report", "yourowneval".to_string())];
    if !items.is_empty() {
        let shown = items.len().min(SHORT_LIST);
        let last = items.iter().map(|item| item.0).max().unwrap_or(0);
        let (lines, cut) = short_lines(&items[..shown], digits(last), style);
        out.push('\n');
        out.push_str(&lines);
        if shown < items.len() {
            out.push_str(&format!(
                "  {} more: {}\n",
                number(items.len() - shown),
                style.cyan("yourowneval rules --all")
            ));
        }
        steps.push(("Read a rule in full", format!("yourowneval show {cut}")));
    }
    out.push_str(&next(&steps, style));
    out
}

/// Shows the plan and gets the choice of the user. `None` when nothing
/// must be saved.
fn decide(
    plan: &Plan,
    files: usize,
    mode: Mode,
    input: &mut impl BufRead,
    out: &mut impl Write,
    style: Style,
) -> io::Result<Option<Entries>> {
    match files {
        0 => writeln!(out, "No rule file was found.")?,
        1 => writeln!(out, "Read 1 rule file.")?,
        n => writeln!(out, "Read {n} rule files.")?,
    }
    if plan.nothing_checkable && files > 0 {
        writeln!(out, "No rule in your rule files can be checked yet.")?;
    }
    if plan.proposals.is_empty() && plan.judgment.is_empty() {
        writeln!(
            out,
            "No new rule to suggest. The rules that you confirmed are kept."
        )?;
        return Ok(None);
    }
    if plan.nothing_checkable && !plan.proposals.is_empty() {
        writeln!(out, "Here are common checks that you can turn on.")?;
    }

    let mut entries = Entries::default();
    let total = plan.proposals.len();
    for (n, proposal) in plan.proposals.iter().enumerate() {
        write!(out, "\n{}", describe(proposal, n + 1, total, style))?;
        let answer = match mode {
            Mode::PrintOnly => continue,
            Mode::AcceptAll => Answer::Yes(proposal.suggestion.label.clone()),
            Mode::Ask => ask(input, out, &proposal.suggestion.label)?,
        };
        match answer {
            Answer::Yes(label) => {
                entries.toml.push(rules::rule_toml(
                    &proposal.id,
                    &label,
                    proposal.text.as_deref(),
                    proposal.suggestion.kind,
                    &proposal.suggestion.patterns,
                    proposal.suggestion.scope.as_ref(),
                ));
                if let Some(id) = &proposal.cd_rule {
                    writeln!(
                        out,
                        "Your rule {id} also counts cd. Both rules now count cd."
                    )?;
                }
            }
            Answer::No => {
                let declined = match &proposal.text {
                    Some(text) => Declined::Text(text.clone()),
                    None => Declined::Id(proposal.id.clone()),
                };
                entries.toml.push(rules::declined_toml(&declined));
            }
            // The input ended: the rules not answered yet are asked again
            // next time.
            Answer::Stop => {
                writeln!(out)?;
                break;
            }
        }
    }

    if mode == Mode::PrintOnly {
        // Nothing is saved, so the new rules have no number yet.
        if !plan.judgment.is_empty() {
            writeln!(
                out,
                "\n{}.",
                match plan.judgment.len() {
                    1 => "1 new rule is not checked yet".to_string(),
                    n => format!("{} new rules are not checked yet", number(n)),
                }
            )?;
            for text in &plan.judgment {
                writeln!(out, "  {}", fit(&plain(text), COLUMNS - 2))?;
            }
        }
        writeln!(
            out,
            "\nNothing was changed. Run yourowneval init in a terminal to choose, \
             or add --yes to accept all suggestions."
        )?;
        return Ok(None);
    }
    for text in &plan.judgment {
        entries.judgment.push(text.clone());
        entries.toml.push(rules::judgment_toml(text));
    }
    Ok(Some(entries))
}

fn describe(proposal: &Proposal, n: usize, total: usize, style: Style) -> String {
    let suggestion = &proposal.suggestion;
    let rule = match &proposal.text {
        Some(text) => clean(text.trim()),
        None => "A common check, not from a rule file".to_string(),
    };
    let checks = match proposal.checks {
        1 => "1 check".to_string(),
        n => format!("{n} checks"),
    };
    let breaks = proposal.breaks.to_string();
    format!(
        "{}\n\
         Rule: {rule}\n\
         Type: {}\n\
         Looks for: {}\n\
         Breaks in the last {DAYS} days: {} in {checks}\n\
         Label: {}\n",
        style.bold(&format!("Suggestion {n} of {total}")),
        suggestion.kind,
        clean(&suggestion.looks_for),
        if proposal.breaks > 0 {
            style.red(&breaks)
        } else {
            style.green(&breaks)
        },
        style.bold(&clean(&suggestion.label)),
    )
}

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// Keep the rule, with this label.
    Yes(String),
    No,
    Stop,
}

fn ask(input: &mut impl BufRead, out: &mut impl Write, label: &str) -> io::Result<Answer> {
    loop {
        write!(
            out,
            "Keep this rule? Answer y for yes, n for no, or e to edit the label: "
        )?;
        out.flush()?;
        let Some(line) = read_line(input)? else {
            return Ok(Answer::Stop);
        };
        match line.to_lowercase().as_str() {
            "y" | "yes" => return Ok(Answer::Yes(label.to_string())),
            "n" | "no" => return Ok(Answer::No),
            "e" | "edit" => loop {
                write!(out, "New label: ")?;
                out.flush()?;
                let Some(label) = read_line(input)? else {
                    return Ok(Answer::Stop);
                };
                if !label.is_empty() {
                    return Ok(Answer::Yes(clean(&label)));
                }
                writeln!(out, "The label cannot be empty.")?;
            },
            _ => writeln!(out, "Please answer y, n or e.")?,
        }
    }
}

/// One trimmed line, or `None` at the end of the input.
fn read_line(input: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut line = String::new();
    if input.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(line.trim().to_string()))
}

#[cfg(test)]
mod tests;
