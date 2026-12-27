//! `yourowneval rules`: the rules of `rules.toml`, with their numbers. The
//! checked rules come first, then the rules that are not checked yet, each
//! in the order of the file.

use yourowneval_core::paths;
use yourowneval_core::rules::{self, RulesFile};
use yourowneval_core::text::clean;

use crate::Style;
use crate::layout::{COLUMNS, digits, fit, next, pad, plain, rule_number};
use crate::report::LABEL;

/// The rules that are not checked listed without `--all`.
pub const SHORT_LIST: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// One line for each rule, and only the first unchecked rules.
    Short,
    /// One line for each rule.
    All,
    /// The full text of each rule and the id of each checked rule.
    Full,
}

pub fn run(mode: Mode, style: Style) -> Result<String, String> {
    let home = paths::tool_home().map_err(|e| e.to_string())?;
    match rules::read(&home) {
        Ok(file) => Ok(render(&file, mode, style)),
        Err(rules::Error::Missing) => Err(format!(
            "{}\nRun yourowneval init first.",
            rules::Error::Missing
        )),
        Err(error) => Err(error.to_string()),
    }
}

pub fn render(file: &RulesFile, mode: Mode, style: Style) -> String {
    let unchecked = file.unchecked();
    let person = file.for_person();
    if file.rules.is_empty() && unchecked.is_empty() && person.is_empty() {
        let steps = [("Choose the rules to check", "yourowneval init".to_string())];
        return format!("No rule in rules.toml yet.\n{}", next(&steps, style));
    }
    let mut out = String::new();
    if !file.rules.is_empty() {
        out.push_str(&format!(
            "{} ({})\n",
            style.green("CHECKED"),
            file.rules.len()
        ));
        let digits = digits(file.rules.len());
        let indent = " ".repeat(digits + 6);
        for (i, rule) in file.rules.iter().enumerate() {
            let label = fit(&clean(&rule.label), LABEL - digits - 5);
            out.push_str(&format!(
                "  {}  {}{}\n",
                rule_number(i + 1, digits, style),
                pad(&label, LABEL - digits - 4),
                style.dim(kind_words(rule.check.kind()))
            ));
            if mode == Mode::Full {
                out.push_str(&format!("{indent}Id: {}\n", rule.id));
                match &rule.text {
                    Some(text) => out.push_str(&full_text(text, &indent)),
                    None => {
                        out.push_str(&format!("{indent}A common check, not from a rule file.\n"))
                    }
                }
            }
        }
    }
    let digits = digits(file.rules.len() + unchecked.len() + person.len());
    let mut first = file.rules.len() + 1;
    let mut cut = None;
    let mut more = false;
    let sections = [
        (style.bold("NOT CHECKED YET"), None, &unchecked),
        (
            style.bold("A PERSON MUST JUDGE"),
            Some("yourowneval cannot tell if Claude follows these rules."),
            &person,
        ),
    ];
    for (title, note, texts) in sections {
        if texts.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("{title} ({})\n", texts.len()));
        if let Some(note) = note {
            out.push_str(&format!("{note}\n"));
        }
        if mode == Mode::Full {
            let indent = " ".repeat(digits + 4);
            for (i, text) in texts.iter().enumerate() {
                let text = full_text(text, &indent);
                out.push_str(&format!(
                    "  {}  {}",
                    rule_number(first + i, digits, style),
                    text.trim_start()
                ));
            }
        } else {
            let shown = match mode {
                Mode::Short => texts.len().min(SHORT_LIST),
                _ => texts.len(),
            };
            more |= shown < texts.len();
            let items: Vec<(usize, &str)> = texts[..shown]
                .iter()
                .enumerate()
                .map(|(i, text)| (first + i, *text))
                .collect();
            let (lines, this_cut) = short_lines(&items, digits, style);
            out.push_str(&lines);
            cut = cut.or((this_cut != items[0].0).then_some(this_cut));
            cut.get_or_insert(items[0].0);
        }
        first += texts.len();
    }
    if mode == Mode::Full || (unchecked.is_empty() && person.is_empty()) {
        return out;
    }
    let mut steps = Vec::new();
    if more {
        steps.push(("List all of them", "yourowneval rules --all".to_string()));
    }
    if let Some(cut) = cut {
        steps.push(("Read a rule in full", format!("yourowneval show {cut}")));
    }
    if !file.for_claude().is_empty() {
        steps.push(("Check more rules", "yourowneval prompt".to_string()));
    }
    out.push_str(&next(&steps, style));
    out
}

/// One line for each rule that is not checked, after its number on
/// `digits` columns. Also the number of the first text that was cut, or of
/// the first one when none was cut, to read in full.
pub fn short_lines(items: &[(usize, &str)], digits: usize, style: Style) -> (String, usize) {
    let mut out = String::new();
    let mut cut = None;
    for &(number, text) in items {
        let short = plain(text);
        let line = fit(&short, COLUMNS - digits - 4);
        if line != short && cut.is_none() {
            cut = Some(number);
        }
        out.push_str(&format!(
            "  {}  {line}\n",
            rule_number(number, digits, style)
        ));
    }
    let first = items.first().map_or(0, |item| item.0);
    (out, cut.unwrap_or(first))
}

/// The text as written, each of its lines cleaned and after `indent`.
fn full_text(text: &str, indent: &str) -> String {
    let mut out = String::new();
    for line in text.trim().lines() {
        let line = clean(line.trim());
        if line.is_empty() {
            out.push('\n');
        } else {
            out.push_str(&format!("{indent}{line}\n"));
        }
    }
    out
}

/// The type of a rule in simple words.
pub fn kind_words(kind: &str) -> &'static str {
    match kind {
        "forbidden_command" => "commands",
        "protected_files" | "agent_files" => "file edits",
        "commit_message" => "commit messages",
        "reply_text" => "replies",
        "code_text" => "code",
        "root_folder" => "folder of commands",
        _ => "",
    }
}

#[cfg(test)]
mod tests;
