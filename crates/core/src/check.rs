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
//!
//! An `agent_files` rule is about the choice of the main agent, which
//! decides who does the work. So it counts when the main agent had the text
//! loaded, and each edit, also by a subagent, counts for the main agent,
//! with the model, effort and version of its last answer before the edit.
//!
//! A `root_folder` rule needs the root of each call: the folder of the
//! project rule file that holds the rule, or else the first folder of the
//! session, also for a subagent.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use regex::Regex;

use crate::code;
use crate::loaded::Loaded;
use crate::logs::{Agent, Block, Event, EventKind, IsoWeek, Timestamp, ToolInput};
use crate::root::{self, Call, Disk};
use crate::rules::{AgentRule, Check, CodeRule, CommandPattern, FileGlob, RootRule, Rule};
use crate::shell;

/// What one rule gave over all the events.
#[derive(Debug)]
pub struct RuleResult<'a> {
    pub rule: &'a Rule,
    /// Other rules with the same check, counted with `rule`. Each event
    /// counts once, when any of these rules was loaded.
    pub merged: Vec<&'a Rule>,
    pub groups: BTreeMap<GroupKey, Counts>,
    /// The same counts over the whole period, so that a session of two
    /// weeks counts once.
    pub totals: BTreeMap<AgentKey, Counts>,
    /// Sorted by time.
    pub breaks: Vec<Break>,
    /// The rule counted for at least one event of the main agent.
    pub loaded_main: bool,
    /// The rule counted for at least one event of a subagent.
    pub loaded_subagent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupKey {
    /// In UTC.
    pub week: IsoWeek,
    pub model: String,
    /// A subagent, or else the main agent.
    pub subagent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AgentKey {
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
    /// The text just before `matched`, at most [`AROUND`] characters.
    pub before: String,
    /// The part of the call or the text that broke the rule.
    pub matched: String,
    /// The text just after `matched`, at most [`AROUND`] characters.
    pub after: String,
}

/// The characters kept on each side of a break.
pub const AROUND: usize = 80;

/// What broke a rule, with the text around it.
struct Found {
    before: String,
    matched: String,
    after: String,
}

impl Found {
    fn alone(matched: String) -> Found {
        Found {
            before: String::new(),
            matched,
            after: String::new(),
        }
    }

    /// The part `start..end` of `text`, with the text around it.
    fn within(text: &str, start: usize, end: usize) -> Found {
        let before = &text[..start];
        let skip = before.chars().count().saturating_sub(AROUND);
        Found {
            before: before.chars().skip(skip).collect(),
            matched: text[start..end].to_string(),
            after: text[end..].chars().take(AROUND).collect(),
        }
    }
}

enum Outcome {
    Followed,
    Broken(Found),
    NotReadable,
}

#[derive(Default)]
struct Group<'e> {
    counts: Counts,
    checked: HashSet<&'e str>,
    broken: HashSet<&'e str>,
}

impl<'e> Group<'e> {
    fn count(&mut self, session: &'e str, answer: Answer<'e>, outcome: &Outcome) {
        self.counts.versions.extend(answer.version.cloned());
        self.counts.efforts.extend(answer.effort.cloned());
        match outcome {
            Outcome::NotReadable => self.counts.message_not_readable += 1,
            Outcome::Followed => {
                self.counts.checks += 1;
                self.checked.insert(session);
            }
            Outcome::Broken(_) => {
                self.counts.checks += 1;
                self.counts.breaks += 1;
                self.checked.insert(session);
                self.broken.insert(session);
            }
        }
    }
}

/// The model, effort and version that a check counts with.
#[derive(Clone, Copy)]
struct Answer<'e> {
    model: &'e String,
    effort: Option<&'e String>,
    version: Option<&'e String>,
}

impl<'e> Answer<'e> {
    fn of(event: &'e Event) -> Option<Answer<'e>> {
        match &event.kind {
            EventKind::Assistant { model, effort, .. } => Some(Answer {
                model,
                effort: effort.as_ref(),
                version: event.version.as_ref(),
            }),
            EventKind::RulesLoaded { .. } => None,
        }
    }
}

/// The counts of each group, with the number of sessions.
fn finish<K: Ord>(groups: BTreeMap<K, Group>) -> BTreeMap<K, Counts> {
    groups
        .into_iter()
        .map(|(key, mut group)| {
            group.counts.sessions_checked = group.checked.len();
            group.counts.sessions_broken = group.broken.len();
            (key, group.counts)
        })
        .collect()
}

/// Checks each rule alone against `events`, sorted by time as the reader
/// gives them. `home` is the home folder of this computer, for a `cd ~` in
/// a `root_folder` rule. It is never kept in a result.
pub fn check<'a>(rules: &'a [Rule], events: &[Event], home: Option<&str>) -> Vec<RuleResult<'a>> {
    check_sets(rules.iter().map(|rule| vec![rule]).collect(), events, home)
}

/// Same as [`check`], but rules with the same check, such as one rule
/// written in two rule files with other words, give one result. The results
/// keep the order of the first rule of each set.
pub fn check_merged<'a>(
    rules: &'a [Rule],
    events: &[Event],
    home: Option<&str>,
) -> Vec<RuleResult<'a>> {
    let mut sets: Vec<Vec<&Rule>> = Vec::new();
    for rule in rules {
        match sets
            .iter_mut()
            .find(|set| set[0].check.same_as(&rule.check))
        {
            Some(set) => set.push(rule),
            None => sets.push(vec![rule]),
        }
    }
    check_sets(sets, events, home)
}

/// Each set holds one or more rules with the same check.
fn check_sets<'a>(
    sets: Vec<Vec<&'a Rule>>,
    events: &[Event],
    home: Option<&str>,
) -> Vec<RuleResult<'a>> {
    let loaded = Loaded::new(events);
    // The first folder of each session, only for a rule about the root.
    let mut starts: HashMap<&str, &str> = HashMap::new();
    if sets
        .iter()
        .any(|set| matches!(set[0].check, Check::RootFolder(_)))
    {
        for event in events {
            if let Some(cwd) = &event.cwd {
                starts.entry(&event.session).or_insert(cwd);
            }
        }
    }
    let mut disk = Disk::default();
    sets.into_iter()
        .map(|set| {
            let rule = set[0];
            // `None` when a rule of the set has no text, so that it counts
            // in every session.
            let rule_loaded: Option<Vec<_>> = set
                .iter()
                .map(|rule| rule.text.as_deref().map(|text| loaded.rule(text)))
                .collect();
            let by_main = matches!(rule.check, Check::AgentFiles(_));
            let counts = |event: &Event, agent: &Agent| {
                rule_loaded.as_ref().is_none_or(|all| {
                    all.iter().any(|loaded| {
                        loaded
                            .since(&event.session, agent)
                            .is_some_and(|since| event.time >= since)
                    })
                })
            };
            let (mut loaded_main, mut loaded_subagent) = (false, false);
            let mut groups: BTreeMap<GroupKey, Group> = BTreeMap::new();
            let mut totals: BTreeMap<AgentKey, Group> = BTreeMap::new();
            let mut breaks = Vec::new();
            // The last answer of the main agent in each session.
            let mut last_main: HashMap<&str, Answer> = HashMap::new();
            for event in events {
                let Some(own) = Answer::of(event) else {
                    continue;
                };
                let EventKind::Assistant { block, .. } = &event.kind else {
                    continue;
                };
                if event.agent == Agent::Main {
                    last_main.insert(&event.session, own);
                }
                let (answer, subagent, outcomes) = if by_main {
                    if !counts(event, &Agent::Main) {
                        continue;
                    }
                    loaded_main = true;
                    let Some(&answer) = last_main.get(event.session.as_str()) else {
                        continue;
                    };
                    let outcomes = match &rule.check {
                        Check::AgentFiles(agents) => agent_files(agents, &event.agent, block)
                            .into_iter()
                            .collect(),
                        _ => Vec::new(),
                    };
                    (answer, false, outcomes)
                } else {
                    if !counts(event, &event.agent) {
                        continue;
                    }
                    let subagent = event.agent != Agent::Main;
                    if subagent {
                        loaded_subagent = true;
                    } else {
                        loaded_main = true;
                    }
                    let outcomes = match &rule.check {
                        Check::RootFolder(root_rule) => {
                            let roots: Vec<&str> = rule_loaded
                                .iter()
                                .flatten()
                                .flat_map(|loaded| {
                                    loaded.roots(&event.session, &event.agent, event.time)
                                })
                                .collect();
                            let start = starts.get(event.session.as_str()).copied();
                            root_folder(root_rule, block, event, &roots, start, home, &mut disk)
                                .into_iter()
                                .collect()
                        }
                        check => outcomes(check, block),
                    };
                    (own, subagent, outcomes)
                };
                if outcomes.is_empty() {
                    continue;
                }
                let key = GroupKey {
                    week: event.time.iso_week(),
                    model: answer.model.clone(),
                    subagent,
                };
                let total_key = AgentKey {
                    model: answer.model.clone(),
                    subagent,
                };
                let group = groups.entry(key).or_default();
                let total = totals.entry(total_key).or_default();
                for outcome in outcomes {
                    for group in [&mut *group, &mut *total] {
                        group.count(&event.session, answer, &outcome);
                    }
                    if let Outcome::Broken(found) = outcome {
                        breaks.push(Break {
                            time: event.time,
                            model: answer.model.clone(),
                            session: event.session.clone(),
                            subagent,
                            before: found.before,
                            matched: found.matched,
                            after: found.after,
                        });
                    }
                }
            }
            RuleResult {
                rule,
                merged: set[1..].to_vec(),
                groups: finish(groups),
                totals: finish(totals),
                breaks,
                loaded_main,
                loaded_subagent,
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
            let Some(path) = edited(&call.input) else {
                return Vec::new();
            };
            let broken = globs.iter().any(|glob: &FileGlob| glob.matches(path));
            vec![if broken {
                Outcome::Broken(Found::alone(path.clone()))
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
        (Check::CodeText(rule), Block::ToolCall(call)) => {
            code_text(rule, &call.input).into_iter().collect()
        }
        // The whole text counts, code blocks included.
        (Check::ReplyText(forbidden), Block::Text(text)) => vec![first_match(forbidden, text)],
        _ => Vec::new(),
    }
}

/// The path of a call of an edit tool. A Bash call can also change a file,
/// with `sed -i`, `>` or a script, but there are too many ways to do it to
/// read them all, and a count that sees only some of them would mislead. So
/// shell commands are never counted as edits.
fn edited(input: &ToolInput) -> Option<&String> {
    match input {
        ToolInput::Edit { file_path, .. }
        | ToolInput::Write { file_path, .. }
        | ToolInput::MultiEdit { file_path, .. } => Some(file_path),
        ToolInput::NotebookEdit { notebook_path, .. } => Some(notebook_path),
        ToolInput::Bash { .. } | ToolInput::Other => None,
    }
}

/// What one block gives for an `agent_files` rule: no outcome when it is
/// not an edit of a file of the rule, or when the name of the subagent that
/// made it is not known.
fn agent_files(rule: &AgentRule, agent: &Agent, block: &Block) -> Option<Outcome> {
    let Block::ToolCall(call) = block else {
        return None;
    };
    let path = edited(&call.input).filter(|path| rule.covers(path))?;
    let by = match agent {
        Agent::Main => "main agent",
        Agent::Subagent(_) => {
            let kind = agent.agent_type()?;
            if rule.allows(kind) {
                return Some(Outcome::Followed);
            }
            kind
        }
    };
    Some(Outcome::Broken(Found {
        before: format!("{by}: "),
        matched: path.clone(),
        after: String::new(),
    }))
}

/// What one block gives for a `root_folder` rule: no outcome when it is not
/// a Bash call, or when the call is not a check. `roots` are the roots of
/// the project rule files that hold the rule, and `start` the first folder
/// of the session.
fn root_folder(
    rule: &RootRule,
    block: &Block,
    event: &Event,
    roots: &[&str],
    start: Option<&str>,
    home: Option<&str>,
    disk: &mut Disk,
) -> Option<Outcome> {
    let Block::ToolCall(call) = block else {
        return None;
    };
    let ToolInput::Bash { command } = &call.input else {
        return None;
    };
    let cwd = event.cwd.as_deref();
    let root = root::pick(roots, cwd).or(start)?;
    match root::check_call(rule, command, cwd, root, home, disk) {
        Call::Followed => Some(Outcome::Followed),
        // Only the folder from the root is kept, never the text of the call,
        // which can hold the whole path of the root.
        Call::Broken(found) => Some(Outcome::Broken(Found::alone(found))),
        Call::NotACheck => None,
    }
}

/// What one edit gives for a `code_text` rule: no outcome when it is not a
/// check. As for `protected_files`, a shell command that writes a file is
/// never counted.
fn code_text(rule: &CodeRule, input: &ToolInput) -> Option<Outcome> {
    // Each part is an old text and its new text, at the same place of the
    // file. `whole` when the new text is the whole file.
    let (path, parts, whole): (&str, Vec<(&str, &str)>, bool) = match input {
        ToolInput::Edit {
            file_path,
            old_string,
            new_string,
        } => (file_path, vec![(old_string, new_string)], false),
        ToolInput::MultiEdit { file_path, edits } => (
            file_path,
            edits
                .iter()
                .map(|e| (e.old_string.as_str(), e.new_string.as_str()))
                .collect(),
            false,
        ),
        // The old content is not in the log, so each match is new.
        ToolInput::Write { file_path, content } => (file_path, vec![("", content)], true),
        // The log has the kind of cell but not the language of the
        // notebook, so its comments cannot be told apart.
        ToolInput::NotebookEdit {
            notebook_path,
            new_source: Some(source),
            cell_type: Some(_),
        } if rule.everywhere => (notebook_path, vec![("", source)], true),
        _ => return None,
    };
    // A changed value can only be told from the old text, which a whole
    // file does not have.
    if !rule.covers(path) || parts.iter().all(|(_, new)| new.is_empty()) || (rule.changes && whole)
    {
        return None;
    }
    let lang = if rule.everywhere {
        None
    } else {
        Some(code::language(path)?)
    };
    if rule.changes {
        let found = parts.iter().find_map(|(old, new)| {
            code::new_match(old, new, lang, &rule.forbidden)
                .map(|range| Found::within(new, range.start, range.end))
        });
        return Some(found.map_or(Outcome::Followed, Outcome::Broken));
    }
    let mut added = 0;
    let mut found = None;
    for (old, new) in parts {
        let change = code::change(old, new, lang, whole, &rule.forbidden);
        if found.is_none() && change.added > 0 {
            found = change
                .first
                .map(|range| Found::within(new, range.start, range.end));
        }
        added += change.added;
    }
    Some(match found {
        Some(found) if added > 0 => Outcome::Broken(found),
        _ => Outcome::Followed,
    })
}

fn forbidden_command(patterns: &[CommandPattern], command: &str) -> Outcome {
    // When the text cannot be fully read, the commands found so far still
    // count.
    shell::split(command)
        .commands
        .iter()
        .find(|simple| patterns.iter().any(|p| p.matches_command(simple)))
        .map_or(Outcome::Followed, |simple| {
            Outcome::Broken(in_command(command, simple.words.join(" ")))
        })
}

/// Finds the simple command `matched` in the text of the call, to keep the
/// text around it. Quotes and wrappers make the words differ from the text,
/// and then only the text before the program name is kept.
fn in_command(command: &str, matched: String) -> Found {
    if let Some(start) = command.find(&matched) {
        return Found::within(command, start, start + matched.len());
    }
    let program = matched.split(' ').next().unwrap_or_default();
    match command.find(program) {
        Some(start) if !program.is_empty() => Found {
            before: Found::within(command, start, start).before,
            matched,
            after: String::new(),
        },
        _ => Found::alone(matched),
    }
}

fn first_match(forbidden: &[Regex], text: &str) -> Outcome {
    forbidden
        .iter()
        .find_map(|regex| regex.find(text))
        .map_or(Outcome::Followed, |found| {
            Outcome::Broken(Found::within(text, found.start(), found.end()))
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
