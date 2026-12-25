use crate::suggest::{ROOT_FOLDER, Verdict, classify};

const ALL: &[&str] = &[];

/// Texts that give a check, with its folders.
const CHECKS: &[(&str, &[&str])] = &[
    ("Run commands from the repo root.", ALL),
    ("Always run commands from the root of the repository.", ALL),
    (
        "Run all commands from the project root, never `cd` into subfolders.",
        ALL,
    ),
    ("Stay in the repo root. Do not `cd` into packages.", ALL),
    ("Never change directory, run everything from the root.", ALL),
    ("Run every command from the repository root.", ALL),
    (
        "Always run shell commands from the root of the project.",
        ALL,
    ),
    ("Execute all commands from the workspace root.", ALL),
    ("Run commands from the monorepo root folder.", ALL),
    ("Stay at the repo root.", ALL),
    ("Always stay in the root directory of the repository.", ALL),
    ("Run bash commands only from the repo root.", ALL),
    (
        "Do not `cd` into subdirectories, run commands from the repo root.",
        ALL,
    ),
    ("Never cd into subfolders.", ALL),
    (
        "Don't change directories. Run all commands from the root.",
        ALL,
    ),
    (
        "Run everything from the repo root; never `cd` into a subfolder.",
        ALL,
    ),
    ("Run commands from the repo root, not from subfolders.", ALL),
    (
        "Always run all commands from the root of the monorepo.",
        ALL,
    ),
    ("Never `cd` into sub-directories.", ALL),
    ("**Run commands from the repo root.**", ALL),
    ("Never `cd` into `packages/`.", &["packages/**"]),
    (
        "Do not `cd` into `apps/` or `packages/`, use `pnpm --filter`.",
        &["apps/**", "packages/**"],
    ),
    ("Don't cd into `services/`.", &["services/**"]),
    (
        "Never `cd` into `packages/`, `apps/` or `tools/`.",
        &["packages/**", "apps/**", "tools/**"],
    ),
    (
        "Avoid `cd` into `apps/web/`; use `npm --prefix` instead.",
        &["apps/web/**"],
    ),
    ("Never change directory into `backend/`.", &["backend/**"]),
    ("Do not `cd` into `packages`.", &["packages/**"]),
    ("Never cd into packages/.", &["packages/**"]),
    // Common ways to write the rule.
    ("All commands must be run from the repo root.", ALL),
    ("Commands must run from the repo root.", ALL),
    ("You must run all commands from the root directory.", ALL),
    ("IMPORTANT: Always run commands from the repo root.", ALL),
    ("Important: Always run commands from the repo root.", ALL),
    ("Note: Always run commands from the repo root.", ALL),
    ("Rule: Always run commands from the repo root.", ALL),
    ("Never use `cd`. Run commands from the repo root.", ALL),
    (
        "Do not use `cd`; run all commands from the project root.",
        ALL,
    ),
    ("Run commands from the repo root, do not use `cd`.", ALL),
    (
        "Run commands from the repo root and never `cd` into packages.",
        ALL,
    ),
    (
        "Run commands from the repo root instead of `cd`-ing into packages.",
        ALL,
    ),
    (
        "Run commands from the repo root (never `cd` into `packages/`).",
        ALL,
    ),
    ("Keep the working directory at the repo root.", ALL),
    ("Always work from the repo root.", ALL),
    ("Never `cd` into a package directory.", ALL),
    ("Don't `cd` into individual packages.", ALL),
    (
        "Do not `cd` into package folders, use `pnpm --filter` or `turbo run`.",
        ALL,
    ),
    ("Run commands from the repository's root.", ALL),
    ("Always run commands from the top-level directory.", ALL),
    ("Do not run commands from subfolders.", ALL),
    ("Never `cd` into `packages/*`.", &["packages/**"]),
    // More texts in the style of rule files.
    (
        "Always run commands from the repository root, never from a subdirectory.",
        ALL,
    ),
    (
        "**Important:** run every command from the root of the monorepo.",
        ALL,
    ),
    (
        "Never `cd` into `apps/*` or `packages/*`; use `pnpm --filter` instead.",
        &["apps/**", "packages/**"],
    ),
    (
        "All shell commands should be executed from the project root.",
        ALL,
    ),
    (
        "Do not change directories into packages; run everything from the root.",
        ALL,
    ),
    ("Keep your shell in the repo root.", ALL),
    (
        "You should always run commands from the workspace root.",
        ALL,
    ),
    ("NOTE: never `cd` into subdirectories.", ALL),
    (
        "Run commands from the repo root rather than `cd`-ing into a package.",
        ALL,
    ),
    (
        "Commands should always be run from the top-level folder of the repo.",
        ALL,
    ),
    (
        "Don't run any commands inside `packages/`.",
        &["packages/**"],
    ),
];

/// Texts that give no check of this type.
const NOT_CHECKS: &[&str] = &[
    // About one command.
    "Run `npm test` from the repo root.",
    "Run `pnpm install` only from the root.",
    // With a condition.
    "Run commands from the repo root, except in `mobile/`.",
    "Run commands from the repo root unless I ask otherwise.",
    "Run commands from the repo root when you build.",
    "Run commands from the repo root if possible.",
    "Always run commands from the repo root, but `cd` into `docs/` to build the site.",
    "Never `cd` into `packages/` unless asked.",
    // Another folder.
    "Run the server from `backend/`.",
    "Run commands from `packages/app`.",
    "Run all commands from the `frontend/` folder.",
    "Run tests from the package folder.",
    "Run commands from the root of each package.",
    // Not about commands.
    "The config is in the repo root.",
    "Create new files in the repo root.",
    "Keep the repo root clean.",
    "Put scripts in the repo root.",
    "The repo root has a Makefile.",
    // The opposite.
    "Always `cd` into the package before you run its tests.",
    "Use `cd` to go into a package first.",
    "cd into packages/app before running tests.",
    "Do not run commands from the repo root.",
    // About cd alone, or with another goal.
    "Never use cd.",
    "Never change directory.",
    "Never `cd` into `node_modules/` to edit files.",
    "- [ ] Run commands from the repo root.",
    // Close to the common ways, but about something else.
    "Never use `cd`.",
    "Run git commands from the repo root.",
    "Run all test commands from the repo root.",
    "Run commands from the repo root in CI.",
    "Run commands from the repo root using `make`.",
    "Never `cd` into `packages/legacy/` without asking.",
    "Never `cd` into the repo root.",
    "Do not `cd` out of the repo root.",
    "Stay in the project folder.",
    "Do not `cd` into `../other-repo`.",
    "Run commands from the root of `apps/web`.",
    "Run commands from the root user.",
    "Keep the files at the repo root.",
    "Always work from the main branch.",
    // More texts in the style of rule files.
    "Run `pnpm build` from the repo root, never from a package.",
    "Run commands from the repo root unless a package README says otherwise.",
    "Run database migrations from the repo root.",
    "Never `cd` into `dist/` or edit built files.",
    "Keep the repo root tidy.",
    "Work from a feature branch, never from main.",
    "Commands that touch Docker must run from the repo root.",
    "IMPORTANT: Run tests from the package folder.",
    "Note: the repo root holds the lockfile.",
    "Do not run commands from the repo root in production.",
    "Run commands from the repo root and commit often.",
    "Never run commands from `packages/` as root.",
];

fn root_check(text: &str) -> Option<Vec<String>> {
    match classify(text) {
        Verdict::Check(s) if s.kind == ROOT_FOLDER => Some(s.patterns),
        Verdict::Checks(list) => list
            .into_iter()
            .find(|s| s.kind == ROOT_FOLDER)
            .map(|s| s.patterns),
        _ => None,
    }
}

#[test]
fn these_texts_give_a_check() {
    assert!(CHECKS.len() >= 20);
    let mut wrong = Vec::new();
    for (text, folders) in CHECKS {
        let found = root_check(text);
        if found.as_deref() != Some(&folders.iter().map(|f| f.to_string()).collect::<Vec<_>>()[..])
        {
            wrong.push(format!("{text:?}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn these_texts_give_no_check() {
    assert!(NOT_CHECKS.len() >= 20);
    let wrong: Vec<&&str> = NOT_CHECKS
        .iter()
        .filter(|text| root_check(text).is_some())
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_label_names_the_folders() {
    let label = |text: &str| match classify(text) {
        Verdict::Check(s) => (s.label, s.looks_for),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        label("Run commands from the repo root.").0,
        "Run commands from the root"
    );
    assert_eq!(
        label("Never `cd` into `packages/`."),
        (
            "Never cd into packages".to_string(),
            "Bash calls that cd into packages/, below the root of the project".to_string()
        )
    );
    assert_eq!(
        label("Do not `cd` into `apps/` or `packages/`, use `pnpm --filter`.").0,
        "Never cd into apps or packages"
    );
    assert_eq!(
        label("Run commands from the repo root.").1,
        "Bash calls that cd into a folder below the root of the project"
    );
}
