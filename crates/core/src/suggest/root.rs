//! Suggests `root_folder` rules: commands run from the root of the project,
//! like "Run commands from the repo root." or "Never `cd` into
//! `packages/`."
//!
//! The whole text must be made of known parts, each a sentence or a part
//! between commas, after "and" or in parentheses. A text with any other
//! part, like a condition, an exception or another folder, gives nothing,
//! so it stays a rule that is not checked.

use std::sync::LazyLock;

use regex::Regex;

use super::{ROOT_FOLDER, Suggestion};

/// The root of the project, like "the repo root", "the root of the
/// repository", "the repository's root" or "the top-level directory".
const ROOT: &str = r"(?:the\s+)?(?:(?:(?:repository|repo|project|workspace|monorepo|git)(?:'s|’s)?\s+)?root(?:\s+(?:folder|directory|dir))?|top[-\s]level\s+(?:folder|directory|dir))(?:\s+of\s+the\s+(?:repository|repo|project|workspace|monorepo))?";

/// Folders below the root, named in general.
const BELOW: &str = r"(?:(?:a|any|the|other|individual|each)\s+)?(?:sub-?folders?|sub-?directory|sub-?directories|subdirs?|packages?(?:\s+(?:folders?|director(?:y|ies)|dirs?))?|folders|directories)";

const CD: &str = r"(?:`cd`|cd|change\s+(?:the\s+)?(?:(?:working|current)\s+)?director(?:y|ies))";

/// A `cd` as a noun, after "instead of".
const CDING: &str = r"(?:`cd`-?ing|cd-?ing|`cd`'ing|cd'ing|changing\s+(?:the\s+)?(?:(?:working|current)\s+)?director(?:y|ies)|using\s+(?:`cd`|cd))";

const NOT: &str = r"(?:never|do\s+not|don't|avoid)";

/// Commands in general, like "all shell commands" or "everything".
const COMMANDS: &str = r"(?:(?:all|every|any|your|the)\s+)?(?:(?:shell|bash|terminal|cli)\s+)?(?:commands?|everything)";

/// A folder in a code span, or a bare folder that ends with `/`, with or
/// without `*` or `**` at the end.
const FOLDER: &str = r"(?:`[\w.-]+(?:/[\w.-]+)*(?:/\*{1,2}|/)?`|[\w.-]+(?:/[\w.-]+)*/(?:\*{1,2})?)";

/// What can end a part that runs everything from the root, like ", not
/// from subfolders" or "instead of `cd`-ing into packages".
const FROM_ROOT_END: &str = r"(?:\s*,?\s+(?:not|never)\s+(?:from\s+|in\s+)?{BELOW}|\s+(?:instead\s+of|rather\s+than)\s+{CDING}(?:\s+(?:in|into|to)\s+{BELOW})?)?";

fn whole(pattern: &str) -> Regex {
    let pattern = pattern
        .replace("{ROOT}", ROOT)
        .replace("{BELOW}", BELOW)
        .replace("{CDING}", CDING)
        .replace("{CD}", CD)
        .replace("{NOT}", NOT)
        .replace("{COMMANDS}", COMMANDS)
        .replace("{FOLDER}", FOLDER);
    Regex::new(&format!("(?i)^(?:{pattern})")).expect("valid pattern")
}

/// What a part of the text says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Run everything from the root.
    FromRoot,
    /// Never change the folder.
    NoCd,
    /// Never `cd` into these folders, in group `folders`, or into any
    /// folder.
    NotInto,
    /// Use another way, like "use `pnpm --filter`".
    Instead,
}

static PARTS: LazyLock<Vec<(Part, Regex)>> = LazyLock::new(|| {
    let from_root = |pattern: &str| whole(&format!("{pattern}{FROM_ROOT_END}"));
    vec![
        (
            Part::FromRoot,
            from_root(
                r"(?:you\s+(?:must|should)\s+)?(?:always\s+)?(?:run|execute)\s+{COMMANDS}\s+(?:only\s+)?from\s+{ROOT}",
            ),
        ),
        (
            Part::FromRoot,
            from_root(
                r"{COMMANDS}\s+(?:must|should)\s+(?:always\s+)?(?:be\s+)?(?:run|executed)\s+(?:only\s+)?from\s+{ROOT}",
            ),
        ),
        (
            Part::FromRoot,
            from_root(r"(?:always\s+)?(?:stay|remain)\s+(?:in|at)\s+{ROOT}"),
        ),
        (
            Part::FromRoot,
            from_root(
                r"(?:always\s+)?keep\s+(?:the\s+|your\s+)?(?:(?:current\s+)?working\s+directory|cwd|shell)\s+(?:in|at)\s+{ROOT}",
            ),
        ),
        (
            Part::FromRoot,
            from_root(r"(?:always\s+)?work\s+from\s+{ROOT}"),
        ),
        (
            Part::NotInto,
            whole(
                r"{NOT}\s+(?:{CD}\s+(?:in|into|to)|(?:run|execute)\s+{COMMANDS}\s+(?:from|in|inside))\s+(?:(?P<folders>{FOLDER}(?:(?:\s*,\s*|\s*,?\s+(?:or|and)\s+){FOLDER})*)|{BELOW})",
            ),
        ),
        (Part::NoCd, whole(r"{NOT}\s+(?:use\s+)?{CD}")),
        (
            Part::Instead,
            whole(r"(?:use|prefer)\s+`[^`]+`(?:(?:\s*,\s*|\s*,?\s+or\s+)`[^`]+`)*(?:\s+instead)?"),
        ),
    ]
});

/// What can come between two parts: ", ", ". ", " and " or " (", after the
/// end of a part in parentheses.
static SEPARATOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\)?(?:\s*[,;]\s*|[.!]\s+|\s*\(\s*|\s*,?\s+and\s+)").expect("valid pattern")
});

/// A word that only marks a rule, like "IMPORTANT:" or "Note:".
static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:important|note|rule)\s*:\s*").expect("valid pattern"));

static FOLDER_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(FOLDER).expect("valid pattern"));

/// The suggestion for a text in a known form, or `None`.
pub fn suggestion(raw: &str) -> Option<Suggestion> {
    let text = raw.trim().replace("**", "").replace("__", "");
    let text = text.trim();
    let text = MARKER
        .find(text)
        .map_or(text, |marker| &text[marker.end()..]);
    let mut text = text.trim_end_matches(['.', '!']).trim_end();
    let mut parts = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    loop {
        let (part, found) = PARTS
            .iter()
            .find_map(|(part, regex)| Some((*part, regex.captures(text)?)))?;
        if let Some(list) = found.name("folders") {
            for name in FOLDER_NAME.find_iter(list.as_str()) {
                let name = name.as_str().trim_matches('`').trim_end_matches(['*', '/']);
                // A folder from the root only: `..` is out of the project.
                if name.split('/').any(|part| part == "." || part == "..") {
                    return None;
                }
                folders.push(name.to_string());
            }
        }
        parts.push(part);
        text = &text[found.get(0)?.end()..];
        // A text can end with the end of a part in parentheses.
        if text.is_empty() || text == ")" {
            break;
        }
        text = &text[SEPARATOR.find(text)?.end()..];
    }
    // "Never change directory" alone does not say where commands run, and
    // "use X" only follows a rule.
    if !parts
        .iter()
        .any(|p| matches!(p, Part::FromRoot | Part::NotInto))
        || parts.first() == Some(&Part::Instead)
    {
        return None;
    }
    // A rule that runs everything from the root covers every folder.
    if parts
        .iter()
        .any(|p| matches!(p, Part::FromRoot | Part::NoCd))
    {
        folders.clear();
    }
    folders.dedup();
    let patterns: Vec<String> = folders.iter().map(|f| format!("{f}/**")).collect();
    let (label, looks_for) = if folders.is_empty() {
        (
            "Run commands from the root".to_string(),
            "Bash calls that cd into a folder below the root of the project".to_string(),
        )
    } else {
        let slashed: Vec<String> = folders.iter().map(|f| format!("{f}/")).collect();
        (
            format!("Never cd into {}", either(&folders)),
            format!(
                "Bash calls that cd into {}, below the root of the project",
                either(&slashed)
            ),
        )
    };
    Some(Suggestion {
        kind: ROOT_FOLDER,
        patterns,
        label,
        looks_for,
        scope: None,
    })
}

/// "a", "a or b", "a, b or c".
fn either(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests;
