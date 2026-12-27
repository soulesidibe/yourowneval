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
//! A `code_text` rule looks for forbidden code in the new text of the edits
//! of some files. `where = "all"` also reads the comments and the strings:
//!
//! ```toml
//! [[rule]]
//! id = "no-console-log"
//! label = "No console.log"
//! type = "code_text"
//! forbidden = ['\bconsole\.log\b']
//! files = ["*.ts", "*.tsx"]
//! except_files = ["*.test.ts"]
//! ```
//!
//! `text` is the exact rule, used to know if it was loaded. A rule with no
//! `text` is not from a rule file and counts in every session.
//!
//! The tool adds a random `version` to each rule, and gives a new one when
//! the type or the patterns change, so that the saved weekly totals of the
//! old check are not mixed with the new.
//!
//! `yourowneval init` also keeps the rules that a script cannot check, and
//! the suggestions that the user refused, so that it does not ask again:
//!
//! ```toml
//! [[judgment]]
//! text = "never use global state"
//!
//! [[declined]]
//! text = "avoid yarn"
//!
//! [[declined]]
//! id = "no-em-dash"
//! ```
//!
//! A refused check that is not from a rule file is kept by its id.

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
    /// A random value that the tool replaces when the check changes, so
    /// that the saved totals of the old check are not mixed with the new.
    pub version: Option<String>,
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
    /// One check is one edit with `Edit`, `Write`, `MultiEdit` or
    /// `NotebookEdit` of a file that the rule covers.
    CodeText(CodeRule),
    /// One check is one edit with `Edit`, `Write`, `MultiEdit` or
    /// `NotebookEdit` of a file that the rule covers, by any agent. It
    /// counts for the main agent, which decides who does the work.
    AgentFiles(AgentRule),
    /// One check is one Bash call. A `cd` into a folder below the root
    /// breaks the rule.
    RootFolder(RootRule),
}

#[derive(Debug)]
pub struct RootRule {
    /// The folders below the root that count. Empty when all of them count.
    pub folders: Vec<FileGlob>,
}

impl RootRule {
    /// Whether a `cd` into this folder below the root counts. `relative` is
    /// the path from the root, with `/`, and `absolute` the whole path.
    pub fn covers(&self, relative: &str, absolute: &str) -> bool {
        // `packages/**` also matches the folder `packages` itself.
        self.folders.is_empty()
            || self.folders.iter().any(|glob| {
                let path = if glob.anchored { absolute } else { relative };
                glob.matches(path) || glob.matches(&format!("{path}/"))
            })
    }
}

#[derive(Debug)]
pub struct AgentRule {
    pub files: Vec<FileGlob>,
    pub except_files: Vec<FileGlob>,
    /// The agents that may edit these files.
    pub agents: Vec<String>,
}

impl AgentRule {
    /// Whether an edit of the file at `path` is checked.
    pub fn covers(&self, path: &str) -> bool {
        self.files.iter().any(|g| g.matches(path))
            && !self.except_files.iter().any(|g| g.matches(path))
    }

    /// Whether the agent named `kind` may edit the files. A plugin can
    /// give its agents a prefix, so `go-expert` also allows
    /// `my-plugin:go-expert`, but `my-plugin:go-expert` allows only itself.
    pub fn allows(&self, kind: &str) -> bool {
        self.agents.iter().any(|agent| {
            kind == agent
                || (!agent.contains(':')
                    && kind
                        .strip_suffix(agent.as_str())
                        .is_some_and(|prefix| prefix.ends_with(':')))
        })
    }
}

#[derive(Debug)]
pub struct CodeRule {
    pub forbidden: Vec<Regex>,
    pub files: Vec<FileGlob>,
    pub except_files: Vec<FileGlob>,
    /// The whole text counts, with its comments and strings.
    pub everywhere: bool,
    /// Only a match that is not in the replaced text, letter for letter,
    /// counts: `count = "changes"`.
    pub changes: bool,
}

impl CodeRule {
    /// Whether an edit of the file at `path` is checked.
    pub fn covers(&self, path: &str) -> bool {
        self.files.iter().any(|g| g.matches(path))
            && !self.except_files.iter().any(|g| g.matches(path))
    }
}

/// The files and the place of a `code_text` rule, as written in
/// `rules.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodeScope {
    pub files: Vec<String>,
    pub except_files: Vec<String>,
    pub everywhere: bool,
    /// `count = "changes"`.
    pub changes: bool,
}

impl Check {
    /// The type, as written in `rules.toml`.
    pub fn kind(&self) -> &'static str {
        match self {
            Check::ForbiddenCommand(_) => "forbidden_command",
            Check::ProtectedFiles(_) => "protected_files",
            Check::CommitMessage(_) => "commit_message",
            Check::ReplyText(_) => "reply_text",
            Check::CodeText(_) => "code_text",
            Check::AgentFiles(_) => "agent_files",
            Check::RootFolder(_) => "root_folder",
        }
    }

    /// Whether both look for the same thing: the same type and the same
    /// patterns, in any order.
    pub fn same_as(&self, other: &Check) -> bool {
        self.options() == other.options()
    }

    /// The type and the patterns, sorted, without repeats. Two checks with
    /// the same options look for the same thing.
    pub fn options(&self) -> Vec<String> {
        std::iter::once(self.kind().to_string())
            .chain(self.patterns())
            .collect()
    }

    /// The patterns, sorted, without repeats. The files and the place of a
    /// code check are patterns too, with a prefix.
    fn patterns(&self) -> Vec<String> {
        let mut patterns: Vec<String> = match self {
            Check::ForbiddenCommand(list) => list.iter().map(|p| p.text.clone()).collect(),
            Check::ProtectedFiles(list) => list.iter().map(|g| g.as_str().to_string()).collect(),
            Check::CommitMessage(list) | Check::ReplyText(list) => {
                list.iter().map(|r| r.as_str().to_string()).collect()
            }
            Check::CodeText(code) => code
                .forbidden
                .iter()
                .map(|r| r.as_str().to_string())
                .chain(code.files.iter().map(|g| format!("files: {}", g.as_str())))
                .chain(
                    code.except_files
                        .iter()
                        .map(|g| format!("except_files: {}", g.as_str())),
                )
                .chain(code.everywhere.then(|| "where: all".to_string()))
                .chain(code.changes.then(|| "count: changes".to_string()))
                .collect(),
            Check::AgentFiles(rule) => rule
                .files
                .iter()
                .map(|g| format!("files: {}", g.as_str()))
                .chain(
                    rule.except_files
                        .iter()
                        .map(|g| format!("except_files: {}", g.as_str())),
                )
                .chain(rule.agents.iter().map(|a| format!("agents: {a}")))
                .collect(),
            Check::RootFolder(rule) => rule
                .folders
                .iter()
                .map(|g| format!("folders: {}", g.as_str()))
                .collect(),
        };
        patterns.sort_unstable();
        patterns.dedup();
        patterns
    }
}

/// A command such as `git commit --no-verify`, with its words separated by
/// spaces.
#[derive(Debug)]
pub struct CommandPattern {
    /// The words joined by one space.
    text: String,
    /// The words before the first option. A command must start with them.
    first: Vec<String>,
    /// The words from the first option on. Each must be in the command,
    /// in any place after the first words.
    rest: Vec<String>,
}

/// The shell reader drops these wrappers and keeps the command they run, so
/// a rule cannot name them.
pub const WRAPPERS: [&str; 6] = ["sudo", "env", "command", "time", "nohup", "exec"];

impl CommandPattern {
    fn new(text: &str) -> Result<CommandPattern, String> {
        let words: Vec<String> = text.split_whitespace().map(String::from).collect();
        let Some(program) = words.first() else {
            return Err("A command is empty.".to_string());
        };
        if program.starts_with('-') || is_assignment(program) {
            return Err("This command must start with a program name.".to_string());
        }
        if WRAPPERS.contains(&program.as_str()) {
            return Err(format!(
                "The command {program} cannot be checked, because the tool reads the command that {program} runs."
            ));
        }
        let split = words
            .iter()
            .position(|w| w.starts_with('-') || is_assignment(w))
            .unwrap_or(words.len());
        let (first, rest) = words.split_at(split);
        if program == ANY && rest.is_empty() {
            return Err(
                "A command for any program needs an option or a value, like * --force.".to_string(),
            );
        }
        Ok(CommandPattern {
            text: words.join(" "),
            first: first.to_vec(),
            rest: rest.to_vec(),
        })
    }

    /// The program that the command runs, like `git`.
    pub fn program(&self) -> &str {
        self.first.first().map_or("", String::as_str)
    }

    /// Whether a simple command, given by its words, is this command. The
    /// program can be given with its folder, like `/usr/local/bin/npx`.
    ///
    /// When the rule names a git subcommand, like `git push`, the options of
    /// git itself before the subcommand are stepped over. A rule with no
    /// subcommand, like `git -C`, compares its options with every word.
    pub fn matches(&self, words: &[String]) -> bool {
        self.matches_in(words, None)
    }

    /// Whether a simple command is this command. A value `NAME=value` of
    /// the rule can also be given before the program, like
    /// `NAME=value make`.
    pub fn matches_command(&self, command: &shell::Command) -> bool {
        self.matches_in(&command.words, Some(command))
    }

    fn matches_in(&self, words: &[String], command: Option<&shell::Command>) -> bool {
        let (Some(word), Some(wanted)) = (words.first(), self.first.first()) else {
            return false;
        };
        let program = word.rsplit('/').next().unwrap_or(word);
        let any = wanted == ANY;
        let same_program = if any {
            !READERS.contains(&program)
        } else if wanted.contains('/') {
            word == wanted
        } else {
            program == wanted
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
        if !after.starts_with(names) {
            return false;
        }
        let from = start + names.len();
        // For any program, a word in quotes is a text, like the message of a
        // commit, and a word with an expansion has a value that is not known.
        let counts = |i: usize| {
            !any || command
                .is_none_or(|c| c.quoted.get(i) != Some(&true) && c.expanded.get(i) != Some(&true))
        };
        let assigns = command.map_or(&[][..], |c| c.assigns.as_slice());
        self.rest.iter().all(|wanted| {
            (from..words.len()).any(|i| words[i] == *wanted && counts(i))
                || (is_assignment(wanted) && assigns.contains(wanted))
        })
    }
}

/// The program of a command that any program can run, like `* --force`.
pub const ANY: &str = "*";

/// Programs that only read or print text. A command of one of them never
/// breaks a rule for any program, as `grep -- --force` only looks for the
/// text.
const READERS: [&str; 17] = [
    "grep", "egrep", "fgrep", "rg", "ag", "ack", "echo", "printf", "cat", "less", "more", "head",
    "tail", "wc", "sort", "uniq", "jq",
];

/// A word like `NAME=value`, that gives a value to a variable.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// A glob for the path of a file. With a leading `/` it matches the whole
/// path. Without it, it matches the end of the path, from the start of a
/// folder or file name, so `.env` matches `/work/app/.env`.
#[derive(Debug)]
pub struct FileGlob {
    pattern: glob::Pattern,
    /// Starts with `/`.
    anchored: bool,
}

impl FileGlob {
    fn new(text: &str) -> Result<FileGlob, String> {
        let pattern = glob::Pattern::new(text)
            .map_err(|error| format!("This glob is not valid: {}.", error.msg))?;
        Ok(FileGlob {
            pattern,
            anchored: text.starts_with('/'),
        })
    }

    pub fn as_str(&self) -> &str {
        self.pattern.as_str()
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

/// Everything that `rules.toml` holds.
#[derive(Debug, Default)]
pub struct RulesFile {
    pub rules: Vec<Rule>,
    /// The texts of the rules that a script cannot check, as saved. A text
    /// can also be the text of a rule, when an older version could not
    /// check it.
    pub judgment: Vec<String>,
    /// The judgment texts with `person = true`: Claude read them and found
    /// that a person must judge them.
    pub person: Vec<String>,
    /// The texts that are only information, not rules.
    pub information: Vec<String>,
    pub declined: Vec<Declined>,
}

impl RulesFile {
    /// The rules that are not checked yet: the judgment texts that are not
    /// also the text of a rule, nor information, nor for a person.
    pub fn unchecked(&self) -> Vec<&str> {
        self.judgments(false)
    }

    /// The rules that Claude can still try to check: the ones not checked
    /// yet, without the texts of a refused check, that Claude leaves out.
    pub fn for_claude(&self) -> Vec<&str> {
        let refused: Vec<String> = self
            .declined
            .iter()
            .filter_map(|declined| match declined {
                Declined::Text(text) => Some(crate::suggest::key(text)),
                Declined::Id(_) => None,
            })
            .collect();
        self.unchecked()
            .into_iter()
            .filter(|text| !refused.contains(&crate::suggest::key(text)))
            .collect()
    }

    /// The rules that are not checked because a person must judge them.
    pub fn for_person(&self) -> Vec<&str> {
        self.judgments(true)
    }

    /// The rules that are not checked, in the order of their numbers: the
    /// ones not checked yet, then the ones for a person.
    pub fn not_checked(&self) -> Vec<&str> {
        let mut all = self.unchecked();
        all.extend(self.for_person());
        all
    }

    fn judgments(&self, person: bool) -> Vec<&str> {
        let key = crate::suggest::key;
        let left_out: Vec<String> = self
            .rules
            .iter()
            .filter_map(|rule| rule.text.as_deref())
            .chain(self.information.iter().map(String::as_str))
            .map(key)
            .collect();
        let marked: Vec<String> = self.person.iter().map(|t| key(t)).collect();
        self.judgment
            .iter()
            .map(String::as_str)
            .filter(|text| {
                let key = key(text);
                !left_out.contains(&key) && marked.contains(&key) == person
            })
            .collect()
    }
}

/// A suggestion that the user refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declined {
    /// A rule text from a rule file.
    Text(String),
    /// A check that is not from a rule file.
    Id(String),
}

/// Reads `rules.toml` in `folder`.
pub fn read(folder: &Path) -> Result<RulesFile, Error> {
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
    #[serde(default)]
    judgment: Vec<RawJudgment>,
    #[serde(default)]
    information: Vec<RawInformation>,
    #[serde(default)]
    declined: Vec<Spanned<RawDeclined>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawJudgment {
    text: Spanned<String>,
    person: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawInformation {
    text: Spanned<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDeclined {
    text: Option<String>,
    id: Option<String>,
}

type Strings = Spanned<Vec<Spanned<String>>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    id: Spanned<String>,
    label: Spanned<String>,
    text: Option<Spanned<String>>,
    version: Option<Spanned<String>>,
    #[serde(rename = "type")]
    kind: Spanned<String>,
    commands: Option<Strings>,
    files: Option<Strings>,
    forbidden: Option<Strings>,
    except_files: Option<Strings>,
    agents: Option<Strings>,
    folders: Option<Strings>,
    #[serde(rename = "where")]
    place: Option<Spanned<String>>,
    count: Option<Spanned<String>>,
}

/// The seven types of rules.
pub const TYPES: [&str; 7] = [
    "forbidden_command",
    "protected_files",
    "commit_message",
    "reply_text",
    "code_text",
    "agent_files",
    "root_folder",
];

/// The fields that a rule of this type needs, and the ones that it can
/// have, after `id`, `label`, `text` and `type`. `None` for a type that
/// is not known.
pub fn fields(kind: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match kind {
        "forbidden_command" => (&["commands"], &[]),
        "protected_files" => (&["files"], &[]),
        "commit_message" | "reply_text" => (&["forbidden"], &[]),
        "code_text" => (&["forbidden", "files"], &["except_files", "where", "count"]),
        "agent_files" => (&["files", "agents"], &["except_files"]),
        "root_folder" => (&[], &["folders"]),
        _ => return None,
    })
}

/// Reads the text of a `rules.toml` file.
pub fn parse(text: &str) -> Result<RulesFile, Error> {
    let invalid = |span: Range<usize>, reason: String| invalid(text, span, reason);
    let raw: RawFile = toml::from_str(text).map_err(|error| {
        let mut reason = without_strings(error.message().trim());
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

        if let Some(version) = &raw.version {
            if !valid_version(version.get_ref()) {
                return Err(invalid(
                    version.span(),
                    "The version can use only 1 to 32 small letters and digits.".to_string(),
                ));
            }
        }

        let kind = raw.kind.get_ref().as_str();
        let Some((wanted, optional)) = fields(kind) else {
            return Err(invalid(
                raw.kind.span(),
                format!(
                    "The type {kind} is not known. Use {}.",
                    TYPES[..TYPES.len() - 1].join(", ") + " or " + TYPES[TYPES.len() - 1]
                ),
            ));
        };
        if let Some(place) = &raw.place {
            if !optional.contains(&"where") {
                return Err(invalid(
                    place.span(),
                    format!("A rule of type {kind} cannot have where."),
                ));
            }
            if !["code", "all"].contains(&place.get_ref().as_str()) {
                return Err(invalid(
                    place.span(),
                    "The value of where can be code or all.".to_string(),
                ));
            }
        }
        if let Some(count) = &raw.count {
            if !optional.contains(&"count") {
                return Err(invalid(
                    count.span(),
                    format!("A rule of type {kind} cannot have count."),
                ));
            }
            if count.get_ref() != "changes" {
                return Err(invalid(
                    count.span(),
                    "The value of count can only be changes.".to_string(),
                ));
            }
        }
        let mut lists: Vec<(&str, Vec<Spanned<String>>)> = Vec::new();
        for (name, option) in [
            ("commands", raw.commands),
            ("files", raw.files),
            ("forbidden", raw.forbidden),
            ("except_files", raw.except_files),
            ("agents", raw.agents),
            ("folders", raw.folders),
        ] {
            match option {
                Some(option) if wanted.contains(&name) || optional.contains(&name) => {
                    if option.get_ref().is_empty() {
                        return Err(invalid(option.span(), format!("The list {name} is empty.")));
                    }
                    lists.push((name, option.into_inner()));
                }
                Some(option) => {
                    return Err(invalid(
                        option.span(),
                        format!("A rule of type {kind} cannot have {name}."),
                    ));
                }
                None => {}
            }
        }
        if let Some(missing) = wanted
            .iter()
            .find(|name| !lists.iter().any(|(got, _)| got == *name))
        {
            return Err(invalid(
                span,
                format!("A rule of type {kind} needs {missing}."),
            ));
        }
        let list = |name: &str| {
            lists
                .iter()
                .find(|(got, _)| *got == name)
                .map_or(&[][..], |(_, items)| items.as_slice())
        };
        let check = match kind {
            "forbidden_command" => {
                Check::ForbiddenCommand(each(text, list("commands"), CommandPattern::new)?)
            }
            "protected_files" => Check::ProtectedFiles(each(text, list("files"), FileGlob::new)?),
            "commit_message" => Check::CommitMessage(each(text, list("forbidden"), regex)?),
            "reply_text" => Check::ReplyText(each(text, list("forbidden"), regex)?),
            "agent_files" => Check::AgentFiles(AgentRule {
                files: each(text, list("files"), FileGlob::new)?,
                except_files: each(text, list("except_files"), FileGlob::new)?,
                agents: each(text, list("agents"), agent_name)?,
            }),
            "root_folder" => Check::RootFolder(RootRule {
                folders: each(text, list("folders"), FileGlob::new)?,
            }),
            _ => Check::CodeText(CodeRule {
                forbidden: each(text, list("forbidden"), regex)?,
                files: each(text, list("files"), FileGlob::new)?,
                except_files: each(text, list("except_files"), FileGlob::new)?,
                everywhere: raw.place.as_ref().is_some_and(|p| p.get_ref() == "all"),
                changes: raw.count.is_some(),
            }),
        };
        rules.push(Rule {
            id: id.clone(),
            label: raw.label.into_inner(),
            text: raw.text.map(Spanned::into_inner),
            version: raw.version.map(Spanned::into_inner),
            check,
        });
    }

    let mut judgment = Vec::new();
    let mut person = Vec::new();
    for raw in raw.judgment {
        if raw.text.get_ref().trim().is_empty() {
            return Err(invalid(raw.text.span(), "The text is empty.".to_string()));
        }
        if raw.person == Some(true) {
            person.push(raw.text.get_ref().clone());
        }
        judgment.push(raw.text.into_inner());
    }
    let mut information = Vec::new();
    for raw in raw.information {
        if raw.text.get_ref().trim().is_empty() {
            return Err(invalid(raw.text.span(), "The text is empty.".to_string()));
        }
        information.push(raw.text.into_inner());
    }
    let mut declined = Vec::new();
    for raw in raw.declined {
        let span = raw.span();
        declined.push(match raw.into_inner() {
            RawDeclined {
                text: Some(text),
                id: None,
            } => Declined::Text(text),
            RawDeclined {
                text: None,
                id: Some(id),
            } => Declined::Id(id),
            _ => {
                return Err(invalid(
                    span,
                    "A declined entry needs a text or an id, not both.".to_string(),
                ));
            }
        });
    }
    Ok(RulesFile {
        rules,
        judgment,
        person,
        information,
        declined,
    })
}

/// The `rules.toml` text of one rule.
pub fn rule_toml(
    id: &str,
    label: &str,
    text: Option<&str>,
    kind: &str,
    patterns: &[String],
    scope: Option<&CodeScope>,
) -> String {
    let list = match kind {
        "forbidden_command" => "commands",
        "protected_files" => "files",
        "agent_files" => "agents",
        "root_folder" => "folders",
        _ => "forbidden",
    };
    let strings = |items: &[String]| {
        let items: Vec<String> = items.iter().map(|p| toml_string(p)).collect();
        format!("[{}]", items.join(", "))
    };
    let mut out = format!(
        "[[rule]]\nid = {}\nlabel = {}\n",
        toml_string(id),
        toml_string(label)
    );
    if let Some(text) = text {
        out.push_str(&format!("text = {}\n", toml_string(text)));
    }
    out.push_str(&format!("type = {}\n", toml_string(kind)));
    // The folders of a root rule are optional: without them, every folder
    // counts.
    let patterns = if kind == "root_folder" && patterns.is_empty() {
        String::new()
    } else {
        format!("{list} = {}\n", strings(patterns))
    };
    // The agents come after the files that they may edit.
    if kind != "agent_files" {
        out.push_str(&patterns);
    }
    if let Some(scope) = scope {
        out.push_str(&format!("files = {}\n", strings(&scope.files)));
        if !scope.except_files.is_empty() {
            out.push_str(&format!(
                "except_files = {}\n",
                strings(&scope.except_files)
            ));
        }
        if scope.everywhere {
            out.push_str("where = \"all\"\n");
        }
        if scope.changes {
            out.push_str("count = \"changes\"\n");
        }
    }
    if kind == "agent_files" {
        out.push_str(&patterns);
    }
    out
}

/// The `rules.toml` text of a rule that a script cannot check.
pub fn judgment_toml(text: &str) -> String {
    format!("[[judgment]]\ntext = {}\n", toml_string(text))
}

/// The `rules.toml` text of a text that is only information.
pub fn information_toml(text: &str) -> String {
    format!(
        "[[information]]
text = {}
",
        toml_string(text)
    )
}

/// The `rules.toml` text of a refused suggestion.
pub fn declined_toml(declined: &Declined) -> String {
    match declined {
        Declined::Text(text) => format!("[[declined]]\ntext = {}\n", toml_string(text)),
        Declined::Id(id) => format!("[[declined]]\nid = {}\n", toml_string(id)),
    }
}

/// A TOML basic string.
pub(crate) fn toml_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() || crate::text::changes_direction(c) => {
                out.push_str(&format!("\\u{:04X}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Why [`append`] saved nothing.
#[derive(Debug)]
pub enum SaveError {
    /// Another run held the lock for too long.
    Busy,
    /// The file changed since it was read, so the entries no longer fit, as
    /// when another `init` saved the same rule.
    Changed,
    Io(io::ErrorKind),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::Busy => write!(
                f,
                "Another yourowneval is still running, so nothing was saved. \
                 Try again when it ends."
            ),
            SaveError::Changed => write!(
                f,
                "rules.toml changed while init was running, so nothing was saved. \
                 Run yourowneval init again."
            ),
            // The kind of an IO error never holds a path.
            SaveError::Io(kind) => write!(f, "Cannot save rules.toml: {kind}."),
        }
    }
}

impl std::error::Error for SaveError {}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> SaveError {
        if error.kind() == io::ErrorKind::WouldBlock {
            SaveError::Busy
        } else {
            SaveError::Io(error.kind())
        }
    }
}

/// Adds entries at the end of `rules.toml` in `folder`, and creates the
/// folder and the file when they are missing. The text already there is
/// kept as it is, with the comments and changes of the user. The file is
/// read and written under the lock, so a report that saves at the same time
/// loses nothing.
pub fn append(folder: &Path, entries: &[String]) -> Result<(), SaveError> {
    save(folder, entries, &[])
}

/// Same as [`append`], and also sets `person = true` in the judgment
/// entries of the texts in `person`, in place.
pub fn save(folder: &Path, entries: &[String], person: &[String]) -> Result<(), SaveError> {
    if entries.is_empty() && person.is_empty() {
        return Ok(());
    }
    crate::files::create_folder(folder)?;
    let _lock = crate::files::Lock::new(folder)?;
    let path = folder.join("rules.toml");
    let mut text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    if !person.is_empty() {
        text = mark_person(&text, person).ok_or(SaveError::Changed)?;
    }
    for entry in entries {
        if !text.is_empty() && !text.ends_with("\n\n") {
            text.push_str(if text.ends_with('\n') { "\n" } else { "\n\n" });
        }
        text.push_str(entry);
    }
    // The whole file is checked before it is written, so a mistake can never
    // leave a file that the tool cannot read. The entries fit the file that
    // init read, so an error means that the file changed since.
    parse(&text).map_err(|_| SaveError::Changed)?;
    Ok(crate::files::write(&path, text.as_bytes())?)
}

/// Adds `person = true` after the text of each judgment entry of
/// `texts` that does not have it. The rest of the text is kept as it is.
fn mark_person(text: &str, texts: &[String]) -> Option<String> {
    let raw: RawFile = toml::from_str(text).ok()?;
    let keys: Vec<String> = texts.iter().map(|t| crate::suggest::key(t)).collect();
    let mut places: Vec<usize> = raw
        .judgment
        .iter()
        .filter(|j| j.person.is_none() && keys.contains(&crate::suggest::key(j.text.get_ref())))
        .map(|j| j.text.span().end)
        .collect();
    places.sort_unstable_by(|a, b| b.cmp(a));
    let mut text = text.to_string();
    for end in places {
        let mut edited = text.clone();
        edited.insert_str(
            end,
            "
person = true",
        );
        if toml::from_str::<RawFile>(&edited).is_err() {
            edited = text.clone();
            edited.insert_str(end, ", person = true");
        }
        text = edited;
    }
    Some(text)
}

/// Sets the version of each rule given by its id, in `rules.toml` in
/// `folder`. Only the versions change: the rest of the text, with the
/// comments of the user, is kept as it is.
pub fn set_versions(folder: &Path, versions: &[(String, String)]) -> io::Result<()> {
    if versions.is_empty() {
        return Ok(());
    }
    let path = folder.join("rules.toml");
    let mut text = fs::read_to_string(&path)?;
    let not_valid = || io::Error::new(io::ErrorKind::InvalidData, "Cannot use rules.toml.");
    let raw: RawFile = toml::from_str(&text).map_err(|_| not_valid())?;
    // Each change is a place in the text and two ways to write the new
    // text: as a line of a table, or in an inline table.
    let mut edits: Vec<(Range<usize>, String, String)> = Vec::new();
    for rule in &raw.rule {
        let rule = rule.get_ref();
        let Some((_, version)) = versions.iter().find(|(id, _)| id == rule.id.get_ref()) else {
            continue;
        };
        let value = toml_string(version);
        edits.push(match &rule.version {
            Some(old) => (old.span(), value.clone(), value),
            None => {
                let end = rule.id.span().end;
                (
                    end..end,
                    format!("\nversion = {value}"),
                    format!(", version = {value}"),
                )
            }
        });
    }
    // From the end, so that the places of the other changes stay right.
    edits.sort_by_key(|(range, _, _)| std::cmp::Reverse(range.start));
    for (range, line, inline) in edits {
        let mut edited = text.clone();
        edited.replace_range(range.clone(), &line);
        if toml::from_str::<RawFile>(&edited).is_err() {
            edited = text.clone();
            edited.replace_range(range, &inline);
        }
        text = edited;
    }
    // The whole file is checked before it is written, so a mistake can never
    // leave a file that the tool cannot read.
    let file = parse(&text).map_err(|_| not_valid())?;
    for (id, version) in versions {
        if let Some(rule) = file.rules.iter().find(|rule| rule.id == *id) {
            if rule.version.as_ref() != Some(version) {
                return Err(not_valid());
            }
        }
    }
    crate::files::write(&path, text.as_bytes())
}

fn valid_version(version: &str) -> bool {
    (1..=32).contains(&version.len())
        && version
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// The message of the TOML reader with each quoted value left out. A value
/// can be a rule text or a path, and an error message is often shared.
pub(crate) fn without_strings(message: &str) -> String {
    match Regex::new(r#"(string )?"(?:[^"\\]|\\.)*""#) {
        Ok(quoted) => quoted.replace_all(message, "a string").into_owned(),
        Err(_) => "The file is not valid TOML.".to_string(),
    }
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

fn agent_name(text: &str) -> Result<String, String> {
    if text.is_empty() || text.contains(char::is_whitespace) {
        return Err("The name of an agent cannot be empty or have a space.".to_string());
    }
    Ok(text.to_string())
}

fn regex(text: &str) -> Result<Regex, String> {
    Regex::new(text).map_err(|error| {
        // The message of a syntax error ends with a line like
        // `error: unclosed group`, after lines that point at the place.
        let message = error.to_string();
        let last = message.lines().last().unwrap_or_default();
        let last = last.strip_prefix("error: ").unwrap_or(last);
        format!("This regular expression is not valid: {last}.")
    })
}

#[cfg(test)]
mod tests;
