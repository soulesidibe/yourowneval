//! Suggests `agent_files` rules: some files are written by a named agent,
//! like "Go files are written by the `go-expert` agent."
//!
//! The whole text must be in a known form. Every file must be clear: a
//! language that the tool knows, a file name or a folder. A text with any
//! other part, like a condition, gives nothing, so it stays a rule that is
//! not checked.

use std::sync::LazyLock;

use regex::Regex;

use super::{AGENT_FILES, MAX_LABEL, Suggestion, code};
use crate::rules::CodeScope;

/// An agent name, in a code span or bare, followed by "agent".
const AGENT: &str = r"(?P<agent>`[^`\s]+`|[a-z0-9][a-z0-9_.:-]*)\s+(?:sub-?)?agent";

fn agent_form(pattern: &str) -> Regex {
    let pattern = pattern
        .replace("{AGENT}", AGENT)
        .replace("{THE}", r"(?:the\s+)?");
    Regex::new(&format!("(?i)^{pattern}$")).expect("valid pattern")
}

/// Each form has the files in group `files`, the agent in group `agent`,
/// and what follows in group `tail`.
static FORMS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        // Go files are written by the go-expert agent.
        r"(?P<files>.+?)\s+(?:is|are|(?:must|should)(?:\s+only|\s+always)?\s+be)\s+(?:(?:always|only)\s+)?(?:written|edited|changed|modified)\s+(?:only\s+)?by\s+{THE}{AGENT}(?P<tail>.*)",
        // Go files go to the go-expert agent.
        r"(?P<files>.+?)\s+(?:go|goes)\s+to\s+{THE}{AGENT}(?P<tail>.*)",
        // The go-expert agent must write every Go file.
        r"{THE}{AGENT}\s+(?:(?:must|should|always)\s+)*(?:writes?|edits?)\s+(?P<files>.+)(?P<tail>)",
        // Delegate all TypeScript files to the web-dev agent.
        r"(?:always\s+)?delegate\s+(?P<files>.+?)\s+to\s+{THE}{AGENT}(?P<tail>)",
        // Only the db-admin agent edits files in migrations/.
        r"only\s+{THE}{AGENT}\s+(?:(?:may|can|should)\s+)?(?:writes?|edits?|changes?|modify|modifies)\s+(?P<files>.+)(?P<tail>)",
        // Use the go-expert agent to write all Go files.
        r"(?:always\s+)?use\s+{THE}{AGENT}\s+to\s+(?:write|edit|change)\s+(?P<files>.+)(?P<tail>)",
        // Do not edit files in migrations/ yourself, use the db-admin agent.
        r"(?:do\s+not|don't|never)\s+(?:edit|write|change|modify|touch)\s+(?P<files>.+?)(?:\s+(?:yourself|directly|by\s+hand|manually))?\s*[,;]\s*(?:use|delegate\s+(?:it|them|this|these|the\s+work)\s+to|hand\s+(?:it|them)\s+(?:over\s+)?to)\s+{THE}{AGENT}(?:\s+instead)?(?P<tail>)",
    ]
    .into_iter()
    .map(agent_form)
    .collect()
});

/// The only text allowed after the agent: another agent for a part of the
/// files, as in "(tests by `test-expert`)".
static TAIL: LazyLock<Regex> = LazyLock::new(|| {
    agent_form(
        r"\s*\((?P<part>[^()]*?)\s+by\s+{THE}(?P<other>`[^`\s]+`|[a-z0-9][a-z0-9_.:-]*)(?:\s+(?:sub-?)?agent)?\s*\)",
    )
});

const THEM: &str =
    r"(?:it|them|this(?:\s+file)?|these(?:\s+files)?|those(?:\s+files)?|the\s+work|this\s+work)";

/// A sentence after the rule that only says it again, as in "Delegate it."
/// or "Use the Task tool."
static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^(?:(?:always\s+)?(?:delegate|hand)\s+{THEM}(?:\s+over)?(?:\s+to\s+(?:it|them|this\s+agent|the\s+agent))?|(?:always\s+)?(?:delegate(?:\s+{THEM})?\s+(?:via|with|through|using)|use)\s+the\s+(?:agent|task)\s+tool)$"
    ))
    .expect("valid pattern")
});

/// "Do not edit them directly" after the rule. The files can be named again
/// with a word of the rule, which replaces `{NAMES}`.
const DO_NOT_EDIT: &str = r"(?i)^(?:do\s+not|don't|never)\s+(?:edit|write|change|modify|touch)\s+(?:{THEM}|(?:(?:the|any|these|those)\s+)?(?:{NAMES})\s+(?:files?|code))(?:\s+(?:yourself|directly|by\s+hand|manually))?$";

/// A word just before "files" or "code", like "backend" in "All backend
/// code".
static NAME_OF_FILES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b([\w#+]+)\s+(?:files?|code)\b").expect("valid pattern"));

static SENTENCE_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[.!]\s+(?:[A-Z`*(])").expect("valid pattern"));

static ITEM_SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*[,;]\s*|\s+(?:and|or|&)\s+").expect("valid pattern"));

static CLAUSE_SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*[,;]\s*").expect("valid pattern"));

static BRACKETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<head>[^()]*?)\s*\((?P<list>[^()]*)\)$").expect("valid pattern")
});

const PATH: &str = r"(?P<path>[\w.-]+(?:/[\w.-]+)*/?)";

/// "Files in server/", "anything in server/" or "the server folder".
static FOLDER: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        format!(r"(?i)^(?:(?:(?:all|any|the)\s+)?(?:files?|code)\s+(?:in|under|inside)|(?:anything|everything)\s+(?:in|under|inside))\s+(?:the\s+)?{PATH}(?:\s+(?:folder|directory|dir))?$"),
        format!(r"(?i)^(?:the\s+)?{PATH}\s+(?:folder|directory|dir)$"),
    ]
    .iter()
    .map(|pattern| Regex::new(pattern).expect("valid pattern"))
    .collect()
});

static EXTENSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:every|all|any|each|the)\s+)?\*?\.(?P<ext>[a-z0-9]+)\s+files?$")
        .expect("valid pattern")
});

static DETERMINER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:every|all|any|each|the|our)\s+)+").expect("valid pattern")
});

static CODE_NOUN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s+(?:files?|code|source\s+files?|sources?)$").expect("valid pattern")
});

static FILE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\w./-]*\.[A-Za-z][A-Za-z0-9]*$").expect("valid pattern"));

static CODE_SPAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\w./-]+$").expect("valid pattern"));

/// One clear part of the files of a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    /// A language that the tool knows, or a kind of data file like "yaml",
    /// as written, with its globs.
    Lang(String, &'static [&'static str]),
    /// Files with this extension, like `tsx`.
    Extension(String),
    /// A file name or a path.
    File(String),
    /// A folder, without the `/` at the end.
    Folder(String),
}

impl Item {
    fn globs(&self) -> Vec<String> {
        match self {
            Item::Lang(_, globs) => globs.iter().map(|g| g.to_string()).collect(),
            Item::Extension(ext) => vec![format!("*.{ext}")],
            Item::File(name) => vec![name.clone()],
            Item::Folder(path) => vec![format!("{path}/**")],
        }
    }

    fn label(&self) -> String {
        match self {
            Item::Lang(name, _) => format!("{name} files"),
            Item::Extension(ext) => format!("*.{ext} files"),
            Item::File(name) => name.clone(),
            Item::Folder(path) => format!("{path}/"),
        }
    }

    fn words(&self) -> String {
        match self {
            Item::Folder(path) => format!("files in {path}/"),
            _ => self.label(),
        }
    }
}

/// The `agent_files` check of a rule text, when the whole text is in a
/// known form.
pub(super) fn suggestion(raw: &str) -> Option<Suggestion> {
    let text = raw
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{201C}', '\u{201D}'], "\"")
        .replace("**", "")
        .replace("__", "");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut sentences = Vec::new();
    let mut start = 0;
    for found in SENTENCE_END.find_iter(&text) {
        sentences.push(&text[start..found.start()]);
        start = found.start() + 1;
    }
    sentences.push(&text[start..]);
    let sentences: Vec<&str> = sentences
        .iter()
        .map(|s| s.trim().trim_end_matches(['.', '!']).trim())
        .collect();
    let (first, rest) = sentences.split_first()?;

    let caps = FORMS.iter().find_map(|form| form.captures(first))?;
    let mut agents = vec![agent_name(caps.name("agent")?.as_str())?];
    let tail = caps.name("tail").map_or("", |m| m.as_str());
    if !tail.is_empty() {
        let tail = TAIL.captures(tail)?;
        let part = tail.name("part")?.as_str();
        // The part is a subset of the files, like "tests". It must say
        // nothing else, such as a condition.
        if part.split_whitespace().count() > 3 {
            return None;
        }
        let other = agent_name(tail.name("other")?.as_str())?;
        if !agents.contains(&other) {
            agents.push(other);
        }
    }
    let items = files(caps.name("files")?.as_str())?;
    if !says_again(rest, first, &items) {
        return None;
    }

    let mut globs: Vec<String> = Vec::new();
    for glob in items.iter().flat_map(Item::globs) {
        if !globs.contains(&glob) {
            globs.push(glob);
        }
    }
    let who = match agents.as_slice() {
        [one] => one.clone(),
        many => format!("{} agents", many.len()),
    };
    let labels: Vec<String> = items.iter().map(Item::label).collect();
    let mut label = format!("{} only by {who}", and_list(&labels));
    if label.chars().count() > MAX_LABEL && labels.len() > 1 {
        label = format!("{} and more only by {who}", labels[0]);
    }
    if label.chars().count() > MAX_LABEL {
        label = format!("Files only by {who}");
    }
    if label.chars().count() > MAX_LABEL {
        label = "Files only by named agents".to_string();
    }
    let words: Vec<String> = items.iter().map(Item::words).collect();
    let looks_for = format!(
        "Edits of {} by an agent other than {}",
        and_list(&words),
        or_list(&agents)
    );
    Some(Suggestion {
        kind: AGENT_FILES,
        patterns: agents,
        label,
        looks_for,
        scope: Some(CodeScope {
            files: globs,
            except_files: Vec::new(),
            everywhere: false,
            changes: false,
        }),
    })
}

/// Whether each sentence after the rule only says it again, in each of its
/// parts. It can name the files with a language of the rule, or with a
/// word that the rule has before "files" or "code", like "backend files"
/// after "All backend code".
fn says_again(sentences: &[&str], rule: &str, items: &[Item]) -> bool {
    if sentences.is_empty() {
        return true;
    }
    const NOT_NAMES: &[&str] = &[
        "the", "all", "any", "every", "each", "these", "those", "other", "edit", "edits", "write",
        "writes",
    ];
    let mut names: Vec<String> = NAME_OF_FILES
        .captures_iter(rule)
        .filter_map(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
        .filter(|word| !NOT_NAMES.contains(&word.to_lowercase().as_str()))
        .collect();
    names.extend(items.iter().filter_map(|item| match item {
        Item::Lang(name, _) => Some(name.clone()),
        _ => None,
    }));
    let names: Vec<String> = names.iter().map(|name| regex::escape(name)).collect();
    let names = if names.is_empty() {
        // Matches nothing, so only "them" and the like are left.
        r"[^\s\S]".to_string()
    } else {
        names.join("|")
    };
    let Ok(do_not_edit) = Regex::new(
        &DO_NOT_EDIT
            .replace("{THEM}", THEM)
            .replace("{NAMES}", &names),
    ) else {
        return false;
    };
    sentences.iter().all(|sentence| {
        CLAUSE_SEPARATOR.split(sentence).all(|part| {
            let part = part.trim();
            AGAIN.is_match(part) || do_not_edit.is_match(part)
        })
    })
}

/// Whether the text names an agent, like "the `reviewer` agent". Such a
/// text tells Claude what to do with the agent, so it is a rule, even when
/// a script cannot check it.
pub(super) fn names_an_agent(raw: &str) -> bool {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"(?i)\b(?:the|an?)\s+{AGENT}\b")).expect("valid pattern")
    });
    NAMED.captures_iter(raw).any(|caps| {
        caps.name("agent")
            .and_then(|m| agent_name(m.as_str()))
            .is_some()
    })
}

/// A name of an agent. A bare word must have a sign that a common word
/// does not have, so "the main agent" names no agent.
fn agent_name(word: &str) -> Option<String> {
    let (name, quoted) = match word.strip_prefix('`').and_then(|w| w.strip_suffix('`')) {
        Some(name) => (name, true),
        None => (word, false),
    };
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        && !name.ends_with(['.', ':'])
        && (quoted
            || (name.contains(['-', '_', ':']) && !name.chars().any(|c| c.is_ascii_uppercase())));
    valid.then(|| name.to_string())
}

/// The clear parts of the files. Every part must be clear, except in a
/// list between brackets, where a word that is not clear is left out when
/// another word is clear. The words before such a list can be a name for
/// it, like "All backend code".
fn files(phrase: &str) -> Option<Vec<Item>> {
    let (head, list) = match BRACKETS.captures(phrase) {
        Some(caps) => (
            caps.name("head")?.as_str(),
            Some(caps.name("list")?.as_str()),
        ),
        None => (phrase, None),
    };
    let head = with_data_files(
        split(head)
            .into_iter()
            .map(|part| (part, item(part)))
            .collect(),
    );
    let all_clear = !head.is_empty() && head.iter().all(Option::is_some);
    let mut items: Vec<Item> = if all_clear {
        head.into_iter().flatten().collect()
    } else if list.is_some() && head.iter().all(Option::is_none) {
        Vec::new()
    } else {
        return None;
    };
    if let Some(list) = list {
        let clear: Vec<Item> = with_data_files(
            split(list)
                .into_iter()
                .map(|part| (part, item(part)))
                .collect(),
        )
        .into_iter()
        .flatten()
        .collect();
        if clear.is_empty() {
            return None;
        }
        items.extend(clear);
    }
    items.dedup();
    Some(items)
}

/// Each part of a list, with a bare word like "proto" or "yaml" made clear
/// when another part of the list is clear. Alone, such a word can mean
/// something else.
fn with_data_files(parts: Vec<(&str, Option<Item>)>) -> Vec<Option<Item>> {
    let any_clear = parts.iter().any(|(_, item)| item.is_some());
    parts
        .into_iter()
        .map(|(part, item)| item.or_else(|| any_clear.then(|| data_file(part)).flatten()))
        .collect()
}

/// Known extensions of configuration and data files, with their globs.
const DATA_FILES: &[(&str, &[&str])] = &[
    ("proto", &["*.proto"]),
    ("sql", &["*.sql"]),
    ("tf", &["*.tf"]),
    ("graphql", &["*.graphql"]),
    ("plist", &["*.plist"]),
    ("xcconfig", &["*.xcconfig"]),
    ("yaml", &["*.yaml", "*.yml"]),
    ("yml", &["*.yaml", "*.yml"]),
    ("json", &["*.json"]),
    ("toml", &["*.toml"]),
];

fn data_file(part: &str) -> Option<Item> {
    let word = part.replace('`', "");
    let word = word.trim();
    DATA_FILES
        .iter()
        .find(|(ext, _)| ext.eq_ignore_ascii_case(word))
        .map(|(_, globs)| Item::Lang(word.to_string(), globs))
}

fn split(list: &str) -> Vec<&str> {
    ITEM_SEPARATOR
        .split(list.trim())
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

fn item(part: &str) -> Option<Item> {
    let quoted = part.contains('`');
    let part = part.replace('`', "");
    let part = part.trim();
    if let Some(caps) = FOLDER.iter().find_map(|folder| folder.captures(part)) {
        let path = caps.name("path")?.as_str().trim_end_matches('/');
        return (!path.is_empty()).then(|| Item::Folder(path.to_string()));
    }
    if part.ends_with('/') && CODE_SPAN.is_match(part) {
        let path = part.trim_end_matches('/');
        return (!path.is_empty()).then(|| Item::Folder(path.to_string()));
    }
    if let Some(caps) = EXTENSION.captures(part) {
        return Some(Item::Extension(caps.name("ext")?.as_str().to_lowercase()));
    }
    // A glob in a code span, like `*.sql`.
    if let Some(ext) = part
        .strip_prefix("*.")
        .filter(|ext| quoted && !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric()))
    {
        return Some(Item::Extension(ext.to_lowercase()));
    }
    let name = DETERMINER.replace(part, "");
    let name = CODE_NOUN.replace(&name, "");
    if let Some(globs) = code::lang_globs(&name) {
        return Some(Item::Lang(name.into_owned(), globs));
    }
    let name = part.strip_prefix("the ").unwrap_or(part);
    if FILE_NAME.is_match(name) || (quoted && CODE_SPAN.is_match(name)) {
        return Some(Item::File(name.to_string()));
    }
    None
}

fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn or_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests;
