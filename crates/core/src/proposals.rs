//! Reads `proposals.toml`, the checks that the Claude of the user wrote for
//! the rules that are not checked, beside `rules.toml`:
//!
//! ```toml
//! [[rule]]
//! text = "Never open the store database directly."
//! label = "Never open the store database directly"
//! type = "forbidden_command"
//! commands = ["sqlite3 store.db"]
//!
//! [[information]]
//! text = "The store keeps its data between two starts."
//!
//! [[person]]
//! text = "Keep functions short."
//! ```
//!
//! Each entry is read apart, so a wrong entry never stops the others. An
//! entry counts only for a rule of `rules.toml` that is not checked. The
//! file is written by a model, so a message never quotes it.

use std::fs;
use std::io;
use std::path::Path;

use serde::Deserialize;
use toml::Spanned;

use crate::check::check;
use crate::logs::Event;
use crate::rules::{self, CodeScope, Declined, RulesFile};
use crate::suggest::{self, Suggestion};
use crate::text::clean;

pub const FILE: &str = "proposals.toml";

/// A check that Claude proposes for a rule that is not checked.
#[derive(Debug)]
pub struct Proposed {
    /// The text as saved in `rules.toml`.
    pub text: String,
    pub suggestion: Suggestion,
    pub checks: usize,
    pub breaks: usize,
}

/// The entries of `proposals.toml` that wait for an answer, and the wrong
/// ones.
#[derive(Debug, Default)]
pub struct Proposals {
    pub rules: Vec<Proposed>,
    /// The texts that are only information.
    pub information: Vec<String>,
    /// The texts that a person must judge.
    pub person: Vec<String>,
    /// One line for each wrong entry, with its number and the reason.
    pub errors: Vec<String>,
}

impl Proposals {
    /// The number of entries that wait for an answer.
    pub fn waiting(&self) -> usize {
        self.rules.len() + self.information.len() + self.person.len()
    }
}

/// The text of `proposals.toml` in `folder`, or `None` when there is none.
pub fn read(folder: &Path) -> Result<Option<String>, String> {
    match fs::read(folder.join(FILE)) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        // The kind of an IO error never holds a path.
        Err(error) => Err(format!("Cannot read {FILE}: {}.", error.kind())),
    }
}

/// Removes `proposals.toml` in `folder`, under the lock of the tool.
pub fn remove(folder: &Path) -> io::Result<()> {
    let _lock = crate::files::Lock::new(folder)?;
    match fs::remove_file(folder.join(FILE)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    #[serde(default)]
    rule: Vec<Spanned<toml::Table>>,
    #[serde(default)]
    information: Vec<Spanned<toml::Table>>,
    #[serde(default)]
    person: Vec<Spanned<toml::Table>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Rule,
    Information,
    Person,
}

/// Reads the text of `proposals.toml`, for the rules of `existing`. An
/// entry for one of the texts that init suggests a check for, `own`, is
/// answered by the answer to that suggestion, so it is left out.
pub fn parse(text: &str, existing: &RulesFile, own: &[&str]) -> Proposals {
    let line = |at: usize| {
        1 + text.as_bytes()[..at.min(text.len())]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
    };
    let mut found = Proposals::default();
    let raw: RawFile = match toml::from_str(text) {
        Ok(raw) => raw,
        Err(error) => {
            let mut reason = rules::without_strings(error.message().trim());
            if let Some(first) = reason.get(..1) {
                reason.replace_range(..1, &first.to_uppercase());
            }
            if !reason.ends_with('.') {
                reason.push('.');
            }
            let at = error.span().map_or(0, |span| span.start);
            found
                .errors
                .push(format!("Cannot use {FILE}. Line {}: {reason}", line(at)));
            return found;
        }
    };
    let mut entries: Vec<(Kind, Spanned<toml::Table>)> = Vec::new();
    entries.extend(raw.rule.into_iter().map(|e| (Kind::Rule, e)));
    entries.extend(raw.information.into_iter().map(|e| (Kind::Information, e)));
    entries.extend(raw.person.into_iter().map(|e| (Kind::Person, e)));
    entries.sort_by_key(|(_, entry)| entry.span().start);

    let key = suggest::key;
    let answered: Vec<String> = existing
        .rules
        .iter()
        .filter_map(|rule| rule.text.as_deref())
        .chain(existing.information.iter().map(String::as_str))
        .chain(existing.declined.iter().filter_map(|d| match d {
            Declined::Text(text) => Some(text.as_str()),
            Declined::Id(_) => None,
        }))
        .chain(own.iter().copied())
        .map(key)
        .collect();
    let person: Vec<String> = existing.for_person().into_iter().map(key).collect();
    let open = existing.not_checked();
    let mut seen = Vec::new();
    for (n, (kind, entry)) in entries.into_iter().enumerate() {
        let at = line(entry.span().start);
        let table = entry.into_inner();
        let result = (|| {
            let Some(toml::Value::String(text)) = table.get("text") else {
                return Err("The entry needs a text.".to_string());
            };
            let wanted = key(text);
            if seen.contains(&wanted) {
                return Err("Another entry has the same text.".to_string());
            }
            if answered.contains(&wanted) || (kind == Kind::Person && person.contains(&wanted)) {
                return Ok(None);
            }
            let Some(saved) = open.iter().find(|t| key(t) == wanted) else {
                return Err("The text is not a rule of rules.toml that is not checked.".to_string());
            };
            if kind != Kind::Rule {
                if table.len() > 1 {
                    return Err("An entry of this kind can only have text.".to_string());
                }
                return Ok(Some((kind, saved.to_string(), None)));
            }
            proposed(&table, saved).map(|rule| Some((kind, saved.to_string(), Some(rule))))
        })();
        if result.is_ok() {
            if let Some(toml::Value::String(text)) = table.get("text") {
                seen.push(key(text));
            }
        }
        match result {
            Ok(None) => {}
            Ok(Some((_, _, Some(rule)))) => found.rules.push(rule),
            Ok(Some((Kind::Information, text, None))) => found.information.push(text),
            Ok(Some((_, text, None))) => found.person.push(text),
            Err(reason) => found
                .errors
                .push(format!("Entry {}, line {at}: {reason}", n + 1)),
        }
    }
    found
}

/// A `[[rule]]` entry as a check, made valid by the same rules as a rule of
/// `rules.toml`.
fn proposed(table: &toml::Table, text: &str) -> Result<Proposed, String> {
    let mut toml = String::from("[[rule]]\nid = \"proposed\"\n");
    for (name, value) in table {
        match name.as_str() {
            "id" => return Err("Leave out id: yourowneval makes it.".to_string()),
            "version" => return Err("Leave out version: yourowneval makes it.".to_string()),
            "text" => continue,
            _ => {}
        }
        const LISTS: [&str; 6] = [
            "commands",
            "files",
            "forbidden",
            "except_files",
            "agents",
            "folders",
        ];
        let value = match value {
            toml::Value::String(one) if !LISTS.contains(&name.as_str()) => rules::toml_string(one),
            toml::Value::Array(list) if LISTS.contains(&name.as_str()) => {
                let items: Option<Vec<String>> = list
                    .iter()
                    .map(|item| item.as_str().map(rules::toml_string))
                    .collect();
                let Some(items) = items else {
                    return Err(format!("The value of {name} must be a list of texts."));
                };
                format!("[{}]", items.join(", "))
            }
            _ if LISTS.contains(&name.as_str()) => {
                return Err(format!("The value of {name} must be a list of texts."));
            }
            _ => return Err(format!("The value of {} must be a text.", clean(name))),
        };
        toml.push_str(&format!("{} = {value}\n", rules::toml_string(name)));
    }
    toml.push_str(&format!("text = {}\n", rules::toml_string(text)));
    let file = rules::parse(&toml).map_err(|error| match error {
        rules::Error::Invalid { reason, .. } => reason,
        other => other.to_string(),
    })?;
    let Some(rule) = file.rules.into_iter().next() else {
        return Err("The entry is not a rule.".to_string());
    };
    let kind = rule.check.kind();
    let strings = |name: &str| -> Vec<String> {
        table
            .get(name)
            .and_then(toml::Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let list = match kind {
        "forbidden_command" => "commands",
        "protected_files" => "files",
        "agent_files" => "agents",
        "root_folder" => "folders",
        _ => "forbidden",
    };
    let patterns = strings(list);
    let scope = matches!(kind, "code_text" | "agent_files").then(|| CodeScope {
        files: strings("files"),
        except_files: strings("except_files"),
        everywhere: table.get("where").and_then(toml::Value::as_str) == Some("all"),
        changes: table.contains_key("count"),
    });
    let mut label = clean(&rule.label);
    let mut looks_for = looks_for(kind, &patterns, scope.as_ref());
    // "Never run * --skip-cache" does not tell what the check does.
    if let Some((short, words)) = (kind == "forbidden_command")
        .then(|| suggest::any_program_words(&patterns))
        .flatten()
    {
        if label.contains('*') {
            label = short;
        }
        looks_for = words;
    }
    Ok(Proposed {
        text: text.to_string(),
        suggestion: Suggestion {
            kind,
            patterns,
            label,
            looks_for,
            scope,
        },
        checks: 0,
        breaks: 0,
    })
}

/// What a proposed check looks for, in words.
fn looks_for(kind: &str, patterns: &[String], scope: Option<&CodeScope>) -> String {
    let list = |items: &[String]| items.join(", ");
    let files = scope.map(|s| list(&s.files)).unwrap_or_default();
    match kind {
        "forbidden_command" => format!("Bash commands that run {}", list(patterns)),
        "protected_files" => format!("Edits of {}", list(patterns)),
        "commit_message" => format!("Commit messages that match {}", list(patterns)),
        "reply_text" => format!("Replies that match {}", list(patterns)),
        "code_text" if scope.is_some_and(|s| s.changes) => {
            format!("Edits of {files} that change {}", list(patterns))
        }
        "code_text" => format!("Edits of {files} that add {}", list(patterns)),
        "agent_files" => format!("Edits of {files} by an agent other than {}", list(patterns)),
        _ if patterns.is_empty() => {
            "Bash commands that cd into a folder below the root".to_string()
        }
        _ => format!(
            "Bash commands that cd into a folder below the root: {}",
            list(patterns)
        ),
    }
}

/// Counts the checks and the breaks of each proposed check in `events`.
pub fn count(proposed: &mut [Proposed], events: &[Event], home: Option<&str>) {
    let mut rules = Vec::new();
    let mut counted = Vec::new();
    for (i, one) in proposed.iter().enumerate() {
        let toml = rules::rule_toml(
            &format!("proposed-{i}"),
            &one.suggestion.label,
            Some(&one.text),
            one.suggestion.kind,
            &one.suggestion.patterns,
            one.suggestion.scope.as_ref(),
        );
        if let Ok(Some(rule)) = rules::parse(&toml).map(|file| file.rules.into_iter().next()) {
            rules.push(rule);
            counted.push(i);
        }
    }
    for (i, result) in counted.into_iter().zip(check(&rules, events, home)) {
        for counts in result.groups.values() {
            proposed[i].checks += counts.checks;
            proposed[i].breaks += counts.breaks;
        }
    }
}
