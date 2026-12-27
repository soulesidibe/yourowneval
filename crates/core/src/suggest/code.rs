//! Suggests `code_text` rules: forbidden code in the edits of some files.
//!
//! Most forbidden code is in a table of well-known code, with the right
//! pattern for each language. Other code is suggested only when it clearly
//! looks like code. A word that many languages share, like `print`, needs
//! the language that the rule or its file names.

use std::cell::Cell;
use std::sync::LazyLock;

use regex::Regex;

use super::{CODE_TEXT, Found, LIST, MARK_OPEN, PROGRAMS, Text, or_list};
use crate::rules::CodeScope;

/// The languages that a rule can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    TypeScript,
    JavaScript,
    /// JSX and TSX files.
    React,
    Css,
    Rust,
    Python,
    Go,
    Swift,
    Kotlin,
    Java,
    Php,
    CSharp,
    Dart,
    Ruby,
}

use Lang::*;

const ALL_LANGS: [Lang; 14] = [
    TypeScript, JavaScript, React, Css, Rust, Python, Go, Swift, Kotlin, Java, Php, CSharp, Dart,
    Ruby,
];

impl Lang {
    fn globs(self) -> &'static [&'static str] {
        match self {
            TypeScript => &["*.ts", "*.tsx", "*.mts", "*.cts"],
            JavaScript => &["*.js", "*.jsx", "*.mjs", "*.cjs"],
            React => &["*.jsx", "*.tsx"],
            Css => &["*.css", "*.scss", "*.less"],
            Rust => &["*.rs"],
            Python => &["*.py", "*.pyi"],
            Go => &["*.go"],
            Swift => &["*.swift"],
            Kotlin => &["*.kt", "*.kts"],
            Java => &["*.java"],
            Php => &["*.php"],
            CSharp => &["*.cs"],
            Dart => &["*.dart"],
            Ruby => &["*.rb"],
        }
    }

    fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// A set of languages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Langs(u16);

impl Langs {
    fn of(list: &[Lang]) -> Langs {
        Langs(list.iter().fold(0, |bits, lang| bits | lang.bit()))
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    fn has(self, lang: Lang) -> bool {
        self.0 & lang.bit() != 0
    }

    pub(super) fn with(self, other: Langs) -> Langs {
        Langs(self.0 | other.0)
    }

    fn list(self) -> Vec<Lang> {
        ALL_LANGS.into_iter().filter(|&l| self.has(l)).collect()
    }
}

/// What a rule tells about its code, outside of the words that it forbids.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context {
    /// The languages named by the rule item, or else by the headings or
    /// the front matter of its file.
    pub langs: Langs,
    /// The rule said "outside tests" or "except in tests".
    pub tests: bool,
}

pub type ContextCell = Cell<Context>;

/// The names of languages and of their main frameworks.
static NAMES: LazyLock<Vec<(Regex, Lang)>> = LazyLock::new(|| {
    [
        (r"\bTypeScript\b|(?i:\btypescript\b)|\bTS\b", TypeScript),
        (
            r"\bJavaScript\b|(?i:\bjavascript\b)|\bJS\b|\bNode(?:\.js|JS)?\b",
            JavaScript,
        ),
        // ES modules are the modules of both.
        (r"\bES ?modules?\b|\bESM\b", TypeScript),
        (r"\bES ?modules?\b|\bESM\b", JavaScript),
        (r"\bReact(?: Native)?\b|\bJSX\b|\bTSX\b", React),
        (r"\bCSS\b|\bSCSS\b|\bSass\b|(?i:\bstylesheets?\b)", Css),
        (r"(?i:\brust\b)", Rust),
        (r"(?i:\bpython\b)|\bDjango\b|\bFlask\b|\bFastAPI\b", Python),
        (r"\bGo\b|(?i:\bgolang\b)", Go),
        (r"\bSwift(?:UI)?\b", Swift),
        (r"(?i:\bkotlin\b)", Kotlin),
        (r"\bJava\b", Java),
        (r"(?i:\bphp\b)|\bLaravel\b", Php),
        (r"C#|\.NET\b|(?i:\bcsharp\b)", CSharp),
        (r"\bDart\b|\bFlutter\b", Dart),
        (r"\bRuby\b|\bRails\b", Ruby),
    ]
    .into_iter()
    .map(|(pattern, lang)| (Regex::new(pattern).expect("valid pattern"), lang))
    .collect()
});

/// The globs of the language with this exact name, like `Go` or
/// `TypeScript`.
pub fn lang_globs(name: &str) -> Option<&'static [&'static str]> {
    NAMES
        .iter()
        .find(|(pattern, _)| {
            pattern
                .find(name)
                .is_some_and(|m| m.start() == 0 && m.end() == name.len())
        })
        .map(|(_, lang)| lang.globs())
}

/// An extension of a file name, like `.ts` or `*.py`.
static EXTENSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[\s`*(/,])\*?\.(tsx|ts|mts|cts|jsx|js|mjs|cjs|css|scss|less|rs|py|go|swift|kts|kt|java|php|cs|dart|rb)\b")
        .expect("valid pattern")
});

fn extension_lang(extension: &str) -> Lang {
    match extension {
        "tsx" | "jsx" => React,
        "ts" | "mts" | "cts" => TypeScript,
        "js" | "mjs" | "cjs" => JavaScript,
        "css" | "scss" | "less" => Css,
        "rs" => Rust,
        "py" => Python,
        "go" => Go,
        "swift" => Swift,
        "kt" | "kts" => Kotlin,
        "java" => Java,
        "php" => Php,
        "cs" => CSharp,
        "dart" => Dart,
        _ => Ruby,
    }
}

/// The languages that a text names. In a heading, "Go" alone is the
/// language. In a sentence, "Go" at the start is the verb.
pub fn named(text: &str, heading: bool) -> Langs {
    let mut langs = Langs::default();
    for (pattern, lang) in NAMES.iter() {
        let found = pattern.find_iter(text).any(|m| {
            *lang != Go || heading || m.as_str() != "Go" || {
                let before = text[..m.start()].trim_end();
                !before.is_empty() && !before.ends_with(['.', '!', '?', ':'])
            }
        });
        if found {
            langs = langs.with(Langs::of(&[*lang]));
        }
    }
    for caps in EXTENSION.captures_iter(text) {
        langs = langs.with(Langs::of(&[extension_lang(&caps[1])]));
    }
    langs
}

/// A start of a rule that names its language, like "In TypeScript code,".
/// It is not a limit of the rule, so it is dropped, and the language counts.
pub fn strip_lang_lead(sentence: &str) -> Option<&str> {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?i:in|for|within|inside)\s+(?i:(?:all|any|the|our)\s+)?([A-Za-z#.+]+(?:\s*/\s*[A-Za-z#.+]+)?)(?i:\s+(?:code(?:base)?|files?|sources?|projects?|apps?))?\s*[,:]\s*")
            .expect("valid pattern")
    });
    let caps = LEAD.captures(sentence)?;
    let name = caps.get(1)?.as_str();
    let all = caps.get(0)?;
    (!named(name, true).is_empty()).then(|| &sentence[all.end()..])
}

/// "Outside tests" or "except in tests", with the place of the words.
static TESTS: LazyLock<Regex> = LazyLock::new(|| {
    const PHRASE: &str = r"(?:outside\s+(?:of\s+)?|except\s+(?:in\s+|for\s+|within\s+)?|other\s+than\s+in\s+|apart\s+from\s+(?:in\s+)?)(?:the\s+|our\s+)?(?:unit\s+)?tests?(?:\s+(?:files?|code|folders?|suites?))?";
    Regex::new(&format!(r"(?i)\s*\(\s*{PHRASE}\s*\)|,?\s+{PHRASE}\b")).expect("valid pattern")
});

/// The sentence without "outside tests", when it has it.
pub fn strip_tests(sentence: &str) -> Option<String> {
    TESTS
        .is_match(sentence)
        .then(|| TESTS.replace_all(sentence, "").into_owned())
}

/// The usual names of test files and folders.
const TEST_FILES: &[&str] = &[
    "*.test.*",
    "*.spec.*",
    "*_test.*",
    "*_spec.*",
    "test_*.py",
    "*Test.*",
    "*Tests.*",
    "__tests__/**",
    "test/**",
    "tests/**",
    "spec/**",
    "Tests/**",
    "src/test/**",
];

/// The files of code, for a rule that reads them as text.
const CODE_FILES: &[&str] = &[
    "*.ts", "*.tsx", "*.mts", "*.cts", "*.js", "*.jsx", "*.mjs", "*.cjs", "*.vue", "*.svelte",
    "*.py", "*.rs", "*.go", "*.swift", "*.kt", "*.kts", "*.java", "*.c", "*.h", "*.cc", "*.cpp",
    "*.hpp", "*.m", "*.mm", "*.cs", "*.php", "*.rb", "*.dart", "*.scala", "*.css", "*.scss",
    "*.sh", "*.sql", "*.lua", "*.ex", "*.exs", "*.hs",
];

const DOC_FILES: &[&str] = &["*.md", "*.mdx", "*.rst", "*.txt", "*.adoc"];

/// One well-known forbidden code.
struct Known {
    /// The ways to name it, on the text of the rule with code spans in
    /// backticks and other words in small letters.
    names: &'static str,
    /// What it is, for the user.
    words: &'static str,
    /// The pattern in each language that has it.
    patterns: &'static [(Lang, &'static str)],
    /// The languages when the rule names none. Empty when the words are
    /// shared by many languages.
    default: &'static [Lang],
    /// It is in a comment, so the whole text is read.
    everywhere: bool,
}

const JS: &[Lang] = &[TypeScript, JavaScript];

macro_rules! known {
    ($names:expr, $words:expr, $patterns:expr, $default:expr) => {
        Known {
            names: $names,
            words: $words,
            patterns: $patterns,
            default: $default,
            everywhere: false,
        }
    };
    ($names:expr, $words:expr, $patterns:expr, $default:expr, all) => {
        Known {
            names: $names,
            words: $words,
            patterns: $patterns,
            default: $default,
            everywhere: true,
        }
    };
}

const ANY: &str = r"(?:[:<,|&]|\bas)\s*any\b|\bany\s*\[\]";
const CONSOLE_LOG: &str = r"\bconsole\.log\b";
const VAR: &str = r"\bvar\s+[A-Za-z_$]";
const DEBUGGER: &str = r"\bdebugger\b";
const DEFAULT_EXPORT: &str = r"\bexport\s+default\b";
const REQUIRE: &str = r"\brequire\s*\(";
const EVAL: &str = r"\beval\s*\(";
const INNER_HTML: &str = r"\.innerHTML\s*\+?=[^=]";
const DANGEROUS_HTML: &str = r"\bdangerouslySetInnerHTML\b";
const INLINE_STYLE: &str = r"\bstyle=\{";
const TS_IGNORE: &str = r"@ts-ignore\b";
const TS_NOCHECK: &str = r"@ts-nocheck\b";
const TS_EXPECT_ERROR: &str = r"@ts-expect-error\b";
const CALL_PRINT: &str = r"(?:^|[^.\w])print\s*\(";
const CALL_PRINTLN: &str = r"(?:^|[^.\w])println\s*\(";
const RUST_PANIC: &str = r"\bpanic!";
const RUST_PRINTLN: &str = r"\bprintln!";
const UNSAFE: &str = r"\bunsafe\b";
const ESLINT_DISABLE: &str = r"\beslint-disable\b";
const THEN: &str = r"\.then\s*\(";

static KNOWN: &[Known] = &[
    // TypeScript and JavaScript.
    known!(
        r"`(?::\s*)?any`(?:\s+(?:types?|keyword|annotations?))?|`any`\s+as\s+an?\s+type|any\s+types?",
        "the any type",
        &[(TypeScript, ANY)],
        &[TypeScript]
    ),
    known!(
        r"`as any`(?:\s+(?:casts?|assertions?))?|as\s+any(?:\s+(?:casts?|assertions?))?",
        "as any",
        &[(TypeScript, r"\bas\s+any\b")],
        &[TypeScript]
    ),
    known!(
        r"`(?://\s*)?@ts-ignore`(?:\s+comments?)?|@ts-ignore(?:\s+comments?)?",
        "@ts-ignore",
        &[(TypeScript, TS_IGNORE), (JavaScript, TS_IGNORE)],
        JS,
        all
    ),
    known!(
        r"`(?://\s*)?@ts-nocheck`(?:\s+comments?)?|@ts-nocheck(?:\s+comments?)?",
        "@ts-nocheck",
        &[(TypeScript, TS_NOCHECK), (JavaScript, TS_NOCHECK)],
        JS,
        all
    ),
    known!(
        r"`(?://\s*)?@ts-expect-error`(?:\s+comments?)?|@ts-expect-error(?:\s+comments?)?",
        "@ts-expect-error",
        &[(TypeScript, TS_EXPECT_ERROR), (JavaScript, TS_EXPECT_ERROR)],
        JS,
        all
    ),
    known!(
        r"`(?://\s*|/\*\s*)?eslint-disable(?:-next-line|-line)?`(?:\s+(?:comments?|directives?))?|eslint-disable(?:\s+(?:comments?|directives?))?",
        "eslint-disable",
        &[(TypeScript, ESLINT_DISABLE), (JavaScript, ESLINT_DISABLE)],
        JS,
        all
    ),
    known!(
        r"`\.then(?:\(\))?`(?:\s+(?:chains?|calls?))?|\.then\(\)(?:\s+(?:chains?|calls?))?",
        ".then()",
        &[(TypeScript, THEN), (JavaScript, THEN)],
        JS
    ),
    known!(
        r"`var`(?:\s+(?:declarations?|keyword|statements?))?|var(?:\s+(?:declarations?|keyword))?",
        "var",
        &[(TypeScript, VAR), (JavaScript, VAR)],
        &[]
    ),
    known!(
        r"`console\.log(?:\(\))?`(?:\s+(?:calls?|statements?))?|console\.log(?:\(\))?(?:\s+(?:calls?|statements?))?",
        "console.log",
        &[(TypeScript, CONSOLE_LOG), (JavaScript, CONSOLE_LOG)],
        JS
    ),
    known!(
        r"`debugger;?`(?:\s+statements?)?|debugger\s+statements?",
        "debugger",
        &[(TypeScript, DEBUGGER), (JavaScript, DEBUGGER)],
        JS
    ),
    known!(
        r"`(?:const\s+)?enums?`|(?:const\s+)?enums?",
        "enum",
        &[(TypeScript, r"\benum\s+[A-Za-z_$]")],
        &[]
    ),
    known!(
        r"default\s+exports?|`export default`(?:\s+statements?)?",
        "export default",
        &[(TypeScript, DEFAULT_EXPORT), (JavaScript, DEFAULT_EXPORT)],
        JS
    ),
    known!(
        r"`require(?:\(\))?`(?:\s+calls?)?|require\(\)(?:\s+calls?)?",
        "require()",
        &[(TypeScript, REQUIRE), (JavaScript, REQUIRE)],
        &[]
    ),
    known!(
        r"`eval(?:\(\))?`|eval(?:\(\))?",
        "eval",
        &[
            (TypeScript, EVAL),
            (JavaScript, EVAL),
            (Python, EVAL),
            (Php, EVAL),
            (Ruby, r"\beval\b"),
        ],
        &[]
    ),
    known!(
        r"`\.?innerHTML(?:\s*=)?`|innerhtml",
        "innerHTML",
        &[(TypeScript, INNER_HTML), (JavaScript, INNER_HTML)],
        JS
    ),
    known!(
        r"`dangerouslySetInnerHTML`|dangerouslysetinnerhtml",
        "dangerouslySetInnerHTML",
        &[(TypeScript, DANGEROUS_HTML), (JavaScript, DANGEROUS_HTML)],
        JS
    ),
    known!(
        r"inline\s+styles?(?:\s+(?:props?|attributes?))?|`style`\s+props?|`style=\{\{.*\}\}`",
        "inline styles",
        &[
            (React, INLINE_STYLE),
            (TypeScript, INLINE_STYLE),
            (JavaScript, INLINE_STYLE),
        ],
        &[]
    ),
    // CSS.
    known!(
        r"`!important`(?:\s+(?:rules?|declarations?))?|!important(?:\s+(?:rules?|declarations?))?",
        "!important",
        &[(Css, r"!\s*important\b")],
        &[Css]
    ),
    // Rust.
    known!(
        r"`\.?unwrap(?:\(\))?`(?:\s+calls?)?|\.?unwrap\(\)(?:\s+calls?)?",
        "unwrap()",
        &[(Rust, r"\.unwrap\(\)")],
        &[Rust]
    ),
    known!(
        r"`\.?expect(?:\(\))?`(?:\s+calls?)?|\.?expect\(\)(?:\s+calls?)?",
        "expect()",
        &[(Rust, r"\.expect\(")],
        &[]
    ),
    known!(
        r"`panic!(?:\(\))?`|panic!(?:\(\))?",
        "panic!",
        &[(Rust, RUST_PANIC)],
        &[Rust]
    ),
    known!(
        r"`panic(?:\(\))?`(?:\s+calls?)?|panic\(\)(?:\s+calls?)?",
        "panic",
        &[(Rust, RUST_PANIC), (Go, r"\bpanic\s*\(")],
        &[]
    ),
    known!(
        r"`todo!(?:\(\))?`|todo!(?:\(\))?",
        "todo!",
        &[(Rust, r"\btodo!")],
        &[Rust]
    ),
    known!(
        r"`unimplemented!(?:\(\))?`|unimplemented!(?:\(\))?",
        "unimplemented!",
        &[(Rust, r"\bunimplemented!")],
        &[Rust]
    ),
    known!(
        r"`dbg!(?:\(\))?`|dbg!(?:\(\))?",
        "dbg!",
        &[(Rust, r"\bdbg!")],
        &[Rust]
    ),
    known!(
        r"`println!(?:\(\))?`|println!(?:\(\))?",
        "println!",
        &[(Rust, RUST_PRINTLN)],
        &[Rust]
    ),
    known!(
        r"`println(?:\(\))?`(?:\s+(?:calls?|statements?))?|println\(\)(?:\s+calls?)?",
        "println",
        &[
            (Rust, RUST_PRINTLN),
            (Kotlin, CALL_PRINTLN),
            (Java, r"\bSystem\.out\.println\b"),
        ],
        &[]
    ),
    known!(
        r"`unsafe`(?:\s+(?:blocks?|code|keyword))?|unsafe\s+(?:blocks?|code)",
        "unsafe",
        &[(Rust, UNSAFE), (CSharp, UNSAFE)],
        &[]
    ),
    // Python.
    known!(
        r"`print(?:\(\))?`(?:\s+(?:calls?|statements?))?|print\(\)(?:\s+calls?)?|print\s+statements?",
        "print()",
        &[
            (Python, CALL_PRINT),
            (Swift, CALL_PRINT),
            (Kotlin, CALL_PRINT),
            (Dart, CALL_PRINT),
        ],
        &[]
    ),
    known!(
        r"bare\s+`?except:?`?(?:\s+(?:clauses?|blocks?|statements?))?|`except:`(?:\s+(?:clauses?|blocks?))?",
        "a bare except",
        &[(Python, r"(?m)^[ \t]*except\s*:")],
        &[Python]
    ),
    known!(
        r"`(?:from \S+ )?import \*`|(?:wildcard|star)\s+imports?",
        "import *",
        &[
            (Python, r"(?m)^[ \t]*from\s+\S+\s+import\s+\*"),
            (Java, r"(?m)^[ \t]*import\s+(?:static\s+)?[\w.]+\.\*"),
            (Kotlin, r"(?m)^[ \t]*import\s+[\w.]+\.\*"),
            (TypeScript, r"\bimport\s+\*\s+as\b"),
            (JavaScript, r"\bimport\s+\*\s+as\b"),
        ],
        &[]
    ),
    known!(
        r"`#\s*type:\s*ignore(?:\[[^\]]*\])?`(?:\s+comments?)?|#?\s*type:\s*ignore(?:\s+comments?)?",
        "# type: ignore",
        &[(Python, r"#\s*type:\s*ignore\b")],
        &[Python],
        all
    ),
    // Go.
    known!(
        r"`fmt\.Println(?:\(\))?`|fmt\.println(?:\(\))?",
        "fmt.Println",
        &[(Go, r"\bfmt\.Println\b")],
        &[Go]
    ),
    known!(
        r"`interface\s*\{\s*\}`|interface\{\}|empty\s+interfaces?",
        "interface{}",
        &[(Go, r"\binterface\s*\{\s*\}")],
        &[Go]
    ),
    // Swift.
    known!(
        r"`try!`|try!|force[- ]tr(?:y|ies)",
        "try!",
        &[(Swift, r"\btry!")],
        &[Swift]
    ),
    known!(
        r"`as!`|as!|force[- ]casts?",
        "as!",
        &[(Swift, r"\bas!")],
        &[Swift]
    ),
    known!(
        r"`(?:import )?XCTest`|xctest",
        "XCTest",
        &[(Swift, r"(?m)^[ \t]*(?:@testable\s+)?import\s+XCTest\b")],
        &[Swift]
    ),
    // Kotlin.
    known!(
        r"`!!`(?:\s+operators?)?|!!(?:\s+operators?)?|not-null\s+assertions?(?:\s+operators?)?|double[- ]bang(?:\s+operators?)?",
        "!!",
        &[(Kotlin, r"[\w)\]]!!")],
        &[Kotlin]
    ),
    known!(
        r"`GlobalScope(?:\.\w+)?`|globalscope",
        "GlobalScope",
        &[(Kotlin, r"\bGlobalScope\b")],
        &[Kotlin]
    ),
    // PHP.
    known!(
        r"`var_dump(?:\(\))?`|var_dump(?:\(\))?",
        "var_dump",
        &[(Php, r"\bvar_dump\s*\(")],
        &[Php]
    ),
    known!(r"`dd\(\)`|dd\(\)", "dd()", &[(Php, r"\bdd\s*\(")], &[Php]),
    // C#.
    known!(
        r"`dynamic`(?:\s+(?:types?|keyword))?",
        "dynamic",
        &[(CSharp, r"\bdynamic\s+[A-Za-z_@]"), (Dart, r"\bdynamic\b")],
        &[]
    ),
];

static KNOWN_NAMES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    KNOWN
        .iter()
        .map(|k| Regex::new(&format!("^(?:{})$", k.names)).expect("valid pattern"))
        .collect()
});

impl Known {
    /// The pattern in a language. JSX and TSX files use the pattern of
    /// JavaScript.
    fn pattern(&self, lang: Lang) -> Option<&'static str> {
        let find = |wanted: Lang| {
            self.patterns
                .iter()
                .find(|(l, _)| *l == wanted)
                .map(|(_, p)| *p)
        };
        find(lang).or_else(|| (lang == React).then(|| find(JavaScript)).flatten())
    }
}

/// A forbidden code of a rule.
enum Thing {
    Known(&'static Known),
    /// Code in a code span, found as it is written.
    Plain {
        pattern: String,
        words: String,
    },
}

/// The words of a part of a rule, with code spans in backticks and the
/// other words in small letters.
fn norm(part: &str, text: &Text) -> String {
    part.split_whitespace()
        .map(|word| match text.code(word) {
            Some(code) => format!("`{code}`"),
            None => word.to_lowercase(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn thing(part: &str, text: &Text) -> Option<Thing> {
    static ARTICLE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:the|a|an|any)\s+").expect("valid pattern"));
    let full = norm(part.trim(), text);
    let words = ARTICLE.replace(&full, "");
    let known = |words: &str| KNOWN_NAMES.iter().position(|r| r.is_match(words));
    if let Some(n) = known(&full).or_else(|| known(&words)) {
        return Some(Thing::Known(&KNOWN[n]));
    }
    static PLAIN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^`([^`]+)`(?:\s+(?:calls?|statements?|macros?|functions?|methods?|hooks?|decorators?|annotations?|attributes?))?$")
            .expect("valid pattern")
    });
    let code = PLAIN.captures(&words)?.get(1)?.as_str().to_string();
    looks_like_code(&code).then(|| Thing::Plain {
        pattern: plain_pattern(&code),
        words: code,
    })
}

/// Endings of names of files that are not a part of code, like the
/// `.json` of `package.json`.
const FILE_ENDINGS: &[&str] = &[
    "json",
    "md",
    "mdx",
    "ts",
    "tsx",
    "js",
    "jsx",
    "mjs",
    "cjs",
    "yaml",
    "yml",
    "toml",
    "lock",
    "txt",
    "py",
    "rs",
    "go",
    "sh",
    "css",
    "scss",
    "html",
    "sql",
    "xml",
    "csv",
    "swift",
    "kt",
    "java",
    "rb",
    "php",
    "cs",
    "dart",
    "png",
    "svg",
    "jpg",
    "ini",
    "cfg",
    "conf",
    "config",
    "env",
    "local",
    "example",
    "gradle",
    "plist",
    "pbxproj",
    "xcconfig",
    "storyboard",
    "com",
    "org",
    "io",
    "net",
    "dev",
    "app",
];

/// Code in a code span that clearly is code, and not a program, a path, an
/// option or a file name.
fn looks_like_code(code: &str) -> bool {
    static DOT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[A-Za-z_$][\w$]*\.[A-Za-z_$]").expect("valid pattern"));
    static CAMEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:[a-z][a-z0-9]*|[A-Z][a-z0-9]+)(?:[A-Z][a-z0-9]+)+$")
            .expect("valid pattern")
    });
    // A name is needed, and a placeholder like `...` is not code.
    if code.is_empty()
        || code.contains(char::is_whitespace)
        || !code.contains(char::is_alphanumeric)
        || code.contains("...")
        || code.contains('\u{2026}')
        || code.starts_with(['-', '~', '/'])
        || code.contains(MARK_OPEN)
    {
        return false;
    }
    let call = code.contains('(');
    if code.contains('/') && !call {
        return false;
    }
    let name = code.split('(').next().unwrap_or(code);
    if PROGRAMS.contains(&name) {
        return false;
    }
    let ending = name.rsplit('.').next().unwrap_or_default();
    if !call && name.contains('.') && FILE_ENDINGS.contains(&ending.to_lowercase().as_str()) {
        return false;
    }
    if code.starts_with('.') && !call {
        return false;
    }
    code.contains("()")
        || DOT.is_match(code)
        || code.contains("::")
        || code.contains('!')
        || code.contains('@')
        || code.contains("#[")
        || CAMEL.is_match(code)
}

/// A pattern that finds code as it is written, with a word border on each
/// side. A call like `alert()` finds each call, with its arguments.
fn plain_pattern(code: &str) -> String {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let (body, call) = match code.strip_suffix("()") {
        Some(name) if !name.is_empty() && !name.contains('(') => (name, true),
        _ => (code, false),
    };
    let mut pattern = String::new();
    if word(body.chars().next()) {
        pattern.push_str(r"\b");
    }
    pattern.push_str(&regex::escape(body));
    if call {
        pattern.push_str(r"\s*\(");
    } else if word(body.chars().last()) {
        pattern.push_str(r"\b");
    }
    pattern
}

/// Where the forbidden code is, from the end of a rule.
#[derive(Default)]
struct Tail {
    langs: Langs,
    folder: Option<String>,
}

/// The start of the end of a rule, after the forbidden code.
static TAIL_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s+(?:in|inside|within|under|for|from|on|across|throughout|anywhere|everywhere|ever|at\s+all|when|unless|without|to|outside|except|directly|with|while|during|at|by)\b")
        .expect("valid pattern")
});

pub(super) fn split_tail(phrase: &str) -> (&str, &str) {
    match TAIL_START.find(phrase) {
        Some(m) => (&phrase[..m.start()], &phrase[m.start()..]),
        None => (phrase, ""),
    }
}

/// Reads the end of a rule: its languages, files and folder. Any other
/// words are a condition that needs human judgment.
fn tail(mut rest: &str, text: &Text) -> Option<Tail> {
    static FILLER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*(?:anywhere|everywhere|ever|at\s+all|whatsoever)\b")
            .expect("valid pattern")
    });
    static LANG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*(?i:in|inside|within|for|to)\s+(?i:(?:any|the|our|all)\s+)?([A-Za-z#.+]+(?:\s*(?:/|or|and)\s*[A-Za-z#.+]+)?)(?i:\s+(?:code(?:base)?|files?|sources?|source\s+files|projects?|components?|apps?|modules?))?(?:\b|$)")
            .expect("valid pattern")
    });
    static EXT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)^\s*(?:in|inside|within|for|to)\s+(?:any\s+|the\s+|all\s+)?({MARK_OPEN}c[0-9]+\u{{203A}}|\*?\.\w+)\s+files?\b"
        ))
        .expect("valid pattern")
    });
    static FOLDER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)^\s*(?:in|inside|within|under|to)\s+(?:the\s+)?({MARK_OPEN}c[0-9]+\u{{203A}}|[\w.-]+(?:/[\w.-]*)+)(\s+(?:folders?|director(?:y|ies)|dirs?))?"
        ))
        .expect("valid pattern")
    });
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*(?:in|inside|within|across|throughout)\s+(?:the\s+|our\s+|any\s+|all\s+|this\s+)?(?:code(?:base)?|source(?:\s+code)?|source\s+files|files|project|repo(?:sitory)?)\b")
            .expect("valid pattern")
    });
    let mut out = Tail::default();
    while !rest.trim().is_empty() {
        if let Some(m) = FILLER.find(rest) {
            rest = &rest[m.end()..];
        } else if let Some(caps) = EXT.captures(rest) {
            let ext = text.code(&caps[1]).unwrap_or(&caps[1]);
            let langs = named(&format!(" {ext}"), false);
            if langs.is_empty() {
                return None;
            }
            out.langs = out.langs.with(langs);
            rest = &rest[caps.get(0)?.end()..];
        } else if let Some(caps) = FOLDER.captures(rest) {
            let path = text.code(&caps[1]).unwrap_or(&caps[1]);
            let path = path
                .strip_prefix("./")
                .unwrap_or(path)
                .trim_end_matches('/');
            let valid = !path.is_empty()
                && path
                    .chars()
                    .all(|c| c.is_alphanumeric() || "_.-/".contains(c))
                && (caps.get(2).is_some()
                    || caps[1].contains('/')
                    || text.code(&caps[1]).is_some_and(|c| c.contains('/')));
            if !valid || out.folder.is_some() {
                return None;
            }
            out.folder = Some(path.to_string());
            rest = &rest[caps.get(0)?.end()..];
        } else if let Some(caps) = LANG.captures(rest) {
            let langs = named(&caps[1], true);
            if langs.is_empty() {
                // "In tests" or "in components" is a condition.
                return None;
            }
            out.langs = out.langs.with(langs);
            rest = &rest[caps.get(0)?.end()..];
        } else {
            // Any other words are a condition.
            let m = CODE.find(rest)?;
            rest = &rest[m.end()..];
        }
    }
    Some(out)
}

/// "Never use `X`" and "no `X`" when `X` is code.
pub fn found(phrase: &str, text: &Text) -> Option<Found> {
    let (things_text, rest) = split_tail(phrase.trim());
    let tail = tail(rest, text)?;
    let things: Vec<Thing> = LIST
        .split(things_text.trim())
        .map(|part| thing(part, text))
        .collect::<Option<_>>()?;
    if things.is_empty() {
        return None;
    }
    let context = text.context.get();
    let named = if tail.langs.is_empty() {
        context.langs
    } else {
        tail.langs
    };
    let known: Vec<&Known> = things
        .iter()
        .filter_map(|t| match t {
            Thing::Known(k) => Some(*k),
            Thing::Plain { .. } => None,
        })
        .collect();
    // With no language named, the languages that all the known code has.
    let langs = if !named.is_empty() || known.is_empty() {
        named
    } else {
        let mut langs: Option<Langs> = None;
        for k in known.iter().filter(|k| !k.default.is_empty()) {
            let own = Langs::of(k.default);
            langs = Some(langs.map_or(own, |l| Langs(l.0 & own.0)));
        }
        langs?
    };
    if !known.is_empty() && langs.is_empty() {
        return None;
    }
    let everywhere = known.first().is_some_and(|k| k.everywhere);
    if things.iter().any(|t| match t {
        Thing::Known(k) => k.everywhere != everywhere,
        Thing::Plain { .. } => everywhere,
    }) {
        return None;
    }
    let mut patterns = Vec::new();
    let mut words = Vec::new();
    for t in &things {
        match t {
            Thing::Known(k) => {
                // One pattern for all the files of the rule.
                let mut each = langs.list().into_iter().map(|l| k.pattern(l));
                let first = each.next().flatten()?;
                if !each.all(|p| p == Some(first)) {
                    return None;
                }
                patterns.push(first.to_string());
                words.push(k.words.to_string());
            }
            Thing::Plain { pattern, words: w } => {
                patterns.push(pattern.clone());
                words.push(w.clone());
            }
        }
    }
    patterns.dedup();
    scoped(
        patterns,
        &words,
        langs,
        tail.folder,
        everywhere,
        context.tests,
    )
}

/// "Do not import X": an import of X in the form of the language.
pub fn import_found(phrase: &str, text: &Text) -> Option<Found> {
    let (modules, rest) = split_tail(phrase.trim());
    let tail = tail(rest, text)?;
    let context = text.context.get();
    let named = if tail.langs.is_empty() {
        context.langs
    } else {
        tail.langs
    };
    let mut patterns = Vec::new();
    let mut words = Vec::new();
    let mut langs = named;
    let mut everywhere = None;
    for part in LIST.split(modules.trim()) {
        let part = part.trim();
        let module = text.code(part).or_else(|| text.quote(part)).unwrap_or(part);
        let valid = !module.is_empty()
            && module
                .chars()
                .all(|c| c.is_alphanumeric() || "_@/.:-$".contains(c))
            && (text.code(part).is_some()
                || text.quote(part).is_some()
                || module.contains(['@', '/', '.', '-', '_', ':']));
        if !valid {
            return None;
        }
        let (pattern, all) = if let Some(k) = KNOWN_NAMES
            .iter()
            .position(|r| r.is_match(&format!("`import {module}`")))
            .map(|n| &KNOWN[n])
        {
            if langs.is_empty() {
                langs = Langs::of(k.default);
            }
            let mut each = langs.list().into_iter().map(|l| k.pattern(l));
            let first = each.next().flatten()?;
            if !each.all(|p| p == Some(first)) {
                return None;
            }
            (first.to_string(), k.everywhere)
        } else {
            let mut each = langs.list().into_iter().map(|l| import_pattern(l, module));
            let first = each.next().flatten()?;
            if !each.all(|p| p.as_ref() == Some(&first)) {
                return None;
            }
            first
        };
        if everywhere.is_some_and(|e| e != all) {
            return None;
        }
        everywhere = Some(all);
        patterns.push(pattern);
        words.push(format!("an import of {module}"));
    }
    if langs.is_empty() {
        return None;
    }
    scoped(
        patterns,
        &words,
        langs,
        tail.folder,
        everywhere.unwrap_or(false),
        context.tests,
    )
}

/// The pattern of an import of `module` in a language, and whether it is
/// in a string, so that the whole text must be read.
fn import_pattern(lang: Lang, module: &str) -> Option<(String, bool)> {
    let e = regex::escape(module);
    let end = if module.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
        r"\b"
    } else {
        ""
    };
    Some(match lang {
        TypeScript | JavaScript | React => (
            format!(
                r#"\bfrom\s*['"]{e}(?:/[^'"\n]*)?['"]|\brequire\s*\(\s*['"]{e}(?:/[^'"\n]*)?['"]\s*\)|\bimport\s*\(?\s*['"]{e}(?:/[^'"\n]*)?['"]"#
            ),
            true,
        ),
        Python => (
            format!(r"(?m)^[ \t]*(?:import\s+{e}{end}|from\s+{e}(?:\.[\w.]+)?\s+import\b)"),
            false,
        ),
        Rust => (
            format!(
                r"(?m)^[ \t]*(?:pub(?:\([^)]*\))?\s+)?use\s+(?:::)?{e}{end}|\bextern\s+crate\s+{e}{end}"
            ),
            false,
        ),
        Go => (
            format!(r#"(?m)^[ \t]*(?:import\s+)?(?:[\w.]+\s+)?"{e}(?:/[^"\n]*)?"\s*$"#),
            true,
        ),
        Swift => (
            format!(r"(?m)^[ \t]*(?:@testable\s+)?import\s+(?:\w+\s+)?{e}{end}"),
            false,
        ),
        Kotlin | Java => (
            format!(r"(?m)^[ \t]*import\s+(?:static\s+)?{e}{end}"),
            false,
        ),
        Php => (format!(r"(?m)^[ \t]*use\s+\\?{e}{end}"), false),
        CSharp => (
            format!(r"(?m)^[ \t]*(?:global\s+)?using\s+(?:static\s+)?{e}{end}"),
            false,
        ),
        Ruby => (
            format!(r#"\brequire(?:_relative)?\s*\(?\s*['"]{e}['"]"#),
            true,
        ),
        Css | Dart => return None,
    })
}

/// The suggestion with its files: the files of the languages, in the
/// folder of the rule, without the tests when the rule says so.
fn scoped(
    patterns: Vec<String>,
    words: &[String],
    langs: Langs,
    folder: Option<String>,
    everywhere: bool,
    tests: bool,
) -> Option<Found> {
    // The tests of Rust are in the same file as the code.
    if tests && langs.has(Rust) {
        return None;
    }
    let mut globs: Vec<&str> = Vec::new();
    for lang in langs.list() {
        for glob in lang.globs() {
            if !globs.contains(glob) {
                globs.push(glob);
            }
        }
    }
    if globs.is_empty() {
        globs.push("*");
    }
    let files: Vec<String> = match &folder {
        Some(folder) => globs
            .iter()
            .map(|g| match *g {
                "*" => format!("{folder}/**"),
                g => format!("{folder}/**/{g}"),
            })
            .collect(),
        None => globs.iter().map(|g| g.to_string()).collect(),
    };
    let except_files = if tests {
        TEST_FILES.iter().map(|g| g.to_string()).collect()
    } else {
        Vec::new()
    };
    let place = match (&folder, langs.is_empty()) {
        (None, true) => "code files".to_string(),
        (Some(folder), true) => format!("code files in {folder}/"),
        _ => or_list(&files),
    };
    let outside = if tests { ", outside the tests," } else { "" };
    let looks_for = format!("Edits of {place}{outside} that add {}", or_list(words));
    Some((
        CODE_TEXT,
        patterns,
        looks_for,
        Some(CodeScope {
            files,
            except_files,
            everywhere,
            changes: false,
        }),
    ))
}

/// Emojis or dashes in the code or the docs, read as text with the
/// comments and the strings. `None` when a place is not code or docs.
pub fn text_places(places: &[&str], tests: bool) -> Option<CodeScope> {
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:(?:the|your|any|all|our)\s+)?(?:code(?:base)?|source(?:\s+code)?|source\s+files|code\s+files|files|(?:code\s+)?comments|identifiers|variable\s+names)$")
            .expect("valid pattern")
    });
    static DOCS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:(?:the|your|any|all|our)\s+)?(?:docs|documentation|markdown(?:\s+files)?|readmes?|readme\s+files)$")
            .expect("valid pattern")
    });
    let code = places.iter().filter(|p| CODE.is_match(p)).count();
    let docs = places.iter().filter(|p| DOCS.is_match(p)).count();
    if places.is_empty() || code + docs != places.len() {
        return None;
    }
    let files: &[&str] = match (code > 0, docs > 0) {
        (true, true) => &["*"],
        (true, false) => CODE_FILES,
        _ => DOC_FILES,
    };
    Some(CodeScope {
        files: files.iter().map(|g| g.to_string()).collect(),
        except_files: if tests {
            TEST_FILES.iter().map(|g| g.to_string()).collect()
        } else {
            Vec::new()
        },
        everywhere: true,
        changes: false,
    })
}

#[cfg(test)]
mod tests;
