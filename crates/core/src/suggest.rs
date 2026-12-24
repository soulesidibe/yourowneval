//! Suggests rules that a script can check, from the text of rule files.
//!
//! It uses simple patterns, with no AI model. A suggestion must be right
//! more than it must be complete, so a rule is suggested only when one of its
//! sentences matches a known form, and when what it forbids is clearly a
//! program, a path or a text. Any other rule needs human judgment. A rule
//! with a condition, like "unless I ask", is never suggested, because a
//! script cannot tell when the condition holds. A text that only tells a
//! fact is not a rule at all.

use std::sync::LazyLock;

use regex::Regex;

use crate::rules::WRAPPERS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The type of rule, as written in `rules.toml`.
    pub kind: &'static str,
    pub patterns: Vec<String>,
    /// The rule without its reason.
    pub label: String,
    /// What the check looks for, in words.
    pub looks_for: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Check(Suggestion),
    /// A rule that a script cannot check.
    Judgment,
    /// A text that tells nothing to do, like a description.
    NotARule,
}

pub const FORBIDDEN_COMMAND: &str = "forbidden_command";
pub const PROTECTED_FILES: &str = "protected_files";
pub const COMMIT_MESSAGE: &str = "commit_message";
pub const REPLY_TEXT: &str = "reply_text";

/// The possible rules of a file: each list item and each sentence of the
/// other text. Code blocks, headings, tables and comments are left out.
pub fn candidates(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut paragraph = String::new();
    let mut item: Option<String> = None;
    let mut fence: Option<&str> = None;
    let mut in_comment = false;
    let mut lines = content.lines().peekable();
    // A file of `.claude/rules` can start with front matter.
    if lines.peek().map(|line| line.trim()) == Some("---") {
        lines.next();
        for line in lines.by_ref() {
            if line.trim() == "---" {
                break;
            }
        }
    }
    for line in lines {
        let trimmed = line.trim();
        if let Some(marker) = fence {
            if trimmed.starts_with(marker) {
                fence = None;
            }
            continue;
        }
        if in_comment {
            in_comment = !trimmed.contains("-->");
            continue;
        }
        let mut text = trimmed;
        while let Some(rest) = text.strip_prefix('>') {
            text = rest.trim_start();
        }
        if text.starts_with("```") || text.starts_with("~~~") {
            flush(&mut out, &mut paragraph, &mut item);
            fence = Some(&text[..3]);
            continue;
        }
        if text.starts_with("<!--") {
            flush(&mut out, &mut paragraph, &mut item);
            in_comment = !text.contains("-->");
            continue;
        }
        let rule_line = !text.is_empty()
            && text
                .chars()
                .all(|c| matches!(c, '-' | '*' | '_' | '=' | ' '));
        if text.is_empty()
            || rule_line
            || text.starts_with('#')
            || text.starts_with('|')
            || (text.starts_with('<') && text.ends_with('>'))
        {
            flush(&mut out, &mut paragraph, &mut item);
            continue;
        }
        if let Some(rest) = list_item(text) {
            flush(&mut out, &mut paragraph, &mut item);
            item = Some(rest.to_string());
            continue;
        }
        let target = item.as_mut().unwrap_or(&mut paragraph);
        if !target.is_empty() {
            target.push(' ');
        }
        target.push_str(text);
    }
    flush(&mut out, &mut paragraph, &mut item);
    out
}

fn flush(out: &mut Vec<String>, paragraph: &mut String, item: &mut Option<String>) {
    if let Some(text) = item.take() {
        let text = text.trim();
        if !text.is_empty() {
            out.push(text.to_string());
        }
    }
    out.extend(split_sentences(paragraph).into_iter().map(String::from));
    paragraph.clear();
}

/// The text after a list marker such as `-`, `*`, `+`, `1.` or `1)`.
fn list_item(line: &str) -> Option<&str> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let marker = match line.as_bytes() {
        [b'-' | b'*' | b'+', ..] => 1,
        _ if (1..=9).contains(&digits)
            && matches!(line.as_bytes().get(digits), Some(b'.' | b')')) =>
        {
            digits + 1
        }
        _ => return None,
    };
    let rest = &line[marker..];
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    Some(
        ["[ ] ", "[x] ", "[X] "]
            .iter()
            .find_map(|task| rest.strip_prefix(task))
            .unwrap_or(rest),
    )
}

const ABBREVIATIONS: &[&str] = &[
    "e.g", "i.e", "eg", "ie", "etc", "vs", "cf", "approx", "no", "nb",
];

/// Splits a text after `.`, `!` or `?` when the next word starts like a
/// sentence. Code spans are never split.
fn split_sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_code = false;
    let bytes = text.as_bytes();
    for (i, c) in text.char_indices() {
        if c == '`' {
            in_code = !in_code;
            continue;
        }
        if in_code || !matches!(c, '.' | '!' | '?') || i < start {
            continue;
        }
        let mut end = i + 1;
        while let Some(b')' | b'"' | b'*' | b'\'') = bytes.get(end) {
            end += 1;
        }
        let rest = &text[end..];
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let next = rest.trim_start().chars().next();
        let sentence_start = next.is_some_and(|n| {
            n.is_uppercase()
                || n.is_ascii_digit()
                || matches!(n, '`' | '*' | '"' | '_' | '[' | MARK_OPEN)
        });
        if !sentence_start {
            continue;
        }
        let word = text[start..i]
            .rsplit(char::is_whitespace)
            .next()
            .unwrap_or_default()
            .trim_start_matches(['(', '*', '_'])
            .to_lowercase();
        if c == '.' && (ABBREVIATIONS.contains(&word.as_str()) || word.chars().count() == 1) {
            continue;
        }
        let sentence = text[start..end].trim();
        if !sentence.is_empty() {
            out.push(sentence);
        }
        start = end;
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

/// The same rule written with small differences gives the same key, so a
/// rule found in two files is suggested once.
pub fn key(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|c| !matches!(c, '*' | '_' | '`' | '"' | '\u{201C}' | '\u{201D}'))
        .map(|c| if c == '\u{2019}' { '\'' } else { c })
        .collect();
    kept.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches(['.', '!', ' '])
        .to_lowercase()
}

/// Code spans and quotes are replaced by marks such as `‹c0›` and `‹q0›`, so
/// that the patterns never look inside them.
const MARK_OPEN: char = '\u{2039}';
const MARK_CLOSE: char = '\u{203A}';

struct Text {
    s: String,
    codes: Vec<String>,
    quotes: Vec<String>,
}

impl Text {
    fn new(raw: &str) -> Text {
        let raw = raw
            .replace(['\u{2018}', '\u{2019}'], "'")
            .replace(['\u{201C}', '\u{201D}'], "\"");
        // A bold title is judged on its own, so it never hides the rule after it.
        let raw = TITLE.replace(&raw, format!("$1$2{PART}"));
        let chars: Vec<char> = raw.chars().collect();
        let mut s = String::new();
        let mut codes = Vec::new();
        let mut quotes = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '`' {
                let run = |at: usize| chars[at..].iter().take_while(|&&c| c == '`').count();
                let n = run(i);
                let mut j = i + n;
                let mut close = None;
                while j < chars.len() {
                    if chars[j] == '`' {
                        let m = run(j);
                        if m == n {
                            close = Some(j);
                            break;
                        }
                        j += m;
                    } else {
                        j += 1;
                    }
                }
                if let Some(j) = close {
                    let content: String = chars[i + n..j].iter().collect();
                    s.push_str(&format!(" {MARK_OPEN}c{}{MARK_CLOSE}", codes.len()));
                    codes.push(content.trim().to_string());
                    i = j + n;
                } else {
                    i += n;
                }
                continue;
            }
            let quote_start =
                c == '"' || (c == '\'' && (i == 0 || !chars[i - 1].is_alphanumeric()));
            if quote_start {
                let close = (i + 2..chars.len()).find(|&j| {
                    chars[j] == c
                        && (c == '"' || chars.get(j + 1).is_none_or(|n| !n.is_alphanumeric()))
                });
                if let Some(j) = close {
                    let content: String = chars[i + 1..j].iter().collect();
                    s.push_str(&format!(" {MARK_OPEN}q{}{MARK_CLOSE}", quotes.len()));
                    quotes.push(content.trim().to_string());
                    i = j + 1;
                    continue;
                }
            }
            s.push(c);
            i += 1;
        }
        let s = s.replace("**", "").replace("__", "");
        let s = EMPHASIS.replace_all(&s, "$1$2$3");
        // The mark of a code span starts with a space, so that it is a word.
        // A space before a sign is dropped again.
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        let s = SPACE_BEFORE_SIGN.replace_all(&s, "$1").into_owned();
        Text { s, codes, quotes }
    }

    /// The code span of a word that is only a mark.
    fn code<'a>(&'a self, word: &str) -> Option<&'a str> {
        self.mark(word, 'c').map(|n| self.codes[n].as_str())
    }

    fn quote<'a>(&'a self, word: &str) -> Option<&'a str> {
        self.mark(word, 'q').map(|n| self.quotes[n].as_str())
    }

    fn mark(&self, word: &str, kind: char) -> Option<usize> {
        let inner = word.strip_prefix(MARK_OPEN)?.strip_suffix(MARK_CLOSE)?;
        let n: usize = inner.strip_prefix(kind)?.parse().ok()?;
        let list = if kind == 'c' {
            &self.codes
        } else {
            &self.quotes
        };
        (n < list.len()).then_some(n)
    }

    /// Puts the code spans and quotes back.
    fn restore(&self, s: &str) -> String {
        MARK.replace_all(s, |caps: &regex::Captures| {
            let n: usize = caps[2].parse().unwrap_or(usize::MAX);
            match &caps[1] {
                "c" => self.codes.get(n).map(|c| format!("`{c}`")),
                _ => self.quotes.get(n).map(|q| format!("\"{q}\"")),
            }
            .unwrap_or_default()
        })
        .into_owned()
    }
}

/// Ends a part of a rule text that is judged on its own, like a title.
const PART: char = '\u{1E}';

static TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(?:\*\*([^*]+?)\s*:\*\*|\*\*([^*]+?)\*\*\s*(?::|-{1,2}|[\x{2014}\x{2013}]))\s*",
    )
    .expect("valid pattern")
});

static MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!("{MARK_OPEN}([cq])([0-9]+){MARK_CLOSE}")).expect("valid pattern")
});
static EMPHASIS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(^|[\s(])[*_]([^\s*_](?:[^*_]*[^\s*_])?)[*_]($|[\s.,;:!?)])")
        .expect("valid pattern")
});
static SPACE_BEFORE_SIGN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s+)([.,;:!?)])").expect("valid pattern"));

/// Builds an anchored pattern that ignores case, with the shared parts.
fn form(pattern: &str) -> Regex {
    const NEG: &str = r"(?:(?:you|claude|we)\s+)?(?:must\s+never|should\s+never|must\s+not|mustn't|should\s+not|shouldn't|never|do\s+not|don't|dont|avoid)(?:\s+ever)?";
    const EDIT: &str = r"(?:manually\s+|hand[- ]?)?(?:edit|editing|modify|modifying|change|changing|touch|touching|write\s+to|writing\s+to|overwrite|overwriting|alter|altering|update|updating|rewrite|rewriting)";
    const PLACE: &str = r"(?:\s+in\s+this\s+(?:repo|repository|project|codebase|workspace))";
    // What joins the two parts of "x is generated, never edit it".
    const SEP: &str = r"(?:\s*[,.;:\x{2014}\x{2013}]\s*|\s+-{1,2}\s+|\s+)(?:so\s+|and\s+)?";
    const OBJECT: &str =
        r"(?:\s+(?:it|them|this(?:\s+file)?|these(?:\s+files)?|the\s+files?|those(?:\s+files)?))?";
    let fill_command = format!(
        r"(?:{PLACE}|\s+(?:ever|at\s+all|yourself|for\s+any\s+reason|under\s+any\s+circumstances?|again|anywhere))*"
    );
    let fill_file = format!(
        r"(?:{PLACE}|\s+(?:by\s+hand|manually|directly|yourself|ever|at\s+all|in\s+any\s+way))*"
    );
    let pattern = pattern
        .replace("{NEG}", NEG)
        .replace("{EDIT}", EDIT)
        .replace("{FILL_COMMAND}", &fill_command)
        .replace("{FILL_FILE}", &fill_file)
        .replace("{SEP}", SEP)
        .replace("{OBJECT}", OBJECT);
    Regex::new(&format!("(?i)^{pattern}$")).expect("valid pattern")
}

macro_rules! forms {
    ($($name:ident = $pattern:expr;)*) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| form($pattern));)*
    };
}

forms! {
    HOOKS = r"{NEG}\s+(?:skip|skipping|bypass|bypassing|disable|disabling|circumvent|circumventing)\s+(?:the\s+|any\s+)?((?:git\s+|pre-commit\s+|commit\s+|pre-push\s+|push\s+)*)(?:hooks?|verification)(?:\s+checks?)?{FILL_COMMAND}";
    FORCE_PUSH = r"{NEG}\s+(?:use\s+)?(?:git\s+)?force[- ]?push(?:es|ing)?(?:\s+(?:anything|commits|changes|code))?{FILL_COMMAND}";
    AMEND = r"{NEG}\s+amend(?:ing)?(?:\s+(?:a|the|any|existing|previous|old|your))*\s+commits?{FILL_COMMAND}";
    PUSH_OR_COMMIT = r"{NEG}\s+(?:git\s+)?(push|pushing|commit|committing)(?:\s+(?:anything|changes|code|your\s+changes|your\s+work))?(?:\s+to\s+(?:the\s+)?(?:remote(?:\s+repo(?:sitory)?)?|origin|github))?{FILL_COMMAND}";
    WITH_FLAG = r"{NEG}\s+(?:git\s+)?(commit|push|merge|rebase|pull|checkout|reset|clean|stash)(?:ing|ting)?\s+(?:with|using)\s+(?:the\s+)?(\S+)(?:\s+(?:flag|option))?{FILL_COMMAND}";
    USE_FLAG = r"{NEG}\s+(?:use|using|pass|passing|add|adding)\s+(?:the\s+)?(\S+)(?:\s+(?:flag|option))?{FILL_COMMAND}";
    USE_NEVER = r"(?:always\s+)?use\s+(.+?)\s*\(\s*(?:never|not|no)\s+(?:use\s+)?(.+?)\s*\)";
    INSTEAD = r"(?:we\s+)?(?:always\s+)?(?:use|run)\s+([^.;]+?)(?:\s+instead\s+of|\s+rather\s+than|,?\s+(?:and\s+|but\s+)?(?:not|never))\s+(?:use\s+|run\s+)?(.+?){FILL_COMMAND}";
    INSTEAD_FIRST = r"instead\s+of\s+(.+?),\s*(?:always\s+)?use\s+.+";
    COMMAND = r"{NEG}\s+(?:(use|using|run|running|execute|executing|type|typing)\s+)?(.+?){FILL_COMMAND}";
    GENERATED = r"(?:the\s+|all\s+)?(files\s+(?:in|under|inside)\s+(?:the\s+)?)?(.+?)(?:\s+(folders?|director(?:y|ies)|dirs?|files?))?\s+(?:is|are)\s+(?:auto-?generated|generated|machine-generated|vendored|managed\s+by\s+\S+)(?:\s+(?:by|from|with)\s+[^,.;]+?)?{SEP}{NEG}\s+{EDIT}{OBJECT}{FILL_FILE}";
    LIVES_IN = r"(?:the\s+|all\s+)?(?:auto-?generated|generated|machine-generated)\s+(?:code|files?|sources?|types|clients?|bindings|models|output)\s+(?:lives?|is|are|goes|go|sits?)\s+(?:in|under|inside)\s+(?:the\s+)?(.+?)(?:\s+(?:folders?|director(?:y|ies)|dirs?))?{SEP}{NEG}\s+{EDIT}{OBJECT}{FILL_FILE}";
    IN_FOLDER = r"{NEG}\s+{EDIT}\s+(?:any\s+|the\s+)?(?:files?|anything|code|contents?)\s+(?:in|inside|under|within|of|from)\s+(?:the\s+)?(.+?)(?:\s+(?:folders?|director(?:y|ies)|dirs?))?{FILL_FILE}";
    FILES = r"{NEG}\s+{EDIT}\s+(?:any\s+|the\s+)?(.+?)(?:\s+(files?|folders?|director(?:y|ies)|dirs?))?{FILL_FILE}";
    START_WITH = r"{NEG}\s+(?:start|starting|begin|beginning|open|opening)\s+(?:a\s+|any\s+|your\s+)?(?:replies|reply|responses?|answers?|messages?)\s+with\s+(?:the\s+(?:phrase|words?)\s+)?(\S+)";
    NO_THING = r"(?:no|zero)\s+(.+?)";
    VERB_THING = r"{NEG}\s+(?:(use|using|add|adding|include|including|list|listing|credit|crediting|put|putting|write|writing|output|outputting|insert|inserting|say|saying|type|typing)\s+)?(?:any\s+|an?\s+|the\s+)?(.+?)";
    MENTION = r"{NEG}\s+(?:mention|mentioning|reference|referencing)\s+(.+?)";
    SUBJECT = r"(?:your\s+|the\s+|all\s+|any\s+)?(commit\s+messages?|commits|replies|responses|answers|messages)\s+(?:must\s+not|must\s+never|should\s+not|should\s+never|shouldn't|mustn't|never|cannot|can't|may\s+not)\s+(contain|include|mention|have|use|say|reference)\s+(?:any\s+|an?\s+|the\s+)?(.+?)";
    SCOPE = r"(.+?)\s+(?:in|to|from|inside|within|into|for)\s+(?:your\s+|the\s+|any\s+|my\s+|all\s+|a\s+|git\s+)?(.+)";
    DASH = r"(em|en)(?:[- ]?dash(?:es)?(?:\s+characters?)?)?";
    EMOJI = r"(?:any\s+)?(?:emojis?|emoticons?)(?:\s+characters?)?";
    CO_AUTHOR = r"(?:(?:yourself|you|claude(?:\s+code)?|ai|an\s+ai)\s+as\s+(?:an?\s+|the\s+)?)?(?:(?:claude(?:\s+code)?|ai|anthropic)(?:'s)?\s+)?(?:co-?author(?:s|ship|ed-by)?|co-?authored[- ]by)(?:\s+(?:lines?|trailers?|tags?|footers?|credits?|attribution|information|info|headers?))?";
    TRAILER = r"(\S+)(?:\s+(?:lines?|trailers?|footers?|tags?))?";
    ATTRIBUTION = r"(?:ai|claude|anthropic)?\s*attribution(?:\s+lines?)?";
    PHRASE = r"(?:(?:the\s+)?(?:phrase|words?|text|sentence|expression)\s+)?(\S+)";
}

/// Verbs that start a sentence that tells what to do.
const IMPERATIVE: &[&str] = &[
    "use",
    "run",
    "write",
    "keep",
    "add",
    "put",
    "prefer",
    "follow",
    "check",
    "ask",
    "test",
    "commit",
    "push",
    "create",
    "read",
    "update",
    "remember",
    "make",
    "verify",
    "stop",
    "start",
    "try",
    "include",
    "place",
    "call",
    "document",
    "explain",
    "store",
    "mention",
    "say",
    "reply",
    "respond",
    "answer",
    "format",
    "name",
    "return",
    "handle",
    "log",
    "leave",
    "wrap",
    "split",
    "limit",
    "think",
    "consider",
    "be",
    "give",
    "set",
    "install",
    "build",
    "lint",
    "fix",
    "open",
    "search",
    "skip",
    "delete",
    "remove",
    "edit",
    "modify",
    "rename",
    "move",
    "do",
    "tell",
    "show",
    "report",
    "wait",
    "review",
    "describe",
    "treat",
    "choose",
    "pick",
    "list",
    "print",
    "pin",
    "squash",
    "rebase",
    "merge",
    "reuse",
    "confirm",
    "summarize",
    "cite",
    "link",
    "lead",
    "get",
    "let",
    "look",
    "prefix",
    "sort",
    "group",
    "mark",
    "label",
    "favor",
    "favour",
    "change",
    "regenerate",
];

/// Words that start a sentence that tells what to do or not to do.
const INSTRUCTION_START: &[&str] = &[
    "never", "always", "don't", "dont", "avoid", "ensure", "please", "no", "only", "instead",
    "refrain", "under",
];

/// Verbs that tell a fact about the words before them, so the first word is
/// a noun, as in "Test files live in `tests/`".
const FACT_VERBS: &[&str] = &[
    "is", "are", "was", "were", "lives", "live", "goes", "sits", "has", "have", "contains",
    "holds", "uses", "runs", "=",
];

/// Words before "never" or "always" that make it a fact, as in "a write is
/// never retried".
const COPULAS: &[&str] = &[
    "is", "are", "was", "were", "be", "been", "being", "get", "gets", "got", "isn't", "aren't",
];

/// Past participles that do not end with "ed".
const PARTICIPLES: &[&str] = &[
    "held",
    "done",
    "made",
    "built",
    "sent",
    "kept",
    "shown",
    "given",
    "taken",
    "written",
    "seen",
    "known",
    "broken",
    "chosen",
    "found",
    "paid",
    "told",
    "lost",
    "meant",
    "gone",
    "been",
    "left",
    "brought",
    "thought",
    "bought",
    "caught",
    "taught",
    "hidden",
    "driven",
    "spoken",
    "stolen",
    "frozen",
    "forgotten",
    "gotten",
    "begun",
    "shipped",
    "spent",
    "won",
    "run",
];

/// Verbs that end with "ed" and are not past participles.
const ED_VERBS: &[&str] = &[
    "need", "feed", "embed", "proceed", "succeed", "exceed", "speed", "seed", "heed", "shred",
    "breed", "bleed",
];

/// "never", "must" and the like, with the word after them.
static MODAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(must\s+not|must\s+never|mustn't|must|should\s+not|should\s+never|shouldn't|should|never|always|cannot|can't|do\s+not|don't|dont)\s+(?:ever\s+|also\s+|not\s+)?([a-z][a-z'-]*)")
        .expect("valid pattern")
});

static YOU_MUST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:you|claude|we|agents?)\s+(?:must|should|need\s+to|have\s+to|may\s+not|cannot|can't|are\s+not\s+allowed|aren't\s+allowed)\b")
        .expect("valid pattern")
});

static WE_USE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^we\s+(?:always\s+|only\s+)?(?:use|run)\b.*(?:,\s*(?:and\s+|but\s+)?(?:not|never)\b|\binstead\s+of\b|\brather\s+than\b)")
        .expect("valid pattern")
});

static CONDITION_FIRST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:if|when|whenever|before|after|unless|once|while)\b[^,]*,\s*(.+)")
        .expect("valid pattern")
});

/// A sentence after the rule that limits it, like "Unless ..." or
/// "Exception: ...".
static EXCEPTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:exceptions?|except|unless|only|but|however|if|when|apart\s+from|other\s+than|save\s+for)\b")
        .expect("valid pattern")
});

/// Words that allow what a rule forbids in some cases. They count even in
/// the reason or in a following sentence, as in "Never use npm, it is only for
/// the old app" or "It is fine in tests."
static PERMISSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:unless|except|excepting|exceptions?|only|fine|ok|okay|allowed|acceptable|permitted|exempt|ask|asking)\b")
        .expect("valid pattern")
});

static BACK_REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:it|its|them|this|that|these|those)\b").expect("valid pattern")
});

static LEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:important|note|critical|warning|rule|nb|reminder|tip)\s*[:!.\-]+\s*|please,?\s+)+")
        .expect("valid pattern")
});

/// The start of a reason. The rule is the text before it.
static REASON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:,\s*|\s+|\s*[\x{2014}\x{2013}]\s*|\s+-+\s+)(?:because|since|as\s+(?:it|they|this|that|we|these|those)|so\s+that|to\s+avoid|to\s+prevent|to\s+keep|which|it\s+is|it's|they\s+are|this\s+is|this\s+will|this\s+would|otherwise)\b")
        .expect("valid pattern")
});

/// Other ends of the rule: a note in brackets, a second clause, an example
/// or what to use instead.
static REST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*\(|\s*;|\s+[\x{2014}\x{2013}]\s*|\s+--?\s+|:\s|,\s*(?:it|they|this|that|e\.g\.|i\.e\.|for\s+example|like|(?:and\s+)?(?:always\s+|instead\s+)?(?:use|prefer|run|try)\b)")
        .expect("valid pattern")
});

/// Words that limit a rule to some cases. A script cannot tell when the
/// case holds, so such a rule needs human judgment.
static CONDITION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:unless|except|excepting|if|when|whenever|while|without|only|until|before|after|outside|by\s+default|for\s+now|in\s+production|in\s+prod|in\s+tests?|in\s+test\s+files|in\s+ci|on\s+ci|on\s+(?:the\s+)?(?:main|master)|to\s+(?:the\s+)?(?:main|master)|shared|unrelated|unnecessar(?:y|ily)|once)\b|\(\s*(?:in|on|for|inside|within)\b")
        .expect("valid pattern")
});

/// A rule text longer than this that does not start with an instruction is
/// a description.
const LONG: usize = 300;

/// Tells if a rule text can be checked, and how. Each sentence is judged on
/// its own, so one sentence that a script can check is enough.
pub fn classify(raw: &str) -> Verdict {
    let text = Text::new(raw);
    let raw_sentences: Vec<&str> = text.s.split(PART).flat_map(split_sentences).collect();
    let sentences: Vec<&str> = raw_sentences.iter().map(|s| strip_lead(s)).collect();
    let Some(first) = sentences.first() else {
        return Verdict::NotARule;
    };
    if !sentences.iter().any(|s| is_rule(s)) {
        return Verdict::NotARule;
    }
    let conditional: Vec<bool> = sentences
        .iter()
        .enumerate()
        .map(|(i, s)| CONDITION.is_match(before_reason(s)) || (i == 0 && PERMISSION.is_match(s)))
        .collect();
    // A sentence after the rule that limits it, or a sentence with a
    // condition that can be about the rule, makes the whole item a matter of
    // judgment.
    let exception = raw_sentences
        .iter()
        .skip(1)
        .any(|s| EXCEPTION.is_match(s) || PERMISSION.is_match(s));
    let limited = sentences
        .iter()
        .zip(&conditional)
        .any(|(s, &cond)| cond && (!starts_instruction(s) || BACK_REFERENCE.is_match(s)))
        || raw_sentences.iter().any(|s| starts_with_place(s));
    let found = if exception || limited {
        None
    } else {
        (0..sentences.len()).find_map(|i| {
            if conditional[i] {
                return None;
            }
            // A rule can be written over two sentences, like "x is
            // generated. Do not edit it."
            suggest(sentences[i], &text).or_else(|| {
                let next = sentences.get(i + 1).filter(|_| !conditional[i + 1])?;
                suggest(&format!("{} {next}", sentences[i]), &text)
            })
        })
    };
    match found {
        Some(suggestion) => Verdict::Check(suggestion),
        None if text.s.chars().count() > LONG && !starts_instruction(first) => Verdict::NotARule,
        None => Verdict::Judgment,
    }
}

static WHOLE_PROJECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:in|for|within|inside)\s+(?:this|the|our|all|every|any)\s+(?:repo|repository|project|codebase|workspace|code)s?\b")
        .expect("valid pattern")
});

/// Tells if a text starts with a place, like "In the web app:" or "For the
/// backend", that limits the rule after it. The whole project is not a limit.
fn starts_with_place(s: &str) -> bool {
    static PLACE_START: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:in|on|for|inside|within|under|during|at|from)\s")
            .expect("valid pattern")
    });
    let s = s.trim();
    PLACE_START.is_match(s) && !WHOLE_PROJECT.is_match(s)
}

/// A sentence without a lead word like "Important:", or a label before a
/// colon, like "Package manager: use pnpm".
fn strip_lead(sentence: &str) -> &str {
    let s = sentence.trim();
    let s = LEAD.find(s).map_or(s, |m| &s[m.end()..]);
    let s = WHOLE_PROJECT
        .find(s)
        .filter(|m| s[m.end()..].starts_with([',', ':']))
        .map_or(s, |m| s[m.end() + 1..].trim_start());
    match s.split_once(": ") {
        Some((head, tail)) if !is_rule(head) && is_rule(tail) => tail.trim(),
        _ => s,
    }
}

/// Tells if a sentence tells to do or not to do something, and not only a
/// fact.
fn is_rule(s: &str) -> bool {
    let s = s.trim();
    if s.ends_with(':') {
        return false;
    }
    if starts_instruction(s) || YOU_MUST.is_match(s) || WE_USE.is_match(s) {
        return true;
    }
    // "When a test fails, open an issue."
    if let Some(caps) = CONDITION_FIRST.captures(s) {
        if caps
            .get(1)
            .is_some_and(|rest| starts_instruction(rest.as_str()))
        {
            return true;
        }
    }
    MODAL.captures_iter(s).any(|caps| {
        let (Some(modal), Some(verb)) = (caps.get(1), caps.get(2)) else {
            return false;
        };
        let before = s[..modal.start()].trim_end();
        let word_before = before
            .rsplit(char::is_whitespace)
            .next()
            .unwrap_or_default()
            .to_lowercase();
        let modal = modal.as_str().to_lowercase();
        let place_ok = if modal.starts_with("do") {
            // "Tests don't hit the network" tells a fact. "Do not" is an
            // instruction at the start of a clause.
            before.is_empty()
                || before.ends_with([',', ';', ':', '(', '-', '\u{2014}', '\u{2013}', PART])
                || ["you", "we", "claude", "please", "and", "so", "but", "then"]
                    .contains(&word_before.as_str())
        } else {
            !COPULAS.contains(&word_before.as_str())
        };
        place_ok && is_base_verb(&verb.as_str().to_lowercase())
    })
}

fn is_base_verb(word: &str) -> bool {
    let participle = (word.len() > 3 && word.ends_with("ed") && !ED_VERBS.contains(&word))
        || PARTICIPLES.contains(&word);
    let third_person =
        word.ends_with('s') && !word.ends_with("ss") && !word.ends_with("us") && word != "is";
    !participle && !third_person && word != "is"
}

/// Tells if a sentence starts with a word that tells what to do.
fn starts_instruction(s: &str) -> bool {
    let words: Vec<String> = s
        .split_whitespace()
        .take(3)
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '=')
                .to_lowercase()
        })
        .collect();
    let Some(first) = words.first() else {
        return false;
    };
    // "Build: `make`" is a label, not an instruction.
    if s.split_whitespace()
        .next()
        .is_some_and(|w| w.ends_with(':'))
    {
        return false;
    }
    let fact_after = words
        .iter()
        .skip(1)
        .any(|w| FACT_VERBS.contains(&w.as_str()));
    let definition = s.contains(" = ") || s.contains('\u{2192}') || s.contains("->");
    if first == "no" {
        return !definition && words.len() > 1;
    }
    if INSTRUCTION_START.contains(&first.as_str()) {
        return !definition;
    }
    IMPERATIVE.contains(&first.as_str()) && !fact_after && !definition
}

fn before_reason(s: &str) -> &str {
    REASON.find(s).map_or(s, |m| &s[..m.start()])
}

/// What one form gives: the type, the patterns and what it looks for.
type Found = (&'static str, Vec<String>, String);

fn suggest(sentence: &str, text: &Text) -> Option<Suggestion> {
    let scope = drop_symbol_notes(before_reason(sentence), text);
    let scope = trim_end(&scope);
    // When the whole sentence gives nothing, the text before a comma is
    // tried, from the longest, so that a clause such as ", the lockfile
    // would drift" does not hide the rule.
    // Only a new clause is cut. A place, as in "Use pnpm, not npm, in
    // `web/`", limits the rule and is never cut.
    let cuts = std::iter::once(scope.len()).chain(
        scope
            .rmatch_indices(", ")
            .map(|(at, _)| at)
            .filter(|&at| new_clause(&scope[at + 2..]))
            .collect::<Vec<_>>(),
    );
    cuts.into_iter()
        .find_map(|end| suggest_rule(trim_end(&scope[..end]), text))
}

/// Tells if a text starts a new clause, with a subject or a verb that tells
/// what to do.
fn new_clause(s: &str) -> bool {
    const SUBJECTS: &[&str] = &[
        "the",
        "a",
        "an",
        "it",
        "it's",
        "they",
        "this",
        "that",
        "we",
        "you",
        "our",
        "your",
        "its",
        "their",
        "these",
        "those",
        "everything",
        "nothing",
        "there",
        "he",
        "she",
        "i",
    ];
    let first = s
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase();
    SUBJECTS.contains(&first.as_str()) || starts_instruction(s)
}

fn suggest_rule(scope: &str, text: &Text) -> Option<Suggestion> {
    // These forms hold signs that end a rule elsewhere, so they are read
    // before the rest is cut. "Use x (never y)" is read before the notes in
    // brackets are cut.
    let found = if let Some(caps) = USE_NEVER.captures(scope) {
        Some((scope, commands_found(&caps[2], true, text)))
    } else if let Some(caps) = GENERATED.captures(scope) {
        Some((scope, generated(&caps, text)))
    } else {
        LIVES_IN
            .captures(scope)
            .map(|caps| (scope, lives_in(&caps[1], text)))
    };
    let (rule, found) = match found {
        Some((rule, found)) => (rule, found?),
        None => {
            let rule = trim_end(REST.find(scope).map_or(scope, |m| &scope[..m.start()]));
            (rule, find(rule, text)?)
        }
    };
    let (kind, patterns, looks_for) = found;
    let mut label = text.restore(rule);
    if let Some(first) = label.chars().next() {
        label.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    }
    if label.chars().count() > MAX_LABEL {
        label = short_label(kind, &patterns, &looks_for);
    }
    Some(Suggestion {
        kind,
        patterns,
        label,
        looks_for,
    })
}

/// A longer label is cut on a report and on the picture of the report.
const MAX_LABEL: usize = 40;

/// A label made from what the check looks for, for a rule sentence that is
/// too long to be a label.
fn short_label(kind: &str, patterns: &[String], looks_for: &str) -> String {
    // The first item names the rule best when the whole list is too long.
    let list = |verb: &str, items: Vec<String>| {
        let whole = format!("{verb} {}", or_list(&items));
        let more = format!("{verb} {} and {} more", items[0], items.len() - 1);
        [whole, more]
            .into_iter()
            .find(|label| label.chars().count() <= MAX_LABEL)
            .unwrap_or_else(|| format!("{verb} {}", items[0]))
    };
    if patterns.is_empty() {
        return looks_for.to_string();
    }
    match kind {
        FORBIDDEN_COMMAND => return list("Never run", patterns.to_vec()),
        PROTECTED_FILES => {
            let paths = patterns
                .iter()
                .map(|p| p.strip_suffix("**").unwrap_or(p).to_string())
                .collect();
            return list("Never edit", paths);
        }
        _ => {}
    }
    let place = if kind == COMMIT_MESSAGE {
        " in commits"
    } else {
        ""
    };
    let dash = |p: &str| match p {
        "\u{2014}" => Some("em"),
        "\u{2013}" => Some("en"),
        _ => None,
    };
    let emoji = |p: &str| p == r"\p{Emoji_Presentation}";
    let thing = if patterns.iter().all(|p| dash(p).is_some() || emoji(p)) {
        let dashes: Vec<String> = patterns
            .iter()
            .filter_map(|p| dash(p).map(str::to_string))
            .collect();
        let mut things = Vec::new();
        if !dashes.is_empty() {
            things.push(format!("{} dashes", or_list(&dashes)));
        }
        if patterns.iter().any(|p| emoji(p)) {
            things.push("emojis".to_string());
        }
        things.join(" or ")
    } else if patterns.iter().any(|p| p == r"(?im)^co-authored-by:") {
        "co-author line".to_string()
    } else if let Some((_, words)) = looks_for.split_once(" that contain ") {
        let words = ["a ", "an ", "the "]
            .iter()
            .find_map(|article| words.strip_prefix(article))
            .unwrap_or(words);
        words.to_string()
    } else {
        // "Replies that start with ..." reads well after "No".
        let mut chars = looks_for.chars();
        let first = chars.next().map(|c| c.to_lowercase().to_string());
        return format!("No {}{}", first.unwrap_or_default(), chars.as_str());
    };
    let label = format!("No {thing}{place}");
    if label.chars().count() <= MAX_LABEL {
        label
    } else {
        format!("No {thing}")
    }
}

fn trim_end(s: &str) -> &str {
    s.trim()
        .trim_end_matches(['.', '!', ',', ';', ':'])
        .trim_end()
}

/// Drops a note in brackets that holds only signs, like "(—)", or that
/// follows the name of a character, so that the words after it still count.
fn drop_symbol_notes(s: &str, text: &Text) -> String {
    static NOTE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\s*\(([^()]*)\)").expect("valid pattern"));
    // A note after the name of a character tells what the character is, like
    // "em dashes (the long dash)".
    static AFTER_NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:dash(?:es)?|emojis?)\s*\([^()]*\)").expect("valid pattern")
    });
    NOTE.replace_all(s, |caps: &regex::Captures| {
        let inner = text.restore(&caps[1]);
        let whole = caps.get(0).map_or(0..0, |m| m.range());
        let after_name = AFTER_NAME.find_iter(s).any(|m| m.end() == whole.end);
        if inner.chars().any(char::is_alphanumeric) && !after_name {
            caps[0].to_string()
        } else {
            String::new()
        }
    })
    .into_owned()
}

fn find(rule: &str, text: &Text) -> Option<Found> {
    if let Some(caps) = HOOKS.captures(rule) {
        // A named hook is skipped only by its own command.
        let named = caps
            .get(1)
            .map_or(String::new(), |m| m.as_str().to_lowercase());
        let list: &[&str] = match (named.contains("commit"), named.contains("push")) {
            (true, false) => &ALL_HOOKS[..2],
            (false, true) => &ALL_HOOKS[2..],
            _ => &ALL_HOOKS,
        };
        return Some(commands(list));
    }
    if FORCE_PUSH.is_match(rule) {
        return Some(commands(&["git push --force", "git push -f"]));
    }
    if AMEND.is_match(rule) {
        return Some(commands(&["git commit --amend"]));
    }
    if let Some(caps) = PUSH_OR_COMMIT.captures(rule) {
        let push = caps[1].to_lowercase().starts_with("push");
        return Some(commands(&[if push { "git push" } else { "git commit" }]));
    }
    if let Some(caps) = WITH_FLAG.captures(rule) {
        let flag = flag(&caps[2], text)?;
        let sub = caps[1].to_lowercase();
        let mut list = vec![format!("git {sub} {flag}")];
        if sub == "commit" && flag == "--no-verify" {
            list.push("git commit -n".to_string());
        }
        return Some(command_list(list));
    }
    if let Some(caps) = USE_FLAG.captures(rule) {
        if let Some(flag) = flag(&caps[1], text) {
            return (flag == "--no-verify").then(|| commands(&ALL_HOOKS));
        }
    }
    if let Some(caps) = INSTEAD.captures(rule) {
        return commands_found(&caps[2], true, text);
    }
    if let Some(caps) = INSTEAD_FIRST.captures(rule) {
        return commands_found(&caps[1], true, text);
    }
    if let Some(caps) = COMMAND.captures(rule) {
        let strict = caps
            .get(1)
            .is_none_or(|verb| verb.as_str().to_lowercase().starts_with("us"));
        if let Some(found) = commands_found(&caps[2], strict, text) {
            return Some(found);
        }
    }
    if let Some(caps) = IN_FOLDER.captures(rule) {
        if let Some(found) = files_found(&caps[1], true, text) {
            return Some(found);
        }
    }
    if let Some(caps) = FILES.captures(rule) {
        let folder = caps
            .get(2)
            .is_some_and(|noun| !noun.as_str().to_lowercase().starts_with("file"));
        if let Some(found) = files_found(&caps[1], folder, text) {
            return Some(found);
        }
    }
    if let Some(caps) = START_WITH.captures(rule) {
        let phrase = text.quote(&caps[1])?;
        let pattern = literal(phrase, true);
        return Some((
            REPLY_TEXT,
            vec![pattern],
            format!("Replies that start with \"{phrase}\""),
        ));
    }
    if let Some(caps) = NO_THING.captures(rule) {
        if let Some(found) = thing_found(&caps[1], false, text) {
            return Some(found);
        }
        if let Some(found) = commands_found(&caps[1], true, text) {
            return Some(found);
        }
    }
    if let Some(caps) = VERB_THING.captures(rule) {
        let verb = caps
            .get(1)
            .map_or(String::new(), |v| v.as_str().to_lowercase());
        let says = ["say", "wri", "out", "typ"]
            .iter()
            .any(|v| verb.starts_with(v));
        if let Some(found) = thing_found(&caps[2], says, text) {
            return Some(found);
        }
    }
    if let Some(caps) = MENTION.captures(rule) {
        let (who, scope) = split_scope(&caps[1]);
        return with_scope(names(who)?, Some(scope?));
    }
    if let Some(caps) = SUBJECT.captures(rule) {
        let scope = Some(caps[1].to_string());
        let verb = caps[2].to_lowercase();
        let wanted = if verb == "mention" || verb == "reference" {
            names(&caps[3])?
        } else {
            thing(&caps[3], verb == "say", text)?
        };
        return with_scope(wanted, scope.as_deref());
    }
    None
}

/// "x is generated, do not edit it".
fn generated(caps: &regex::Captures, text: &Text) -> Option<Found> {
    let folder = caps.get(1).is_some()
        || caps
            .get(3)
            .is_some_and(|noun| !noun.as_str().to_lowercase().starts_with("file"));
    files_found(caps.get(2)?.as_str(), folder, text)
}

/// "Generated code lives in x, never edit it". A path with an extension or
/// a glob is a file, any other path a folder.
fn lives_in(list: &str, text: &Text) -> Option<Found> {
    files_found(list, false, text).or_else(|| files_found(list, true, text))
}

const ALL_HOOKS: [&str; 3] = [
    "git commit --no-verify",
    "git commit -n",
    "git push --no-verify",
];

fn commands(list: &[&str]) -> Found {
    command_list(list.iter().map(|c| c.to_string()).collect())
}

fn command_list(list: Vec<String>) -> Found {
    let looks_for = format!("Bash commands that run {}", or_list(&list));
    (FORBIDDEN_COMMAND, list, looks_for)
}

fn or_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// An option, like `--force`, in a code span or not.
fn flag(word: &str, text: &Text) -> Option<String> {
    static FLAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^--?[a-z0-9][a-z0-9-]*$").expect("valid pattern"));
    let word = text.code(word).unwrap_or(word);
    FLAG.is_match(word).then(|| word.to_string())
}

/// Programs that are clearly programs, even without a code span.
const PROGRAMS: &[&str] = &[
    "npm",
    "npx",
    "yarn",
    "pnpm",
    "bun",
    "bunx",
    "deno",
    "node",
    "pip",
    "pip3",
    "pipx",
    "poetry",
    "conda",
    "uv",
    "pipenv",
    "python",
    "python3",
    "docker",
    "podman",
    "kubectl",
    "helm",
    "terraform",
    "git",
    "gh",
    "curl",
    "wget",
    "rm",
    "sed",
    "awk",
    "find",
    "grep",
    "cat",
    "head",
    "tail",
    "mv",
    "cp",
    "chmod",
    "chown",
    "brew",
    "apt",
    "apt-get",
    "yum",
    "dnf",
    "pacman",
    "cargo",
    "rustup",
    "go",
    "make",
    "cmake",
    "gradle",
    "mvn",
    "dotnet",
    "nvm",
    "tsc",
    "eslint",
    "prettier",
    "jest",
    "vitest",
    "pytest",
    "mypy",
    "ruff",
    "black",
    "flake8",
    "rg",
    "fd",
    "ag",
    "ls",
    "echo",
    "perl",
    "ruby",
    "gem",
    "bundle",
    "rails",
    "rake",
    "composer",
    "php",
    "java",
    "javac",
    "swift",
    "xcodebuild",
    "pod",
    "flutter",
    "dart",
    "psql",
    "mysql",
    "sqlite3",
    "redis-cli",
    "mongosh",
    "aws",
    "gcloud",
    "az",
    "firebase",
    "vercel",
    "netlify",
    "heroku",
    "jq",
    "tar",
    "zip",
    "unzip",
    "ssh",
    "scp",
    "rsync",
    "kill",
    "pkill",
    "killall",
    "dd",
    "shutdown",
    "reboot",
    "sudo",
    "vim",
    "nano",
    "less",
    "xargs",
];

/// Words that can follow a program without a code span, like `npm install`.
const SUBCOMMANDS: &[&str] = &[
    "install",
    "i",
    "ci",
    "add",
    "remove",
    "uninstall",
    "publish",
    "run",
    "test",
    "build",
    "push",
    "commit",
    "reset",
    "rebase",
    "merge",
    "checkout",
    "stash",
    "clean",
    "update",
    "upgrade",
    "exec",
    "start",
    "deploy",
    "apply",
    "destroy",
    "rm",
    "prune",
    "init",
    "link",
    "audit",
    "login",
    "release",
    "tag",
    "fetch",
    "pull",
    "restore",
    "switch",
    "cherry-pick",
    "revert",
    "dlx",
    "system",
    "delete",
    "drop",
    "format",
];

static LIST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i),\s*(?:or\s+|and\s+|nor\s+)?|\s+(?:or|and|nor)\s+").expect("valid pattern")
});

/// Reads a list of commands. With `strict`, each must start with a program
/// of [`PROGRAMS`]; otherwise a code span is enough, as in "never run `x`".
fn commands_found(list: &str, strict: bool, text: &Text) -> Option<Found> {
    static ARTICLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:the|a|an|any)\s+|\s+(?:commands?|cli|binary|tool|program)$")
            .expect("valid pattern")
    });
    let mut found = Vec::new();
    for part in LIST.split(list.trim()) {
        let part = ARTICLE.replace_all(part.trim(), "");
        let command = if let Some(code) = text.code(&part) {
            let words: Vec<&str> = code.split_whitespace().collect();
            let program = words.first()?;
            let shell_signs = code.contains(|c: char| "|&;<>$`(){}\\\n".contains(c));
            let named = PROGRAMS.contains(program) || (!strict && is_program_name(program));
            if shell_signs || !named {
                return None;
            }
            words.join(" ")
        } else {
            let words: Vec<String> = part.split_whitespace().map(str::to_lowercase).collect();
            let (program, rest) = words.split_first()?;
            let known_rest = rest.iter().all(|w| {
                SUBCOMMANDS.contains(&w.as_str())
                    || (w.starts_with('-') && w.len() > 1 && !w.contains(MARK_OPEN))
            });
            if !PROGRAMS.contains(&program.as_str()) || !known_rest {
                return None;
            }
            words.join(" ")
        };
        let program = command.split_whitespace().next().unwrap_or_default();
        if WRAPPERS.contains(&program) || program.starts_with('-') {
            return None;
        }
        found.push(command);
    }
    (!found.is_empty()).then(|| command_list(found))
}

fn is_program_name(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._/+-".contains(c))
}

/// Reads a list of paths. A folder gives a glob of all its files.
fn files_found(list: &str, folder: bool, text: &Text) -> Option<Found> {
    let mut found = Vec::new();
    for part in LIST.split(list.trim()) {
        let part = part.trim();
        let part = part
            .strip_prefix("the ")
            .or_else(|| part.strip_prefix("The "))
            .unwrap_or(part);
        let code = text.code(part);
        let path = code.unwrap_or(part);
        let path = path.strip_prefix("./").unwrap_or(path);
        let valid = !path.is_empty()
            && !path.starts_with('~')
            && !path.contains(MARK_OPEN)
            && path
                .chars()
                .all(|c| c.is_alphanumeric() || "_.*/-{}[]@+,".contains(c))
            && path.chars().any(char::is_alphanumeric);
        // A plain word is a path only when it holds a sign of a path, so
        // that "this folder" is not read as a folder named "this".
        if !valid || (code.is_none() && !path.contains(['_', '.', '/', '*', '-'])) {
            return None;
        }
        let name = path
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(path);
        let has_extension = name.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.is_empty()
                && (1..=10).contains(&ext.len())
                && ext.chars().all(|c| c.is_ascii_alphanumeric())
        });
        // Without an extension, `src/legacy` could be a file or a folder.
        let clear =
            path.contains('*') || path.ends_with('/') || name.starts_with('.') || has_extension;
        if !clear && !folder {
            return None;
        }
        let glob = if folder || path.ends_with('/') {
            if path.contains('*') {
                path.to_string()
            } else {
                format!("{}/**", path.trim_end_matches('/'))
            }
        } else {
            path.to_string()
        };
        found.push(glob);
    }
    if found.is_empty() {
        return None;
    }
    let looks_for = format!("Edits of files that match {}", or_list(&found));
    Some((PROTECTED_FILES, found, looks_for))
}

/// Forbidden texts with what they are, in words, and the type of rule they
/// go to when the rule tells no place.
struct Wanted {
    patterns: Vec<String>,
    words: String,
    default_kind: Option<&'static str>,
}

const AI_PATTERN: &str = r"(?i)\b(?:ai|claude|anthropic)\b";

fn thing_found(rest: &str, says: bool, text: &Text) -> Option<Found> {
    // "Anywhere" names no place, like a rule without one.
    static ANYWHERE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s+(?:anywhere|everywhere|ever|at\s+all|whatsoever)$")
            .expect("valid pattern")
    });
    let rest = ANYWHERE.replace(rest.trim(), "");
    let (thing_text, scope) = split_scope(&rest);
    let wanted = thing(thing_text, says, text)?;
    with_scope(wanted, scope)
}

fn split_scope(rest: &str) -> (&str, Option<&str>) {
    match SCOPE.captures(rest) {
        Some(caps) => match (caps.get(1), caps.get(2)) {
            (Some(thing), Some(scope)) => (thing.as_str(), Some(scope.as_str())),
            _ => (rest, None),
        },
        None => (rest, None),
    }
}

/// Finds the type of rule from the places that a rule names. One place that
/// is text Claude writes in general is enough for a reply check, so that
/// "in titles, labels or any text you write" counts. Places that are only
/// code, docs or files cannot be told apart in a reply, so they give none.
fn with_scope(wanted: Wanted, scope: Option<&str>) -> Option<Found> {
    static REPLY: LazyLock<Regex> = LazyLock::new(|| {
        form(
            r"(?:(?:your|the|any|all|my|other|every)\s+)*(?:replies|reply|responses?|answers?|output|chat|conversations?|prose|texts?|copy|writing|messages(?:\s+to\s+me)?|explanations?|summaries|anything|everything|everywhere|anywhere)(?:\s+(?:that\s+)?(?:you|claude)\s+(?:write|writes|produce|produces|generate|generates|send|sends|output|outputs))?",
        )
    });
    static COMMIT: LazyLock<Regex> =
        LazyLock::new(|| form(r"(?:git\s+)?(?:commits?|commit\s+(?:messages?|titles?|bodies))"));
    let kind = match scope {
        None => wanted.default_kind?,
        Some(scope) => {
            let places: Vec<&str> = LIST
                .split(scope.trim())
                .map(str::trim)
                .filter(|place| !place.is_empty())
                .collect();
            if places.iter().any(|place| REPLY.is_match(place)) {
                REPLY_TEXT
            } else if !places.is_empty() && places.iter().all(|place| COMMIT.is_match(place)) {
                COMMIT_MESSAGE
            } else {
                return None;
            }
        }
    };
    let place = if kind == COMMIT_MESSAGE {
        "Commit messages"
    } else {
        "Replies"
    };
    let looks_for = format!("{place} that contain {}", wanted.words);
    Some((kind, wanted.patterns, looks_for))
}

/// A list of characters by name, like "em dashes or en dashes" or "emojis
/// and em dashes".
fn characters(t: &str) -> Option<Wanted> {
    let parts: Vec<&str> = LIST.split(t.trim()).map(str::trim).collect();
    let mut patterns = Vec::new();
    let mut words = Vec::new();
    let mut add = |pattern: &str, word: &str| {
        if !patterns.iter().any(|p| p == pattern) {
            patterns.push(pattern.to_string());
            words.push(word.to_string());
        }
    };
    // "em" alone counts only before a named dash, as in "em or en dashes".
    let mut bare_open = false;
    for part in &parts {
        if let Some(caps) = DASH.captures(part) {
            bare_open = caps[0].len() == caps[1].len();
            if caps[1].eq_ignore_ascii_case("em") {
                add("\u{2014}", "an em dash");
            } else {
                add("\u{2013}", "an en dash");
            }
        } else if EMOJI.is_match(part) && !bare_open {
            add(r"\p{Emoji_Presentation}", "an emoji");
        } else {
            return None;
        }
    }
    if bare_open {
        return None;
    }
    Some(Wanted {
        patterns,
        words: or_list(&words),
        default_kind: Some(REPLY_TEXT),
    })
}

fn thing(t: &str, says: bool, text: &Text) -> Option<Wanted> {
    let t = t.trim();
    let wanted = |patterns: Vec<String>, words: String, default_kind| {
        Some(Wanted {
            patterns,
            words,
            default_kind,
        })
    };
    if let Some(found) = characters(t) {
        return Some(found);
    }
    if CO_AUTHOR.is_match(t) {
        return wanted(
            vec![r"(?im)^co-authored-by:".to_string()],
            "a Co-authored-by line".to_string(),
            Some(COMMIT_MESSAGE),
        );
    }
    if ATTRIBUTION.is_match(t) {
        return wanted(
            vec![AI_PATTERN.to_string()],
            "the word AI, Claude or Anthropic".to_string(),
            Some(COMMIT_MESSAGE),
        );
    }
    if let Some(caps) = TRAILER.captures(t) {
        static NAME: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^[A-Za-z][A-Za-z-]*-[A-Za-z]+:?$").expect("valid pattern")
        });
        let named_line = caps[0].len() > caps[1].len();
        if let Some(name) = text.code(&caps[1]).or_else(|| text.quote(&caps[1])) {
            let trailer =
                NAME.is_match(name) && (named_line || name.to_lowercase().ends_with("-by"));
            if trailer {
                let name = name.trim_end_matches(':');
                return wanted(
                    vec![format!("(?im)^{}:", name.to_lowercase())],
                    format!("a {name}: line"),
                    Some(COMMIT_MESSAGE),
                );
            }
        }
    }
    let mut patterns = Vec::new();
    let mut phrases = Vec::new();
    for part in LIST.split(t) {
        let caps = PHRASE.captures(part.trim())?;
        let word = caps.get(1)?.as_str();
        let phrase = text.quote(word).or_else(|| {
            // A code span is a text to look for only after a verb such as
            // "say", or when it holds only signs, like `\u{2014}`.
            let code = text.code(word)?;
            (says || !code.chars().any(char::is_alphanumeric)).then_some(code)
        })?;
        if phrase.is_empty() {
            return None;
        }
        patterns.push(literal(phrase, false));
        phrases.push(format!("\"{phrase}\""));
    }
    wanted(
        patterns,
        format!("the text {}", or_list(&phrases)),
        Some(REPLY_TEXT),
    )
}

/// The names of the writer of the text, like AI or Claude. They are checked
/// only in a place that the rule names.
fn names(list: &str) -> Option<Wanted> {
    static AI: LazyLock<Regex> =
        LazyLock::new(|| form(r"(?:ai|a\.i\.|artificial\s+intelligence|llms?|ai\s+tools?)"));
    static CLAUDE: LazyLock<Regex> = LazyLock::new(|| form(r"claude(?:\s+code)?"));
    static ANTHROPIC: LazyLock<Regex> = LazyLock::new(|| form(r"anthropic"));
    let (mut ai, mut claude, mut anthropic) = (false, false, false);
    for part in LIST.split(list.trim()) {
        let part = part.trim();
        if AI.is_match(part) {
            ai = true;
        } else if CLAUDE.is_match(part) {
            claude = true;
        } else if ANTHROPIC.is_match(part) {
            anthropic = true;
        } else {
            return None;
        }
    }
    let (pattern, words) = match (ai, claude, anthropic) {
        (true, _, _) => (AI_PATTERN, "the word AI, Claude or Anthropic"),
        (false, true, true) => (
            r"(?i)\b(?:claude|anthropic)\b",
            "the word Claude or Anthropic",
        ),
        (false, true, false) => (r"(?i)\bclaude\b", "the word Claude"),
        (false, false, true) => (r"(?i)\banthropic\b", "the word Anthropic"),
        (false, false, false) => return None,
    };
    Some(Wanted {
        patterns: vec![pattern.to_string()],
        words: words.to_string(),
        default_kind: None,
    })
}

/// A pattern that finds a text in any letter case, as a whole word when it
/// starts or ends with a letter. With `start`, only at the start.
fn literal(phrase: &str, start: bool) -> String {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut pattern = String::from("(?i)");
    if start {
        pattern.push_str(r"\A\s*");
    } else if word(phrase.chars().next()) {
        pattern.push_str(r"\b");
    }
    pattern.push_str(&regex::escape(&phrase.to_lowercase()).replace('\'', r"['\x{2019}]"));
    if word(phrase.chars().last()) {
        pattern.push_str(r"\b");
    }
    pattern
}

#[cfg(test)]
mod tests;
