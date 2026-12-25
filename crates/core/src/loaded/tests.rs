use super::*;

#[test]
fn normalize_trims_and_joins_white_space() {
    assert_eq!(normalize("  Never   use\tnpx \n"), "never use npx");
    assert_eq!(normalize("never\nuse\r\n  npx"), "never use npx");
}

#[test]
fn normalize_drops_list_markers_on_each_line() {
    for text in [
        "- never use npx",
        "* never use npx",
        "+ never use npx",
        "1. never use npx",
        "12) never use npx",
        "  -   never use npx",
    ] {
        assert_eq!(normalize(text), "never use npx", "{text}");
    }
    assert_eq!(
        normalize("- never use npx\n* no em dashes\n"),
        "never use npx no em dashes"
    );
}

#[test]
fn normalize_keeps_what_is_not_a_list_marker() {
    assert_eq!(normalize("-x is a flag"), "-x is a flag");
    assert_eq!(normalize("2026 is the year"), "2026 is the year");
    assert_eq!(normalize("use a - b"), "use a - b");
    assert_eq!(normalize("-"), "-");
    assert_eq!(normalize(""), "");
}

#[test]
fn normalize_ignores_letter_case_beyond_ascii() {
    assert_eq!(normalize("ÉVITE les Tirets"), "évite les tirets");
}

#[test]
fn the_root_of_a_rule_file_is_its_folder_or_the_folder_above_claude() {
    assert_eq!(rule_root("/work/shop/CLAUDE.md"), Some("/work/shop"));
    assert_eq!(
        rule_root("/work/shop/.claude/CLAUDE.md"),
        Some("/work/shop")
    );
    assert_eq!(
        rule_root("/work/shop/.claude/rules/style.md"),
        Some("/work/shop")
    );
    assert_eq!(
        rule_root("/work/shop/packages/app/CLAUDE.md"),
        Some("/work/shop/packages/app")
    );
    assert_eq!(
        rule_root("/work/.claudeish/CLAUDE.md"),
        Some("/work/.claudeish")
    );
    assert_eq!(
        rule_root("C:\\work\\shop\\.claude\\CLAUDE.md"),
        Some("C:\\work\\shop")
    );
    assert_eq!(rule_root("CLAUDE.md"), None);
}

fn loaded_event(session: &str, agent: Agent, time: i64, files: &[(&str, RuleKind)]) -> Event {
    Event {
        session: session.to_string(),
        time: Timestamp(time),
        version: None,
        agent,
        cwd: None,
        kind: EventKind::RulesLoaded {
            files: files
                .iter()
                .map(|(path, kind)| crate::logs::RuleFile {
                    path: path.to_string(),
                    kind: kind.clone(),
                    content: "- Run commands from the repo root.\n".to_string(),
                })
                .collect(),
        },
    }
}

#[test]
fn the_roots_are_the_project_files_that_hold_the_text() {
    let events = [
        loaded_event(
            "s1",
            Agent::Main,
            10,
            &[
                ("/home/me/.claude/CLAUDE.md", RuleKind::User),
                ("/work/shop/CLAUDE.md", RuleKind::Project),
            ],
        ),
        loaded_event(
            "s1",
            Agent::Main,
            20,
            &[("/work/shop/packages/app/CLAUDE.md", RuleKind::Project)],
        ),
        loaded_event(
            "s1",
            Agent::Main,
            30,
            &[(
                "/work/shop/CLAUDE.local.md",
                RuleKind::Other("Local".into()),
            )],
        ),
    ];
    let loaded = Loaded::new(&events);
    let rule = loaded.rule("Run commands from the repo root.");
    assert_eq!(
        rule.roots("s1", &Agent::Main, Timestamp(5)),
        Vec::<&str>::new()
    );
    assert_eq!(
        rule.roots("s1", &Agent::Main, Timestamp(10)),
        ["/work/shop"]
    );
    assert_eq!(
        rule.roots("s1", &Agent::Main, Timestamp(30)),
        ["/work/shop", "/work/shop/packages/app"]
    );
    assert_eq!(
        rule.roots("s2", &Agent::Main, Timestamp(30)),
        Vec::<&str>::new()
    );
    let other = loaded.rule("Never use npx.");
    assert_eq!(
        other.roots("s1", &Agent::Main, Timestamp(30)),
        Vec::<&str>::new()
    );
}
