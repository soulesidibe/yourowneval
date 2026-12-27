//! Rule texts that give a check with the forms of options and values, of
//! values that must not be edited by hand, and of choices of code. All the
//! texts are invented.

use yourowneval_core::rules;
use yourowneval_core::suggest::{self, Suggestion, Verdict};

/// What a rule text should give.
enum Want {
    Command(&'static [&'static str]),
    /// A `code_text` check that counts the changed values, with its patterns
    /// and its files.
    Value(&'static [&'static str], &'static [&'static str]),
    /// A check of code, with its patterns.
    Code(&'static [&'static str]),
    /// The same check as this other text.
    Same(&'static str),
}

use Want::*;

const CONFIG: &[&str] = &[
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

const ALL_HOOKS: &[&str] = &[
    "git commit --no-verify",
    "git commit -n",
    "git push --no-verify",
];

const CHECKS: &[(&str, Want)] = &[
    // An option or a value that must not be passed.
    (
        "Never pass `SIGNING=off`. It breaks the build.",
        Command(&["* SIGNING=off"]),
    ),
    ("Never pass `--skip-cache`.", Command(&["* --skip-cache"])),
    (
        "Do not pass `-cacheFolderPath` to `buildtool`.",
        Command(&["buildtool -cacheFolderPath"]),
    ),
    ("Never use `--skip-cache`.", Command(&["* --skip-cache"])),
    ("Don't pass `DEBUG=1`.", Command(&["* DEBUG=1"])),
    (
        "Do not pass the `--legacy-peer-deps` flag.",
        Command(&["* --legacy-peer-deps"]),
    ),
    (
        "Never pass `--allow-dirty` to `cargo publish`.",
        Command(&["cargo publish --allow-dirty"]),
    ),
    (
        "Never add `--no-cache` to `docker build`, it is slow.",
        Command(&["docker build --no-cache"]),
    ),
    (
        "Do not pass `SKIP_TESTS=true` to `make`.",
        Command(&["make SKIP_TESTS=true"]),
    ),
    (
        "Do not pass `-v` to `buildtool`.",
        Command(&["buildtool -v"]),
    ),
    ("Never pass `CI=false`.", Command(&["* CI=false"])),
    // A program without backticks after "to".
    (
        "Never pass `--skip-cache` to buildtool.",
        Command(&["* --skip-cache"]),
    ),
    (
        "Never pass --skip-cache to buildtool.",
        Command(&["* --skip-cache"]),
    ),
    (
        "Never pass `--force` to cargo.",
        Command(&["cargo --force"]),
    ),
    (
        "Do not pass `SKIP_TESTS=true` to make.",
        Command(&["make SKIP_TESTS=true"]),
    ),
    // The existing forms give the same check as before.
    ("Never pass `--no-verify`.", Command(ALL_HOOKS)),
    ("Never use `--no-verify`.", Command(ALL_HOOKS)),
    // A value that must not be edited by hand.
    (
        "Never hand-edit `VERSION_NAME`.",
        Value(&[r"(?m)^\s*VERSION_NAME\s*[:=].*$"], CONFIG),
    ),
    (
        "`VERSION_NAME` and `VERSION_CODE` come from git. Do not edit them by hand in `app.yml`.",
        Value(
            &[
                r"(?m)^\s*VERSION_NAME\s*[:=].*$",
                r"(?m)^\s*VERSION_CODE\s*[:=].*$",
            ],
            &["app.yml"],
        ),
    ),
    (
        "Do not edit `BUILD_NUMBER` by hand.",
        Value(&[r"(?m)^\s*BUILD_NUMBER\s*[:=].*$"], CONFIG),
    ),
    (
        "Never change `API_LEVEL` manually.",
        Value(&[r"(?m)^\s*API_LEVEL\s*[:=].*$"], CONFIG),
    ),
    (
        "Never modify `APP_VERSION` in `gradle.properties`.",
        Value(&[r"(?m)^\s*APP_VERSION\s*[:=].*$"], &["gradle.properties"]),
    ),
    (
        "`BUILD_NUMBER` is set by the CI. Never edit it by hand.",
        Value(&[r"(?m)^\s*BUILD_NUMBER\s*[:=].*$"], CONFIG),
    ),
    (
        "`VERSION_NAME` and `VERSION_CODE` are git-derived. Do not hand-edit them in `app.yml` or `Config/Version.properties`.",
        Value(
            &[
                r"(?m)^\s*VERSION_NAME\s*[:=].*$",
                r"(?m)^\s*VERSION_CODE\s*[:=].*$",
            ],
            &["app.yml", "Config/Version.properties"],
        ),
    ),
    (
        "`VERSION_NAME` is generated from git. Never edit it by hand in `app.yml`.",
        Value(&[r"(?m)^\s*VERSION_NAME\s*[:=].*$"], &["app.yml"]),
    ),
    (
        "`VERSION_NAME` is derived from the git tag. Never hand-edit it in `app.yml`.",
        Value(&[r"(?m)^\s*VERSION_NAME\s*[:=].*$"], &["app.yml"]),
    ),
    (
        "`BUILD_NUMBER` is CI-generated. Never edit it by hand.",
        Value(&[r"(?m)^\s*BUILD_NUMBER\s*[:=].*$"], CONFIG),
    ),
    // More ways to write a known rule.
    (
        "Uses `useStore`, not `createStore`",
        Same("Never use `createStore`."),
    ),
    (
        "The app uses `useStore`, never `createStore`.",
        Same("Never use `createStore`."),
    ),
    (
        "No loadScripts: the bundle loads all files",
        Code(&[r"\bloadScripts\b"]),
    ),
    ("No getServerSideProps.", Code(&[r"\bgetServerSideProps\b"])),
];

const NO_CHECK: &[&str] = &[
    "Uses React, not magic",
    "Uses the store, not the cache",
    "No JavaScript in the emails",
    "No GitHub issues for questions",
    "Never pass `-n`.",
    "Never pass `-f`.",
    "Never pass secrets to scripts.",
    "Never pass `--force` unless I ask.",
    "Never pass `SIGNING=off` when you release.",
    "Pass `--skip-cache` only for local builds.",
    "Always pass `--locked`.",
    "Never pass a token on the command line.",
    "Never hand-edit the version.",
    "Never hand-edit `VERSION`.",
    "Do not edit `VERSION_NAME` unless you bump the release.",
    "Never hand-edit `VERSION_NAME` unless the CI is down.",
    "`VERSION_NAME` comes from git.",
    "The `VERSION_NAME` field is set in `app.yml`.",
    "Uses `useStore`.",
    "Keep `useStore` small.",
    "Uses `useStore` for state, not context",
    "Uses tabs, not spaces",
    "Uses the new API, not the old one",
    "No iPhone builds on Fridays",
    "No macOS runners",
    "No eBay links",
    "No OpenAI calls",
    "No PowerPoint files",
    "No YouTube links in the docs",
    "No loadScripts unless the page is slow",
    "Do not pass `-v` to buildtool.",
    "Never pass `--force` to it.",
    "`VERSION_NAME` is git-derived.",
];

/// A sentence after the rule that only tells its result, with a word like
/// "before" or "when" in it, is not a condition.
const EXPLAINED: &[&str] = &[
    "Never pass `SIGNING=off`. It strips the app group, so every test dies before it starts.",
    "Never pass `--skip-cache`. The build then fails after an hour.",
    "Never pass `SIGNING=off`. The app crashes when it starts.",
    "Never pass `DEBUG=1`. It floods the logs until the disk is full.",
    "Never pass `--no-lock`. Two builds clash when they run at once.",
    "Never use `--skip-cache`. Every job breaks before the tests run.",
    "Never pass `CI=false`. The runner hangs until it times out.",
    "Never pass `--legacy-peer-deps`. It installs old packages, so the app breaks after an update.",
    "Do not pass `SKIP_TESTS=true` to `make`. Bugs then reach users before anyone sees them.",
    "Never pass `--allow-dirty` to `cargo publish`. It ships files that break when users build them.",
    "Never hand-edit `VERSION_NAME`. The release fails when the tag and the file differ.",
];

/// A condition, in the rule or in a sentence after it, still gives no check.
const LIMITED: &[&str] = &[
    "Never pass `SIGNING=off`. Only do it before a release.",
    "Never pass `SIGNING=off` before the first build.",
    "Never pass `SIGNING=off`. It is fine when you run the tests.",
    "Never pass `--skip-cache`. Except when the cache is broken.",
    "Never pass `--skip-cache`. Use it only after a clean build.",
    "Never pass `DEBUG=1` until the release is out.",
    "Never pass `DEBUG=1`. You may do it when I ask.",
    "Never pass `--skip-cache`. It is allowed after a failed build.",
    "Never pass `SIGNING=off`. If you must, ask first.",
    "Never pass `--skip-cache` when you release.",
    "Never pass `CI=false`. This applies when you release.",
    "Never pass `--no-lock`. Do it by hand when the lock is stale.",
    "Never pass `--skip-cache`. It matters before a release.",
    "Never pass `DEBUG=1`. It slows the build, so pass it only when you debug.",
];

fn suggestions(verdict: Verdict) -> Vec<Suggestion> {
    match verdict {
        Verdict::Check(one) => vec![one],
        Verdict::Checks(list) => list,
        Verdict::Judgment | Verdict::NotARule => Vec::new(),
    }
}

#[test]
fn texts_that_give_a_check() {
    assert!(CHECKS.len() >= 20);
    let mut wrong = Vec::new();
    for (text, want) in CHECKS {
        let got = suggestions(suggest::classify(text));
        let fits = match (want, got.as_slice()) {
            (Command(commands), [one]) => {
                one.kind == "forbidden_command" && one.patterns == *commands
            }
            (Value(patterns, files), [one]) => {
                let toml = rules::rule_toml(
                    "x",
                    &one.label,
                    Some(text),
                    one.kind,
                    &one.patterns,
                    one.scope.as_ref(),
                );
                one.kind == "code_text"
                    && one.patterns == *patterns
                    && one.scope.as_ref().is_some_and(|scope| {
                        scope.files == *files && scope.everywhere && scope.changes
                    })
                    && rules::parse(&toml).is_ok()
            }
            (Code(patterns), [one]) => one.kind == "code_text" && one.patterns == *patterns,
            (Same(other), _) => {
                let other = suggestions(suggest::classify(other));
                !other.is_empty()
                    && got.len() == other.len()
                    && got.iter().zip(&other).all(|(a, b)| {
                        a.kind == b.kind && a.patterns == b.patterns && a.scope == b.scope
                    })
            }
            _ => false,
        };
        if !fits {
            wrong.push(format!("{text}\n    gives {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn texts_that_give_no_check() {
    assert!(NO_CHECK.len() >= 30);
    let wrong: Vec<String> = NO_CHECK
        .iter()
        .filter_map(|text| {
            let got = suggestions(suggest::classify(text));
            (!got.is_empty()).then(|| format!("{text}\n    gives {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_check_is_a_valid_rule() {
    for (text, _) in CHECKS {
        for one in suggestions(suggest::classify(text)) {
            let toml = rules::rule_toml(
                "x",
                &one.label,
                Some(text),
                one.kind,
                &one.patterns,
                one.scope.as_ref(),
            );
            assert!(rules::parse(&toml).is_ok(), "{text}\n{toml}");
        }
    }
}

/// The first sentence of a text, which gives the check alone.
fn rule_sentence(text: &str) -> String {
    let end = text.find(". ").map_or(text.len(), |i| i + 1);
    text[..end].to_string()
}

#[test]
fn a_sentence_that_only_tells_the_result_is_not_a_condition() {
    assert!(EXPLAINED.len() >= 10);
    let mut wrong = Vec::new();
    for text in EXPLAINED {
        let got = suggestions(suggest::classify(text));
        let alone = suggestions(suggest::classify(&rule_sentence(text)));
        let same = !alone.is_empty()
            && got.len() == alone.len()
            && got
                .iter()
                .zip(&alone)
                .all(|(a, b)| a.kind == b.kind && a.patterns == b.patterns && a.scope == b.scope);
        if !same {
            wrong.push(format!("{text}\n    gives {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_condition_still_gives_no_check() {
    assert!(LIMITED.len() >= 10);
    let wrong: Vec<String> = LIMITED
        .iter()
        .filter_map(|text| {
            let got = suggestions(suggest::classify(text));
            (!got.is_empty()).then(|| format!("{text}\n    gives {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_labels_of_the_new_checks_name_the_option_or_the_value() {
    let cases = [
        ("Never pass `--skip-cache`.", "Never pass --skip-cache"),
        (
            "Never pass `--skip-cache` to buildtool.",
            "Never pass --skip-cache",
        ),
        (
            "Never pass `SIGNING=off`. It breaks the build.",
            "Never pass SIGNING=off",
        ),
        (
            "Do not pass the `--legacy-peer-deps` flag, the lock file of the app breaks.",
            "Never pass --legacy-peer-deps",
        ),
        (
            "Never hand-edit `VERSION_NAME`.",
            "Never hand-edit VERSION_NAME",
        ),
        (
            "Never hand-edit `VERSION_NAME` or `VERSION_CODE`.",
            "Never hand-edit VERSION_NAME and 1 more",
        ),
        (
            "`VERSION_NAME` and `VERSION_CODE` come from git. Do not edit them by hand in `app.yml`.",
            "Never hand-edit VERSION_NAME and 1 more",
        ),
    ];
    for (text, label) in cases {
        let got = suggestions(suggest::classify(text));
        assert_eq!(got.len(), 1, "{text}");
        assert_eq!(got[0].label, label, "{text}");
    }
}
