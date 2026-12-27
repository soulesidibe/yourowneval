//! Decides what `yourowneval init` suggests: the rules of the rule files
//! that a script can check, each once, without the ones that the user
//! already confirmed or refused.

use std::collections::HashSet;

use crate::check::check;
use crate::logs::Event;
use crate::rules::{self, Check, Declined, RulesFile};
use crate::suggest::{self, Suggestion, Verdict};

/// A check to suggest, with what it found in the logs of the period.
#[derive(Debug)]
pub struct Proposal {
    pub id: String,
    /// The rule text from a rule file. A common check has none.
    pub text: Option<String>,
    pub suggestion: Suggestion,
    pub checks: usize,
    pub breaks: usize,
    /// For a `root_folder` check, the id of a saved `forbidden_command` rule
    /// for `cd` with the same text or no text, which also counts `cd`.
    pub cd_rule: Option<String>,
}

#[derive(Debug)]
pub struct Plan {
    pub proposals: Vec<Proposal>,
    /// The new rules that a script cannot check.
    pub judgment: Vec<String>,
    /// No rule of the files can be checked, so the common checks are
    /// offered.
    pub nothing_checkable: bool,
    /// The ids of the rules of `rules.toml` and of the proposals.
    pub ids: HashSet<String>,
}

/// A check that many people want and that is not from a rule file.
pub struct Common {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: &'static str,
    pub patterns: &'static [&'static str],
    pub looks_for: &'static str,
}

pub const COMMON: [Common; 3] = [
    Common {
        id: "no-em-dash",
        label: "No em dashes in replies",
        kind: suggest::REPLY_TEXT,
        patterns: &["\u{2014}"],
        looks_for: "Replies that contain an em dash",
    },
    Common {
        id: "no-co-author",
        label: "No co-author line in commits",
        kind: suggest::COMMIT_MESSAGE,
        patterns: &["(?im)^co-authored-by:"],
        looks_for: "Commit messages that contain a Co-authored-by line",
    },
    Common {
        id: "no-no-verify",
        label: "No git commit --no-verify",
        kind: suggest::FORBIDDEN_COMMAND,
        patterns: &["git commit --no-verify", "git commit -n"],
        looks_for: "Bash commands that run git commit --no-verify or git commit -n",
    },
];

/// Reads the rule files, in order, and tells what to suggest. `events` are
/// the events of the period, used to count the breaks of each suggestion,
/// and `home` the home folder of this computer.
pub fn plan(files: &[String], existing: &RulesFile, events: &[Event], home: Option<&str>) -> Plan {
    // A `forbidden_command` rule for `cd` may be a rule about the root
    // written by hand, so its text does not hide a `root_folder` check.
    let mut cd_rules: Vec<(Option<String>, &str)> = Vec::new();
    let mut known = HashSet::new();
    for rule in &existing.rules {
        let key = rule.text.as_deref().map(suggest::key);
        match &rule.check {
            Check::ForbiddenCommand(commands) if commands.iter().any(|c| c.program() == "cd") => {
                cd_rules.push((key, &rule.id));
            }
            _ => known.extend(key),
        }
    }
    let cd_texts: HashSet<String> = cd_rules.iter().filter_map(|(k, _)| k.clone()).collect();
    // A text saved as one that a script cannot check is asked again when
    // this version can check it, as an older version could not.
    let judged: HashSet<String> = existing.judgment.iter().map(|t| suggest::key(t)).collect();
    let mut ids: HashSet<String> = existing.rules.iter().map(|rule| rule.id.clone()).collect();
    // A text that is only information is never asked again.
    known.extend(existing.information.iter().map(|t| suggest::key(t)));
    for declined in &existing.declined {
        match declined {
            Declined::Text(text) => known.insert(suggest::key(text)),
            Declined::Id(id) => ids.insert(id.clone()),
        };
    }

    let mut found: Vec<(Option<String>, Suggestion)> = Vec::new();
    let mut judgment = Vec::new();
    let mut checkable = false;
    let mut seen = HashSet::new();
    for file in files {
        for (text, langs) in suggest::candidates_in(file) {
            let key = suggest::key(&text);
            if !seen.insert(key.clone()) {
                continue;
            }
            let suggestions = match suggest::classify_in(&text, langs) {
                Verdict::NotARule => continue,
                Verdict::Judgment => {
                    if !known.contains(&key) && !cd_texts.contains(&key) && !judged.contains(&key) {
                        judgment.push(text);
                    }
                    continue;
                }
                Verdict::Check(suggestion) => vec![suggestion],
                Verdict::Checks(list) => list,
            };
            checkable = true;
            if !known.contains(&key) {
                let text = suggest::without_checkbox(&text);
                found.extend(
                    suggestions
                        .into_iter()
                        .filter(|s| s.kind == suggest::ROOT_FOLDER || !cd_texts.contains(&key))
                        .map(|s| (Some(text.to_string()), s)),
                );
            }
        }
    }
    if !checkable {
        for common in &COMMON {
            if !ids.contains(common.id) {
                found.push((
                    None,
                    Suggestion {
                        kind: common.kind,
                        patterns: common.patterns.iter().map(|p| p.to_string()).collect(),
                        label: common.label.to_string(),
                        looks_for: common.looks_for.to_string(),
                        scope: None,
                    },
                ));
            }
        }
    }

    let mut proposals = Vec::new();
    let mut parsed = Vec::new();
    for (text, suggestion) in found {
        // A label is printed and shared, so it never holds a character that
        // drives the terminal. The text stays exact, to find the rule loaded.
        let suggestion = Suggestion {
            label: crate::text::clean(&suggestion.label),
            ..suggestion
        };
        let id = match &text {
            Some(_) => unique_id(&slug(&suggestion.label), &ids),
            None => COMMON
                .iter()
                .find(|common| common.label == suggestion.label)
                .map_or_else(|| slug(&suggestion.label), |common| common.id.to_string()),
        };
        let toml = rules::rule_toml(
            &id,
            &suggestion.label,
            text.as_deref(),
            suggestion.kind,
            &suggestion.patterns,
            suggestion.scope.as_ref(),
        );
        // A pattern that the rule file cannot hold, like a wrong glob, makes
        // the rule one that needs human judgment.
        match rules::parse(&toml).map(|file| file.rules.into_iter().next()) {
            Ok(Some(rule)) => {
                let cd_rule = (suggestion.kind == suggest::ROOT_FOLDER)
                    .then(|| {
                        let key = text.as_deref().map(suggest::key);
                        cd_rules
                            .iter()
                            .find(|(saved, _)| saved.is_none() || *saved == key)
                            .map(|(_, id)| id.to_string())
                    })
                    .flatten();
                ids.insert(id.clone());
                parsed.push(rule);
                proposals.push(Proposal {
                    id,
                    text,
                    suggestion,
                    checks: 0,
                    breaks: 0,
                    cd_rule,
                });
            }
            _ => judgment.extend(text),
        }
    }
    for (proposal, result) in proposals.iter_mut().zip(check(&parsed, events, home)) {
        for counts in result.groups.values() {
            proposal.checks += counts.checks;
            proposal.breaks += counts.breaks;
        }
    }
    Plan {
        proposals,
        judgment,
        nothing_checkable: !checkable,
        ids,
    }
}

/// A new id made of the first words of a label, not in `ids`.
pub fn new_id(label: &str, ids: &HashSet<String>) -> String {
    unique_id(&slug(label), ids)
}

/// An id made of the first words of a label.
fn slug(label: &str) -> String {
    const MAX: usize = 40;
    let mut id = String::new();
    for word in label
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if !id.is_empty() && id.len() + 1 + word.len() > MAX {
            break;
        }
        if !id.is_empty() {
            id.push('-');
        }
        id.push_str(word);
    }
    if id.is_empty() {
        id.push_str("rule");
    }
    id.truncate(MAX);
    id
}

fn unique_id(base: &str, ids: &HashSet<String>) -> String {
    if !ids.contains(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !ids.contains(id))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
