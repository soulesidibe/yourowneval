//! Weekly totals of each rule, kept in `totals.json` in the folder of the
//! tool, so that a week keeps its counts when Claude Code deletes its logs.
//!
//! The file holds counts, rule ids, model names, weeks, Claude Code versions
//! and effort levels. Never a text, a path, a project or a session, and no
//! hash of them.
//!
//! Each run reads the logs that are still there, so a week can be seen
//! again with fewer logs. For each entry the count with more checks is
//! kept, never the sum, so a second run adds nothing.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::check::RuleResult;
use crate::files::{self, Lock};
use crate::rules::{self, RulesFile};

pub const FILE: &str = "totals.json";

/// The private copy of the options of each rule, to see when the user
/// changes a rule by hand in `rules.toml`. It never leaves the folder of
/// the tool.
pub const OPTIONS_FILE: &str = "rule-options.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    /// The version of the format. A file from before it had none.
    #[serde(default = "schema")]
    pub schema: u32,
    /// By rule id.
    pub rules: BTreeMap<String, RuleTotals>,
    /// The fields of a newer version of the tool, kept as they are.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// The version of the format of `totals.json`. It changes when a field
/// changes its meaning or goes away.
pub const SCHEMA: u32 = 1;

fn schema() -> u32 {
    SCHEMA
}

impl Default for Totals {
    fn default() -> Totals {
        Totals {
            schema: SCHEMA,
            rules: BTreeMap::new(),
            other: Map::new(),
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleTotals {
    /// The version of the rule in `rules.toml` when these weeks were counted.
    pub version: String,
    /// Sorted by week, model and agent.
    pub weeks: Vec<Week>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// The counts of one rule, for one model, ISO week and agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Week {
    /// Like `2026-W52`, in UTC.
    pub week: String,
    pub model: String,
    pub agent: AgentKind,
    pub checks: usize,
    pub breaks: usize,
    pub sessions: usize,
    pub sessions_with_break: usize,
    pub claude_code_versions: Vec<String>,
    pub effort_levels: Vec<String>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Main,
    Subagent,
}

impl Week {
    fn key(&self) -> (&str, &str, AgentKind) {
        (&self.week, &self.model, self.agent)
    }
}

/// The weeks of one result, with at least one check each.
pub fn weeks(result: &RuleResult) -> Vec<Week> {
    result
        .groups
        .iter()
        .filter(|(_, counts)| counts.checks > 0)
        .map(|(key, counts)| Week {
            week: key.week.to_string(),
            model: key.model.clone(),
            agent: if key.subagent {
                AgentKind::Subagent
            } else {
                AgentKind::Main
            },
            checks: counts.checks,
            breaks: counts.breaks,
            sessions: counts.sessions_checked,
            sessions_with_break: counts.sessions_broken,
            claude_code_versions: counts.versions.iter().cloned().collect(),
            effort_levels: counts.efforts.iter().cloned().collect(),
            other: Map::new(),
        })
        .collect()
}

/// Adds the weeks of one run. For each week that is already there, the
/// count with more checks is kept, with its own breaks.
pub fn merge(totals: &mut RuleTotals, weeks: Vec<Week>) {
    for week in weeks {
        match totals.weeks.iter_mut().find(|old| old.key() == week.key()) {
            Some(old) if week.checks > old.checks => *old = week,
            Some(_) => {}
            None => totals.weeks.push(week),
        }
    }
    totals.weeks.sort_by(|a, b| a.key().cmp(&b.key()));
}

/// What [`save`] gives back.
#[derive(Debug)]
pub struct Saved {
    /// The totals of the rules of `rules.toml`, after this run.
    pub totals: Totals,
    /// The new name of `totals.json` when it could not be read.
    pub damaged: Option<String>,
    /// `totals.json` was written by a newer version of the tool, so it was
    /// not changed.
    pub newer: bool,
}

#[derive(Debug)]
pub enum Error {
    Busy,
    Rules(rules::Error),
    Io(io::ErrorKind),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Busy => write!(
                f,
                "Cannot save the weekly totals. Another yourowneval is still running."
            ),
            Error::Rules(error) => write!(f, "{error}"),
            // The kind of an IO error never holds a path.
            Error::Io(kind) => write!(f, "Cannot save the weekly totals: {kind}."),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        if error.kind() == io::ErrorKind::WouldBlock {
            Error::Busy
        } else {
            Error::Io(error.kind())
        }
    }
}

/// Adds the weeks of `results` to `totals.json` in `folder`. The rules are
/// read again from `rules.toml` while the files are locked, and a rule whose
/// check changed starts again with no week.
pub fn save(folder: &Path, results: &[RuleResult]) -> Result<Saved, Error> {
    // The folder exists, as rules.toml was read, but an old one can be open
    // to all.
    files::create_folder(folder)?;
    let _lock = Lock::new(folder)?;
    let file = rules::read(folder).map_err(Error::Rules)?;
    let versions = versions(folder, &file)?;
    let (old, damaged, newer) = match load(folder)? {
        Loaded::Read(totals) => (totals, None, false),
        Loaded::Damaged(name) => (Totals::default(), Some(name), false),
        // The report still shows the weeks of the logs that are there.
        Loaded::Newer => (Totals::default(), None, true),
    };
    let mut totals = old.clone();
    for (id, version) in &versions {
        let rule = totals.rules.entry(id.clone()).or_default();
        if rule.version != *version {
            *rule = RuleTotals {
                version: version.clone(),
                ..RuleTotals::default()
            };
        }
    }
    for result in results {
        let same = file.rules.iter().any(|rule| {
            rule.id == result.rule.id && rule.check.options() == result.rule.check.options()
        });
        // Changed by the user during this run: these counts are of the old
        // check.
        if !same {
            continue;
        }
        if let Some(rule) = totals.rules.get_mut(&result.rule.id) {
            merge(rule, weeks(result));
        }
    }
    if !newer && (totals != old || damaged.is_some()) {
        let json =
            serde_json::to_vec_pretty(&totals).map_err(|_| Error::Io(io::ErrorKind::Other))?;
        files::write(&folder.join(FILE), &json)?;
    }
    // The totals of a rule that is no longer in rules.toml stay in the file,
    // but are not shown.
    totals.rules.retain(|id, _| versions.contains_key(id));
    Ok(Saved {
        totals,
        damaged,
        newer,
    })
}

enum Loaded {
    Read(Totals),
    /// The new name of the file that could not be read.
    Damaged(String),
    /// Written by a newer version of the tool, so it is left as it is.
    Newer,
}

/// Reads `totals.json`. A file that cannot be read is kept with another
/// name, and the totals start again.
fn load(folder: &Path) -> Result<Loaded, Error> {
    let path = folder.join(FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Loaded::Read(Totals::default()));
        }
        Err(error) => return Err(error.into()),
    };
    // Only the schema of a newer file is known: the rest can have any form.
    let schema = serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|value| value.get("schema").and_then(Value::as_u64));
    if schema.is_some_and(|schema| schema > u64::from(SCHEMA)) {
        return Ok(Loaded::Newer);
    }
    let totals = serde_json::from_slice::<Totals>(&bytes).ok();
    if let Some(totals) = totals.filter(|totals| totals.schema == SCHEMA) {
        return Ok(Loaded::Read(totals));
    }
    let mut n = 1;
    let name = loop {
        let name = match n {
            1 => "totals.damaged.json".to_string(),
            n => format!("totals.damaged-{n}.json"),
        };
        if !folder.join(&name).exists() {
            break name;
        }
        n += 1;
    };
    fs::rename(&path, folder.join(&name))?;
    Ok(Loaded::Damaged(name))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Options {
    version: String,
    options: Vec<String>,
}

/// The version of each rule of `file`, by id. A rule with no version, or
/// whose options changed since its version was given, gets a new random
/// version in `rules.toml`.
fn versions(folder: &Path, file: &RulesFile) -> io::Result<BTreeMap<String, String>> {
    let copy_path = folder.join(OPTIONS_FILE);
    // A copy that cannot be read only means that a change by hand before
    // this run cannot be seen.
    let mut copy: BTreeMap<String, Options> = fs::read(&copy_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let before = copy.clone();
    let mut new = Vec::new();
    let mut versions = BTreeMap::new();
    for rule in &file.rules {
        let options = rule.check.options();
        let kept = match (&rule.version, copy.get(&rule.id)) {
            (Some(version), Some(old)) if old.version == *version && old.options != options => None,
            (version, _) => version.clone(),
        };
        let version = kept.unwrap_or_else(|| {
            let version = random_version();
            new.push((rule.id.clone(), version.clone()));
            version
        });
        copy.insert(
            rule.id.clone(),
            Options {
                version: version.clone(),
                options,
            },
        );
        versions.insert(rule.id.clone(), version);
    }
    // rules.toml first: after a crash between the two writes, the copy has
    // an old version, which is then taken as a version given by hand.
    rules::set_versions(folder, &new)?;
    if copy != before {
        let json = serde_json::to_vec_pretty(&copy).map_err(io::Error::other)?;
        files::write(&copy_path, &json)?;
    }
    Ok(versions)
}

/// 16 random hex digits. The keys of `RandomState` come from the random
/// source of the system.
fn random_version() -> String {
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
    );
    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests;
