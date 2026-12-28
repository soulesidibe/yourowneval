//! `yourowneval init`: suggests the rules of the rule files that a script can
//! check, and saves the ones that the user confirms. It never changes a
//! rule file, and it never prints a path.

use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use yourowneval_core::init::{Plan, Proposal, new_id, plan};
use yourowneval_core::loaded::Loaded;
use yourowneval_core::proposals::{self, Proposals, Proposed};
use yourowneval_core::rules::{self, Declined, RulesFile};
use yourowneval_core::suggest::Suggestion;
use yourowneval_core::text::clean;
use yourowneval_core::{logs, paths, suggest};

use crate::layout::{COLUMNS, digits, fit, next, plain};
use crate::list::{SHORT_LIST, short_lines};
use crate::{Style, number, plural};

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
    let events = match crate::reading(|| logs::read(&root, DAYS, SystemTime::now())) {
        Ok(read) => {
            // The counts of the suggestions miss the logs behind them too.
            if let Some(line) = crate::unopened_links(read.stats.unopened_links) {
                eprintln!("{line}");
            }
            read.events
        }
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
    let mut claude = claude_entries(&home, &existing, &plan)?;
    // The names of the subagents are in other files, read only when a
    // check needs them to count its breaks.
    let agents = plan
        .proposals
        .iter()
        .map(|p| &p.suggestion)
        .chain(
            claude
                .iter()
                .flat_map(|c| c.rules.iter().map(|r| &r.suggestion)),
        )
        .any(|s| s.kind == suggest::AGENT_FILES);
    let mut events = events;
    if agents {
        if let Ok(read) =
            crate::reading(|| logs::read_with_agent_types(&root, DAYS, SystemTime::now()))
        {
            events = read.events;
            plan = yourowneval_core::init::plan(&files, &existing, &events, home_folder.as_deref());
        }
    }
    if let Some(claude) = &mut claude {
        proposals::count(&mut claude.rules, &events, home_folder.as_deref());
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
    answer(
        &home,
        &plan,
        claude.as_ref(),
        files.len(),
        mode,
        &mut io::stdin().lock(),
        &mut out,
        style,
    )
}

/// The entries of `proposals.toml`. The user is asked once about a text:
/// an entry for a text that init suggests a check for itself is left out.
fn claude_entries(
    home: &Path,
    existing: &RulesFile,
    plan: &Plan,
) -> Result<Option<Proposals>, String> {
    let own: Vec<&str> = plan
        .proposals
        .iter()
        .filter_map(|p| p.text.as_deref())
        .collect();
    Ok(proposals::read(home)?.map(|text| proposals::parse(&text, existing, &own)))
}

/// Asks about the plan and the proposals of Claude, saves the answers and
/// tells what comes next.
#[allow(clippy::too_many_arguments)]
fn answer(
    home: &Path,
    plan: &Plan,
    claude: Option<&Proposals>,
    files: usize,
    mode: Mode,
    input: &mut impl BufRead,
    out: &mut impl Write,
    style: Style,
) -> Result<(), String> {
    let entries =
        decide(plan, claude, files, mode, input, out, style).map_err(crate::write_error)?;
    if mode == Mode::PrintOnly {
        return Ok(());
    }
    let read = |home: &Path| match rules::read(home) {
        Ok(file) => Ok(file),
        Err(rules::Error::Missing) => Ok(RulesFile::default()),
        Err(error) => Err(error.to_string()),
    };
    let Some(entries) = entries else {
        let _ = write!(out, "{}", paste(&read(home)?, claude.is_some()));
        return Ok(());
    };
    let changed = !entries.toml.is_empty() || !entries.person.is_empty();
    let answered = claude.is_some() && entries.summary != Summary::default();
    if changed {
        // The lock is taken only now, never while init waits for an answer.
        rules::save(home, &entries.toml, &entries.person).map_err(|error| error.to_string())?;
    } else if !answered {
        let _ = writeln!(out, "Nothing was changed.");
    }
    if entries.done {
        proposals::remove(home)
            .map_err(|error| format!("Cannot remove {}: {}.", proposals::FILE, error.kind()))?;
    } else if claude.is_some() {
        private(&home.join(proposals::FILE));
    }
    // Read again, for the counts and the numbers after the save.
    let file = read(home)?;
    if answered {
        let mut steps = vec![("See your report", "yourowneval".to_string())];
        if !file.not_checked().is_empty() {
            steps.push(("See the rules", "yourowneval rules".to_string()));
        }
        let _ = write!(out, "{}{}", summary(&entries.summary), next(&steps, style));
    } else if changed {
        let _ = write!(out, "{}", saved(&file, &entries.judgment, style));
    }
    let _ = write!(out, "{}", paste(&file, claude.is_some() && !entries.done));
    Ok(())
}

/// A file that Claude wrote gets the rights of the other files of the tool
/// in `~/.yourowneval`: only the user can read it.
fn private(path: &Path) {
    #[cfg(unix)]
    if path.parent() == paths::default_tool_home().as_deref() {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// The lines of the answers about `proposals.toml`. A line with 0 is left
/// out.
fn summary(summary: &Summary) -> String {
    let lines = [
        (
            summary.checked,
            "new rule is checked",
            "new rules are checked",
        ),
        (
            summary.person,
            "rule needs a person to judge",
            "rules need a person to judge",
        ),
        (
            summary.information,
            "text is only information, removed from the list",
            "texts are only information, removed from the list",
        ),
        (summary.refused, "check refused", "checks refused"),
    ];
    let width = digits(lines.iter().map(|line| line.0).max().unwrap_or(0));
    let mut out = String::from("\n");
    for (n, one, many) in lines {
        if n > 0 {
            let words = if n == 1 { one } else { many };
            out.push_str(&format!("  {:>width$}  {words}\n", number(n)));
        }
    }
    out
}

/// The sentence to paste in Claude Code, when a rule is not checked yet and
/// no entry of `proposals.toml` waits for an answer.
fn paste(file: &RulesFile, waiting: bool) -> String {
    let n = file.for_claude().len();
    if n == 0 || waiting {
        return String::new();
    }
    // `rules` lists all the rules not checked yet, also those with a refused
    // check that Claude leaves out, so both numbers are told.
    let all = file.unchecked().len();
    let first = match (all - n, n) {
        (0, 1) => {
            "1 rule is not checked yet. Your Claude can try to write a check for it.".to_string()
        }
        (0, n) => format!(
            "{} rules are not checked yet. Your Claude can write checks for some of them.",
            number(n)
        ),
        (refused, others) => format!(
            "{} rules are not checked yet. You refused a check for {} of them.\n{}",
            number(all),
            number(refused),
            if others == 1 {
                "Your Claude can try to write a check for the other one."
            } else {
                "Your Claude can write checks for some of the others."
            }
        ),
    };
    format!(
        "\n{first}\nPaste this in Claude Code. It uses some of your Claude limit, once:\n\n  \
         Run \"yourowneval prompt\" and do what it says.\n"
    )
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
    /// The texts to mark with `person = true`.
    person: Vec<String>,
    /// The answers about `proposals.toml`.
    summary: Summary,
    /// Each entry of `proposals.toml` has its answer, so the file can go.
    done: bool,
}

/// What the user answered about `proposals.toml`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Summary {
    /// The checks accepted in this run.
    checked: usize,
    person: usize,
    information: usize,
    refused: usize,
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

/// Shows the plan and the proposals of Claude, and gets the choice of the
/// user. `None` when nothing must be saved.
fn decide(
    plan: &Plan,
    claude: Option<&Proposals>,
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
        if claude.is_none() {
            return Ok(None);
        }
    }
    if plan.nothing_checkable && !plan.proposals.is_empty() {
        writeln!(out, "Here are common checks that you can turn on.")?;
    }
    let empty = Proposals::default();
    let claude_entries = claude.unwrap_or(&empty);
    if !claude_entries.errors.is_empty() {
        writeln!(
            out,
            "\n{} of {} cannot be used. {} in the file:",
            plural(claude_entries.errors.len(), "entry", "entries"),
            proposals::FILE,
            if claude_entries.errors.len() == 1 {
                "It stays"
            } else {
                "They stay"
            },
        )?;
        for error in &claude_entries.errors {
            writeln!(out, "  {}", clean(error))?;
        }
    }
    // Claude cannot accept its own checks: --yes leaves them for a person.
    let theirs: &[Proposed] = if mode == Mode::AcceptAll {
        &[]
    } else {
        &claude_entries.rules
    };

    let mut entries = Entries::default();
    let mut ids = plan.ids.clone();
    let total = plan.proposals.len() + theirs.len();
    let mut stopped = false;
    let own = plan.proposals.iter().map(|p| (Shown::of(p), Some(p)));
    let by_claude = theirs.iter().map(|p| {
        let shown = Shown {
            text: Some(p.text.as_str()),
            suggestion: &p.suggestion,
            checks: p.checks,
            breaks: p.breaks,
            by_claude: true,
        };
        (shown, None)
    });
    for (n, (shown, proposal)) in own.chain(by_claude).enumerate() {
        let (text, suggestion) = (shown.text, shown.suggestion);
        write!(out, "\n{}", describe(&shown, n + 1, total, style))?;
        let answer = match mode {
            Mode::PrintOnly => continue,
            Mode::AcceptAll => Answer::Yes(suggestion.label.clone()),
            Mode::Ask => ask(input, out, &suggestion.label)?,
        };
        let Some(proposal) = proposal else {
            let text = text.unwrap_or_default();
            match answer {
                Answer::Yes(label) => {
                    let id = new_id(&suggestion.label, &ids);
                    ids.insert(id.clone());
                    entries.toml.push(rules::rule_toml(
                        &id,
                        &label,
                        Some(text),
                        suggestion.kind,
                        &suggestion.patterns,
                        suggestion.scope.as_ref(),
                    ));
                    entries.summary.checked += 1;
                }
                // A refused check is not asked again, and the rule then
                // needs a person, so Claude does not read it again.
                Answer::No => {
                    entries
                        .toml
                        .push(rules::declined_toml(&Declined::Text(text.to_string())));
                    entries.person.push(text.to_string());
                    entries.summary.refused += 1;
                    entries.summary.person += 1;
                }
                Answer::Stop => {
                    writeln!(out)?;
                    stopped = true;
                    break;
                }
            }
            continue;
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
                entries.summary.checked += 1;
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
                entries.summary.refused += 1;
            }
            // The input ended: the rules not answered yet are asked again
            // next time.
            Answer::Stop => {
                writeln!(out)?;
                stopped = true;
                break;
            }
        }
    }

    let information = &claude_entries.information;
    if !information.is_empty() && mode != Mode::AcceptAll && !stopped {
        writeln!(out)?;
        for text in information {
            writeln!(out, "  {}", fit(&plain(text), COLUMNS - 2))?;
        }
        let question = match information.len() {
            1 => "1 text is only information. Take it out of the list? y/n".to_string(),
            n => format!(
                "{} texts are only information. Take them out of the list? y/n",
                number(n)
            ),
        };
        match mode {
            Mode::Ask => match yes_no(input, out, &question)? {
                Some(true) => {
                    entries
                        .toml
                        .extend(information.iter().map(|t| rules::information_toml(t)));
                    entries.summary.information = information.len();
                }
                Some(false) => {}
                None => {
                    writeln!(out)?;
                    stopped = true;
                }
            },
            _ => writeln!(out, "{question}")?,
        }
    }
    let person = &claude_entries.person;
    if !person.is_empty() {
        match mode {
            // Saved with no question: these rules stay as they are, only
            // in their own list.
            Mode::Ask => {
                entries.person.extend(person.iter().cloned());
                entries.summary.person += person.len();
            }
            Mode::PrintOnly => writeln!(
                out,
                "\n{} for a person to judge.",
                plural(person.len(), "rule is", "rules are")
            )?,
            Mode::AcceptAll => {}
        }
    }
    if mode == Mode::AcceptAll && claude_entries.waiting() > 0 {
        writeln!(
            out,
            "\n--yes never accepts the entries of {}. \
             Run yourowneval init in a terminal to answer them.",
            proposals::FILE
        )?;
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
    entries.done = claude.is_some_and(|c| c.errors.is_empty()) && mode == Mode::Ask && !stopped;
    Ok(Some(entries))
}

/// A check to show: a suggestion of init or a proposal of Claude.
struct Shown<'a> {
    /// The rule text from a rule file. A common check has none.
    text: Option<&'a str>,
    suggestion: &'a Suggestion,
    checks: usize,
    breaks: usize,
    by_claude: bool,
}

impl<'a> Shown<'a> {
    fn of(proposal: &'a Proposal) -> Shown<'a> {
        Shown {
            text: proposal.text.as_deref(),
            suggestion: &proposal.suggestion,
            checks: proposal.checks,
            breaks: proposal.breaks,
            by_claude: false,
        }
    }
}

fn describe(shown: &Shown, n: usize, total: usize, style: Style) -> String {
    let suggestion = shown.suggestion;
    let rule = match shown.text {
        Some(text) => clean(text.trim()),
        None => "A common check, not from a rule file".to_string(),
    };
    let checks = match shown.checks {
        1 => "1 check".to_string(),
        n => format!("{n} checks"),
    };
    let breaks = shown.breaks.to_string();
    format!(
        "{}\n{}\
         Rule: {rule}\n\
         Type: {}\n\
         Looks for: {}\n\
         Breaks in the last {DAYS} days: {} in {checks}\n\
         Label: {}\n",
        style.bold(&format!("Suggestion {n} of {total}")),
        if shown.by_claude {
            "Proposed by Claude\n"
        } else {
            ""
        },
        suggestion.kind,
        clean(&suggestion.looks_for),
        if shown.breaks > 0 {
            style.red(&breaks)
        } else {
            style.green(&breaks)
        },
        style.bold(&clean(&suggestion.label)),
    )
}

/// Asks a question with a yes or no answer. `None` at the end of the input.
fn yes_no(
    input: &mut impl BufRead,
    out: &mut impl Write,
    question: &str,
) -> io::Result<Option<bool>> {
    loop {
        write!(out, "{question} ")?;
        out.flush()?;
        let Some(line) = read_line(input)? else {
            return Ok(None);
        };
        match line.to_lowercase().as_str() {
            "y" | "yes" => return Ok(Some(true)),
            "n" | "no" => return Ok(Some(false)),
            _ => writeln!(out, "Please answer y or n.")?,
        }
    }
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
