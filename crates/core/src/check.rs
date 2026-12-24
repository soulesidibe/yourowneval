//! Checks the rules against the events of the logs and counts the breaks.
//!
//! One call is one check and at most one break, except for
//! `commit_message`, where each commit of a call is a check. What Claude
//! tried counts, also when a hook or the user refused it, so the result of a
//! call is never read.
//!
//! A rule with a `text` counts only for the events of an agent that had this
//! text loaded, from the moment it was loaded. A rule with no `text` counts
//! in every session.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use regex::Regex;

use crate::loaded::Loaded;
use crate::logs::{Agent, Block, Event, EventKind, IsoWeek, Timestamp, ToolInput};
use crate::rules::{Check, CommandPattern, FileGlob, Rule};
use crate::shell;

/// What one rule gave over all the events.
#[derive(Debug)]
pub struct RuleResult<'a> {
    pub rule: &'a Rule,
    pub groups: BTreeMap<GroupKey, Counts>,
    /// Sorted by time.
    pub breaks: Vec<Break>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupKey {
    /// In UTC.
    pub week: IsoWeek,
    pub model: String,
    /// A subagent, or else the main agent.
    pub subagent: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Counts {
    pub checks: usize,
    pub breaks: usize,
    pub sessions_checked: usize,
    pub sessions_broken: usize,
    /// Commits with a message option whose message cannot be read. They are
    /// not checks.
    pub message_not_readable: usize,
    /// Claude Code versions of the events that were checked.
    pub versions: BTreeSet<String>,
    /// Effort levels of the events that were checked.
    pub efforts: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Break {
    pub time: Timestamp,
    pub model: String,
    pub session: String,
    pub subagent: bool,
    /// The part of the call or the text that broke the rule.
    pub matched: String,
}

enum Outcome {
    Followed,
    Broken(String),
    NotReadable,
}

#[derive(Default)]
struct Group<'e> {
    counts: Counts,
    checked: HashSet<&'e str>,
    broken: HashSet<&'e str>,
}

/// Checks each rule against `events`, sorted by time as the reader gives
/// them.
pub fn check<'a>(rules: &'a [Rule], events: &[Event]) -> Vec<RuleResult<'a>> {
    let loaded = Loaded::new(events);
    rules
        .iter()
        .map(|rule| {
            let rule_loaded = rule.text.as_deref().map(|text| loaded.rule(text));
            let mut groups: BTreeMap<GroupKey, Group> = BTreeMap::new();
            let mut breaks = Vec::new();
            for event in events {
                let EventKind::Assistant {
                    model,
                    effort,
                    block,
                } = &event.kind
                else {
                    continue;
                };
                if rule_loaded
                    .as_ref()
                    .is_some_and(|since| !since.counts(event))
                {
                    continue;
                }
                let outcomes = outcomes(&rule.check, block);
                if outcomes.is_empty() {
                    continue;
                }
                let subagent = event.agent != Agent::Main;
                let key = GroupKey {
                    week: event.time.iso_week(),
                    model: model.clone(),
                    subagent,
                };
                let group = groups.entry(key).or_default();
                group.counts.versions.extend(event.version.clone());
                group.counts.efforts.extend(effort.clone());
                for outcome in outcomes {
                    match outcome {
                        Outcome::NotReadable => group.counts.message_not_readable += 1,
                        Outcome::Followed => {
                            group.counts.checks += 1;
                            group.checked.insert(&event.session);
                        }
                        Outcome::Broken(matched) => {
                            group.counts.checks += 1;
                            group.counts.breaks += 1;
                            group.checked.insert(&event.session);
                            group.broken.insert(&event.session);
                            breaks.push(Break {
                                time: event.time,
                                model: model.clone(),
                                session: event.session.clone(),
                                subagent,
                                matched,
                            });
                        }
                    }
                }
            }
            let groups = groups
                .into_iter()
                .map(|(key, mut group)| {
                    group.counts.sessions_checked = group.checked.len();
                    group.counts.sessions_broken = group.broken.len();
                    (key, group.counts)
                })
                .collect();
            RuleResult {
                rule,
                groups,
                breaks,
            }
        })
        .collect()
}

/// What one block gives for a rule: no outcome when it is not a check.
fn outcomes(check: &Check, block: &Block) -> Vec<Outcome> {
    match (check, block) {
        (Check::ForbiddenCommand(patterns), Block::ToolCall(call)) => {
            let ToolInput::Bash { command } = &call.input else {
                return Vec::new();
            };
            vec![forbidden_command(patterns, command)]
        }
        (Check::ProtectedFiles(globs), Block::ToolCall(call)) => {
            // Only the edit tools count. A Bash call can also change a file,
            // with `sed -i`, `>` or a script, but there are too many ways to
            // do it to read them all, and a count that sees only some of them
            // would mislead. So shell commands are never counted as edits.
            let path = match &call.input {
                ToolInput::Edit { file_path, .. }
                | ToolInput::Write { file_path, .. }
                | ToolInput::MultiEdit { file_path, .. } => file_path,
                ToolInput::NotebookEdit { notebook_path } => notebook_path,
                ToolInput::Bash { .. } | ToolInput::Other => return Vec::new(),
            };
            let broken = globs.iter().any(|glob: &FileGlob| glob.matches(path));
            vec![if broken {
                Outcome::Broken(path.clone())
            } else {
                Outcome::Followed
            }]
        }
        (Check::CommitMessage(forbidden), Block::ToolCall(call)) => {
            let ToolInput::Bash { command } = &call.input else {
                return Vec::new();
            };
            commit_messages(command)
                .into_iter()
                .map(|message| match message {
                    Some(message) => first_match(forbidden, &message),
                    None => Outcome::NotReadable,
                })
                .collect()
        }
        // The whole text counts, code blocks included.
        (Check::ReplyText(forbidden), Block::Text(text)) => vec![first_match(forbidden, text)],
        _ => Vec::new(),
    }
}

fn forbidden_command(patterns: &[CommandPattern], command: &str) -> Outcome {
    // When the text cannot be fully read, the commands found so far still
    // count.
    shell::split(command)
        .commands
        .iter()
        .find(|simple| patterns.iter().any(|p| p.matches(&simple.words)))
        .map_or(Outcome::Followed, |simple| {
            Outcome::Broken(simple.words.join(" "))
        })
}

fn first_match(forbidden: &[Regex], text: &str) -> Outcome {
    forbidden
        .iter()
        .find_map(|regex| regex.find(text))
        .map_or(Outcome::Followed, |found| {
            Outcome::Broken(found.as_str().to_string())
        })
}

/// The message of each `git commit` of a Bash call, in order. `None` when a
/// message is given but cannot be read. A commit with no message option is
/// left out.
///
/// A message is read from `-m` and `--message`, several of them being
/// paragraphs, from `$(cat <<EOF ... EOF)`, from `-F -` with a heredoc, and
/// from `-F file` when an earlier command of the same call wrote the file
/// with `cat` and a heredoc or with `echo`.
pub fn commit_messages(text: &str) -> Vec<Option<String>> {
    let commands = shell::split(text).commands;
    // The content of each file written so far, `None` when not known.
    let mut written: HashMap<&str, Option<String>> = HashMap::new();
    let mut messages = Vec::new();
    for command in &commands {
        if let Some(message) = commit_message(command, &written) {
            messages.push(message);
        }
        let content = output(command);
        for target in &command.writes {
            written.insert(target, content.clone());
        }
    }
    messages
}

/// The text that a command prints, when it is plain.
fn output(command: &shell::Command) -> Option<String> {
    let words = &command.words;
    match words.first()?.as_str() {
        "cat" if words.len() == 1 => command.heredoc.clone(),
        "echo"
            if !command.expanded.contains(&true)
                && !words[1..].iter().any(|w| w.starts_with('-')) =>
        {
            Some(format!("{}\n", words[1..].join(" ")))
        }
        _ => None,
    }
}

/// A value of an option, `None` when it is missing or holds an expansion.
type Value = Option<String>;

fn commit_message(
    command: &shell::Command,
    written: &HashMap<&str, Option<String>>,
) -> Option<Option<String>> {
    let words = &command.words;
    let value = |i: usize| {
        let word = words.get(i)?;
        (!command.expanded.get(i).copied().unwrap_or(true)).then(|| word.clone())
    };
    let mut i = shell::git_subcommand(words)?;
    if words.get(i).map(String::as_str) != Some("commit") {
        return None;
    }

    let mut messages: Vec<Value> = Vec::new();
    let mut file: Option<Value> = None;
    let mut reuse = false;
    i += 1;
    while let Some(word) = words.get(i) {
        if word == "--" {
            break;
        }
        if let Some(long) = word.strip_prefix("--") {
            let (name, attached) = match long.split_once('=') {
                Some((name, attached)) => (name, Some(attached)),
                None => (long, None),
            };
            let takes_value = matches!(
                name,
                "message"
                    | "file"
                    | "reuse-message"
                    | "reedit-message"
                    | "author"
                    | "date"
                    | "template"
                    | "trailer"
                    | "fixup"
                    | "squash"
                    | "cleanup"
                    | "pathspec-from-file"
            );
            let found = match attached {
                Some(attached) => value(i).map(|_| attached.to_string()),
                None if takes_value => {
                    i += 1;
                    value(i)
                }
                None => None,
            };
            match name {
                "message" => messages.push(found),
                "file" => file = Some(found),
                "reuse-message" | "reedit-message" => reuse = true,
                _ => {}
            }
        } else if let Some(letters) = word.strip_prefix('-').filter(|l| !l.is_empty()) {
            // Short options can be grouped, like `-am`. The first one that
            // takes a value takes the rest of the word, or the next word.
            if let Some((at, letter)) = letters.char_indices().find(|&(_, c)| "mFCct".contains(c)) {
                let rest = &letters[at + 1..];
                let found = if rest.is_empty() {
                    i += 1;
                    value(i)
                } else {
                    value(i).map(|_| rest.to_string())
                };
                match letter {
                    'm' => messages.push(found),
                    'F' => file = Some(found),
                    'C' | 'c' => reuse = true,
                    _ => {}
                }
            }
        }
        i += 1;
    }

    if reuse {
        return Some(None);
    }
    if !messages.is_empty() {
        let messages: Option<Vec<String>> = messages.into_iter().collect();
        return Some(messages.map(|m| m.join("\n\n")));
    }
    let content = match file? {
        Some(name) if name == "-" => command.heredoc.clone(),
        Some(name) => written.get(name.as_str()).cloned().flatten(),
        None => None,
    };
    Some(content.map(|text| text.trim_end_matches('\n').to_string()))
}

#[cfg(test)]
mod tests;
