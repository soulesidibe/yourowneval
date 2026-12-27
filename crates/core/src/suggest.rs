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

use crate::rules::{CodeScope, WRAPPERS};

mod agent;
mod code;
mod root;

pub use code::Langs;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The type of rule, as written in `rules.toml`.
    pub kind: &'static str,
    pub patterns: Vec<String>,
    /// The rule without its reason.
    pub label: String,
    /// What the check looks for, in words.
    pub looks_for: String,
    /// The files and the place of a `code_text` rule, or the files of an
    /// `agent_files` rule.
    pub scope: Option<CodeScope>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Check(Suggestion),
    /// One check for each type of rule, from a list of forbidden things
    /// of more than one type.
    Checks(Vec<Suggestion>),
    /// A rule that a script cannot check.
    Judgment,
    /// A text that tells nothing to do, like a description.
    NotARule,
}

pub const FORBIDDEN_COMMAND: &str = "forbidden_command";
pub const PROTECTED_FILES: &str = "protected_files";
pub const COMMIT_MESSAGE: &str = "commit_message";
pub const REPLY_TEXT: &str = "reply_text";
pub const CODE_TEXT: &str = "code_text";
pub const AGENT_FILES: &str = "agent_files";
pub const ROOT_FOLDER: &str = "root_folder";

/// The possible rules of a file: each list item and each sentence of the
/// other text. Code blocks, headings, tables and comments are left out.
pub fn candidates(content: &str) -> Vec<String> {
    candidates_in(content)
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}

/// The possible rules of a file, each with the languages that its file
/// names: in the headings above it, or else in the front matter.
pub fn candidates_in(content: &str) -> Vec<(String, Langs)> {
    let mut out = Vec::new();
    let mut langs_out: Vec<Langs> = Vec::new();
    let mut front = Langs::default();
    // The level and the languages of each heading above the line.
    let mut headings: Vec<(usize, Langs)> = Vec::new();
    let current = |headings: &[(usize, Langs)], front: Langs| {
        headings
            .iter()
            .rev()
            .map(|(_, langs)| *langs)
            .find(|langs| !langs.is_empty())
            .unwrap_or(front)
    };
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
            front = front.with(code::named(line, false));
        }
    }
    for line in lines {
        langs_out.resize(out.len(), current(&headings, front));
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
            langs_out.resize(out.len(), current(&headings, front));
            let level = text.bytes().take_while(|&b| b == b'#').count();
            if level > 0 {
                headings.retain(|(l, _)| *l < level);
                headings.push((level, code::named(&text[level..], true)));
            }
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
    langs_out.resize(out.len(), current(&headings, front));
    out.into_iter().zip(langs_out).collect()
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
    // A checkbox stays: it tells that the item is a task, not a rule.
    Some(rest.trim_start())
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

/// A text without the checkbox of a task list at its start.
pub fn without_checkbox(text: &str) -> &str {
    CHECKBOX.find(text).map_or(text, |m| &text[m.end()..])
}

/// The same rule written with small differences gives the same key, so a
/// rule found in two files is suggested once.
pub fn key(text: &str) -> String {
    let kept: String = without_checkbox(text)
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
    /// What the rule tells about its code, for the sentence being read.
    context: code::ContextCell,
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
        Text {
            s,
            codes,
            quotes,
            context: Default::default(),
        }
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
    PASS_TO = r"{NEG}\s+(?:use|using|pass|passing|add|adding)\s+(?:the\s+)?(\S+)(?:\s+(?:flag|option))?\s+(?:to|with)\s+(.+?){FILL_COMMAND}";
    VALUE = r"{NEG}\s+{EDIT}\s+(?:the\s+)?(.+?)(?:\s+(?:values?|fields?|keys?|settings?|constants?|variables?))?{FILL_FILE}(?:\s+(?:in|inside)\s+(?:the\s+)?(.+?))?{FILL_FILE}";
    VALUE_FIRST = r"(?:the\s+)?(.+?)\s+(?:(?:comes?\s+from|(?:is|are)\s+(?:set|generated|derived|computed|managed|written|bumped|updated|changed)\s+(?:by|from|in|with))\s+[^,.;]+?|(?:is|are)\s+[a-z]+-(?:derived|generated|managed|computed|set)){SEP}{NEG}\s+{EDIT}{OBJECT}{FILL_FILE}(?:\s+(?:in|inside)\s+(?:the\s+)?(.+?))?{FILL_FILE}";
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
    IMPORT = r"(?:{NEG}\s+(?:import|importing)\s+(?:anything\s+)?(?:from\s+)?|no\s+imports?\s+(?:of|from)\s+)(.+?)";
    NOT_PROGRAM = r".+?(?:\s*\(\s*not\s+([^()]+?)\s*\)|,\s*not\s+(.+?))";
    CODE = r"(?:{NEG}\s+(?:(?:use|using|call|calling|add|adding|write|writing|leave|leaving|introduce|introducing|commit|committing|ship|shipping|keep|keeping|put|putting|rely\s+on|relying\s+on)\s+)?|no\s+)(?:the\s+|an?\s+)?(.+?)";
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
    "work",
    "stay",
    "close",
    "filter",
    "convert",
    "clear",
    "delegate",
    "replace",
    "copy",
    "send",
    "pass",
    "validate",
    "escape",
    "refactor",
    "extract",
    "migrate",
    "retry",
    "translate",
    "define",
    "declare",
    "register",
    "bump",
    "sanitize",
    "encrypt",
    "notify",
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

/// Tells if a text refers to the rule before it. "This branch" or "this
/// repo", as in "Work on this branch only", names a place and not the rule.
fn refers_back(s: &str) -> bool {
    static PLACE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bthis\s+(?:branch|repo|repository|project|codebase|workspace|machine)\b")
            .expect("valid pattern")
    });
    BACK_REFERENCE.is_match(&PLACE.replace_all(s, ""))
}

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
    classify_in(raw, Langs::default())
}

/// Tells if a rule text can be checked, with the languages that its file
/// names, for a rule about code that names none.
pub fn classify_in(raw: &str, file_langs: Langs) -> Verdict {
    let checkbox = CHECKBOX.is_match(raw);
    let raw = without_checkbox(raw);
    if !checkbox {
        if let Some(suggestion) = agent::suggestion(raw) {
            return Verdict::Check(suggestion);
        }
        if let Some(suggestion) = root::suggestion(raw) {
            return Verdict::Check(suggestion);
        }
    }
    // "No loadScripts" names code, as a name with a capital letter inside,
    // after small letters, is code.
    let marked = NO_CAMEL.replace(raw, "$1`$2`");
    let text = Text::new(&marked);
    // A language at the start, like "In TypeScript,", and "outside tests"
    // are not conditions for a rule about code, so they are read apart. The
    // sentence can then give only a rule about code.
    let mut code_only = Vec::new();
    let mut tests = Vec::new();
    // "No X" in a sentence that describes a named file or class, as in
    // "`Cart` knows nothing about the page: no `useMemo`", tells a fact.
    let mut facts = Vec::new();
    let mut raw_sentences: Vec<String> = Vec::new();
    for sentence in text.s.split(PART).flat_map(split_sentences) {
        let fact = describes_code(sentence, &text);
        for s in clauses(sentence.to_string()) {
            let s = strip_only(&s);
            let s = s.as_str();
            let lead = code::strip_lang_lead(s);
            let s = lead.unwrap_or(s);
            let without_tests = code::strip_tests(s);
            code_only.push(lead.is_some() || without_tests.is_some());
            tests.push(without_tests.is_some());
            facts.push(fact && NO_WORD.is_match(s));
            raw_sentences.push(without_tests.unwrap_or_else(|| s.to_string()));
        }
    }
    let item_langs = code::named(raw, false);
    let langs = if item_langs.is_empty() {
        file_langs
    } else {
        item_langs
    };
    let sentences: Vec<&str> = raw_sentences.iter().map(|s| strip_lead(s)).collect();
    let Some(first) = sentences.first() else {
        return Verdict::NotARule;
    };
    if !sentences.iter().any(|s| is_rule(s))
        && !facts.contains(&true)
        && !agent::names_an_agent(raw)
    {
        return Verdict::NotARule;
    }
    let conditional: Vec<bool> = sentences
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let rule = before_reason(s);
            if i > 0 && tells_result(s) {
                return false;
            }
            CONDITION.is_match(rule) || (i == 0 && PERMISSION.is_match(s))
        })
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
        .any(|(s, &cond)| cond && (!starts_instruction(s) || refers_back(s)))
        || raw_sentences.iter().any(|s| starts_with_place(s));
    // Each clause can give a rule. One rule of each type is kept, the first.
    let mut found: Vec<Suggestion> = Vec::new();
    if !exception && !limited {
        let each = (0..sentences.len()).filter_map(|i| {
            if conditional[i] || facts[i] {
                return None;
            }
            text.context.set(code::Context {
                langs,
                tests: tests[i],
            });
            // A rule can be written over two sentences, like "x is
            // generated. Do not edit it." A next sentence that tells what to
            // do, as in "Edit the schema and run `x`", is not a part of it.
            let mut found = suggest(sentences[i], &text);
            if found.is_empty() {
                if let Some(next) = sentences
                    .get(i + 1)
                    .filter(|next| !conditional[i + 1] && !facts[i + 1] && !positive(next))
                {
                    found = suggest(&format!("{} {next}", sentences[i]), &text);
                }
            }
            found.retain(|found| {
                let tests_left_out = found
                    .scope
                    .as_ref()
                    .is_some_and(|scope| !scope.except_files.is_empty());
                let fits = !code_only[i] || found.kind == CODE_TEXT;
                fits && tests_left_out == tests[i]
            });
            Some(found)
        });
        for suggestion in each.flatten() {
            if !found.iter().any(|f| f.kind == suggestion.kind) {
                found.push(suggestion);
            }
        }
    }
    // A text that gives no check is judged as a whole. Only then, so that a
    // text that gives a check always gives the same check.
    match found.len() {
        0 if text.s.chars().count() > LONG && !starts_instruction(first) => Verdict::NotARule,
        0 if checkbox || task_entry(&text.s) => Verdict::NotARule,
        0 if !tells_what_to_do(&text) && !agent::names_an_agent(raw) => Verdict::NotARule,
        0 => Verdict::Judgment,
        1 => found.pop().map_or(Verdict::Judgment, Verdict::Check),
        _ => Verdict::Checks(found),
    }
}

/// Tells if a sentence after the rule only tells what breaking it does, as
/// in "It strips the app group, so every test dies before it starts". A word
/// like "before" after the result is then a part of the result, not a
/// condition of the rule.
fn tells_result(s: &str) -> bool {
    static RESULT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:so|then|breaks?|broke|fails?|failed|crash(?:es)?|crashed|dies|died|hangs?|corrupts?|wipes?|floods?|clash(?:es)?|leaks?|loses?|lost|times\s+out)\b")
            .expect("valid pattern")
    });
    let rule = before_reason(s);
    let Some(condition) = CONDITION.find(rule) else {
        return false;
    };
    !starts_instruction(s)
        && !PERMISSION.is_match(s)
        && !EXCEPTION.is_match(s)
        && RESULT.is_match(&rule[..condition.start()])
}

static NO_CAMEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\s*(?:[Nn]o|NO)\s+)([a-z]{2,}(?:[A-Z][a-z0-9]+)+)\b").expect("valid pattern")
});

/// A checkbox of a task list, as in "[x] Add the settings page".
static CHECKBOX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\[[ xX]\]\s+").expect("valid pattern"));

/// An issue number at the start, as in "042 search field loses focus" or
/// "#231 dark mode". A short number is more often a count, as in "80
/// columns".
static ISSUE_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:#[0-9]+|0[0-9]+|[0-9]{3,})\s*(?:\[|[A-Za-z])").expect("valid pattern")
});

/// A number that is a limit, as in "120 characters per line at most".
static LIMIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:at\s+most|at\s+least|max(?:imum)?|min(?:imum)?|per|or\s+(?:less|fewer|more)|limit)\b")
        .expect("valid pattern")
});

/// What tells the state of one piece of work: a status in brackets, a link
/// to an issue in brackets, a dependency, a dated status or a summary like
/// "All shipped".
static WORK_STATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)[\[(]\s*(?:done|open|closed|fixed|todo|to\s+do|wip|in\s+progress|blocked|review|in\s+review|wontfix|won't\s+fix|shipped|merged|landed|dropped|cancell?ed|paused|on\s+hold|[0-9]{4}-[0-9]{2}-[0-9]{2})\s*[\])]",
        r"|\[\s*\[?#[0-9]+",
        r"|[\[(][^\[\]()]*\b[0-9]{4}-[0-9]{2}-[0-9]{2}\b[^\[\]()]*[\])]",
        r"|\b(?:blocks|blocked|depends|waits|waiting)\s+(?:on|by|for)\s*:",
        r"|\b(?:filed|opened|closed|fixed|shipped|done|merged|landed|reported|status|updated|resolved|started|cancell?ed)\W{0,3}(?:on\s+)?[0-9]{4}-[0-9]{2}-[0-9]{2}",
        r"|^(?:all|everything|nothing)\s+(?:is\s+|are\s+)?(?:shipped|done|open|closed|merged|landed|fixed)\b",
    ))
    .expect("valid pattern")
});

/// Tells if a text is an entry of an issue list or a task list. Such an
/// entry is about one piece of work, so an instruction in it, like "Must
/// land before 051", is for this work only.
fn task_entry(s: &str) -> bool {
    // "Build order (checked 2026-03-01): take 31" is a plan from that day.
    static DATED_LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^[^:()\[\]]{1,40}[(\[][^()\[\]]*\b[0-9]{4}-[0-9]{2}-[0-9]{2}\b[^()\[\]]*[)\]]\s*:",
        )
        .expect("valid pattern")
    });
    if (ISSUE_START.is_match(s) && !LIMIT.is_match(s)) || DATED_LABEL.is_match(s) {
        return true;
    }
    // "Mark an entry [done] only when its test passes" is a rule. A first
    // sentence with "cannot" or "should" in it, as in "Menu cannot be opened
    // twice [done]", is the title of the work.
    let first = split_sentences(s)
        .first()
        .map_or("", |first| strip_lead(first));
    // "Build order (checked 2026-03-01): take 31" starts with a label.
    let first = first.split_once(": ").map_or(first, |(_, rest)| rest);
    WORK_STATE.is_match(s) && !starts_instruction(first) && !YOU_MUST.is_match(first)
}

/// The start of a report of the past, as in "Based on the March numbers" or
/// "Last year we moved". Its conclusion is for this report only. "Taken
/// from" is a report only with a date or a number, as in "Taken from the
/// 2026-02-10 survey", and not in "Taken from the shared kit: never edit".
static REPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:based\s+on|according\s+to|as\s+of|last\s+(?:week|month|year|quarter|sprint)|in\s+(?:19|20)[0-9]{2}\b|yesterday|(?:taken|sourced)\s+from\b.*[0-9])")
        .expect("valid pattern")
});

/// Tells if a text has a sentence that tells what to do. A fact, a report of
/// the past and a list of features do not.
fn tells_what_to_do(text: &Text) -> bool {
    static IN_IT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^no\s.*\b(?:in|inside|from|of)\s+(?:it|them|there)\b")
            .expect("valid pattern")
    });
    static FACT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:is|are|was|were|has|have|had)\b").expect("valid pattern")
    });
    let sentences: Vec<&str> = text.s.split(PART).flat_map(split_sentences).collect();
    sentences.iter().enumerate().any(|(n, &sentence)| {
        if REPORT.is_match(sentence) || titles_a_description(sentence) || cannot_fact(sentence) {
            return false;
        }
        // "`tools/demo/` builds a copy. No Go in it and none of it is
        // released." tells what is in the folder. "No hand edits in it" alone
        // can be a rule for it.
        let in_it = IN_IT.is_match(sentence.trim()) && FACT.is_match(sentence);
        if n > 0 && in_it && describes_code(sentences[n - 1], text) {
            return false;
        }
        // "Pure Go, no cgo, runs on Linux" lists the features of a project,
        // and "`src/clock.ts` is pure: no globals" describes a file. "No cgo"
        // and "no globals" are facts. "Pure Go, no cgo" alone can be a rule
        // for the text, as "short sentences, no slang" is.
        let features = describes_code(sentence, text)
            || sentence
                .split([',', ':', ';'])
                .skip(1)
                .any(starts_with_fact_verb);
        clauses(sentence.to_string())
            .iter()
            .enumerate()
            .any(|(i, clause)| {
                let stripped = strip_lead(clause);
                // Not first, or after a label as in "is pure: no globals".
                let inside = i > 0 || stripped.len() < clause.trim().len();
                let feature = NO_START.is_match(stripped) && inside && features;
                is_rule(stripped) && !states_fact(stripped) && !feature
            })
    })
}

/// Tells if a sentence is a title before a description of a command or a
/// file, as in "Store pictures: `npm run pictures` makes 5 for each
/// language". The first word of the title can look like a verb.
fn titles_a_description(sentence: &str) -> bool {
    static TITLED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"^([^:{MARK_OPEN}]{{1,40}}):\s*{MARK_OPEN}c[0-9]+{MARK_CLOSE}\s+(\S+)"
        ))
        .expect("valid pattern")
    });
    // In "`.map` files must be left out" the word after the code span is
    // what the code span names.
    const NOUNS: &[&str] = &[
        "files",
        "folders",
        "directories",
        "tests",
        "classes",
        "types",
        "keys",
        "names",
        "scripts",
        "modules",
        "packages",
        "imports",
        "functions",
        "methods",
        "values",
        "fields",
        "tags",
        "branches",
        "commits",
        "paths",
        "assets",
        "images",
        "strings",
        "calls",
        "errors",
        "logs",
        "options",
        "flags",
        "settings",
        "rules",
        "entries",
        "lines",
        "comments",
        "docs",
    ];
    static INSTRUCTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:must|never|always|should|shouldn't|do\s+not|don't)\b")
            .expect("valid pattern")
    });
    if INSTRUCTION.is_match(sentence) {
        return false;
    }
    TITLED.captures(sentence.trim()).is_some_and(|caps| {
        let title_words = caps
            .get(1)
            .map_or(0, |m| m.as_str().split_whitespace().count());
        title_words <= 3
            && caps.get(2).is_some_and(|verb| {
                let verb = verb.as_str();
                starts_with_fact_verb(verb) && !NOUNS.contains(&verb.to_lowercase().as_str())
            })
    })
}

/// Tells if a sentence tells what a thing cannot do and what follows from
/// it, as in "The cache cannot hold more than 50 images, so old ones drop
/// first". "API keys cannot be stored in the repository" has no such
/// consequence and is a rule.
fn cannot_fact(sentence: &str) -> bool {
    static SO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i),\s*so\s+(.+)$").expect("valid pattern"));
    let Some(caps) = SO.captures(sentence) else {
        return false;
    };
    let (Some(all), Some(after)) = (caps.get(0), caps.get(1)) else {
        return false;
    };
    let before = &sentence[..all.start()];
    let modals: Vec<String> = MODAL
        .captures_iter(before)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_lowercase()))
        .collect();
    !modals.is_empty()
        && modals.iter().all(|m| m == "cannot" || m == "can't")
        && !YOU_MUST.is_match(before)
        && !starts_instruction(before)
        && !is_rule(after.as_str())
}

static NO_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^no\s").expect("valid pattern"));

/// Tells if a text starts with a verb that tells a fact about a subject
/// that it leaves out, as in "runs on Linux", "kept for the audit" or "not
/// tied to one shell".
fn starts_with_fact_verb(part: &str) -> bool {
    let mut words = part.split_whitespace().map(str::to_lowercase);
    let mut word = words.next().unwrap_or_default();
    let not = word == "not";
    if not {
        word = words.next().unwrap_or_default();
    }
    let min = if not { 3 } else { 4 };
    let participle =
        (word.len() > min && word.ends_with("ed") && !ED_VERBS.contains(&word.as_str()))
            || PARTICIPLES.contains(&word.as_str());
    let third_person = word.len() > 3
        && word.ends_with('s')
        && !word.ends_with("ss")
        && !word.ends_with("us")
        && word.chars().all(|c| c.is_ascii_lowercase());
    participle || third_person
}

/// Tells if a text that starts with "No" or "All" tells what is, as in "No
/// desktop issue carries the label" or "All entries keep their numbers",
/// and not what to do, as in "No magic numbers in the code".
fn states_fact(s: &str) -> bool {
    static START: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:no|all|none|nothing|nobody)\b").expect("valid pattern")
    });
    static NO_LONGER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^no\s+longer\b").expect("valid pattern"));
    const DETERMINERS: &[&str] = &[
        "the", "a", "an", "their", "its", "our", "your", "my", "his", "her", "this", "that",
        "these", "those", "any", "each", "every",
    ];
    const NOT_VERBS: &[&str] = &[
        "in", "on", "to", "of", "for", "from", "with", "without", "into", "inside", "outside",
        "under", "over", "at", "by", "through", "across", "about", "after", "before", "than",
        "like", "per", "via", "between", "against", "within", "around", "and", "or", "but", "not",
        "as", "all", "no", "when", "if", "unless", "until",
    ];
    if !START.is_match(s) || MODAL.is_match(s) || YOU_MUST.is_match(s) {
        return false;
    }
    if NO_LONGER.is_match(s) {
        return true;
    }
    // Only the first clause: in "No `x` in the server, use the logger" the
    // verb is for a second clause.
    let first = s.split([',', ';', ':']).next().unwrap_or_default();
    let words: Vec<String> = first
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric() && c != MARK_OPEN && c != MARK_CLOSE)
                .to_lowercase()
        })
        .collect();
    // A verb is found before a determiner or a code span, as in "carries
    // the", or as a form of "be" or "have".
    words.iter().enumerate().skip(1).any(|(i, word)| {
        let object = DETERMINERS.contains(&word.as_str()) || word.starts_with(MARK_OPEN);
        let before = &words[i - 1];
        let verb_before = i >= 2
            && before.chars().all(|c| c.is_alphabetic())
            && !NOT_VERBS.contains(&before.as_str());
        (object && verb_before)
            || ["is", "are", "was", "were", "has", "have", "had"].contains(&word.as_str())
    })
}

static NEGATIVE_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:no|never|don't|dont|do\s+not|avoid|(?:you\s+|we\s+)?(?:must|should)\s+(?:not|never))\b")
        .expect("valid pattern")
});

static NO_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bno\b").expect("valid pattern"));

/// Tells if a text tells what to do, and not what not to do.
fn positive(s: &str) -> bool {
    let s = s.trim();
    starts_instruction(s) && !NEGATIVE_START.is_match(s)
}

/// Tells if a sentence describes a named file, class or function, as in
/// "`Cart` (`src/Cart.tsx`) knows nothing about the page" or "`lib/a.R`
/// holds old names". Its subject is a code span and its verb tells a fact.
fn describes_code(sentence: &str, text: &Text) -> bool {
    static SUBJECT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)^(?:the\s+|this\s+|our\s+)?{MARK_OPEN}c([0-9]+){MARK_CLOSE}(?:\s+(?:class|file|module|function|method|component|hook|type|struct|trait|script|helper|service|view|screen|page|package|crate|folder|directory))?(?:\s*\([^()]*\))?(?:\s+(?:class|file|module|function|method|component|hook|type|struct|trait|script|helper|service|view|screen|page|package|crate|folder|directory))?\s+(\S+)"
        ))
        .expect("valid pattern")
    });
    let Some(caps) = SUBJECT.captures(sentence.trim()) else {
        return false;
    };
    // A program, as in "`npm` is not allowed here", is not described.
    let code = caps
        .get(1)
        .and_then(|n| n.as_str().parse::<usize>().ok())
        .and_then(|n| text.codes.get(n))
        .map_or("", String::as_str);
    if PROGRAMS.contains(&code.split_whitespace().next().unwrap_or_default()) {
        return false;
    }
    let verb = caps.get(2).map_or("", |m| m.as_str()).to_lowercase();
    let verb = verb.trim_matches(|c: char| !c.is_alphanumeric());
    COPULAS.contains(&verb)
        || ["has", "have", "holds", "keeps", "knows", "does", "only"].contains(&verb)
        || (verb.len() > 3 && verb.ends_with('s') && !verb.ends_with("ss"))
}

/// A sentence without the part that tells what to use, like "ES modules
/// only" in "Never use `require()`, ES modules only". This part is not a
/// condition of the rule.
fn strip_only(sentence: &str) -> String {
    static ONLY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:^|,\s*|;\s*|\s*\()([^,;()]+?)\s+only\s*\)?[.!]?$")
            .expect("valid pattern")
    });
    let Some(caps) = ONLY.captures(sentence) else {
        return sentence.to_string();
    };
    let (Some(all), Some(part)) = (caps.get(0), caps.get(1)) else {
        return sentence.to_string();
    };
    // Only a short name, like "ES modules": "it is for the old app only"
    // allows what the rule forbids.
    let words: Vec<String> = part
        .as_str()
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    const NOT_A_NAME: &[&str] = &[
        "it", "it's", "they", "this", "that", "is", "are", "was", "be", "for", "in", "on", "at",
        "when", "if", "with", "to", "by", "from",
    ];
    if words.len() > 3 || words.iter().any(|w| NOT_A_NAME.contains(&w.as_str())) {
        return sentence.to_string();
    }
    if all.start() == 0 && starts_instruction(part.as_str()) {
        // "Use pnpm only" is the rule itself.
        return part.as_str().to_string();
    }
    sentence[..all.start()].to_string()
}

/// The clauses of a sentence that each forbid something, as in "No `any`,
/// no `console.log`" or "Strict typing - no `any`". A place at the end, as
/// in "in code or docs", is for each clause. A condition is only for its
/// own clause.
fn clauses(sentence: String) -> Vec<String> {
    static SEPARATOR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[;,]\s*(?:and\s+|but\s+|or\s+)?|\s+-{1,2}\s+|\s*[\x{2014}\x{2013}]\s*")
            .expect("valid pattern")
    });
    static FORBIDS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:no|never|don't|do\s+not|avoid)\s").expect("valid pattern")
    });
    static AND_THEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\s+and\s+").expect("valid pattern"));
    static PLACE_END: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s+(?:in|inside|within|across|throughout)\s+[^,;()]+$")
            .expect("valid pattern")
    });
    // "Never" before a participle, as in "never held for a release", tells a
    // fact. "Run" is also a verb that tells what to do, as in "and never run
    // `x`".
    let forbids = |rest: &str| {
        FORBIDS.is_match(rest)
            && !(rest.to_lowercase().starts_with("never ")
                && rest.split_whitespace().nth(1).is_none_or(|verb| {
                    let verb = verb.to_lowercase();
                    verb != "run" && !is_base_verb(&verb)
                }))
    };
    let mut parts = Vec::new();
    let mut start = 0;
    for m in SEPARATOR.find_iter(&sentence) {
        let semicolon = m.as_str().starts_with(';');
        // "No" in brackets is only for the words in these brackets.
        let before = &sentence[..m.start()];
        let in_brackets = before.matches('(').count() > before.matches(')').count();
        if m.start() > start && !in_brackets && (semicolon || forbids(&sentence[m.end()..])) {
            parts.push(sentence[start..m.start()].to_string());
            start = m.end();
        }
    }
    // "Do not edit `a.lock` and run `make lock` after a change": what comes
    // after "and" with a verb that is not negative is what the user wants,
    // with its own condition.
    let mut more = Vec::new();
    let mut from = 0;
    let rest = sentence[start..].to_string();
    for m in AND_THEN.find_iter(&rest) {
        let clause = &rest[from..m.start()];
        if FORBIDS.is_match(clause.trim_start())
            && clause.split_whitespace().count() > 2
            && positive(&rest[m.end()..])
        {
            more.push(clause.to_string());
            from = m.end();
        }
    }
    if from > 0 {
        parts.extend(more);
        start += from;
    }
    if start == 0 {
        return vec![sentence];
    }
    parts.push(sentence[start..].to_string());
    let tail = parts
        .last()
        .and_then(|last| PLACE_END.find(last).map(|m| last[m.start()..].to_string()));
    if let Some(tail) = tail.filter(|tail| !CONDITION.is_match(tail)) {
        let n = parts.len() - 1;
        for part in &mut parts[..n] {
            if forbids(part) && !PLACE_END.is_match(part) {
                part.push_str(&tail);
            }
        }
    }
    parts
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

/// What each new thing needs, as in "A new screen needs a snapshot test".
static REQUIREMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:each|every|any|all|a\s+new|new)\s[^,;:]*?\b(?:needs?|requires?)\b")
        .expect("valid pattern")
});

/// A label that names a norm, as in "Acceptance for a new parser: two
/// green builds".
static NORM_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:acceptance|requirements?|conventions?|policy|rules?|standards?|definition\s+of\s+done|done\s+when)\b[^:]*:\s*\S")
        .expect("valid pattern")
});

static WHY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:since|because)\b").expect("valid pattern"));

/// Tells if a sentence tells to do or not to do something, and not only a
/// fact.
fn is_rule(s: &str) -> bool {
    let s = s.trim();
    if s.ends_with(':') {
        return false;
    }
    if starts_instruction(s) || YOU_MUST.is_match(s) || WE_USE.is_match(s) || names_a_choice(s) {
        return true;
    }
    if REQUIREMENT.is_match(s) || NORM_LABEL.is_match(s) {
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
        // "since printed codes cannot be corrected" tells why.
        if WHY.is_match(before) {
            return false;
        }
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
        // "must run" tells what to do, and "has never run" tells a fact.
        let verb = verb.as_str().to_lowercase();
        let run = verb == "run" && !["has", "have", "had"].contains(&word_before.as_str());
        place_ok && (run || is_base_verb(&verb))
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
type Found = (&'static str, Vec<String>, String, Option<CodeScope>);

fn suggest(sentence: &str, text: &Text) -> Vec<Suggestion> {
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
        .map(|end| suggest_rule(trim_end(&scope[..end]), text))
        .find(|found| !found.is_empty())
        .unwrap_or_default()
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

fn suggest_rule(scope: &str, text: &Text) -> Vec<Suggestion> {
    // These forms hold signs that end a rule elsewhere, so they are read
    // before the rest is cut. "Use x (never y)" is read before the notes in
    // brackets are cut.
    let value = VALUE_FIRST
        .captures(scope)
        .and_then(|caps| values(&caps[1], caps.get(2).map(|m| m.as_str()), text));
    let found = if let Some(found) = value {
        Some((scope, Some(found)))
    } else if let Some(caps) = USE_NEVER.captures(scope) {
        Some((scope, not_this(&caps[2], scope, text)))
    } else if let Some(found) = not_program(scope, text) {
        Some((scope, Some(found)))
    } else if let Some(caps) = GENERATED.captures(scope) {
        Some((scope, generated(&caps, text)))
    } else {
        LIVES_IN
            .captures(scope)
            .map(|caps| (scope, lives_in(&caps[1], text)))
    };
    let found: Vec<(String, Found)> = match found {
        Some((rule, found)) => found.map(|f| (rule.to_string(), f)).into_iter().collect(),
        None => {
            let scope = &note_before_place(scope);
            let rule = trim_end(
                REST.find(scope)
                    .map_or(scope.as_str(), |m| &scope[..m.start()]),
            );
            match find(rule, text) {
                Some(found) => vec![(rule.to_string(), found)],
                None => each_part(rule, text),
            }
        }
    };
    found
        .into_iter()
        .map(|(rule, found)| suggestion(&rule, found, text))
        .collect()
}

/// A rule with a note in brackets before its place, as in "Do not add `x`
/// (or `y`) to project files": the place decides the files, so it stays.
/// A note with "or" adds a part to the list.
fn note_before_place(scope: &str) -> String {
    static NOTE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s*\(\s*(?:(or|nor)\s+)?([^()]*?)\s*\)(\s+(?:in|to|into|inside|within|under|for|from)\s)")
            .expect("valid pattern")
    });
    NOTE.replace(scope, |caps: &regex::Captures| match caps.get(1) {
        Some(_) => format!(" or {}{}", &caps[2], &caps[3]),
        None => caps[3].to_string(),
    })
    .into_owned()
}

/// "Bun 1.2 (not npm)" or "pnpm, not yarn": only a known program counts.
fn not_program(scope: &str, text: &Text) -> Option<Found> {
    let caps = NOT_PROGRAM.captures(scope)?;
    let program = caps.get(1).or_else(|| caps.get(2))?;
    if ABOUT_CODE.is_match(scope) {
        return import_only(program.as_str(), scope, text);
    }
    // "Uses `useStore`, not `createStore`" is a choice of code.
    commands_found(program.as_str(), true, text).or_else(|| {
        USES_CODE
            .is_match(scope)
            .then(|| code::found(program.as_str(), text))?
    })
}

/// A choice of the project, written with "uses", as in "The app uses x".
static USES_CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:the|this|our)\s+\w+(?:\s+\w+)?\s+)?uses\s").expect("valid pattern")
});

/// Words that tell that a choice is about code, as in "import from `x`,
/// not `jest`" or "the `vitest` module, not `jest`": what comes after "not"
/// is then not a command.
static ABOUT_CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:import(?:s|ed|ing)?|require[sd]?|requiring|extends?|extending|inherit(?:s|ing)?|modules?|packages?|types?|apis?|librar(?:y|ies)|class(?:es)?|sdks?|crates?|dependenc(?:y|ies))\b")
        .expect("valid pattern")
});

/// An import of what comes after "not", when the verb is an import and the
/// language is clear. Any other choice about code needs human judgment.
fn import_only(list: &str, rule: &str, text: &Text) -> Option<Found> {
    static IMPORT_VERB: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:import(?:s|ed|ing)?|require[sd]?|requiring)\b")
            .expect("valid pattern")
    });
    if !IMPORT_VERB.is_match(rule) {
        return None;
    }
    code::import_found(list, text)
}

/// What "use x, not y" forbids: the command y, or the code y.
fn not_this(list: &str, rule: &str, text: &Text) -> Option<Found> {
    if ABOUT_CODE.is_match(rule) {
        return import_only(list, rule, text);
    }
    commands_found(list, true, text).or_else(|| code::found(list, text))
}

/// Tells if a text is a choice like "Bun (not npm)", where what comes after
/// "not" is a known program or a code span.
fn names_a_choice(s: &str) -> bool {
    let Some(caps) = NOT_PROGRAM.captures(s.trim().trim_end_matches(['.', '!'])) else {
        return false;
    };
    let Some(after) = caps.get(1).or_else(|| caps.get(2)) else {
        return false;
    };
    // "Uses `async` and `await`, not callbacks" is a choice of the project,
    // written without its subject.
    static USES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(?:uses|prefers)\s").expect("valid pattern"));
    if USES.is_match(s.trim()) {
        return true;
    }
    LIST.split(after.as_str()).all(|part| {
        let first = part.split_whitespace().next().unwrap_or_default();
        first.starts_with(MARK_OPEN) || PROGRAMS.contains(&first.to_lowercase().as_str())
    })
}

/// A rule that forbids a list of things of more than one type, as in "Do
/// not use `--no-verify` or `@ts-ignore`": one rule for each type, with the
/// parts of this type. A part that is not clear is left out.
fn each_part(rule: &str, text: &Text) -> Vec<(String, Found)> {
    let Some(list) = CODE.captures(rule).and_then(|caps| caps.get(1)) else {
        return Vec::new();
    };
    let prefix = &rule[..list.start()];
    let list = list.as_str();
    // "including through `bin/tf`" is a note about the list, not a part.
    let list = NOTE.find(list).map_or(list, |m| &list[..m.start()]);
    // "and run `x`" tells what to do: the list of forbidden things ends
    // there, with the words after it. After "or", "never" is for the new
    // verb too, and "and never run `x`" says it again.
    let cut = LIST
        .find_iter(list)
        .find(|m| m.start() > 0 && AND.is_match(m.as_str()) && positive(&list[m.end()..]));
    let list = cut.map_or(list, |m| &list[..m.start()]);
    let (things, tail) = code::split_tail(list);
    let parts: Vec<&str> = LIST
        .split(things.trim())
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 2 && cut.is_none() {
        return Vec::new();
    }
    // The parts of each type, in the order of the text.
    let mut kinds: Vec<(Vec<String>, Vec<Found>)> = Vec::new();
    // The verb of the list, as "run" in "run `x` or `y`", is for each part
    // that has none.
    let mut verb = "";
    for part in parts {
        let part = NEGATIVE_START
            .find(part)
            .map_or(part, |m| part[m.end()..].trim_start());
        let part = if part.starts_with(MARK_OPEN) && !verb.is_empty() {
            format!("{verb} {part}")
        } else {
            if !part.starts_with(MARK_OPEN) {
                verb = part.split_whitespace().next().unwrap_or_default();
            }
            part.to_string()
        };
        let Some(found) = find(&format!("{prefix}{part}{tail}"), text) else {
            continue;
        };
        match kinds.iter_mut().find(|(_, list)| list[0].0 == found.0) {
            Some((names, list)) => {
                names.push(part);
                list.push(found);
            }
            None => kinds.push((vec![part], vec![found])),
        }
    }
    kinds
        .into_iter()
        .filter_map(|(names, list)| {
            let all = format!("{prefix}{}{tail}", or_list(&names));
            if list.len() > 1 {
                // All the parts of a type in one rule, when they fit together.
                if let Some(merged) = find(&all, text).filter(|merged| merged.0 == list[0].0) {
                    return Some((all, merged));
                }
            }
            Some((all, merge(list)?))
        })
        .collect()
}

/// The rules of one type in one rule, when none has files: the patterns of
/// each, and what each looks for after the words that they share, like
/// "Replies that contain". With files, only the first rule is kept.
fn merge(list: Vec<Found>) -> Option<Found> {
    let mut list = list.into_iter();
    let (kind, mut patterns, mut looks_for, scope) = list.next()?;
    if scope.is_some() {
        return Some((kind, patterns, looks_for, scope));
    }
    for (_, more, words, _) in list {
        let shared = looks_for
            .char_indices()
            .zip(words.chars())
            .take_while(|((_, a), b)| a == b)
            .filter(|((_, a), _)| *a == ' ')
            .last()
            .map_or(0, |((at, _), _)| at + 1);
        looks_for = format!("{looks_for} or {}", &words[shared..]);
        for pattern in more {
            if !patterns.contains(&pattern) {
                patterns.push(pattern);
            }
        }
    }
    Some((kind, patterns, looks_for, None))
}

fn suggestion(rule: &str, found: Found, text: &Text) -> Suggestion {
    let (kind, patterns, looks_for, scope) = found;
    let mut label = text.restore(rule);
    if let Some(first) = label.chars().next() {
        label.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    }
    // A label made from the text of these checks would name the program
    // as `*`, or would not tell that only a changed value counts.
    let any_program = kind == FORBIDDEN_COMMAND && patterns.iter().all(|p| is_any_program(p));
    let changes = scope.as_ref().is_some_and(|scope| scope.changes);
    if label.chars().count() > MAX_LABEL || any_program || changes {
        label = short_label(kind, &patterns, &looks_for);
    }
    Suggestion {
        kind,
        patterns,
        label,
        looks_for,
        scope,
    }
}

/// A longer label is cut on a report and on the picture of the report.
const MAX_LABEL: usize = 40;

/// The label and what the check looks for, for commands that all run any
/// program, like `* --skip-cache`.
pub fn any_program_words(commands: &[String]) -> Option<(String, String)> {
    if commands.is_empty() || !commands.iter().all(|c| is_any_program(c)) {
        return None;
    }
    let options: Vec<String> = commands.iter().map(|c| c[2..].to_string()).collect();
    let looks_for = format!(
        "Bash commands that pass {} to any program",
        or_list(&options)
    );
    Some((
        short_label(FORBIDDEN_COMMAND, commands, &looks_for),
        looks_for,
    ))
}

/// A command of a check for any program, like `* --skip-cache`.
fn is_any_program(pattern: &str) -> bool {
    pattern
        .strip_prefix(crate::rules::ANY)
        .is_some_and(|rest| rest.starts_with(' '))
}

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
        FORBIDDEN_COMMAND if patterns.iter().all(|p| is_any_program(p)) => {
            let options = patterns.iter().map(|p| p[2..].to_string()).collect();
            return list("Never pass", options);
        }
        FORBIDDEN_COMMAND => return list("Never run", patterns.to_vec()),
        PROTECTED_FILES => {
            let paths = patterns
                .iter()
                .map(|p| p.strip_suffix("**").unwrap_or(p).to_string())
                .collect();
            return list("Never edit", paths);
        }
        CODE_TEXT if looks_for.contains(" that change ") => {
            let names = looks_for.rsplit(" that change ").next().unwrap_or_default();
            let names = names.split(", ").flat_map(|n| n.split(" or "));
            // The same label for the same values, whatever the length of
            // the text.
            let names: Vec<&str> = names.collect();
            return match names.as_slice() {
                [one] => format!("Never hand-edit {one}"),
                [first, rest @ ..] => {
                    format!("Never hand-edit {first} and {} more", rest.len())
                }
                [] => looks_for.to_string(),
            };
        }
        CODE_TEXT if !looks_for.contains(" that add ") => {}
        CODE_TEXT => {
            let words = looks_for.rsplit(" that add ").next().unwrap_or_default();
            let words = ["a ", "an ", "the "]
                .iter()
                .find_map(|article| words.strip_prefix(article))
                .unwrap_or(words);
            let label = format!("No {words}");
            if label.chars().count() <= MAX_LABEL {
                return label;
            }
            // The first item names the rule best.
            let first = words.split(", ").next().unwrap_or(words);
            let first = first.split(" or ").next().unwrap_or(first);
            return format!("No {first} and more");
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
            if flag == "--no-verify" {
                return Some(commands(&ALL_HOOKS));
            }
            // An option with one letter, like `-n`, means something
            // different for each program.
            return (flag.trim_start_matches('-').chars().count() > 1).then(|| any_program(&flag));
        }
        if let Some(value) = assignment(&caps[1], text) {
            return Some(any_program(value));
        }
    }
    if let Some(caps) = PASS_TO.captures(rule) {
        let option = flag(&caps[1], text).or_else(|| assignment(&caps[1], text).map(String::from));
        let programs = commands_found(&caps[2], false, text);
        if let (Some(option), Some((_, programs, _, _))) = (&option, programs) {
            let list = programs.iter().map(|p| format!("{p} {option}")).collect();
            return Some(command_list(list));
        }
        // "to buildtool", a single word that is not a known program, can be
        // a program of the project or not, so any program counts.
        if let Some(option) = option.filter(|_| is_unknown_program(&caps[2])) {
            let one_letter =
                option.starts_with('-') && option.trim_start_matches('-').chars().count() == 1;
            return (!one_letter).then(|| any_program(&option));
        }
    }
    if let Some(caps) = INSTEAD.captures(rule) {
        return not_this(&caps[2], rule, text);
    }
    if let Some(caps) = INSTEAD_FIRST.captures(rule) {
        if ABOUT_CODE.is_match(rule) {
            return None;
        }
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
    if let Some(caps) = IMPORT.captures(rule) {
        return code::import_found(&caps[1], text);
    }
    if let Some(caps) = CODE.captures(rule) {
        if let Some(found) = code::found(&caps[1], text) {
            return Some(found);
        }
    }
    if let Some(caps) = VALUE.captures(rule) {
        if let Some(found) = values(&caps[1], caps.get(2).map(|m| m.as_str()), text) {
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
            None,
        ));
    }
    if let Some(caps) = NO_THING.captures(rule) {
        if let Some(found) = thing_found(&caps[1], false, text) {
            return Some(found);
        }
        // "No Python, Electron or jQuery" is a choice of technology. It
        // forbids a command only in a code span, or when the rule names the
        // program to use, as in "Bun for everything, no Node".
        if let Some(found) = commands_found(&caps[1], true, text)
            .filter(|found| caps[1].contains(MARK_OPEN) || names_other_program(&found.1, text))
        {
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
        return with_scope(names(who)?, Some(scope?), text);
    }
    if let Some(caps) = SUBJECT.captures(rule) {
        let scope = Some(caps[1].to_string());
        let verb = caps[2].to_lowercase();
        let wanted = if verb == "mention" || verb == "reference" {
            names(&caps[3])?
        } else {
            thing(&caps[3], verb == "say", text)?
        };
        return with_scope(wanted, scope.as_deref(), text);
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

/// An option or a value that no program may get, like `* --skip-cache`.
fn any_program(option: &str) -> Found {
    (
        FORBIDDEN_COMMAND,
        vec![format!("{} {option}", crate::rules::ANY)],
        format!("Bash commands that pass {option} to any program"),
        None,
    )
}

/// A single plain word that can name a program, as in "to buildtool", and
/// that is not a known program.
fn is_unknown_program(word: &str) -> bool {
    const NOT_PROGRAMS: &[&str] = &[
        "it",
        "them",
        "this",
        "that",
        "these",
        "those",
        "me",
        "us",
        "you",
        "anyone",
        "anything",
        "everyone",
        "everything",
        "others",
        "scripts",
        "tools",
        "programs",
        "commands",
    ];
    let word = word.trim();
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
        && word.starts_with(|c: char| c.is_ascii_lowercase())
        && !NOT_PROGRAMS.contains(&word)
        && !PROGRAMS.contains(&word)
}

/// A value like `SIGNING=off`, in a code span or not.
fn assignment<'a>(word: &'a str, text: &'a Text) -> Option<&'a str> {
    static VALUE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*=[^\s=]*$").expect("valid pattern"));
    let word = text.code(word).unwrap_or(word);
    VALUE.is_match(word).then_some(word)
}

/// The configuration files of a value that must not be edited by hand,
/// when the rule names no file.
const CONFIG_FILES: &[&str] = &[
    "*.yml",
    "*.yaml",
    "*.toml",
    "*.properties",
    "*.xcconfig",
    "*.env",
    "*.ini",
    "*.cfg",
    "*.conf",
];

/// "Never hand-edit `VERSION_NAME`": a line that sets one of the values,
/// in the files that the rule names or in the configuration files. Only a
/// changed line counts, so an edit around the value is not a break.
fn values(names: &str, place: Option<&str>, text: &Text) -> Option<Found> {
    static NAME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+$").expect("valid pattern"));
    let mut found = Vec::new();
    for part in LIST.split(names.trim()) {
        let part = part.trim();
        let name = text.code(part).unwrap_or(part);
        if !NAME.is_match(name) {
            return None;
        }
        found.push(name.to_string());
    }
    let (files, place) = match place {
        Some(place) => {
            let files = files_found(place, false, text)?.1;
            let words = or_list(&files);
            (files, words)
        }
        None => (
            CONFIG_FILES.iter().map(|g| g.to_string()).collect(),
            "configuration files".to_string(),
        ),
    };
    let patterns = found
        .iter()
        .map(|name| format!(r"(?m)^\s*{name}\s*[:=].*$"))
        .collect();
    Some((
        CODE_TEXT,
        patterns,
        format!("Edits of {place} that change {}", or_list(&found)),
        Some(CodeScope {
            files,
            except_files: Vec::new(),
            everywhere: true,
            changes: true,
        }),
    ))
}

fn command_list(list: Vec<String>) -> Found {
    let looks_for = format!("Bash commands that run {}", or_list(&list));
    (FORBIDDEN_COMMAND, list, looks_for, None)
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
        LazyLock::new(|| Regex::new(r"^--?[A-Za-z0-9][A-Za-z0-9-]*$").expect("valid pattern"));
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
    // Mobile.
    "agvtool",
    "xcrun",
    "simctl",
    "fastlane",
    "adb",
    "gradlew",
    "emulator",
    "eas",
    "react-native",
    "xcodegen",
    "tuist",
    "carthage",
    "swiftlint",
    "swiftformat",
    "ktlint",
    "detekt",
    "bundletool",
    "plutil",
    "codesign",
    // Web.
    "webpack",
    "vite",
    "nuxt",
    "ng",
    "nx",
    "lerna",
    "rollup",
    "esbuild",
    "parcel",
    "playwright",
    "cypress",
    "storybook",
    "ts-node",
    "nodemon",
    "pm2",
    "wrangler",
    "supabase",
    "prisma",
    "drizzle-kit",
    "biome",
    "turbo",
    // Data.
    "dbt",
    "jupyter",
    "airflow",
    "spark-submit",
    "pyspark",
    "duckdb",
    "bq",
    "sqlcmd",
    "pg_dump",
    "pg_restore",
    "mongodump",
    "mongorestore",
    "mongo",
    "alembic",
    "liquibase",
    "flyway",
    // Cloud.
    "gsutil",
    "eksctl",
    "cdk",
    "pulumi",
    "ansible",
    "ansible-playbook",
    "sls",
    "minikube",
    "skaffold",
    "doctl",
    "flyctl",
    "terragrunt",
    "istioctl",
    "argocd",
    "kustomize",
    "aws-vault",
    "oc",
    "kubectx",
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

/// A separator of [`LIST`] with "and".
static AND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\band\b").expect("valid pattern"));

/// A note at the end of a list, as in ", including through `bin/tf`".
static NOTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i),?\s+(?:including|even|whether)\b").expect("valid pattern"));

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

/// Tells if the rule names a program that is not one of `forbidden`.
fn names_other_program(forbidden: &[String], text: &Text) -> bool {
    let program = |command: &str| {
        command
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_lowercase()
    };
    let forbidden: Vec<String> = forbidden.iter().map(|c| program(c)).collect();
    text.s.split_whitespace().any(|word| {
        let word = match text.code(word.trim_end_matches(['.', ',', ';', ':', ')'])) {
            Some(code) => program(code),
            None => word
                .trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
                .to_lowercase(),
        };
        PROGRAMS.contains(&word.as_str()) && !forbidden.contains(&word)
    })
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
        // Without an extension, `src/legacy` could be a file or a folder, so
        // both are protected.
        let clear =
            path.contains('*') || path.ends_with('/') || name.starts_with('.') || has_extension;
        if !clear && !folder {
            if code.is_none() || !path.contains('/') || path.starts_with('/') {
                return None;
            }
            found.push(path.to_string());
            found.push(format!("{path}/**"));
            continue;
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
    Some((PROTECTED_FILES, found, looks_for, None))
}

/// Forbidden texts with what they are, in words, and the type of rule they
/// go to when the rule tells no place.
struct Wanted {
    patterns: Vec<String>,
    words: String,
    default_kind: Option<&'static str>,
    /// Characters like emojis, that a rule can also forbid in code.
    characters: bool,
}

const AI_PATTERN: &str = r"(?i)\b(?:ai|claude|anthropic)\b";

fn thing_found(rest: &str, says: bool, text: &Text) -> Option<Found> {
    // "Anywhere" names no place, like a rule without one.
    static ANYWHERE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s+(?:anywhere|everywhere|ever|at\s+all|whatsoever)$")
            .expect("valid pattern")
    });
    // "Attribution to Claude" is in a commit.
    static ATTRIBUTION_TO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:any\s+)?attribution\s+(?:to|for)\s+(?:the\s+)?(.+)$")
            .expect("valid pattern")
    });
    // "Emojis in commit messages or mention Claude": the place is also for
    // the names.
    static OR_MENTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s+(?:or|and|nor)\s+(?:mention|mentioning|reference|referencing)\s+(.+)$")
            .expect("valid pattern")
    });
    let rest = ANYWHERE.replace(rest.trim(), "");
    if let Some(caps) = ATTRIBUTION_TO.captures(&rest) {
        let (who, scope) = split_scope(&caps[1]);
        let mut wanted = names(who)?;
        wanted.default_kind = Some(COMMIT_MESSAGE);
        return with_scope(wanted, scope, text);
    }
    let (rest, also) = match OR_MENTION.captures(&rest) {
        Some(caps) => {
            let at = caps.get(0).map_or(rest.len(), |m| m.start());
            (rest[..at].to_string(), Some(names(&caps[1])?))
        }
        None => (rest.into_owned(), None),
    };
    let (thing_text, scope) = split_scope(&rest);
    let mut wanted = thing(thing_text, says, text)?;
    if let Some(also) = also {
        // Names are checked only in a commit or a reply.
        wanted.characters = false;
        wanted.patterns.extend(also.patterns);
        wanted.words = format!("{} or {}", wanted.words, also.words);
        scope?;
    }
    with_scope(wanted, scope, text)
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
fn with_scope(wanted: Wanted, scope: Option<&str>, text: &Text) -> Option<Found> {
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
            } else if wanted.characters {
                // "No emojis in code or docs" is about the edits.
                let tests = text.context.get().tests;
                let scope = code::text_places(&places, tests)?;
                let place = if scope.files == ["*"] {
                    "files".to_string()
                } else {
                    or_list(&scope.files)
                };
                let looks_for = format!("Edits of {place} that add {}", wanted.words);
                return Some((CODE_TEXT, wanted.patterns, looks_for, Some(scope)));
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
    Some((kind, wanted.patterns, looks_for, None))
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
        characters: true,
    })
}

fn thing(t: &str, says: bool, text: &Text) -> Option<Wanted> {
    let t = t.trim();
    let wanted = |patterns: Vec<String>, words: String, default_kind| {
        Some(Wanted {
            patterns,
            words,
            default_kind,
            characters: false,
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
    if let Some(found) = attribution_list(t, text) {
        return Some(found);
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
    // A phrase is a rule for replies only after a verb of speech, or after
    // "the word" or "the phrase". Else only a place of the rule tells it.
    let mut spoken = true;
    for part in LIST.split(t) {
        let caps = PHRASE.captures(part.trim())?;
        let word = caps.get(1)?.as_str();
        spoken &= says || caps[0].len() > word.len() || text.quote(word).is_none();
        let phrase = text.quote(word).or_else(|| {
            // A code span is a text to look for only after a verb such as
            // "say", or when it holds only signs that people write in a
            // text, like `\u{2014}`. Signs like `:=` are code.
            let code = text.code(word)?;
            (says || (!code.chars().any(char::is_alphanumeric) && !code.is_ascii())).then_some(code)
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
        spoken.then_some(REPLY_TEXT),
    )
}

/// A list of the ways to credit an AI in a commit, like "Co-authored-by,
/// Generated by, or any AI attribution".
fn attribution_list(t: &str, text: &Text) -> Option<Wanted> {
    static GENERATED: LazyLock<Regex> = LazyLock::new(|| {
        form(
            r"generated\s+(?:by|with)(?:\s+(?:claude(?:\s+code)?|ai))?(?:\s+(?:lines?|footers?|notes?|trailers?|tags?|text))?",
        )
    });
    let parts: Vec<&str> = LIST.split(t.trim()).map(str::trim).collect();
    if parts.len() < 2 {
        return None;
    }
    let mut patterns: Vec<&str> = Vec::new();
    let mut words = Vec::new();
    for part in parts {
        let part = part.strip_prefix("any ").unwrap_or(part);
        let part = text.quote(part).or_else(|| text.code(part)).unwrap_or(part);
        let (pattern, word) = if CO_AUTHOR.is_match(part) {
            (r"(?im)^co-authored-by:", "a Co-authored-by line")
        } else if GENERATED.is_match(part) {
            (r"(?i)\bgenerated (?:by|with)\b", "Generated by")
        } else if ATTRIBUTION.is_match(part) || CO_AUTHOR.is_match(&format!("{part} line")) {
            (AI_PATTERN, "the word AI, Claude or Anthropic")
        } else {
            return None;
        };
        if !patterns.contains(&pattern) {
            patterns.push(pattern);
            words.push(word.to_string());
        }
    }
    Some(Wanted {
        patterns: patterns.into_iter().map(String::from).collect(),
        words: or_list(&words),
        default_kind: Some(COMMIT_MESSAGE),
        characters: false,
    })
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
        characters: false,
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
