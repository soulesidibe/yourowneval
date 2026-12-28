//! Reads the Claude Code session logs into typed events.
//!
//! What the code relies on, from Claude Code 2.1.260 to 2.1.354. The format
//! is not a public contract, so each point can change:
//!
//! - `<root>/<project>/<session>.jsonl` is a main session.
//!   `<root>/<project>/<session>/subagents/**/agent-<id>.jsonl` is a
//!   subagent, sometimes in a deeper folder under `subagents/`.
//! - Claude Code follows the links of its log folder, for example to old log
//!   folders that were moved to another disk. So does this module, with each
//!   real file read once.
//! - Project folder names come from private paths. No message of this module
//!   holds a path or a part of a line: a file is named by a short hash.
//! - Each line is one JSON object with a `type`. There are more than 80
//!   types. Only `assistant` and `attachment` are read, the others are
//!   ignored without a warning. One line can be several megabytes.
//! - Common fields: `uuid`, `timestamp` (RFC 3339), `sessionId`, `version`,
//!   `isSidechain`. Short records can miss `sessionId`, `version` and
//!   `isSidechain`, so the session then comes from the path. Most records
//!   have `cwd`, the folder of the shell before the record.
//! - The same record can be in more than one file, for example after a
//!   resumed session, with the same `uuid`. An assistant record is counted
//!   once.
//! - A resumed or forked session file can start with copies of older
//!   records. A copy keeps its old `uuid` and its old `sessionId`, while the
//!   new records of the file have the new `sessionId`, which is the file
//!   name. So a rule record counts for its own session and also for the
//!   session of each file that holds a copy, with the agent of that file.
//! - Records older than the period are dropped, except rule records: a
//!   session that began before the period still had its rules loaded. They
//!   are kept for each session that has an event in the period.
//! - An assistant record has `effort` and `message.model`, and
//!   `message.content` is a list of `text`, `thinking` and `tool_use` blocks.
//!   Current versions write one block per record, older ones can write more.
//!   The model `<synthetic>` is not a real model.
//! - An `attachment` record of type `instructions` lists the rule files given
//!   to the model in `attachment.files`, each with `path`, `type` and
//!   `content`. Type `AutoMem` is the memory of Claude, not a rule file.
//!   A rule file loaded later from a subfolder is an attachment of type
//!   `nested_memory`, with the file in `attachment.content`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use memchr::memmem::Finder;
use serde::Deserialize;
use serde_json::Value;

/// Everything read from the logs.
#[derive(Debug)]
pub struct Logs {
    /// Events sorted by time, each record counted once.
    pub events: Vec<Event>,
    pub stats: Stats,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Number of `.jsonl` files found.
    pub files: usize,
    pub damaged_lines: usize,
    /// Records of a known type with a shape that this version cannot read.
    pub unknown_format: usize,
    pub unreadable: usize,
    /// Links whose target is missing or cannot be read, such as a folder on
    /// a disk that is not connected.
    pub unopened_links: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub session: String,
    pub time: Timestamp,
    /// Version of Claude Code that wrote the record.
    pub version: Option<String>,
    pub agent: Agent,
    /// The folder of the shell before the record, when the log has it.
    pub cwd: Option<String>,
    pub kind: EventKind,
}

/// Who wrote a record. Each subagent file is its own agent, and all of them
/// carry the session number of the main session.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Agent {
    Main,
    Subagent(AgentId),
}

/// Tells the subagents of one session apart. It comes from a path, so it
/// has no public value and its debug text hides it.
#[derive(Clone)]
pub struct AgentId {
    path: String,
    /// The name of the agent, like `go-expert`, when it was read.
    kind: Option<String>,
}

// Only the path tells the agents apart. The name can be known for one copy
// of a record and not for another, and the rules that an agent loaded must
// still be found.
impl PartialEq for AgentId {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for AgentId {}

impl std::hash::Hash for AgentId {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.path.hash(state);
    }
}

impl Agent {
    /// The name of a subagent, like `go-expert` or `my-plugin:go-expert`.
    /// `None` for the main agent, and when the name is not known or was not
    /// read.
    pub fn agent_type(&self) -> Option<&str> {
        match self {
            Agent::Main => None,
            Agent::Subagent(id) => id.kind.as_deref(),
        }
    }
}

impl fmt::Debug for AgentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AgentId(..)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    Assistant {
        model: String,
        effort: Option<String>,
        block: Block,
    },
    /// The rule files given to the model. The list is empty when only the
    /// memory of Claude was loaded.
    RulesLoaded { files: Vec<RuleFile> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Text(String),
    ToolCall(ToolCall),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub input: ToolInput,
}

/// The input of the tools that can break a rule. Other tools keep only
/// their name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolInput {
    Bash {
        command: String,
    },
    Edit {
        file_path: String,
        old_string: String,
        new_string: String,
    },
    Write {
        file_path: String,
        content: String,
    },
    MultiEdit {
        file_path: String,
        edits: Vec<Replacement>,
    },
    NotebookEdit {
        notebook_path: String,
        /// The new text of the cell, when the log has it.
        new_source: Option<String>,
        /// `code` or `markdown`, when the log has it.
        cell_type: Option<String>,
    },
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Replacement {
    pub old_string: String,
    pub new_string: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleFile {
    pub path: String,
    pub kind: RuleKind,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleKind {
    User,
    Project,
    Other(String),
}

/// Milliseconds since 1970-01-01 UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp(pub i64);

impl Timestamp {
    /// Reads an RFC 3339 time such as `2026-12-01T10:00:00.000Z`.
    pub fn parse(text: &str) -> Option<Timestamp> {
        let b = text.as_bytes();
        if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[13] != b':' || b[16] != b':' {
            return None;
        }
        if !matches!(b[10], b'T' | b't' | b' ') {
            return None;
        }
        let year = digits(&b[0..4])?;
        let month = digits(&b[5..7])?;
        let day = digits(&b[8..10])?;
        let hour = digits(&b[11..13])?;
        let minute = digits(&b[14..16])?;
        let second = digits(&b[17..19])?;
        if !(1..=12).contains(&month)
            || day < 1
            || day > days_in_month(year, month)
            || hour > 23
            || minute > 59
            || second > 60
        {
            return None;
        }
        let mut rest = &b[19..];
        let mut millis = 0;
        if rest.first() == Some(&b'.') {
            let count = rest[1..].iter().take_while(|c| c.is_ascii_digit()).count();
            if count == 0 {
                return None;
            }
            let mut fraction = rest[1..1 + count.min(3)].to_vec();
            fraction.resize(3, b'0');
            millis = digits(&fraction)?;
            rest = &rest[1 + count..];
        }
        let offset_minutes = match rest {
            [b'Z' | b'z'] => 0,
            [sign @ (b'+' | b'-'), h1, h2, b':', m1, m2] => {
                let hours = digits(&[*h1, *h2])?;
                let minutes = digits(&[*m1, *m2])?;
                if hours > 23 || minutes > 59 {
                    return None;
                }
                let total = hours * 60 + minutes;
                if *sign == b'-' { -total } else { total }
            }
            _ => return None,
        };
        let days = days_from_civil(year, month, day);
        let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second - offset_minutes * 60;
        Some(Timestamp(seconds * 1_000 + millis))
    }
}

fn digits(bytes: &[u8]) -> Option<i64> {
    bytes.iter().try_fold(0, |acc, &c| {
        c.is_ascii_digit().then(|| acc * 10 + i64::from(c - b'0'))
    })
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

const DAY: i64 = 86_400_000;

impl Timestamp {
    /// The ISO 8601 week of this moment in UTC. A week starts on Monday and
    /// belongs to the year of its Thursday.
    pub fn iso_week(self) -> IsoWeek {
        let days = self.0.div_euclid(DAY);
        // 1970-01-01 was a Thursday. Monday is 0.
        let weekday = (days + 3).rem_euclid(7);
        let thursday = days - weekday + 3;
        let (year, _, _) = civil_from_days(thursday);
        let week = (thursday - days_from_civil(year, 1, 1)) / 7 + 1;
        IsoWeek { year, week }
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = civil_from_days(self.0.div_euclid(DAY));
        let seconds = self.0.rem_euclid(DAY) / 1_000;
        let (hour, minute, second) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
        write!(
            f,
            "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC"
        )
    }
}

/// A week of the ISO 8601 calendar, shown as `2026-W52`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IsoWeek {
    pub year: i64,
    pub week: i64,
}

impl fmt::Display for IsoWeek {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-W{:02}", self.year, self.week)
    }
}

// The inverse of `days_from_civil`, from the same paper.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

// Days since 1970-01-01 in the proleptic Gregorian calendar. Algorithm from
// Howard Hinnant, "chrono-Compatible Low-Level Date Algorithms".
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// A short hash that names a file or a folder in a message without showing
/// its path.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PathId(u32);

impl PathId {
    fn of(path: &Path) -> PathId {
        // FNV-1a, so the same path gives the same name on each run and on
        // each version of Rust.
        let mut hash: u32 = 0x811c_9dc5;
        for &byte in path.as_os_str().as_encoded_bytes() {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        PathId(hash)
    }
}

impl fmt::Display for PathId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:08x}", self.0)
    }
}

impl fmt::Debug for PathId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PathId({self})")
    }
}

/// A problem that did not stop the reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub path: PathId,
    /// Line number, starting at 1, when the problem is on one line.
    pub line: Option<u64>,
    pub kind: WarningKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningKind {
    DamagedLine,
    UnknownFormat,
    Unreadable,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path;
        match (self.kind, self.line) {
            (WarningKind::DamagedLine, Some(line)) => {
                write!(f, "Skipped a damaged line in log {path}, line {line}.")
            }
            (WarningKind::UnknownFormat, Some(line)) => write!(
                f,
                "Skipped a record in an unknown format in log {path}, line {line}."
            ),
            (WarningKind::Unreadable, Some(line)) => {
                write!(f, "Cannot read log {path} after line {line}.")
            }
            (_, _) => write!(f, "Cannot read log file or folder {path}."),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    MissingFolder,
    NotAFolder,
    UnreadableFolder(io::ErrorKind),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::MissingFolder => write!(f, "Cannot find the log folder."),
            Error::NotAFolder => write!(f, "The log folder is not a folder."),
            // The kind of an IO error never holds a path.
            Error::UnreadableFolder(kind) => write!(f, "Cannot read the log folder: {kind}."),
        }
    }
}

impl std::error::Error for Error {}

/// Reads every `.jsonl` file under `root` and keeps the records of the last
/// `days` days before `now`. The time of each record decides, not the date
/// of its file, but a session whose files all changed more than 2 days
/// before the period is not read: it can have no record in the period. Rule
/// records of any age are kept for the sessions that have an event in the
/// period.
pub fn read(root: &Path, days: u32, now: SystemTime) -> Result<Logs, Error> {
    read_logs(root, days, now, false)
}

/// Same as [`read`], and also reads the name of each subagent, beside its
/// log file. Only a rule about who edits a file needs it.
pub fn read_with_agent_types(root: &Path, days: u32, now: SystemTime) -> Result<Logs, Error> {
    read_logs(root, days, now, true)
}

fn read_logs(root: &Path, days: u32, now: SystemTime, agent_types: bool) -> Result<Logs, Error> {
    let now = match now.duration_since(UNIX_EPOCH) {
        Ok(since_epoch) => i64::try_from(since_epoch.as_millis()).unwrap_or(i64::MAX),
        Err(_) => 0,
    };
    let since = Timestamp(now.saturating_sub(i64::from(days) * 86_400_000));

    match fs::metadata(root) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Error::MissingFolder),
        Err(error) => return Err(Error::UnreadableFolder(error.kind())),
        Ok(meta) if !meta.is_dir() => return Err(Error::NotAFolder),
        Ok(_) => {}
    }
    let Found {
        files,
        mut warnings,
        unopened_links,
    } = find_files(root)?;
    let mut stats = Stats {
        files: files.len(),
        unreadable: warnings.len(),
        unopened_links,
        ..Stats::default()
    };
    let files = changed_sessions(root, files, since);

    let results = read_in_parallel(root, &files, since, agent_types);

    // A session in two project folders has each record in two files, and the
    // agent file can be beside only one of them. So a copy with no name takes
    // the name of another copy. The smallest name wins, so the result does
    // not depend on the order of the files.
    let mut names: HashMap<String, String> = HashMap::new();
    for record in results.iter().flat_map(|result| &result.records) {
        let Some(name) = record.events.first().and_then(|e| e.agent.agent_type()) else {
            continue;
        };
        match names.get_mut(&record.uuid) {
            Some(kept) if name < kept.as_str() => *kept = name.to_string(),
            Some(_) => {}
            None => {
                names.insert(record.uuid.clone(), name.to_string());
            }
        }
    }
    let mut seen = HashSet::new();
    let mut seen_rules = HashSet::new();
    let mut events = Vec::new();
    for mut result in results {
        for record in &mut result.records {
            if let Some(name) = names.get(&record.uuid) {
                for event in &mut record.events {
                    if let Agent::Subagent(id) = &mut event.agent {
                        id.kind = Some(name.clone());
                    }
                }
            }
        }
        stats.damaged_lines += result.damaged_lines;
        stats.unknown_format += result.unknown_format;
        stats.unreadable += usize::from(result.unreadable);
        warnings.extend(result.warnings);
        for record in result.records {
            if record.rules {
                // Each copy can add a session, so the result is the union of
                // all copies and does not depend on the order of the files.
                for event in record.events {
                    let key = (
                        record.uuid.clone(),
                        event.session.clone(),
                        event.agent.clone(),
                    );
                    if seen_rules.insert(key) {
                        events.push(event);
                    }
                }
            } else if seen.insert(record.uuid) {
                events.extend(record.events);
            }
        }
    }
    // Rule records of any age were kept. Only the sessions with an event in
    // the period keep them.
    let active: HashSet<String> = events
        .iter()
        .filter(|event| event.time >= since)
        .map(|event| event.session.clone())
        .collect();
    events.retain(|event| event.time >= since || active.contains(&event.session));
    // Stable, so events of the same time keep the order of their files.
    events.sort_by_key(|event| event.time);
    Ok(Logs {
        events,
        stats,
        warnings,
    })
}

/// The folders below the log folder that are read at most. The logs are at
/// most 6 folders deep, and a link to a very large folder stops here.
const MAX_DEPTH: usize = 10;

/// A session is read when one of its files changed less than this before
/// the period, so that a clock that is a bit wrong loses nothing.
const MARGIN: i64 = 2 * DAY;

#[derive(Debug)]
struct LogFile {
    /// The path below the log folder, with its links, as Claude Code wrote
    /// the place of the file there.
    path: PathBuf,
    /// The last change, when it can be read.
    modified: Option<SystemTime>,
}

#[derive(Debug, Default)]
struct Found {
    /// Each real file once, sorted by path.
    files: Vec<LogFile>,
    warnings: Vec<Warning>,
    unopened_links: usize,
}

/// A folder to read. The folders that are not behind a link come first,
/// then the smallest path, so that the path kept for a real folder does not
/// depend on the order of the entries. A folder is always read after the
/// folder that holds it, which has a smaller path.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Folder {
    behind_link: bool,
    path: PathBuf,
    real: PathBuf,
    depth: usize,
    /// The entry itself is a link.
    link: bool,
}

fn is_log(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "jsonl")
}

fn unreadable(path: &Path) -> Warning {
    Warning {
        path: PathId::of(path),
        line: None,
        kind: WarningKind::Unreadable,
    }
}

/// Finds the `.jsonl` files under `root`, through the links. Each real
/// folder is read once, so a link to a folder above makes no loop.
fn find_files(root: &Path) -> Result<Found, Error> {
    let mut found = Found::default();
    let mut queue = BTreeSet::new();
    queue.insert(Folder {
        behind_link: false,
        path: root.to_path_buf(),
        real: fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf()),
        depth: 0,
        link: false,
    });
    let mut read_folders = HashSet::new();
    // For each real file: behind a link or not, its path, and its last
    // change. The smallest wins, as for the folders.
    let mut files: HashMap<PathBuf, (bool, PathBuf, Option<SystemTime>)> = HashMap::new();
    while let Some(folder) = queue.pop_first() {
        if !read_folders.insert(folder.real.clone()) {
            continue;
        }
        let entries = match fs::read_dir(&folder.path) {
            Ok(entries) => entries,
            Err(error) if folder.depth == 0 => return Err(Error::UnreadableFolder(error.kind())),
            Err(_) if folder.link => {
                found.unopened_links += 1;
                continue;
            }
            Err(_) => {
                found.warnings.push(unreadable(&folder.path));
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else { continue };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            let link = kind.is_symlink();
            let behind_link = folder.behind_link || link;
            let depth = folder.depth + 1;
            // The type of the target, for a link.
            let target = if link {
                match fs::metadata(&path) {
                    Ok(meta) => Some(meta),
                    // A missing target has no type: only its name tells a file.
                    Err(_) if is_log(&path) => {
                        found.warnings.push(unreadable(&path));
                        continue;
                    }
                    Err(_) => {
                        if depth <= MAX_DEPTH {
                            found.unopened_links += 1;
                        }
                        continue;
                    }
                }
            } else {
                None
            };
            let (is_dir, is_file) = match &target {
                Some(meta) => (meta.is_dir(), meta.is_file()),
                None => (kind.is_dir(), kind.is_file()),
            };
            let real = if link {
                fs::canonicalize(&path)
            } else {
                Ok(folder.real.join(entry.file_name()))
            };
            if is_dir {
                if depth > MAX_DEPTH {
                    continue;
                }
                match real {
                    Ok(real) => {
                        queue.insert(Folder {
                            behind_link,
                            path,
                            real,
                            depth,
                            link,
                        });
                    }
                    Err(_) => found.unopened_links += 1,
                }
            } else if is_file && is_log(&path) {
                let Ok(real) = real else {
                    found.warnings.push(unreadable(&path));
                    continue;
                };
                let meta = match target {
                    Some(meta) => Ok(meta),
                    None => entry.metadata(),
                };
                let modified = meta.and_then(|meta| meta.modified()).ok();
                let candidate = (behind_link, path, modified);
                match files.get_mut(&real) {
                    Some(kept) if (candidate.0, &candidate.1) < (kept.0, &kept.1) => {
                        *kept = candidate
                    }
                    Some(_) => {}
                    None => {
                        files.insert(real, candidate);
                    }
                }
            }
        }
    }
    found.files = files
        .into_values()
        .map(|(_, path, modified)| LogFile { path, modified })
        .collect();
    // Sorted, so the copy of a record that is kept does not depend on the
    // order of the folder entries or of the threads.
    found.files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// The files of the sessions with a file that changed near or in the
/// period. A session can have an old file with the rules that it loaded and
/// a recent file with its events, so one old file is not enough to leave a
/// session out.
fn changed_sessions(root: &Path, files: Vec<LogFile>, since: Timestamp) -> Vec<PathBuf> {
    let limit = since.0.saturating_sub(MARGIN);
    let recent = |file: &LogFile| {
        // A date that cannot be read could be recent.
        file.modified
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|since_epoch| i64::try_from(since_epoch.as_millis()).ok())
            .is_none_or(|millis| millis >= limit)
    };
    let changed: HashSet<PathBuf> = files
        .iter()
        .filter(|file| recent(file))
        .map(|file| session_of(root, &file.path))
        .collect();
    files
        .into_iter()
        .filter(|file| changed.contains(&session_of(root, &file.path)))
        .map(|file| file.path)
        .collect()
}

/// The session of a file: `<session>` for `<project>/<session>.jsonl` and
/// for each file below `<project>/<session>/`, in any project folder.
/// Another file is its own session.
fn session_of(root: &Path, path: &Path) -> PathBuf {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let parts: Vec<_> = relative.components().collect();
    match parts.as_slice() {
        [_, file] => Path::new(file.as_os_str()).with_extension(""),
        [_, session, _, ..] => PathBuf::from(session.as_os_str()),
        _ => relative.to_path_buf(),
    }
}

fn read_in_parallel(
    root: &Path,
    files: &[PathBuf],
    since: Timestamp,
    agent_types: bool,
) -> Vec<FileResult> {
    let threads = thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(files.len())
        .max(1);
    let next = AtomicUsize::new(0);
    let mut results: Vec<Option<FileResult>> = files.iter().map(|_| None).collect();
    thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = files.get(index) else { break };
                        done.push((index, read_file(root, path, since, agent_types)));
                    }
                    done
                })
            })
            .collect();
        for worker in workers {
            match worker.join() {
                Ok(done) => {
                    for (index, result) in done {
                        results[index] = Some(result);
                    }
                }
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    results.into_iter().flatten().collect()
}

#[derive(Default)]
struct FileResult {
    records: Vec<Record>,
    warnings: Vec<Warning>,
    damaged_lines: usize,
    unknown_format: usize,
    unreadable: bool,
}

/// The events of one log line, kept together so a record is counted once.
struct Record {
    uuid: String,
    /// A rule record, with one event for each session it counts for.
    rules: bool,
    events: Vec<Event>,
}

/// What a file tells about its records before any line is read.
struct Source {
    session: Option<String>,
    /// Set for a file under `subagents/`.
    subagent: Option<AgentId>,
}

impl Source {
    fn of(root: &Path, path: &Path) -> Source {
        let relative = path.strip_prefix(root).unwrap_or(path);
        let parts: Vec<_> = relative.components().collect();
        let folders = &parts[..parts.len().saturating_sub(1)];
        let subagents = folders
            .iter()
            .position(|folder| folder.as_os_str() == "subagents");
        let session = match subagents {
            // <project>/<session>/subagents/...
            Some(at) => at.checked_sub(1).and_then(|i| name(folders[i])),
            // <project>/<session>.jsonl
            None => path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(String::from),
        };
        // The path under `subagents/` is unique in a session, and the
        // session is already in each event.
        let subagent = subagents.map(|at| {
            // With `/` on each system.
            let under: Vec<_> = parts[at + 1..]
                .iter()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            AgentId {
                path: under.join("/"),
                kind: None,
            }
        });
        Source { session, subagent }
    }

    fn agent(&self, is_sidechain: bool) -> Agent {
        match &self.subagent {
            Some(id) => Agent::Subagent(id.clone()),
            // Older versions could write subagent records in the main file,
            // with nothing to tell the subagents apart. They count as one.
            None if is_sidechain => Agent::Subagent(AgentId {
                path: String::new(),
                kind: None,
            }),
            None => Agent::Main,
        }
    }
}

/// The name of the agent of a subagent log, from the field `agentType` of
/// `agent-x.meta.json` beside `agent-x.jsonl`. A missing or damaged file,
/// or a file without the field, gives no name and no warning: the rules
/// that need it then skip the edits of this subagent.
fn agent_type(log: &Path) -> Option<String> {
    #[derive(Deserialize)]
    struct Meta {
        #[serde(rename = "agentType")]
        agent_type: Option<Value>,
    }
    let stem = log.file_stem()?.to_str()?;
    let bytes = fs::read(log.with_file_name(format!("{stem}.meta.json"))).ok()?;
    let meta: Meta = serde_json::from_slice(&bytes).ok()?;
    let name = meta.agent_type?.as_str()?.trim().to_string();
    (!name.is_empty()).then_some(name)
}

fn name(component: Component<'_>) -> Option<String> {
    component.as_os_str().to_str().map(String::from)
}

/// Finds lines that could be of a needed type, without parsing them.
struct Filter {
    assistant: Finder<'static>,
    attachment: Finder<'static>,
    instructions: Finder<'static>,
    nested: Finder<'static>,
}

impl Filter {
    fn new() -> Filter {
        Filter {
            assistant: Finder::new(b"\"assistant\""),
            attachment: Finder::new(b"\"attachment\""),
            instructions: Finder::new(b"\"instructions\""),
            nested: Finder::new(b"\"nested_memory\""),
        }
    }

    // A quote inside a JSON string is escaped, so a needed line always holds
    // its type with the quotes around it. A line can match and still be of
    // another type: the parser then decides.
    fn may_need(&self, line: &[u8]) -> bool {
        self.assistant.find(line).is_some()
            || (self.attachment.find(line).is_some()
                && (self.instructions.find(line).is_some() || self.nested.find(line).is_some()))
    }
}

fn read_file(root: &Path, path: &Path, since: Timestamp, agent_types: bool) -> FileResult {
    let mut result = FileResult::default();
    let id = PathId::of(path);
    let warn = |result: &mut FileResult, line, kind| {
        result.warnings.push(Warning {
            path: id,
            line,
            kind,
        })
    };
    let file = match File::open(path) {
        Ok(file) => file,
        Err(_) => {
            result.unreadable = true;
            warn(&mut result, None, WarningKind::Unreadable);
            return result;
        }
    };
    let mut source = Source::of(root, path);
    if agent_types {
        if let Some(id) = &mut source.subagent {
            id.kind = agent_type(path);
        }
    }
    let filter = Filter::new();
    let mut reader = BufReader::with_capacity(256 * 1024, file);
    let mut buffer = Vec::new();
    let mut number = 0;
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) => break,
            Ok(_) => number += 1,
            Err(_) => {
                result.unreadable = true;
                warn(&mut result, Some(number + 1), WarningKind::Unreadable);
                break;
            }
        }
        let finished = buffer.last() == Some(&b'\n');
        let line = buffer.trim_ascii_end();
        if line.is_empty() || !filter.may_need(line) {
            continue;
        }
        match parse_line(line, &source) {
            Ok(parsed) => {
                if parsed.unknown_format {
                    result.unknown_format += 1;
                    warn(&mut result, Some(number), WarningKind::UnknownFormat);
                }
                if let Some(record) = parsed.record {
                    // A rule record stays whatever its age: a session that
                    // began before the period still had the rule loaded.
                    if record.rules || record.events.first().is_some_and(|e| e.time >= since) {
                        result.records.push(record);
                    }
                }
            }
            // A line without its end is the last line of a file that Claude
            // Code is still writing. It is complete on the next run.
            Err(Damaged) if !finished => {}
            Err(Damaged) => {
                result.damaged_lines += 1;
                warn(&mut result, Some(number), WarningKind::DamagedLine);
            }
        }
    }
    result
}

struct Damaged;

#[derive(Default)]
struct Parsed {
    record: Option<Record>,
    unknown_format: bool,
}

impl Parsed {
    fn unknown() -> Parsed {
        Parsed {
            record: None,
            unknown_format: true,
        }
    }
}

#[derive(Deserialize)]
struct Head {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRecord {
    uuid: Option<String>,
    timestamp: Option<String>,
    session_id: Option<String>,
    version: Option<String>,
    #[serde(default)]
    is_sidechain: bool,
    effort: Option<String>,
    // Any value, so that a folder in another form never makes the record
    // unreadable.
    cwd: Option<Value>,
    message: Option<RawMessage>,
    attachment: Option<Value>,
}

#[derive(Deserialize)]
struct RawMessage {
    model: String,
    content: Vec<RawBlock>,
}

// Fields that are not listed, such as the text of a thinking block, are
// skipped without being copied.
#[derive(Deserialize)]
struct RawBlock {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
    id: Option<String>,
    name: Option<String>,
    input: Option<Value>,
}

#[derive(Deserialize)]
struct RawRuleFile {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    content: String,
}

fn parse_line(line: &[u8], source: &Source) -> Result<Parsed, Damaged> {
    // The first pass only checks the JSON and reads the type. Valid JSON with
    // no type is not a record of a needed type.
    let kind = match serde_json::from_slice::<Head>(line) {
        Ok(head) => head.kind,
        Err(error) if error.is_data() => return Ok(Parsed::default()),
        Err(_) => return Err(Damaged),
    };
    if kind != "assistant" && kind != "attachment" {
        return Ok(Parsed::default());
    }
    let Ok(raw) = serde_json::from_slice::<RawRecord>(line) else {
        return Ok(Parsed::unknown());
    };
    let (Some(uuid), Some(time)) = (
        raw.uuid,
        raw.timestamp.as_deref().and_then(Timestamp::parse),
    ) else {
        return Ok(Parsed::unknown());
    };
    let Some(session) = raw.session_id.or_else(|| source.session.clone()) else {
        return Ok(Parsed::unknown());
    };
    let agent = source.agent(raw.is_sidechain);
    let cwd = raw.cwd.as_ref().and_then(Value::as_str).map(String::from);
    let event = |kind| Event {
        session: session.clone(),
        time,
        version: raw.version.clone(),
        agent: agent.clone(),
        cwd: cwd.clone(),
        kind,
    };

    let mut unknown_format = false;
    let mut events = Vec::new();
    if kind == "assistant" {
        let Some(message) = raw.message else {
            return Ok(Parsed::unknown());
        };
        if message.model == "<synthetic>" {
            return Ok(Parsed::default());
        }
        for block in message.content {
            let block = match block.kind.as_str() {
                "thinking" => continue,
                "text" => block.text.map(Block::Text),
                "tool_use" => tool_call(block).map(Block::ToolCall),
                _ => None,
            };
            match block {
                Some(block) => events.push(event(EventKind::Assistant {
                    model: message.model.clone(),
                    effort: raw.effort.clone(),
                    block,
                })),
                None => unknown_format = true,
            }
        }
    } else {
        let Some(attachment) = raw.attachment else {
            return Ok(Parsed::unknown());
        };
        let files = match attachment.get("type").and_then(Value::as_str) {
            Some("instructions") => attachment
                .get("files")
                .and_then(|files| Vec::<RawRuleFile>::deserialize(files).ok()),
            Some("nested_memory") => attachment
                .get("content")
                .and_then(|file| RawRuleFile::deserialize(file).ok())
                .map(|file| vec![file]),
            Some(_) => return Ok(Parsed::default()),
            None => None,
        };
        let Some(files) = files else {
            return Ok(Parsed::unknown());
        };
        let files = files
            .into_iter()
            .filter(|file| file.kind != "AutoMem")
            .map(|file| RuleFile {
                path: file.path,
                kind: match file.kind.as_str() {
                    "User" => RuleKind::User,
                    "Project" => RuleKind::Project,
                    _ => RuleKind::Other(file.kind),
                },
                content: file.content,
            })
            .collect::<Vec<_>>();
        // A resumed or forked session file starts with copies of older
        // records, which keep their old `sessionId`. The rule text was in the
        // context of the session of this file too.
        if let Some(own) = source.session.as_ref().filter(|own| **own != session) {
            events.push(Event {
                session: own.clone(),
                ..event(EventKind::RulesLoaded {
                    files: files.clone(),
                })
            });
        }
        events.push(event(EventKind::RulesLoaded { files }));
    }
    let record = (!events.is_empty()).then_some(Record {
        uuid,
        rules: kind == "attachment",
        events,
    });
    Ok(Parsed {
        record,
        unknown_format,
    })
}

fn tool_call(block: RawBlock) -> Option<ToolCall> {
    #[derive(Deserialize)]
    struct Bash {
        command: String,
    }
    #[derive(Deserialize)]
    struct Edit {
        file_path: String,
        old_string: String,
        new_string: String,
    }
    #[derive(Deserialize)]
    struct Write {
        file_path: String,
        content: String,
    }
    #[derive(Deserialize)]
    struct MultiEdit {
        file_path: String,
        edits: Vec<Replacement>,
    }
    #[derive(Deserialize)]
    struct NotebookEdit {
        notebook_path: String,
        new_source: Option<String>,
        cell_type: Option<String>,
    }

    let name = block.name?;
    let input = block.input?;
    let input = match name.as_str() {
        "Bash" => Bash::deserialize(input)
            .ok()
            .map(|i| ToolInput::Bash { command: i.command })?,
        "Edit" => Edit::deserialize(input).ok().map(|i| ToolInput::Edit {
            file_path: i.file_path,
            old_string: i.old_string,
            new_string: i.new_string,
        })?,
        "Write" => Write::deserialize(input).ok().map(|i| ToolInput::Write {
            file_path: i.file_path,
            content: i.content,
        })?,
        "MultiEdit" => MultiEdit::deserialize(input)
            .ok()
            .map(|i| ToolInput::MultiEdit {
                file_path: i.file_path,
                edits: i.edits,
            })?,
        "NotebookEdit" => {
            NotebookEdit::deserialize(input)
                .ok()
                .map(|i| ToolInput::NotebookEdit {
                    notebook_path: i.notebook_path,
                    new_source: i.new_source,
                    cell_type: i.cell_type,
                })?
        }
        _ => ToolInput::Other,
    };
    Some(ToolCall {
        id: block.id?,
        name,
        input,
    })
}

#[cfg(test)]
mod tests;
