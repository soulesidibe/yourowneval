//! Reads the rules that the user confirmed, from `rules.toml` in the folder
//! of the tool.
//!
//! ```toml
//! [[rule]]
//! id = "no-npx"
//! label = "Never use npx"
//! text = "never use npx, use pnpm"
//! type = "forbidden_command"
//! commands = ["npx"]
//! ```
//!
//! `text` is the exact rule, used to know if it was loaded. A rule with no
//! `text` is not from a rule file and counts in every session.

use std::fmt;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::Path;

use regex::Regex;
use serde::Deserialize;
use toml::Spanned;

use crate::shell;

#[derive(Debug)]
pub struct Rule {
    /// Unique, with small letters, digits and `-`.
    pub id: String,
    /// A short name that is safe to share.
    pub label: String,
    pub text: Option<String>,
    pub check: Check,
}

#[derive(Debug)]
pub enum Check {
    /// One check is one Bash call.
    ForbiddenCommand(Vec<CommandPattern>),
    /// One check is one edit with `Edit`, `Write`, `MultiEdit` or
    /// `NotebookEdit`.
    ProtectedFiles(Vec<FileGlob>),
    /// One check is one `git commit` with a message that can be read.
    CommitMessage(Vec<Regex>),
    /// One check is one assistant text.
    ReplyText(Vec<Regex>),
}

/// A command such as `git commit --no-verify`, with its words separated by
/// spaces.
#[derive(Debug)]
pub struct CommandPattern {
    /// The words before the first option. A command must start with them.
    first: Vec<String>,
    /// The words from the first option on. Each must be in the command,
    /// in any place after the first words.
    rest: Vec<String>,
}

/// The shell reader drops these wrappers and keeps the command they run, so
/// a rule cannot name them.
const WRAPPERS: [&str; 6] = ["sudo", "env", "command", "time", "nohup", "exec"];

impl CommandPattern {
    fn new(text: &str) -> Result<CommandPattern, String> {
        let words: Vec<String> = text.split_whitespace().map(String::from).collect();
        let Some(program) = words.first() else {
            return Err("A command is empty.".to_string());
        };
        if program.starts_with('-') {
            return Err(format!(
                "The command {text} must start with a program name."
            ));
        }
        if WRAPPERS.contains(&program.as_str()) {
            return Err(format!(
                "The command {program} cannot be checked, because the tool reads the command that {program} runs."
            ));
        }
        let split = words
            .iter()
            .position(|w| w.starts_with('-'))
            .unwrap_or(words.len());
        let (first, rest) = words.split_at(split);
        Ok(CommandPattern {
            first: first.to_vec(),
            rest: rest.to_vec(),
        })
    }

    /// Whether a simple command, given by its words, is this command. The
    /// program can be given with its folder, like `/usr/local/bin/npx`.
    ///
    /// When the rule names a git subcommand, like `git push`, the options of
    /// git itself before the subcommand are stepped over. A rule with no
    /// subcommand, like `git -C`, compares its options with every word.
    pub fn matches(&self, words: &[String]) -> bool {
        let (Some(word), Some(wanted)) = (words.first(), self.first.first()) else {
            return false;
        };
        let same_program = if wanted.contains('/') {
            word == wanted
        } else {
            word.rsplit('/').next() == Some(wanted.as_str())
        };
        if !same_program {
            return false;
        }
        let start = match shell::git_subcommand(words) {
            Some(subcommand) if self.first.len() > 1 => subcommand,
            _ => 1,
        };
        let Some(after) = words.get(start..) else {
            return false;
        };
        let names = &self.first[1..];
        after.starts_with(names)
            && self
                .rest
                .iter()
                .all(|wanted| after[names.len()..].contains(wanted))
    }
}

/// A glob for the path of a file. With a leading `/` it matches the whole
/// path. Without it, it matches the end of the path, from the start of a
/// folder or file name, so `.env` matches `/work/app/.env`.
#[derive(Debug)]
pub struct FileGlob {
    pattern: glob::Pattern,
    anchored: bool,
}

impl FileGlob {
    fn new(text: &str) -> Result<FileGlob, String> {
        let pattern = glob::Pattern::new(text)
            .map_err(|error| format!("The glob {text} is not valid: {}.", error.msg))?;
        Ok(FileGlob {
            pattern,
            anchored: text.starts_with('/'),
        })
    }

    pub fn matches(&self, path: &str) -> bool {
        let options = glob::MatchOptions {
            case_sensitive: true,
            require_literal_separator: true,
            require_literal_leading_dot: false,
        };
        let path = path.replace('\\', "/");
        if self.anchored {
            return self.pattern.matches_with(&path, options);
        }
        std::iter::once(0)
            .chain(path.match_indices('/').map(|(i, _)| i + 1))
            .any(|start| self.pattern.matches_with(&path[start..], options))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Missing,
    Unreadable(io::ErrorKind),
    /// `line` starts at 1.
    Invalid {
        line: usize,
        reason: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Missing => write!(f, "Cannot find rules.toml in the folder of yourowneval."),
            // The kind of an IO error never holds a path.
            Error::Unreadable(kind) => write!(f, "Cannot read rules.toml: {kind}."),
            Error::Invalid { line, reason } => {
                write!(f, "Cannot use rules.toml. Line {line}: {reason}")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Reads `rules.toml` in `folder`.
pub fn read(folder: &Path) -> Result<Vec<Rule>, Error> {
    let bytes = match fs::read(folder.join("rules.toml")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Error::Missing),
        Err(error) => return Err(Error::Unreadable(error.kind())),
    };
    match String::from_utf8(bytes) {
        Ok(text) => parse(&text),
        Err(error) => {
            let valid = &error.as_bytes()[..error.utf8_error().valid_up_to()];
            Err(Error::Invalid {
                line: 1 + valid.iter().filter(|&&b| b == b'\n').count(),
                reason: "The text is not in UTF-8.".to_string(),
            })
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    #[serde(default)]
    rule: Vec<Spanned<RawRule>>,
}

type Strings = Spanned<Vec<Spanned<String>>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    id: Spanned<String>,
    label: Spanned<String>,
    text: Option<Spanned<String>>,
    #[serde(rename = "type")]
    kind: Spanned<String>,
    commands: Option<Strings>,
    files: Option<Strings>,
    forbidden: Option<Strings>,
}

/// Reads the text of a `rules.toml` file.
pub fn parse(text: &str) -> Result<Vec<Rule>, Error> {
    let invalid = |span: Range<usize>, reason: String| invalid(text, span, reason);
    let raw: RawFile = toml::from_str(text).map_err(|error| {
        let mut reason = error.message().trim().to_string();
        if let Some(first) = reason.get(..1) {
            reason.replace_range(..1, &first.to_uppercase());
        }
        if !reason.ends_with('.') {
            reason.push('.');
        }
        invalid(error.span().unwrap_or(0..0), reason)
    })?;

    let mut rules: Vec<Rule> = Vec::new();
    for raw in raw.rule {
        let span = raw.span();
        let raw = raw.into_inner();
        let id = raw.id.get_ref();
        let valid_id = !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !valid_id {
            let shown = if id.is_empty() { "" } else { " " };
            return Err(invalid(
                raw.id.span(),
                format!("The id{shown}{id} can use only small letters, digits and the sign -."),
            ));
        }
        if rules.iter().any(|rule| rule.id == *id) {
            return Err(invalid(
                raw.id.span(),
                format!("The id {id} is used by two rules."),
            ));
        }
        if raw.label.get_ref().trim().is_empty() {
            return Err(invalid(raw.label.span(), "The label is empty.".to_string()));
        }
        if let Some(text) = &raw.text {
            if text.get_ref().trim().is_empty() {
                return Err(invalid(text.span(), "The text is empty.".to_string()));
            }
        }

        let kind = raw.kind.get_ref().as_str();
        let wanted = match kind {
            "forbidden_command" => "commands",
            "protected_files" => "files",
            "commit_message" | "reply_text" => "forbidden",
            _ => {
                return Err(invalid(
                    raw.kind.span(),
                    format!(
                        "The type {kind} is not known. Use forbidden_command, protected_files, commit_message or reply_text."
                    ),
                ));
            }
        };
        let mut list = None;
        for (name, option) in [
            ("commands", raw.commands),
            ("files", raw.files),
            ("forbidden", raw.forbidden),
        ] {
            match option {
                Some(option) if name == wanted => list = Some(option),
                Some(option) => {
                    return Err(invalid(
                        option.span(),
                        format!("A rule of type {kind} cannot have {name}."),
                    ));
                }
                None => {}
            }
        }
        let Some(list) = list else {
            return Err(invalid(
                span,
                format!("A rule of type {kind} needs {wanted}."),
            ));
        };
        if list.get_ref().is_empty() {
            return Err(invalid(list.span(), format!("The list {wanted} is empty.")));
        }
        let items = list.into_inner();
        let check = match kind {
            "forbidden_command" => {
                Check::ForbiddenCommand(each(text, &items, CommandPattern::new)?)
            }
            "protected_files" => Check::ProtectedFiles(each(text, &items, FileGlob::new)?),
            "commit_message" => Check::CommitMessage(each(text, &items, regex)?),
            _ => Check::ReplyText(each(text, &items, regex)?),
        };
        rules.push(Rule {
            id: id.clone(),
            label: raw.label.into_inner(),
            text: raw.text.map(Spanned::into_inner),
            check,
        });
    }
    Ok(rules)
}

fn invalid(text: &str, span: Range<usize>, reason: String) -> Error {
    let start = span.start.min(text.len());
    Error::Invalid {
        line: 1 + text.as_bytes()[..start]
            .iter()
            .filter(|&&b| b == b'\n')
            .count(),
        reason,
    }
}

/// Makes a value from each item of a list, or tells the line of the first
/// wrong item.
fn each<T>(
    text: &str,
    items: &[Spanned<String>],
    make: fn(&str) -> Result<T, String>,
) -> Result<Vec<T>, Error> {
    items
        .iter()
        .map(|item| make(item.get_ref()).map_err(|reason| invalid(text, item.span(), reason)))
        .collect()
}

fn regex(text: &str) -> Result<Regex, String> {
    Regex::new(text).map_err(|error| {
        // The message of a syntax error ends with a line like
        // `error: unclosed group`, after lines that point at the place.
        let message = error.to_string();
        let last = message.lines().last().unwrap_or_default();
        let last = last.strip_prefix("error: ").unwrap_or(last);
        format!("The regular expression {text} is not valid: {last}.")
    })
}

#[cfg(test)]
mod tests;
