use super::*;
use crate::code;
use crate::suggest::{Verdict, classify};

/// What a rule text should give.
enum Want {
    /// The patterns, the files, whether the tests are left out, and whether
    /// the whole text is read.
    Code(&'static [&'static str], &'static [&'static str], bool, bool),
    Command(&'static [&'static str]),
    Commit(&'static [&'static str]),
    Judgment,
    NotRule,
    /// One check of each type, in this order.
    Many(&'static [Want]),
}

use Want::{Code, Command, Commit, Judgment, Many, NotRule};

const TS: &[&str] = &["*.ts", "*.tsx", "*.mts", "*.cts"];
const JS_ONLY: &[&str] = &["*.js", "*.jsx", "*.mjs", "*.cjs"];
const TS_JS: &[&str] = &[
    "*.ts", "*.tsx", "*.mts", "*.cts", "*.js", "*.jsx", "*.mjs", "*.cjs",
];
const RS: &[&str] = &["*.rs"];
const PY: &[&str] = &["*.py", "*.pyi"];
const GO: &[&str] = &["*.go"];
const SWIFT: &[&str] = &["*.swift"];
const KT: &[&str] = &["*.kt", "*.kts"];
const PHP: &[&str] = &["*.php"];
const CS: &[&str] = &["*.cs"];
const CSS: &[&str] = &["*.css", "*.scss", "*.less"];
const JSX: &[&str] = &["*.jsx", "*.tsx"];
const ALL: &[&str] = &["*"];
const EMOJI: &[&str] = &[r"\p{Emoji_Presentation}"];

const TABLE: &[(&str, Want)] = &[
    // Well-known code, with the language named or known.
    (
        "Never use `any` in TypeScript.",
        Code(&[ANY], TS, false, false),
    ),
    ("Do not use the `any` type.", Code(&[ANY], TS, false, false)),
    ("Avoid any types.", Code(&[ANY], TS, false, false)),
    (
        "No `as any` casts.",
        Code(&[r"\bas\s+any\b"], TS, false, false),
    ),
    (
        "Never use `@ts-ignore`.",
        Code(&[TS_IGNORE], TS_JS, false, true),
    ),
    (
        "Never use `@ts-nocheck`.",
        Code(&[TS_NOCHECK], TS_JS, false, true),
    ),
    (
        "No `var` in JavaScript.",
        Code(&[VAR], JS_ONLY, false, false),
    ),
    (
        "No `console.log` in TypeScript files.",
        Code(&[CONSOLE_LOG], TS, false, false),
    ),
    (
        "No `console.log` in `server/src/`.",
        Code(
            &[CONSOLE_LOG],
            &[
                "server/src/**/*.ts",
                "server/src/**/*.tsx",
                "server/src/**/*.mts",
                "server/src/**/*.cts",
                "server/src/**/*.js",
                "server/src/**/*.jsx",
                "server/src/**/*.mjs",
                "server/src/**/*.cjs",
            ],
            false,
            false,
        ),
    ),
    (
        "No `console.log` outside tests.",
        Code(&[CONSOLE_LOG], TS_JS, true, false),
    ),
    (
        "No `debugger` statements.",
        Code(&[DEBUGGER], TS_JS, false, false),
    ),
    (
        "No enums in TypeScript.",
        Code(&[r"\benum\s+[A-Za-z_$]"], TS, false, false),
    ),
    (
        "Avoid default exports.",
        Code(&[DEFAULT_EXPORT], TS_JS, false, false),
    ),
    (
        "Never use `require()` in TypeScript.",
        Code(&[REQUIRE], TS, false, false),
    ),
    (
        "Never use `eval()` in JavaScript.",
        Code(&[EVAL], JS_ONLY, false, false),
    ),
    (
        "Never use `innerHTML`.",
        Code(&[INNER_HTML], TS_JS, false, false),
    ),
    (
        "Never use `dangerouslySetInnerHTML`.",
        Code(&[DANGEROUS_HTML], TS_JS, false, false),
    ),
    (
        "No inline styles in React components.",
        Code(&[INLINE_STYLE], JSX, false, false),
    ),
    (
        "Never use `!important` in CSS.",
        Code(&[r"!\s*important\b"], CSS, false, false),
    ),
    (
        "Never use `.unwrap()` in Rust code.",
        Code(&[r"\.unwrap\(\)"], RS, false, false),
    ),
    ("No `unwrap()`.", Code(&[r"\.unwrap\(\)"], RS, false, false)),
    (
        "Don't use `expect()` in Rust.",
        Code(&[r"\.expect\("], RS, false, false),
    ),
    ("Never use `panic!`.", Code(&[RUST_PANIC], RS, false, false)),
    (
        "No `todo!()` or `dbg!()` in Rust.",
        Code(&[r"\btodo!", r"\bdbg!"], RS, false, false),
    ),
    (
        "Avoid `unsafe` code in Rust.",
        Code(&[UNSAFE], RS, false, false),
    ),
    (
        "Never use `print()` in Python.",
        Code(&[CALL_PRINT], PY, false, false),
    ),
    (
        "No `print()` in Python, except in tests.",
        Code(&[CALL_PRINT], PY, true, false),
    ),
    (
        "No bare `except:` clauses.",
        Code(&[r"(?m)^[ \t]*except\s*:"], PY, false, false),
    ),
    (
        "Never use wildcard imports in Python.",
        Code(&[r"(?m)^[ \t]*from\s+\S+\s+import\s+\*"], PY, false, false),
    ),
    (
        "Don't use `eval()` in Python.",
        Code(&[EVAL], PY, false, false),
    ),
    (
        "Never add `# type: ignore` comments.",
        Code(&[r"#\s*type:\s*ignore\b"], PY, false, true),
    ),
    (
        "Never use `panic()` in Go.",
        Code(&[r"\bpanic\s*\("], GO, false, false),
    ),
    (
        "No `fmt.Println`.",
        Code(&[r"\bfmt\.Println\b"], GO, false, false),
    ),
    (
        "Avoid `interface{}` in Go.",
        Code(&[r"\binterface\s*\{\s*\}"], GO, false, false),
    ),
    (
        "Never use `try!` in Swift.",
        Code(&[r"\btry!"], SWIFT, false, false),
    ),
    ("Never use `as!`.", Code(&[r"\bas!"], SWIFT, false, false)),
    (
        "Never use `print()` in Swift.",
        Code(&[CALL_PRINT], SWIFT, false, false),
    ),
    (
        "Do not import `XCTest`.",
        Code(
            &[r"(?m)^[ \t]*(?:@testable\s+)?import\s+XCTest\b"],
            SWIFT,
            false,
            false,
        ),
    ),
    (
        "Never use `!!` in Kotlin.",
        Code(&[r"[\w)\]]!!"], KT, false, false),
    ),
    (
        "No `GlobalScope`.",
        Code(&[r"\bGlobalScope\b"], KT, false, false),
    ),
    (
        "Never use `println()` in Kotlin.",
        Code(&[CALL_PRINTLN], KT, false, false),
    ),
    (
        "No `var_dump()` or `dd()`.",
        Code(&[r"\bvar_dump\s*\(", r"\bdd\s*\("], PHP, false, false),
    ),
    (
        "Never use `dynamic` in C#.",
        Code(&[r"\bdynamic\s+[A-Za-z_@]"], CS, false, false),
    ),
    // Other code that clearly is code.
    (
        "Never use `Math.random()` in TypeScript.",
        Code(&[r"\bMath\.random\s*\("], TS, false, false),
    ),
    (
        "Use `logger.info`, not `console.info`.",
        Code(&[r"\bconsole\.info\b"], ALL, false, false),
    ),
    (
        "Never use `useLayoutEffect`.",
        Code(&[r"\buseLayoutEffect\b"], ALL, false, false),
    ),
    (
        "Never use `std::mem::transmute`.",
        Code(&[r"\bstd::mem::transmute\b"], ALL, false, false),
    ),
    // Imports in the form of the language.
    (
        "Never import `lodash` in TypeScript.",
        Code(
            &[
                r#"\bfrom\s*['"]lodash(?:/[^'"\n]*)?['"]|\brequire\s*\(\s*['"]lodash(?:/[^'"\n]*)?['"]\s*\)|\bimport\s*\(?\s*['"]lodash(?:/[^'"\n]*)?['"]"#,
            ],
            TS,
            false,
            true,
        ),
    ),
    (
        "Do not import `numpy` in Python.",
        Code(
            &[r"(?m)^[ \t]*(?:import\s+numpy\b|from\s+numpy(?:\.[\w.]+)?\s+import\b)"],
            PY,
            false,
            false,
        ),
    ),
    // Emojis and dashes in code are read in the whole text.
    ("No emojis in code.", Code(EMOJI, CODE_FILES, false, true)),
    ("No emojis in code or docs.", Code(EMOJI, ALL, false, true)),
    // Other forms.
    ("No emojis in commit messages.", Commit(EMOJI)),
    ("Do NOT use `agvtool`.", Command(&["agvtool"])),
    ("Do NOT use `fastlane`.", Command(&["fastlane"])),
    (
        "Do NOT add Co-authored-by, Generated by, or any AI attribution",
        Commit(&[
            r"(?im)^co-authored-by:",
            r"(?i)\bgenerated (?:by|with)\b",
            r"(?i)\b(?:ai|claude|anthropic)\b",
        ]),
    ),
    // Needs human judgment.
    ("Do not use any global state.", Judgment),
    ("No `console.log` in the server, use the logger.", Judgment),
    ("Never use `println!` in library code.", Judgment),
    // The tests of Rust are in the same file as the code.
    ("Never use `.unwrap()` outside tests.", Judgment),
    // Many languages have these words.
    ("No `print` statements.", Judgment),
    ("Never use `eval`.", Judgment),
    ("No `panic()` calls.", Judgment),
    ("Never use `println`.", Judgment),
    ("Never use enums.", Judgment),
    ("Don't use `var`.", Judgment),
    ("No `dynamic`.", Judgment),
    ("Never use `expect()`.", Judgment),
    ("Never use `unsafe`.", Judgment),
    ("Never use `require()`.", Judgment),
    ("Do not import `lodash`.", Judgment),
    // A condition.
    ("No inline styles in components.", Judgment),
    ("Never use `any` in production code.", Judgment),
    ("No `unsafe` without a SAFETY comment.", Judgment),
    ("Never use `useMemo` without measuring.", Judgment),
    ("No `todo!()` in merged code.", Judgment),
    ("Avoid `as any` unless there is no other way.", Judgment),
    ("Never use `!important` in components.", Judgment),
    ("No `console.log` in components.", Judgment),
    ("Avoid `Math.random()` in tests.", Judgment),
    ("Never use `useState` in server components.", Judgment),
    (
        "Don't use `UIApplication.shared` in SwiftUI views.",
        Judgment,
    ),
    (
        "Never use the `any` keyword when a better type exists.",
        Judgment,
    ),
    // Not code.
    ("Never use `foo_bar`.", Judgment),
    ("Never use `src/utils.ts`.", Judgment),
    ("Never use `!` in TypeScript.", Judgment),
    ("Do not add `#[allow(clippy::...)]`.", Judgment),
    ("No 'this used to...' in code comments.", Judgment),
    // The rule after another part of the sentence.
    (
        "Strict typing - no `any` types",
        Code(&[ANY], TS, false, false),
    ),
    (
        "Strict typing \u{2014} no `any` types.",
        Code(&[ANY], TS, false, false),
    ),
    (
        "Strict typing: no `any` types.",
        Code(&[ANY], TS, false, false),
    ),
    (
        "Strict mode on; no `any`; use the shared types.",
        Code(&[ANY], TS, false, false),
    ),
    (
        "Strict mode; avoid `any` (the linter reports it).",
        Code(&[ANY], TS, false, false),
    ),
    ("Strict typing - no `any` in production code.", Judgment),
    ("Strict mode; avoid `any` when you can.", Judgment),
    ("Strict typing - no shortcuts.", Judgment),
    // Bold on one word.
    (
        "**Never** use `require()`, ES modules only.",
        Code(&[REQUIRE], TS_JS, false, false),
    ),
    (
        "Do **not** use `eval` in JavaScript.",
        Code(&[EVAL], JS_ONLY, false, false),
    ),
    (
        "Do **not** use `@ts-ignore`.",
        Code(&[TS_IGNORE], TS_JS, false, true),
    ),
    ("**Never** use `any`.", Code(&[ANY], TS, false, false)),
    ("Do **not** use `eval`.", Judgment),
    ("**Never** use `require()`, prefer imports.", Judgment),
    // Lists with several forbidden things.
    (
        "Do not use `--no-verify`, `@ts-ignore` or `eslint-disable`, and do not lower a limit to pass.",
        Many(&[
            Command(&[
                "git commit --no-verify",
                "git commit -n",
                "git push --no-verify",
            ]),
            Code(&[TS_IGNORE, ESLINT_DISABLE], TS_JS, false, true),
        ]),
    ),
    (
        "Never use `git push --force` or `any` types.",
        Many(&[
            Command(&["git push --force"]),
            Code(&[ANY], TS, false, false),
        ]),
    ),
    (
        "No `any` types, no console.log in production.",
        Code(&[ANY], TS, false, false),
    ),
    (
        "No `any` types unless a library forces it, no console.log.",
        Judgment,
    ),
    // Commit messages.
    (
        "Never use emojis in commit messages or mention Claude.",
        Commit(&[r"\p{Emoji_Presentation}", r"(?i)\bclaude\b"]),
    ),
    ("No attribution to Claude.", Commit(&[r"(?i)\bclaude\b"])),
    (
        "NO attribution to AI tools.",
        Commit(&[r"(?i)\b(?:ai|claude|anthropic)\b"]),
    ),
    ("No attribution to the original authors.", Judgment),
    // The program after "not".
    ("Bun 1.2 (NOT npm)", Command(&["npm"])),
    ("Python with uv (not pip)", Command(&["pip"])),
    ("Package manager: pnpm, not yarn", Command(&["yarn"])),
    ("Tests use unittest (not pytest).", Command(&["pytest"])),
    ("Prefix with `Stub` (NOT `Mock`).", Judgment),
    ("Mocks: hand-written fakes (not `MockK`).", Judgment),
    // Code named by a preference.
    (
        "`async/await` only. No `.then()` chains.",
        Code(&[THEN], TS_JS, false, false),
    ),
    ("`async/await` only. No callbacks.", Judgment),
    // A phrase in quotes needs a verb of speech.
    (
        "Never describe code that is gone. No \"this was once...\", no story about the change.",
        Judgment,
    ),
    ("Avoid \"simply\" and \"just\".", Judgment),
    ("No \"quick fix\" comments.", Judgment),
    // The place at the end is for each part of the list.
    (
        "No emojis, no sales language (\"super fast\") in code or docs.",
        Code(EMOJI, ALL, false, true),
    ),
    ("No emojis, no sales language in the UI.", Judgment),
    (
        "Do not use `any`, and never run `npm audit fix`.",
        Many(&[Code(&[ANY], TS, false, false), Command(&["npm audit fix"])]),
    ),
    // A sentence that describes the code tells a fact, so it is not a rule.
    (
        "`CartPreview` (`src/CartPreview.tsx`) knows nothing about the page: no `useMemo`, no timer.",
        NotRule,
    ),
    (
        "`lib/compat.R` holds old names for `fetchAll()` (now a helper, no side effects) and `load()` (now a wrapper).",
        NotRule,
    ),
    (
        "`OrderTable` draws rows and nothing more: no `useEffect`, no fetch.",
        NotRule,
    ),
    (
        "`src/clock.ts` is pure: no `Date.now()`, no globals.",
        NotRule,
    ),
    (
        "The `Mailer` class (no retries) has no `console.log` calls.",
        NotRule,
    ),
    (
        "`utils/text.py` has `slugify()` (no regex) and `print_table()` for the reports.",
        NotRule,
    ),
    // The negative word ends at the next clause with a positive verb.
    (
        "Never edit the slides; change the text and run `python3 tools/slides.py`.",
        Judgment,
    ),
    (
        "Do not touch the generated client. Edit the schema and run `npm run codegen`.",
        Judgment,
    ),
    (
        "Never change the lock file by hand and use `cargo update -p` instead.",
        Judgment,
    ),
    // An import, not a command.
    (
        "Import the test functions from `acme/test`, not `jest`.",
        Judgment,
    ),
    ("Tests import helpers from `vitest`, not `mocha`.", Judgment),
    ("Mock with the `vitest` module, not `jest`.", Judgment),
    ("Extend `BaseView`, not `React.Component`.", Judgment),
    // A bare list of technologies is a choice.
    ("No Python, Electron or jQuery.", Judgment),
    ("No Docker, Redis or Kafka.", Judgment),
    ("No webpack, no Babel.", Judgment),
    // The place at the end decides the files.
    (
        "Do not add `LangVersion` (or `Nullable`) to project files.",
        Judgment,
    ),
    ("Never put `console.log` in build scripts.", Judgment),
    ("Do not add `@ts-ignore` to the snapshots.", Judgment),
    // Near these forms, a rule.
    (
        "No `@ts-ignore` or `@ts-expect-error`.",
        Code(&[TS_IGNORE, r"@ts-expect-error\b"], TS_JS, false, true),
    ),
    (
        "Never run `npm publish`, and use the release script instead.",
        Command(&["npm publish"]),
    ),
    (
        "Run the tests with `vitest`, not `jest`.",
        Command(&["jest"]),
    ),
    ("Use pnpm, no npm.", Command(&["npm"])),
    (
        "Do not add `@ts-ignore` to TypeScript files.",
        Code(&[TS_IGNORE], TS, false, true),
    ),
    (
        "`Parser` is pure. Never use `console.log` in TypeScript.",
        Code(&[CONSOLE_LOG], TS, false, false),
    ),
    // After "or", a new verb is still forbidden: "never" is for it too.
    (
        "Never run `tofu apply` or `tofu import`, including through `bin/tf` or a saved plan.",
        Command(&["tofu apply", "tofu import"]),
    ),
    (
        "Do not run `cap` commands or treat `/srv/app` as the live app.",
        Command(&["cap"]),
    ),
    (
        "Do not run `make deploy` or change the version.",
        Command(&["make deploy"]),
    ),
    (
        "Never push, amend, or rewrite history automatically.",
        Command(&["git push"]),
    ),
    (
        "Work on this branch only; never push, amend, or rewrite history",
        Command(&["git push"]),
    ),
    (
        "Never run `git stash` and never run `git rebase`.",
        Command(&["git stash", "git rebase"]),
    ),
    (
        "Never run `kubectl delete` or `kubectl drain`, even through a script.",
        Command(&["kubectl delete", "kubectl drain"]),
    ),
    (
        "Do not run `terraform destroy` or edit the state file.",
        Command(&["terraform destroy"]),
    ),
    (
        "Do not run `npm publish` or bump the version yourself.",
        Command(&["npm publish"]),
    ),
    (
        "Never run `docker system prune` and never run `docker volume rm`.",
        Command(&["docker system prune", "docker volume rm"]),
    ),
    (
        "Do not run `git reset --hard` and use `git restore` for one file.",
        Command(&["git reset --hard"]),
    ),
    (
        "Never run `rm -rf` or delete folders, including in scripts.",
        Command(&["rm -rf"]),
    ),
    // A code span of operators after "use" is about code.
    ("Never use `:=`. Always declare the type.", Judgment),
    ("Do not use `<=>`. Compare the fields one by one.", Judgment),
    ("Never use `?:` for defaults.", Judgment),
    ("Avoid `=>` in class bodies.", Judgment),
    // Near these forms, a condition or a back reference still needs care.
    (
        "Work on this branch only; never push, unless asked.",
        Judgment,
    ),
    (
        "Never run `git push` and run it only after review.",
        Judgment,
    ),
    (
        "Do not run `make deploy` or change the version when asked.",
        Judgment,
    ),
    ("Never use `print()`. Use it only for debugging.", Judgment),
];

fn describe(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Check(s) => match &s.scope {
            Some(scope) => format!(
                "{} {:?} files {:?} tests {} all {}",
                s.kind,
                s.patterns,
                scope.files,
                !scope.except_files.is_empty(),
                scope.everywhere
            ),
            None => format!("{} {:?}", s.kind, s.patterns),
        },
        Verdict::Checks(list) => list
            .iter()
            .map(|s| describe(&Verdict::Check(s.clone())))
            .collect::<Vec<_>>()
            .join(" and "),
        Verdict::Judgment => "judgment".to_string(),
        Verdict::NotARule => "not a rule".to_string(),
    }
}

fn right(got: &Verdict, want: &Want) -> bool {
    let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match (got, want) {
        (Verdict::Judgment, Judgment) | (Verdict::NotARule, NotRule) => true,
        (Verdict::Check(s), Code(patterns, files, tests, all)) => {
            let Some(scope) = &s.scope else {
                return false;
            };
            s.kind == CODE_TEXT
                && s.patterns == strings(patterns)
                && scope.files == strings(files)
                && scope.except_files.is_empty() != *tests
                && scope.everywhere == *all
        }
        (Verdict::Check(s), Command(patterns)) => {
            s.kind == "forbidden_command" && s.patterns == strings(patterns)
        }
        (Verdict::Check(s), Commit(patterns)) => {
            s.kind == "commit_message" && s.patterns == strings(patterns)
        }
        (Verdict::Checks(list), Many(wants)) => {
            list.len() == wants.len()
                && list
                    .iter()
                    .zip(wants.iter())
                    .all(|(s, want)| right(&Verdict::Check(s.clone()), want))
        }
        _ => false,
    }
}

#[test]
fn table_of_rules_about_code() {
    let code = TABLE.iter().filter(|(_, w)| matches!(w, Code(..))).count();
    let judgment = TABLE.iter().filter(|(_, w)| matches!(w, Judgment)).count();
    assert!(code >= 35, "only {code} rows with code");
    assert!(judgment >= 25, "only {judgment} judgment rows");
    let wrong: Vec<String> = TABLE
        .iter()
        .filter_map(|(text, want)| {
            let got = classify(text);
            (!right(&got, want)).then(|| format!("{text:?}: got {}", describe(&got)))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn the_tests_are_left_out_with_their_usual_names() {
    let Verdict::Check(s) = classify("No `console.log` outside tests.") else {
        panic!("no suggestion");
    };
    let scope = s.scope.expect("a scope");
    for glob in ["*.test.*", "*.spec.*", "__tests__/**", "tests/**"] {
        assert!(scope.except_files.iter().any(|g| g == glob), "{glob}");
    }
}

#[test]
fn the_language_of_the_file_is_used_when_the_rule_names_none() {
    let rust = named("Rust", true);
    let Verdict::Check(s) = crate::suggest::classify_in("Never use `println!`.", rust) else {
        panic!("no suggestion");
    };
    assert_eq!(s.patterns, [RUST_PRINTLN]);
    let python = named("Python", true);
    let Verdict::Check(s) = crate::suggest::classify_in("No `print()` calls.", python) else {
        panic!("no suggestion");
    };
    assert_eq!(s.patterns, [CALL_PRINT]);
    assert_eq!(
        crate::suggest::classify_in("No `print()` calls.", Langs::default()),
        Verdict::Judgment
    );
}

/// A file of each language, for the scanner.
fn path(lang: Lang) -> &'static str {
    match lang {
        TypeScript => "/work/app/a.ts",
        JavaScript => "/work/app/a.js",
        React => "/work/app/a.tsx",
        Css => "/work/app/a.css",
        Rust => "/work/app/a.rs",
        Python => "/work/app/a.py",
        Go => "/work/app/a.go",
        Swift => "/work/app/a.swift",
        Kotlin => "/work/app/a.kt",
        Java => "/work/app/A.java",
        Php => "/work/app/a.php",
        CSharp => "/work/app/a.cs",
        Dart => "/work/app/a.dart",
        Ruby => "/work/app/a.rb",
    }
}

/// For each pattern of the table of well-known code: a text that breaks
/// it, and a text that looks like it but is right.
const CASES: &[(&str, Lang, &str, &str)] = &[
    (
        "eslint-disable",
        TypeScript,
        "// eslint-disable-next-line no-console\nf();",
        "// eslint-enable\nconst disableLint = 1;",
    ),
    (
        "eslint-disable",
        JavaScript,
        "/* eslint-disable */\nf();",
        "const s = \"eslintDisabled\";",
    ),
    (
        ".then()",
        TypeScript,
        "p.then(f);",
        "// p.then(f)\nawait p;",
    ),
    (
        ".then()",
        JavaScript,
        "fetch(u).then((r) => r.json());",
        "const s = \"x.then(y)\"; const thenable = 1;",
    ),
    (
        "the any type",
        TypeScript,
        "let x: any = 1;",
        "let company: Any = f(); let anyone = 1;",
    ),
    (
        "as any",
        TypeScript,
        "f(x as any);",
        "// cast as any later\nf(x as Anything);",
    ),
    (
        "@ts-ignore",
        TypeScript,
        "// @ts-ignore\nf();",
        "// @ts-expect-error\nf();",
    ),
    (
        "@ts-ignore",
        JavaScript,
        "// @ts-ignore\nf();",
        "// @ts-check\nf();",
    ),
    (
        "@ts-nocheck",
        TypeScript,
        "// @ts-nocheck\nf();",
        "// @ts-check\nf();",
    ),
    (
        "@ts-nocheck",
        JavaScript,
        "// @ts-nocheck\nf();",
        "// @ts-check\nf();",
    ),
    (
        "@ts-expect-error",
        TypeScript,
        "// @ts-expect-error\nf();",
        "// @ts-expect-errors are rare\nf();",
    ),
    (
        "@ts-expect-error",
        JavaScript,
        "// @ts-expect-error\nf();",
        "// @ts-expect-errors are rare\nf();",
    ),
    (
        "var",
        TypeScript,
        "var x = 1;",
        "// var x = 1\nconst variable = \"var y\";",
    ),
    (
        "var",
        JavaScript,
        "var x = 1;",
        "// var x = 1\nlet varName = 1;",
    ),
    (
        "console.log",
        TypeScript,
        "console.log(x);",
        "console.error(x); // console.log",
    ),
    (
        "console.log",
        JavaScript,
        "console.log(x);",
        "logger.log(\"console.log\");",
    ),
    (
        "debugger",
        TypeScript,
        "debugger;",
        "const debuggerPort = 9229;",
    ),
    ("debugger", JavaScript, "debugger;", "// debugger\nf();"),
    (
        "enum",
        TypeScript,
        "enum Color { Red }",
        "const Color = { Red: 0 } as const; // enum Color",
    ),
    (
        "export default",
        TypeScript,
        "export default App;",
        "export { App };",
    ),
    (
        "export default",
        JavaScript,
        "export default App;",
        "// export default App;\nexport { App };",
    ),
    (
        "require()",
        TypeScript,
        "const fs = require(\"fs\");",
        "const required = true;",
    ),
    (
        "require()",
        JavaScript,
        "const fs = require(\"fs\");",
        "import fs from \"fs\";",
    ),
    ("eval", TypeScript, "eval(code);", "evaluate(code);"),
    (
        "eval",
        JavaScript,
        "eval(code);",
        "// eval(code)\nrun(code);",
    ),
    ("eval", Python, "eval(code)", "ast.literal_eval(code)"),
    ("eval", Php, "eval($code);", "evaluate($code);"),
    ("eval", Ruby, "eval(code)", "# eval(code)\nevaluate(code)"),
    (
        "innerHTML",
        TypeScript,
        "el.innerHTML = html;",
        "if (el.innerHTML === \"\") { f(); }",
    ),
    (
        "innerHTML",
        JavaScript,
        "el.innerHTML += html;",
        "el.textContent = html;",
    ),
    (
        "dangerouslySetInnerHTML",
        TypeScript,
        "<div dangerouslySetInnerHTML={{ __html: x }} />",
        "<div>{x}</div>; // no dangerouslySetInnerHTML",
    ),
    (
        "dangerouslySetInnerHTML",
        JavaScript,
        "<div dangerouslySetInnerHTML={{ __html: x }} />",
        "const s = \"dangerouslySetInnerHTML\";",
    ),
    (
        "inline styles",
        React,
        "<div style={{ color: \"red\" }} />",
        "<div className=\"red\" />",
    ),
    (
        "inline styles",
        TypeScript,
        "<div style={{ color: \"red\" }} />",
        "const style = { color: \"red\" };",
    ),
    (
        "inline styles",
        JavaScript,
        "<div style={{ color: \"red\" }} />",
        "<div styles={x} />",
    ),
    (
        "!important",
        Css,
        "a { color: red !important; }",
        "/* !important */ a { color: red; }",
    ),
    ("unwrap()", Rust, "x.unwrap();", "x.unwrap_or(0);"),
    ("expect()", Rust, "x.expect(\"y\");", "x.expect_err(\"y\");"),
    (
        "panic!",
        Rust,
        "panic!(\"x\");",
        "// panic!(\"x\")\nstd::panic::catch_unwind(f);",
    ),
    ("panic", Rust, "panic!(\"x\");", "let s = \"panic!\";"),
    ("panic", Go, "panic(err)", "// panic(err)\nlog.Fatal(err)"),
    ("todo!", Rust, "todo!()", "let todo = 1;"),
    (
        "unimplemented!",
        Rust,
        "unimplemented!()",
        "// unimplemented!()\nf();",
    ),
    ("dbg!", Rust, "dbg!(x);", "let dbg = 1; debug!(x);"),
    ("println!", Rust, "println!(\"x\");", "eprintln!(\"x\");"),
    ("println", Rust, "println!(\"x\");", "eprintln!(\"x\");"),
    ("println", Kotlin, "println(\"x\")", "logger.println(\"x\")"),
    (
        "println",
        Java,
        "System.out.println(x);",
        "System.err.println(x);",
    ),
    ("unsafe", Rust, "unsafe { f() }", "#![forbid(unsafe_code)]"),
    (
        "unsafe",
        CSharp,
        "unsafe void F() {}",
        "// unsafe\nvoid F() {}",
    ),
    ("print()", Python, "print(x)", "pprint(x)\nlogger.print(x)"),
    ("print()", Swift, "print(\"x\")", "debugPrint(\"x\")"),
    ("print()", Kotlin, "print(x)", "printer(x)"),
    ("print()", Dart, "print(x);", "debugPrint(x);"),
    (
        "a bare except",
        Python,
        "try:\n    f()\nexcept:\n    pass",
        "try:\n    f()\nexcept ValueError:\n    pass",
    ),
    (
        "import *",
        Python,
        "from os import *",
        "from os import path",
    ),
    (
        "import *",
        Java,
        "import java.util.*;",
        "import java.util.List;",
    ),
    (
        "import *",
        Kotlin,
        "import kotlinx.coroutines.*",
        "import kotlinx.coroutines.launch",
    ),
    (
        "import *",
        TypeScript,
        "import * as fs from \"fs\";",
        "import { readFile } from \"fs\";",
    ),
    (
        "import *",
        JavaScript,
        "import * as fs from \"fs\";",
        "import fs from \"fs\";",
    ),
    (
        "# type: ignore",
        Python,
        "x = f()  # type: ignore",
        "x = f()  # type: int",
    ),
    (
        "fmt.Println",
        Go,
        "fmt.Println(x)",
        "fmt.Printf(\"%d\", x)\ns := \"fmt.Println\"",
    ),
    (
        "interface{}",
        Go,
        "func f(x interface{}) {}",
        "type Reader interface { Read() }",
    ),
    ("try!", Swift, "let x = try! f()", "let x = try? f()"),
    ("as!", Swift, "let x = y as! Int", "let x = y as? Int"),
    (
        "XCTest",
        Swift,
        "import XCTest",
        "import Testing // not XCTest",
    ),
    (
        "!!",
        Kotlin,
        "val n = x!!.length",
        "val ok = a != b && !done\nval s = \"x!!\"",
    ),
    (
        "GlobalScope",
        Kotlin,
        "GlobalScope.launch { }",
        "viewModelScope.launch { } // GlobalScope",
    ),
    (
        "var_dump",
        Php,
        "var_dump($x);",
        "// var_dump($x);\nerror_log($x);",
    ),
    ("dd()", Php, "dd($x);", "$this->add($x);"),
    (
        "dynamic",
        CSharp,
        "dynamic x = Load();",
        "var dynamicValue = Load();",
    ),
    (
        "dynamic",
        Dart,
        "dynamic x = load();",
        "Object x = load(); // dynamic",
    ),
];

/// The matches of a pattern in a whole new file, as a check counts them.
fn matches(pattern: &str, lang: Lang, everywhere: bool, text: &str) -> isize {
    let regex = regex::Regex::new(pattern).expect("valid pattern");
    let scanner = if everywhere {
        None
    } else {
        code::language(path(lang))
    };
    code::change("", text, scanner, true, &[regex]).added
}

#[test]
fn each_known_pattern_finds_the_code_and_not_what_looks_like_it() {
    let mut wrong = Vec::new();
    for known in KNOWN {
        for &(lang, pattern) in known.patterns {
            let Some(&(_, _, bad, good)) = CASES.iter().find(|c| c.0 == known.words && c.1 == lang)
            else {
                wrong.push(format!("{} in {lang:?} has no case", known.words));
                continue;
            };
            if matches(pattern, lang, known.everywhere, bad) != 1 {
                wrong.push(format!("{} in {lang:?} misses {bad:?}", known.words));
            }
            if matches(pattern, lang, known.everywhere, good) != 0 {
                wrong.push(format!("{} in {lang:?} finds {good:?}", known.words));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
