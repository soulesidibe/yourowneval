use crate::suggest::{AGENT_FILES, Verdict, classify};

const GO: &[&str] = &["*.go"];
const TS: &[&str] = &["*.ts", "*.tsx", "*.mts", "*.cts"];
const BACKEND: &[&str] = &["*.go", "go.mod", "server/**"];

/// Texts that give a check, with its agents and its files.
const CHECKS: &[(&str, &[&str], &[&str])] = &[
    (
        "Go files are written by the `go-expert` agent.",
        &["go-expert"],
        GO,
    ),
    (
        "The go-expert agent must write every Go file, `go.mod` and everything in `server/`. \
         Hand the work over, do not edit these files yourself.",
        &["go-expert"],
        BACKEND,
    ),
    (
        "All backend code (Go, Gin, `go.mod`, anything in `server/`) must be written by the \
         go-expert agent.",
        &["go-expert"],
        BACKEND,
    ),
    (
        "Every Go file and `go.mod` is written by the `go-expert` agent (tests by \
         `test-expert`). Do not edit them yourself.",
        &["go-expert", "test-expert"],
        &["*.go", "go.mod"],
    ),
    (
        "Delegate all TypeScript files to the `web-dev` agent.",
        &["web-dev"],
        TS,
    ),
    (
        "Only the `db-admin` agent edits files in `migrations/`.",
        &["db-admin"],
        &["migrations/**"],
    ),
    (
        "Every Go file is written by the `go-expert` agent. Delegate it.",
        &["go-expert"],
        GO,
    ),
    (
        "Python files are edited only by the `py-expert` agent.",
        &["py-expert"],
        &["*.py", "*.pyi"],
    ),
    (
        "All Rust code must be written by the `rust-expert` subagent.",
        &["rust-expert"],
        &["*.rs"],
    ),
    (
        "Delegate every Swift file to the `ios-dev` agent.",
        &["ios-dev"],
        &["*.swift"],
    ),
    (
        "Only the `docs-writer` agent edits files in `docs/`.",
        &["docs-writer"],
        &["docs/**"],
    ),
    (
        "The `ui-expert` agent writes all CSS files.",
        &["ui-expert"],
        &["*.css", "*.scss", "*.less"],
    ),
    (
        "Kotlin files must only be written by the `android-dev` agent.",
        &["android-dev"],
        &["*.kt", "*.kts"],
    ),
    (
        "Always delegate Go files to the `go-expert` agent.",
        &["go-expert"],
        GO,
    ),
    (
        "`schema.prisma` is edited only by the `db-admin` agent.",
        &["db-admin"],
        &["schema.prisma"],
    ),
    (
        "Only the `my-plugin:go-expert` agent writes Go files.",
        &["my-plugin:go-expert"],
        GO,
    ),
    (
        "Files in `infra/` are written by the `ops-expert` agent.",
        &["ops-expert"],
        &["infra/**"],
    ),
    (
        "Every `.tsx` file is written by the `react-dev` agent.",
        &["react-dev"],
        &["*.tsx"],
    ),
    (
        "Delegate all Java files and `pom.xml` to the `java-expert` agent.",
        &["java-expert"],
        &["*.java", "pom.xml"],
    ),
    (
        "Only the `migrations-bot` agent may edit files in `db/migrations/`.",
        &["migrations-bot"],
        &["db/migrations/**"],
    ),
    (
        "The `web-dev` agent must write every TypeScript file. Do not write them yourself.",
        &["web-dev"],
        TS,
    ),
    (
        "Ruby files are written by the `rails-expert` sub-agent.",
        &["rails-expert"],
        &["*.rb"],
    ),
    (
        "PHP files are changed only by the `php-expert` agent.",
        &["php-expert"],
        &["*.php"],
    ),
    (
        "Use the `go-expert` agent to write all Go files.",
        &["go-expert"],
        GO,
    ),
    (
        "**Go code** must be written by the go-expert agent.",
        &["go-expert"],
        GO,
    ),
    // Sentences after the rule that say it again with other words.
    (
        "All backend code (Go, Gin, go.mod, anything under server/) must be written by the \
         go-expert agent. Delegate via the Agent tool. Do not edit backend files directly.",
        &["go-expert"],
        BACKEND,
    ),
    (
        "Python code must be written by the `py-dev` subagent. Use the Task tool.",
        &["py-dev"],
        &["*.py", "*.pyi"],
    ),
    (
        "Go files are written by the `go-expert` agent. Never edit them by hand.",
        &["go-expert"],
        GO,
    ),
    (
        "Go files are written by the `go-expert` agent. Delegate the work to it. Do not edit \
         Go files directly.",
        &["go-expert"],
        GO,
    ),
    (
        "Swift code is written by the `ios-dev` agent. Delegate with the Agent tool, never edit \
         them by hand.",
        &["ios-dev"],
        &["*.swift"],
    ),
    // A bare extension of a configuration or data file, beside a clear part.
    (
        "Every Go file, go.mod and proto is written by the `go-expert` agent (API polish by \
         `api-expert`). Delegate with the Agent tool. Do not edit them directly.",
        &["go-expert", "api-expert"],
        &["*.go", "go.mod", "*.proto"],
    ),
    (
        "Go files and yaml are written by the `go-expert` agent.",
        &["go-expert"],
        &["*.go", "*.yaml", "*.yml"],
    ),
    // "Do not edit these files, use the agent", which is not a
    // `protected_files` rule: the agent does edit them.
    (
        "Do not edit files in `migrations/` yourself, use the `db-admin` agent.",
        &["db-admin"],
        &["migrations/**"],
    ),
    (
        "Never edit `schema.sql` directly, delegate it to the `db-admin` agent.",
        &["db-admin"],
        &["schema.sql"],
    ),
    // In the style of real rule files.
    (
        "Every `.tf` file is written by the `infra-expert` agent. Use the Task tool.",
        &["infra-expert"],
        &["*.tf"],
    ),
    (
        "Dart code must be written by the `flutter-dev` subagent. Delegate via the Agent tool.",
        &["flutter-dev"],
        &["*.dart"],
    ),
    (
        "Go code, go.mod and go.sum are written only by the `go-expert` agent. Do not edit Go \
         code yourself.",
        &["go-expert"],
        &["*.go", "go.mod", "go.sum"],
    ),
    (
        "Only the `infra-bot` agent edits files under `deploy/`. Never edit them by hand.",
        &["infra-bot"],
        &["deploy/**"],
    ),
    (
        "Kotlin and Java files are written by the `android-dev` agent. Use the Agent tool.",
        &["android-dev"],
        &["*.kt", "*.kts", "*.java"],
    ),
    (
        "Delegate all Rust files and `Cargo.toml` to the `rust-expert` agent. Do not edit Rust \
         files directly.",
        &["rust-expert"],
        &["*.rs", "Cargo.toml"],
    ),
    (
        "Never edit `package.json` directly, use the `web-dev` agent.",
        &["web-dev"],
        &["package.json"],
    ),
    (
        "TypeScript files, json and yaml are written by the `web-dev` agent.",
        &["web-dev"],
        &[
            "*.ts", "*.tsx", "*.mts", "*.cts", "*.json", "*.yaml", "*.yml",
        ],
    ),
    (
        "Protobuf definitions (proto, `buf.yaml`) are written by the `api-expert` agent. \
         Delegate with the Agent tool.",
        &["api-expert"],
        &["*.proto", "buf.yaml"],
    ),
    (
        "Do not edit Ruby files yourself; use the `rails-expert` agent instead.",
        &["rails-expert"],
        &["*.rb"],
    ),
    (
        "Database code (`*.sql`, `migrations/`) is written by the `db-admin` agent. Never edit \
         them manually.",
        &["db-admin"],
        &["*.sql", "migrations/**"],
    ),
];

/// Texts that stay rules that are not checked.
const JUDGMENT: &[&str] = &[
    "All backend code is written by the go-expert agent.",
    "Go files are written by the `go-expert` agent, except small fixes.",
    "Styles and build scripts go to the `web-dev` agent.",
    "Ask the `reviewer` agent to read Go files before a commit.",
    "Consult the `store-expert` agent before you change `store.json`.",
    "Go files are written by the `go-expert` agent when the change is large.",
    "Go files are written by the `go-expert` agent, unless I ask otherwise.",
    "Delegate large refactors to the `go-expert` agent.",
    "Delegate the work to the `go-expert` agent.",
    "Frontend files are written by the `web-dev` agent.",
    "Only the `db-admin` agent edits the database.",
    "The `go-expert` agent reviews every Go file.",
    "Go files are written by the `go-expert` agent. Small fixes are fine.",
    "If you touch Go files, use the `go-expert` agent.",
    "Go files and docs are written by the `go-expert` agent.",
    "Prefer the `go-expert` agent for Go files.",
    "Use the `go-expert` agent for Go files when possible.",
    "Tests (unit, integration) are written by the `test-expert` agent.",
    "Go files are written by the `go-expert` agent or by you.",
    "Never let the `go-expert` agent write Go files.",
    "Go backend code is written by the `go-expert` agent.",
    "Big Go changes are written by the `go-expert` agent.",
    // A sentence after the rule that adds something.
    "Go files are written by the `go-expert` agent. Small fixes are fine to do yourself.",
    "Go files are written by the `go-expert` agent. Do not edit CSS files directly.",
    "Go files are written by the `go-expert` agent. Use the Task tool for large changes.",
    // In the style of real rule files.
    "Go files are written by the `go-expert` agent. Delegate via the Agent tool when it is \
     available.",
    "Python code must be written by the `py-dev` subagent. Do not edit backend files yourself.",
    "Prefer the `go-expert` agent for Go files. Use the Task tool.",
    "SQL is written by the `db-admin` agent.",
    "Config (yaml, json) is written by the `ops-expert` agent.",
    "Go files are written by the `go-expert` agent. Do not edit them, except in an emergency.",
];

/// Texts that give no check of this type, and may not be rules at all.
const NO_AGENT_CHECK: &[&str] = &[
    "Go files are written by an agent.",
    "Go files are written by the main agent.",
    "Go files are reviewed by the `reviewer` agent.",
    "Go files may be written by the `go-expert` agent.",
    "The `go-expert` agent knows Go well.",
    "- [ ] Delegate Go files to the `go-expert` agent.",
    "Do not edit files in `migrations/` yourself, ask the user first.",
    "Never edit `schema.sql` directly, use the migration script.",
    "Do not edit Go files yourself unless the `go-expert` agent fails.",
    "Use the Task tool to run the `go-expert` agent for reviews.",
    "Never edit `schema.sql` directly, use the `db-admin` agent to review it.",
];

fn agent_check(text: &str) -> Option<(Vec<String>, Vec<String>, String)> {
    match classify(text) {
        Verdict::Check(s) if s.kind == AGENT_FILES => {
            let scope = s.scope.unwrap_or_default();
            assert!(scope.except_files.is_empty() && !scope.everywhere);
            Some((s.patterns, scope.files, s.label))
        }
        _ => None,
    }
}

#[test]
fn table_of_texts_that_give_an_agent_check() {
    assert!(CHECKS.len() >= 20, "only {} rows", CHECKS.len());
    let mut wrong = Vec::new();
    for (text, agents, files) in CHECKS {
        match agent_check(text) {
            Some((got_agents, got_files, _)) if got_agents == *agents && got_files == *files => {}
            got => wrong.push(format!("{text:?}: got {got:?}")),
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn table_of_texts_that_give_no_agent_check() {
    assert!(JUDGMENT.len() + NO_AGENT_CHECK.len() >= 20);
    let mut wrong = Vec::new();
    for text in JUDGMENT {
        let got = classify(text);
        if got != Verdict::Judgment {
            wrong.push(format!("{text:?}: got {got:?}"));
        }
    }
    for text in NO_AGENT_CHECK {
        if let Some(got) = agent_check(text) {
            wrong.push(format!("{text:?}: got {got:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn the_label_is_short() {
    let label = |text: &str| agent_check(text).map(|(_, _, label)| label);
    assert_eq!(
        label("Go files are written by the `go-expert` agent.").as_deref(),
        Some("Go files only by go-expert")
    );
    assert_eq!(
        label("Only the `db-admin` agent edits files in `migrations/`.").as_deref(),
        Some("migrations/ only by db-admin")
    );
    assert_eq!(
        label(
            "Every Go file and `go.mod` is written by the `go-expert` agent (tests by \
             `test-expert`). Do not edit them yourself."
        )
        .as_deref(),
        Some("Go files and go.mod only by 2 agents")
    );
    for (text, _, _) in CHECKS {
        let label = label(text).unwrap_or_default();
        assert!(
            (1..=40).contains(&label.chars().count()),
            "{text:?}: {label:?}"
        );
    }
}

#[test]
fn says_what_the_check_looks_for() {
    let Verdict::Check(s) = classify("Only the `db-admin` agent edits files in `migrations/`.")
    else {
        panic!("no check");
    };
    assert_eq!(
        s.looks_for,
        "Edits of files in migrations/ by an agent other than db-admin"
    );
}
