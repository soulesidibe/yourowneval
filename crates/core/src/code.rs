//! Reads the code of a file without its comments and the content of its
//! strings, so that a rule about code does not count a word in a comment.
//!
//! It is a small scanner for each family of languages, not a parser. An edit
//! is a part of a file and can start inside a comment or a string, so a scan
//! can also start in these states, and it tells when the text does not fit
//! the state that it started in. When it is not clear, a check finds no
//! break: a wrong break is worse than a missed one.

use std::ops::Range;

use regex::Regex;

/// The state of the file at the start of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Code,
    /// Inside the first kind of block comment of the language.
    Comment,
    Double,
    Single,
    Backtick,
    TripleDouble,
    TripleSingle,
}

const STARTS: [Start; 7] = [
    Start::Code,
    Start::Comment,
    Start::Double,
    Start::Single,
    Start::Backtick,
    Start::TripleDouble,
    Start::TripleSingle,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Backtick {
    /// A shell command, read as code.
    Code,
    /// A raw string, as in Go.
    Raw,
    /// A string with code inside `${}`, as in JavaScript.
    Template,
    /// A name on one line, as in the test names of Kotlin.
    Name,
}

/// How a family of languages writes its comments and strings.
#[derive(Debug)]
pub struct Lang {
    line: &'static [&'static str],
    blocks: &'static [(&'static str, &'static str)],
    nested: bool,
    /// The quotes of a string that ends on the same quote.
    quotes: &'static [u8],
    backtick: Backtick,
    /// The quotes that make a string of three quotes.
    triples: &'static [u8],
    /// A `\` in a string of three quotes escapes the next character.
    triple_escapes: bool,
    /// A `/` where a value can start begins a regular expression, as in
    /// JavaScript.
    regex: bool,
    /// A string in `"` or `'` can hold a new line.
    spans: bool,
    /// A `\` in a `'` string escapes the next character.
    single_escapes: bool,
    /// A `#` starts a comment only at the start of a word.
    hash_word_start: bool,
    /// `#[` is an attribute, not a comment.
    hash_attribute: bool,
    /// Raw strings, lifetimes and character literals of Rust.
    rust: bool,
    /// The `@"` strings of C#.
    verbatim: bool,
    /// A `'` after a letter is not a quote: a part of the name, as in
    /// Haskell, or of the text, as in JSX.
    primes: bool,
}

const C_BLOCK: &[(&str, &str)] = &[("/*", "*/")];

const fn c_style() -> Lang {
    Lang {
        line: &["//"],
        blocks: C_BLOCK,
        nested: false,
        quotes: b"\"'",
        backtick: Backtick::Code,
        triples: b"",
        triple_escapes: true,
        regex: false,
        spans: false,
        single_escapes: true,
        hash_word_start: false,
        hash_attribute: false,
        rust: false,
        verbatim: false,
        primes: false,
    }
}

const fn hash_style() -> Lang {
    Lang {
        line: &["#"],
        blocks: &[],
        spans: true,
        ..c_style()
    }
}

static JAVASCRIPT: Lang = Lang {
    backtick: Backtick::Template,
    regex: true,
    // An apostrophe after a letter is in the text of JSX, as in `Don't`.
    primes: true,
    ..c_style()
};
static MARKUP_SCRIPT: Lang = Lang {
    blocks: &[("/*", "*/"), ("<!--", "-->")],
    backtick: Backtick::Template,
    regex: true,
    primes: true,
    ..c_style()
};
static C_LIKE: Lang = c_style();
static GO: Lang = Lang {
    backtick: Backtick::Raw,
    ..c_style()
};
static RUST: Lang = Lang {
    quotes: b"\"",
    nested: true,
    spans: true,
    rust: true,
    ..c_style()
};
static KOTLIN: Lang = Lang {
    nested: true,
    triples: b"\"",
    triple_escapes: false,
    backtick: Backtick::Name,
    ..c_style()
};
static SWIFT: Lang = Lang {
    nested: true,
    quotes: b"\"",
    triples: b"\"",
    backtick: Backtick::Name,
    ..c_style()
};
static SCALA: Lang = Lang {
    triples: b"\"",
    triple_escapes: false,
    backtick: Backtick::Name,
    ..c_style()
};
static DART: Lang = Lang {
    triples: b"\"'",
    ..c_style()
};
static CSHARP: Lang = Lang {
    verbatim: true,
    ..c_style()
};
static CSS: Lang = Lang {
    line: &[],
    spans: true,
    ..c_style()
};
static SCSS: Lang = Lang {
    spans: true,
    ..c_style()
};
static PHP: Lang = Lang {
    line: &["//", "#"],
    spans: true,
    hash_attribute: true,
    ..c_style()
};
static HCL: Lang = Lang {
    line: &["//", "#"],
    ..c_style()
};
static PYTHON: Lang = Lang {
    spans: false,
    triples: b"\"'",
    ..hash_style()
};
static RUBY: Lang = hash_style();
static SHELL: Lang = Lang {
    single_escapes: false,
    hash_word_start: true,
    ..hash_style()
};
static YAML: Lang = Lang {
    single_escapes: false,
    hash_word_start: true,
    primes: true,
    ..hash_style()
};
static ELIXIR: Lang = Lang {
    triples: b"\"'",
    ..hash_style()
};
static SQL: Lang = Lang {
    line: &["--"],
    spans: true,
    single_escapes: false,
    ..c_style()
};
static LUA: Lang = Lang {
    line: &["--"],
    blocks: &[("--[[", "]]")],
    spans: false,
    ..c_style()
};
static HASKELL: Lang = Lang {
    line: &["--"],
    blocks: &[("{-", "-}")],
    nested: true,
    primes: true,
    ..c_style()
};

/// The language of a file, from the extension of its name. `None` when the
/// file is not a known kind of code, like a Markdown file.
pub fn language(path: &str) -> Option<&'static Lang> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let (stem, extension) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    Some(match extension.to_ascii_lowercase().as_str() {
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => &JAVASCRIPT,
        "vue" | "svelte" | "astro" | "html" | "htm" => &MARKUP_SCRIPT,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" | "m" | "mm" | "java"
        | "groovy" | "gradle" | "zig" | "sol" | "proto" => &C_LIKE,
        "go" => &GO,
        "rs" => &RUST,
        "kt" | "kts" => &KOTLIN,
        "swift" => &SWIFT,
        "scala" | "sc" => &SCALA,
        "dart" => &DART,
        "cs" => &CSHARP,
        "css" => &CSS,
        "scss" | "less" => &SCSS,
        "php" => &PHP,
        "tf" | "hcl" => &HCL,
        "py" | "pyi" => &PYTHON,
        "rb" | "pl" | "pm" | "r" | "toml" | "cr" | "nim" | "jl" => &RUBY,
        "sh" | "bash" | "zsh" | "fish" => &SHELL,
        "yaml" | "yml" => &YAML,
        "ex" | "exs" => &ELIXIR,
        "sql" => &SQL,
        "lua" => &LUA,
        "hs" | "elm" => &HASKELL,
        _ => return None,
    })
}

/// A text read by [`scan`].
#[derive(Debug)]
pub struct Scan {
    /// The text with each byte of a comment or a string replaced by a
    /// space, and the new lines kept. It has the length of the text.
    pub code: String,
    /// The text fits the state it started in.
    pub plausible: bool,
    /// The text ends inside a string or a block comment.
    pub open: bool,
    /// The text left the state it started in at least once.
    left: bool,
    error: bool,
}

enum State {
    /// `braces` counts the open `{` inside the code of a template string.
    Code {
        braces: usize,
    },
    Line,
    Block {
        open: &'static str,
        close: &'static str,
        depth: usize,
    },
    Str {
        quote: u8,
        triple: bool,
    },
    RustRaw {
        hashes: usize,
    },
    Verbatim,
    RawBacktick,
    Template,
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Reads `text` as code of `lang` that starts in the state `start`.
pub fn scan(text: &str, lang: &Lang, start: Start) -> Scan {
    read(text, lang, start, false)
}

/// Reads `text` as [`scan`] does. With `whole`, the text is a whole file,
/// so its start is known and a line that does not fit is only a line in
/// doubt, not a sign of another start.
fn read(text: &str, lang: &Lang, start: Start, whole: bool) -> Scan {
    let bytes = text.as_bytes();
    let n = bytes.len();
    let mut out: Vec<u8> = Vec::with_capacity(n);
    let mask = |out: &mut Vec<u8>, part: &[u8]| {
        out.extend(part.iter().map(|&b| if b == b'\n' { b'\n' } else { b' ' }));
    };
    let mut stack = vec![State::Code { braces: 0 }];
    let first = match start {
        Start::Code => None,
        Start::Comment => lang.blocks.first().map(|&(open, close)| State::Block {
            open,
            close,
            depth: 1,
        }),
        Start::Double => lang.quotes.contains(&b'"').then_some(State::Str {
            quote: b'"',
            triple: false,
        }),
        Start::Single => lang.quotes.contains(&b'\'').then_some(State::Str {
            quote: b'\'',
            triple: false,
        }),
        Start::Backtick => match lang.backtick {
            Backtick::Code | Backtick::Name => None,
            Backtick::Raw => Some(State::RawBacktick),
            Backtick::Template => Some(State::Template),
        },
        Start::TripleDouble => lang.triples.contains(&b'"').then_some(State::Str {
            quote: b'"',
            triple: true,
        }),
        Start::TripleSingle => lang.triples.contains(&b'\'').then_some(State::Str {
            quote: b'\'',
            triple: true,
        }),
    };
    match first {
        Some(state) => stack.push(state),
        None if start != Start::Code => {
            return Scan {
                code: String::new(),
                plausible: false,
                open: false,
                left: false,
                error: true,
            };
        }
        None => {}
    }
    let mut left = start == Start::Code;
    let mut error = false;
    // The places of the lines in doubt: their matches do not count.
    let mut doubts: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < n {
        let b = bytes[i];
        let rest = &bytes[i..];
        let depth = stack.len();
        let raw = if lang.rust && matches!(b, b'r' | b'b') && (i == 0 || !is_ident(bytes[i - 1])) {
            rust_raw(rest)
        } else {
            None
        };
        let Some(top) = stack.last_mut() else {
            break;
        };
        // How many bytes this step reads, and whether they are code.
        let (step, code, next): (usize, bool, Option<Option<State>>) = match top {
            State::Code { braces } => {
                if let Some(&(open, close)) = lang
                    .blocks
                    .iter()
                    .find(|(open, _)| rest.starts_with(open.as_bytes()))
                {
                    (
                        open.len(),
                        false,
                        Some(Some(State::Block {
                            open,
                            close,
                            depth: 1,
                        })),
                    )
                } else if let Some(line) = lang.line.iter().find(|line| {
                    rest.starts_with(line.as_bytes())
                        && !(line.starts_with('#')
                            && ((lang.hash_attribute && rest.get(1) == Some(&b'['))
                                || (lang.hash_word_start
                                    && i > 0
                                    && !bytes[i - 1].is_ascii_whitespace())))
                }) {
                    (line.len(), false, Some(Some(State::Line)))
                } else if lang.triples.contains(&b)
                    && rest.len() >= 3
                    && rest[1] == b
                    && rest[2] == b
                {
                    (
                        3,
                        false,
                        Some(Some(State::Str {
                            quote: b,
                            triple: true,
                        })),
                    )
                } else if lang.rust && b == b'\'' {
                    match rust_char(rest) {
                        Some(len) => (len, false, None),
                        None => (1, true, None),
                    }
                } else if let Some((len, hashes)) = raw {
                    (len, false, Some(Some(State::RustRaw { hashes })))
                } else if lang.verbatim && rest.starts_with(b"@\"") {
                    (2, false, Some(Some(State::Verbatim)))
                } else if lang.verbatim && rest.starts_with(b"@$\"") {
                    (3, false, Some(Some(State::Verbatim)))
                } else if let Some(len) = (lang.regex && b == b'/' && value_starts(bytes, i))
                    .then(|| regex_literal(rest))
                    .flatten()
                {
                    (len, false, None)
                } else if let Some(len) = (b == b'`' && lang.backtick == Backtick::Name)
                    .then(|| rest[1..].iter().position(|&c| c == b'`' || c == b'\n'))
                    .flatten()
                    .filter(|&end| rest[1 + end] == b'`')
                {
                    (len + 2, false, None)
                } else if lang.quotes.contains(&b)
                    && !(lang.primes && b == b'\'' && i > 0 && is_ident(bytes[i - 1]))
                {
                    (
                        1,
                        false,
                        Some(Some(State::Str {
                            quote: b,
                            triple: false,
                        })),
                    )
                } else if b == b'`' && lang.backtick == Backtick::Template {
                    (1, false, Some(Some(State::Template)))
                } else if b == b'`' && lang.backtick == Backtick::Raw {
                    (1, false, Some(Some(State::RawBacktick)))
                } else {
                    if lang
                        .blocks
                        .iter()
                        .any(|(_, close)| *close != "]]" && rest.starts_with(close.as_bytes()))
                        || (b == b'*'
                            && lang.blocks.first() == C_BLOCK.first()
                            && star_line(bytes, i))
                    {
                        if whole {
                            doubts.push(i);
                        } else {
                            error = true;
                        }
                    }
                    // Inside the code of a template string, the `}` that
                    // matches `${` ends the code.
                    if depth > 1 && b == b'{' {
                        *braces += 1;
                        (1, true, None)
                    } else if depth > 1 && b == b'}' {
                        if *braces == 0 {
                            (1, true, Some(None))
                        } else {
                            *braces -= 1;
                            (1, true, None)
                        }
                    } else {
                        (1, true, None)
                    }
                }
            }
            State::Line => {
                if b == b'\n' {
                    (0, true, Some(None))
                } else {
                    (1, false, None)
                }
            }
            State::Block { open, close, depth } => {
                if rest.starts_with(close.as_bytes()) {
                    *depth -= 1;
                    let done = *depth == 0;
                    (close.len(), false, done.then_some(None))
                } else if lang.nested && rest.starts_with(open.as_bytes()) {
                    *depth += 1;
                    (open.len(), false, None)
                } else {
                    (1, false, None)
                }
            }
            State::Str { quote, triple } => {
                let escapes =
                    (*quote != b'\'' || lang.single_escapes) && (!*triple || lang.triple_escapes);
                if b == b'\\' && escapes {
                    (2.min(rest.len()), false, None)
                } else if *triple {
                    if rest.len() >= 3 && rest[..3].iter().all(|c| c == quote) {
                        // Without escapes, a quote before the last three
                        // is in the string, as in `"""a""""`.
                        if !lang.triple_escapes && rest.get(3) == Some(quote) {
                            (1, false, None)
                        } else {
                            (3, false, Some(None))
                        }
                    } else {
                        (1, false, None)
                    }
                } else if b == *quote {
                    (1, false, Some(None))
                } else if b == b'\n' && !lang.spans {
                    // A quote that a line leaves open puts only this line
                    // in doubt, unless the text started in this string.
                    if left {
                        doubts.push(i);
                    } else {
                        error = true;
                    }
                    (0, true, Some(None))
                } else {
                    (1, false, None)
                }
            }
            State::RustRaw { hashes } => {
                let end = rest.first() == Some(&b'"')
                    && rest.len() > *hashes
                    && rest[1..=*hashes].iter().all(|&c| c == b'#');
                if end {
                    (1 + *hashes, false, Some(None))
                } else {
                    (1, false, None)
                }
            }
            State::Verbatim => {
                if rest.starts_with(b"\"\"") {
                    (2, false, None)
                } else if b == b'"' {
                    (1, false, Some(None))
                } else {
                    (1, false, None)
                }
            }
            State::RawBacktick => (1, false, (b == b'`').then_some(None)),
            State::Template => {
                if b == b'\\' {
                    (2.min(rest.len()), false, None)
                } else if b == b'`' {
                    (1, false, Some(None))
                } else if rest.starts_with(b"${") {
                    (2, false, Some(Some(State::Code { braces: 0 })))
                } else {
                    (1, false, None)
                }
            }
        };
        let part = &bytes[i..i + step];
        if code {
            out.extend_from_slice(part);
        } else {
            mask(&mut out, part);
        }
        i += step;
        match next {
            Some(Some(state)) => stack.push(state),
            Some(None) => {
                stack.pop();
                if stack.len() == 1 {
                    left = true;
                }
            }
            None => {}
        }
    }
    let open = stack
        .iter()
        .any(|state| !matches!(state, State::Code { .. } | State::Line));
    for &at in &doubts {
        let from = bytes[..at]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |p| p + 1);
        let to = bytes[at..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(n, |p| at + p);
        out[from..to].fill(b' ');
    }
    // Each byte of a character is either kept or masked, so the text stays
    // valid UTF-8.
    let code = String::from_utf8(out).unwrap_or_default();
    Scan {
        code,
        plausible: !error && left && doubts.is_empty(),
        open,
        left,
        error,
    }
}

/// Whether a value can start at `i`: the code before it cannot end a value,
/// so a `/` there begins a regular expression and is not a division.
fn value_starts(bytes: &[u8], i: usize) -> bool {
    let before = &bytes[..i];
    let Some(last) = before.iter().rposition(|&b| b != b' ' && b != b'\t') else {
        return true;
    };
    match bytes[last] {
        b'(' | b',' | b'=' | b':' | b'[' | b'!' | b'&' | b'|' | b'?' | b'{' | b'}' | b';'
        | b'\n' | b'\r' => true,
        b if is_ident(b) => {
            let start = before[..=last]
                .iter()
                .rposition(|&b| !is_ident(b))
                .map_or(0, |p| p + 1);
            matches!(
                &before[start..=last],
                b"return"
                    | b"typeof"
                    | b"case"
                    | b"void"
                    | b"delete"
                    | b"throw"
                    | b"yield"
                    | b"await"
                    | b"in"
                    | b"of"
                    | b"instanceof"
                    | b"else"
                    | b"do"
            )
        }
        _ => false,
    }
}

/// The length of a regular expression literal at the start of `rest`, with
/// its `/` at each end, or `None` when it does not end on the same line.
fn regex_literal(rest: &[u8]) -> Option<usize> {
    let mut class = false;
    let mut j = 1;
    while j < rest.len() {
        match rest[j] {
            b'\n' | b'\r' => return None,
            b'\\' => j += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return (j > 1).then_some(j + 1),
            _ => {}
        }
        j += 1;
    }
    None
}

/// The length of a character literal at the start of `rest`, or `None` for
/// a lifetime like `'a`.
fn rust_char(rest: &[u8]) -> Option<usize> {
    if rest.get(1) == Some(&b'\\') {
        let close = rest.iter().skip(2).take(10).position(|&b| b == b'\'')?;
        return Some(close + 3);
    }
    let first = *rest.get(1)?;
    let len = match first {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    };
    (rest.get(1 + len) == Some(&b'\'') && first != b'\'').then_some(len + 2)
}

/// The length of the start of a raw string like `r#"`, with its number of
/// `#`.
fn rust_raw(rest: &[u8]) -> Option<(usize, usize)> {
    let after = if rest.starts_with(b"br") {
        2
    } else if rest.starts_with(b"r") {
        1
    } else {
        return None;
    };
    let hashes = rest[after..].iter().take_while(|&&b| b == b'#').count();
    (rest.get(after + hashes) == Some(&b'"')).then_some((after + hashes + 1, hashes))
}

/// Whether the `*` at `i` starts a line, after spaces, and is followed by a
/// space or the end of the line, as in the middle of a block comment.
fn star_line(bytes: &[u8], i: usize) -> bool {
    let after = bytes.get(i + 1);
    if !matches!(after, None | Some(b' ' | b'\t' | b'\n' | b'\r')) {
        return false;
    }
    bytes[..i]
        .iter()
        .rev()
        .find(|&&b| b != b' ' && b != b'\t')
        .is_none_or(|&b| b == b'\n')
}

/// How many times the patterns match the text.
fn count(forbidden: &[Regex], text: &str) -> usize {
    forbidden.iter().map(|r| r.find_iter(text).count()).sum()
}

/// The first match of any pattern.
fn first(forbidden: &[Regex], text: &str) -> Option<Range<usize>> {
    forbidden
        .iter()
        .filter_map(|r| r.find(text).map(|m| m.range()))
        .min_by_key(|range| range.start)
}

/// What an edit adds.
#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    /// The matches in the new text minus the matches in the old text, in
    /// the state that gives the fewest when the start is not clear.
    pub added: isize,
    /// The first match in the new text.
    pub first: Option<Range<usize>>,
}

/// Compares the matches of `forbidden` in the code of `old` and `new`, two
/// texts that start at the same place of a file. With `whole`, they are
/// whole files and start in code. With no `lang`, the whole text counts.
pub fn change(
    old: &str,
    new: &str,
    lang: Option<&Lang>,
    whole: bool,
    forbidden: &[Regex],
) -> Change {
    let Some(lang) = lang else {
        return Change {
            added: count(forbidden, new) as isize - count(forbidden, old) as isize,
            first: first(forbidden, new),
        };
    };
    let starts: &[Start] = if whole { &STARTS[..1] } else { &STARTS };
    let scans: Vec<(Start, Scan, Scan)> = starts
        .iter()
        .map(|&start| {
            (
                start,
                read(old, lang, start, whole),
                read(new, lang, start, whole),
            )
        })
        .collect();
    let fits = |old: &Scan, new: &Scan| !old.error && !new.error && (old.left || new.left);
    let mut code_fits = false;
    let mut code_open = false;
    let mut others = Vec::new();
    for (start, old, new) in &scans {
        if *start == Start::Code {
            code_fits = fits(old, new);
            code_open = old.open || new.open;
        } else if fits(old, new) {
            others.push((old, new));
        }
    }
    // The code start is in doubt when the text does not fit it, or when it
    // ends inside a string or a comment that another start closes.
    let doubt = !code_fits || (code_open && !others.is_empty());
    let mut fitting: Vec<(&Scan, &Scan)> = Vec::new();
    if code_fits {
        fitting.push((&scans[0].1, &scans[0].2));
    }
    if doubt {
        fitting.extend(others);
    }
    let delta = |old: &Scan, new: &Scan| {
        count(forbidden, &new.code) as isize - count(forbidden, &old.code) as isize
    };
    match fitting.first() {
        Some((_, new)) => Change {
            added: fitting
                .iter()
                .map(|(old, new)| delta(old, new))
                .min()
                .unwrap_or(0),
            first: first(forbidden, &new.code),
        },
        // No start fits: a removed match still counts, an added one not.
        None => Change {
            added: scans
                .iter()
                .map(|(_, old, new)| delta(old, new))
                .min()
                .unwrap_or(0)
                .min(0),
            first: None,
        },
    }
}

/// The first match in `new` whose text is not a match in `old`, letter for
/// letter, as when a value changes from `1.2` to `1.3`. With a `lang`, only
/// the code of each text counts, read from the start of the code.
pub fn new_match(
    old: &str,
    new: &str,
    lang: Option<&Lang>,
    forbidden: &[Regex],
) -> Option<Range<usize>> {
    let (old, new) = match lang {
        Some(lang) => (
            read(old, lang, Start::Code, false).code,
            read(new, lang, Start::Code, false).code,
        ),
        None => (old.to_string(), new.to_string()),
    };
    let before: Vec<&str> = forbidden
        .iter()
        .flat_map(|r| r.find_iter(&old).map(|m| m.as_str()))
        .collect();
    forbidden
        .iter()
        .flat_map(|r| r.find_iter(&new))
        .filter(|m| !before.contains(&m.as_str()))
        .map(|m| m.range())
        .min_by_key(|range| range.start)
}

#[cfg(test)]
mod tests;
