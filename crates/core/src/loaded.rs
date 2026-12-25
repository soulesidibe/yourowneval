//! Tells from which moment a rule text was loaded for each agent of a
//! session. A rule counts only when Claude had its text.
//!
//! What the code relies on, from Claude Code 2.1.260 to 2.1.354:
//!
//! - The rule files given to the model are recorded in `instructions` and
//!   `nested_memory` attachments, read as [`EventKind::RulesLoaded`].
//! - A subagent file has its own `instructions` record. A rule loaded in the
//!   main session does not count for a subagent that did not receive it.
//! - Some helper sessions have no `instructions` record: no rule was loaded.
//! - A compacted session can have a second `instructions` record. It does
//!   not reset the first moment: the rule stays loaded.
//! - `AutoMem` files are the memory of Claude, not rule files. The reader
//!   already drops them.
//! - A copy of a rule record in a resumed or forked session file counts for
//!   that session too, and a rule record older than the period is kept when
//!   its session has an event in the period. The reader does both, so the
//!   distinct rule files are those of the sessions active in the period.

use std::collections::HashMap;

use crate::logs::{Agent, Event, EventKind, RuleKind, Timestamp};

/// The rule files loaded in the period, and when each agent got them.
#[derive(Debug)]
pub struct Loaded {
    files: Vec<File>,
    /// For each session and agent, each file with the first moment it was
    /// loaded.
    agents: HashMap<String, HashMap<Agent, Vec<(usize, Timestamp)>>>,
    /// For each session and agent, the root of each project rule file, with
    /// the file and the first moment it was loaded from there.
    roots: Roots,
}

type Roots = HashMap<String, HashMap<Agent, Vec<(usize, Timestamp, String)>>>;

/// A distinct rule file of the period. Its path stays inside the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSource {
    pub kind: RuleKind,
    pub content: String,
}

#[derive(Debug)]
struct File {
    source: RuleSource,
    normalized: String,
}

/// When one rule text was loaded, for each agent of each session.
#[derive(Debug)]
pub struct RuleLoaded<'a> {
    since: HashMap<&'a str, HashMap<&'a Agent, Timestamp>>,
    /// For each file of [`Loaded`], whether it holds the rule.
    holds: Vec<bool>,
    roots: &'a Roots,
}

impl Loaded {
    /// Reads the rule records of `events`, sorted by time.
    pub fn new(events: &[Event]) -> Loaded {
        let mut files: Vec<File> = Vec::new();
        let mut agents: HashMap<String, HashMap<Agent, Vec<(usize, Timestamp)>>> = HashMap::new();
        let mut roots: Roots = HashMap::new();
        for event in events {
            let EventKind::RulesLoaded { files: loaded } = &event.kind else {
                continue;
            };
            let first = agents
                .entry(event.session.clone())
                .or_default()
                .entry(event.agent.clone())
                .or_default();
            for rule_file in loaded {
                let index = match files.iter().position(|file| {
                    file.source.kind == rule_file.kind && file.source.content == rule_file.content
                }) {
                    Some(index) => index,
                    None => {
                        files.push(File {
                            source: RuleSource {
                                kind: rule_file.kind.clone(),
                                content: rule_file.content.clone(),
                            },
                            normalized: normalize(&rule_file.content),
                        });
                        files.len() - 1
                    }
                };
                // Events come sorted by time, so the first record wins and a
                // later one, such as after a compaction, changes nothing.
                if !first.iter().any(|&(seen, _)| seen == index) {
                    first.push((index, event.time));
                }
                let project = match &rule_file.kind {
                    RuleKind::Project => true,
                    RuleKind::Other(kind) => kind == "Local",
                    RuleKind::User => false,
                };
                let Some(root) = rule_root(&rule_file.path).filter(|_| project) else {
                    continue;
                };
                let known = roots
                    .entry(event.session.clone())
                    .or_default()
                    .entry(event.agent.clone())
                    .or_default();
                if !known
                    .iter()
                    .any(|(seen, _, at)| *seen == index && at == root)
                {
                    known.push((index, event.time, root.to_string()));
                }
            }
        }
        Loaded {
            files,
            agents,
            roots,
        }
    }

    /// The distinct rule files of the period, in the order they were first
    /// loaded.
    pub fn files(&self) -> impl Iterator<Item = &RuleSource> {
        self.files.iter().map(|file| &file.source)
    }

    /// Finds when `text` was loaded. The text counts as loaded when it is a
    /// part of a loaded file, after [`normalize`] on both.
    pub fn rule(&self, text: &str) -> RuleLoaded<'_> {
        let text = normalize(text);
        let holds: Vec<bool> = self
            .files
            .iter()
            .map(|file| !text.is_empty() && file.normalized.contains(&text))
            .collect();
        let mut since: HashMap<&str, HashMap<&Agent, Timestamp>> = HashMap::new();
        for (session, agents) in &self.agents {
            for (agent, first) in agents {
                let moment = first
                    .iter()
                    .filter(|&&(index, _)| holds[index])
                    .map(|&(_, time)| time)
                    .min();
                if let Some(moment) = moment {
                    since.entry(session).or_default().insert(agent, moment);
                }
            }
        }
        RuleLoaded {
            since,
            holds,
            roots: &self.roots,
        }
    }
}

impl<'a> RuleLoaded<'a> {
    /// The roots of the project rule files that hold the rule and that this
    /// agent had at `time`, sorted, each once.
    pub fn roots(&self, session: &str, agent: &Agent, time: Timestamp) -> Vec<&'a str> {
        let mut found: Vec<&str> = self
            .roots
            .get(session)
            .and_then(|agents| agents.get(agent))
            .into_iter()
            .flatten()
            .filter(|(index, since, _)| self.holds[*index] && *since <= time)
            .map(|(_, _, root)| root.as_str())
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The first moment the rule was loaded for this agent of the session,
    /// or `None` when it never was.
    pub fn since(&self, session: &str, agent: &Agent) -> Option<Timestamp> {
        self.since.get(session)?.get(agent).copied()
    }

    /// Whether the rule counts for this event: only events at or after the
    /// moment the rule was loaded for their agent count.
    pub fn counts(&self, event: &Event) -> bool {
        self.since(&event.session, &event.agent)
            .is_some_and(|since| event.time >= since)
    }
}

/// The folder that a project rule file is about: its own folder, or the
/// folder above `.claude` for a file in `.claude/`.
fn rule_root(path: &str) -> Option<&str> {
    let folder = &path[..path.rfind(['/', '\\'])?];
    let mut end = folder.len();
    let mut rest = folder;
    while let Some(at) = rest.rfind(['/', '\\']) {
        if &rest[at + 1..] == ".claude" {
            end = at;
            break;
        }
        rest = &rest[..at];
    }
    // A file in `/.claude/` is about the root of the disk.
    Some(if end == 0 {
        &folder[..1]
    } else {
        &folder[..end]
    })
}

/// Makes the small differences of writing not matter: no white space at the
/// ends, one space for any white space, no list marker at the start of a
/// line, and no letter case.
pub fn normalize(text: &str) -> String {
    let words: Vec<&str> = text
        .lines()
        .flat_map(|line| without_list_marker(line.trim()).split_whitespace())
        .collect();
    words.join(" ").to_lowercase()
}

/// Drops a `-`, `*`, `+`, `1.` or `1)` followed by white space.
fn without_list_marker(line: &str) -> &str {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let marker = match line.as_bytes() {
        [b'-' | b'*' | b'+', ..] => 1,
        [..] if (1..=9).contains(&digits)
            && matches!(line.as_bytes().get(digits), Some(b'.' | b')')) =>
        {
            digits + 1
        }
        _ => return line,
    };
    match line[marker..].chars().next() {
        Some(next) if next.is_whitespace() => &line[marker..],
        _ => line,
    }
}

#[cfg(test)]
mod tests;
