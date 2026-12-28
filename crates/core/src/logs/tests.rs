use super::*;

fn time(text: &str) -> Option<i64> {
    Timestamp::parse(text).map(|t| t.0)
}

#[test]
fn timestamp_reads_utc_with_milliseconds() {
    assert_eq!(time("1970-01-01T00:00:00.000Z"), Some(0));
    assert_eq!(time("2026-12-01T10:00:00.123Z"), Some(1_796_119_200_123));
}

#[test]
fn timestamp_reads_offsets_and_other_fractions() {
    assert_eq!(
        time("2026-12-01T11:30:00+01:30"),
        time("2026-12-01T10:00:00Z")
    );
    assert_eq!(
        time("2026-12-01T08:00:00-02:00"),
        time("2026-12-01T10:00:00Z")
    );
    assert_eq!(time("1970-01-01T00:00:00.5Z"), Some(500));
    assert_eq!(time("1970-01-01T00:00:00.123456Z"), Some(123));
}

#[test]
fn timestamp_handles_leap_days() {
    let feb_29 = time("2028-02-29T00:00:00Z");
    assert_eq!(time("2028-03-01T00:00:00Z"), feb_29.map(|t| t + 86_400_000));
    assert_eq!(time("2027-02-29T00:00:00Z"), None);
}

fn week(text: &str) -> String {
    Timestamp::parse(text).unwrap().iso_week().to_string()
}

#[test]
fn iso_week_is_counted_in_utc() {
    assert_eq!(week("2026-12-24T12:00:00Z"), "2026-W52");
    assert_eq!(week("2026-12-21T00:00:00Z"), "2026-W52");
    assert_eq!(week("2026-12-20T23:59:59Z"), "2026-W51");
    // Monday 00:30 at UTC+1 is still Sunday in UTC.
    assert_eq!(week("2026-12-21T00:30:00+01:00"), "2026-W51");
}

#[test]
fn iso_week_crosses_the_year() {
    assert_eq!(week("2026-12-31T00:00:00Z"), "2026-W53");
    assert_eq!(week("2027-01-01T00:00:00Z"), "2026-W53");
    assert_eq!(week("2027-01-04T00:00:00Z"), "2027-W01");
    assert_eq!(week("2024-12-30T00:00:00Z"), "2025-W01");
    assert_eq!(week("2021-01-03T00:00:00Z"), "2020-W53");
    assert_eq!(week("1970-01-01T00:00:00Z"), "1970-W01");
}

#[test]
fn timestamp_is_shown_in_utc() {
    let shown = Timestamp::parse("2026-12-01T11:30:05.250+01:00")
        .unwrap()
        .to_string();
    assert_eq!(shown, "2026-12-01 10:30:05 UTC");
    assert_eq!(Timestamp(-1).to_string(), "1969-12-31 23:59:59 UTC");
}

#[test]
fn timestamp_rejects_bad_text() {
    for text in [
        "",
        "2026-12-01",
        "2026-12-01T10:00:00",
        "2026-13-01T10:00:00Z",
        "2026-12-01T24:00:00Z",
        "2026-12-01T10:00:00.Z",
        "2026-12-01T10:00:00Zx",
        "2026-1x-01T10:00:00Z",
        "２０２６-12-01T10:00:00Z",
    ] {
        assert_eq!(time(text), None, "{text}");
    }
}

#[test]
fn path_id_is_stable_and_short() {
    let id = PathId::of(Path::new("/work/logs/a.jsonl"));
    assert_eq!(id, PathId::of(Path::new("/work/logs/a.jsonl")));
    assert_ne!(id, PathId::of(Path::new("/work/logs/b.jsonl")));
    assert_eq!(id.to_string().len(), 8);
    assert_eq!(PathId::of(Path::new("")).to_string(), "811c9dc5");
}

#[test]
fn source_of_a_main_session() {
    let source = Source::of(Path::new("/r"), Path::new("/r/-work-app/s1.jsonl"));
    assert_eq!(source.session.as_deref(), Some("s1"));
    assert!(source.subagent.is_none());
}

#[test]
fn source_of_a_subagent_in_a_deeper_folder() {
    let path = Path::new("/r/-work-app/s1/subagents/a/b/agent-x.jsonl");
    let source = Source::of(Path::new("/r"), path);
    assert_eq!(source.session.as_deref(), Some("s1"));
    assert_eq!(
        source.subagent,
        Some(AgentId {
            path: "a/b/agent-x.jsonl".into(),
            kind: None
        })
    );
}

#[test]
fn filter_keeps_needed_types_only() {
    let filter = Filter::new();
    assert!(filter.may_need(br#"{"type":"assistant"}"#));
    assert!(filter.may_need(br#"{"type": "assistant"}"#));
    assert!(filter.may_need(br#"{"type":"attachment","attachment":{"type":"instructions"}}"#));
    assert!(filter.may_need(br#"{"type":"attachment","attachment":{"type":"nested_memory"}}"#));
    assert!(!filter.may_need(br#"{"type":"attachment","attachment":{"type":"hook"}}"#));
    assert!(!filter.may_need(br#"{"type":"user","text":"say \"assistant\""}"#));
    assert!(!filter.may_need(br#"{"type":"progress"}"#));
}

#[test]
fn the_name_of_an_agent_is_not_a_part_of_its_identity() {
    use std::collections::HashSet;
    let id = |kind: Option<&str>| AgentId {
        path: "agent-x.jsonl".into(),
        kind: kind.map(String::from),
    };
    assert_eq!(id(None), id(Some("go-expert")));
    let set: HashSet<_> = [id(None), id(Some("go-expert"))].into_iter().collect();
    assert_eq!(set.len(), 1);
    assert_ne!(
        id(None),
        AgentId {
            path: "agent-y.jsonl".into(),
            kind: None
        }
    );
}

#[path = "../../tests/support/mod.rs"]
mod support;

mod links {
    use super::support::{To, below, links_permitted, symlink};
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let path = std::env::temp_dir()
                .join(format!("yourowneval-find-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(path.join("logs")).unwrap();
            TempDir(path)
        }

        /// The folder, or `None` when this computer does not permit
        /// symbolic links.
        fn with_links(name: &str) -> Option<TempDir> {
            let dir = TempDir::new(name);
            links_permitted(&dir.0).then_some(dir)
        }

        fn write(&self, relative: &str) {
            let path = below(&self.0, relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }

        fn link(&self, target: &str, link: &str, to: To) {
            let link = below(&self.0, link);
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            symlink(&below(&self.0, target), &link, to).unwrap();
        }

        /// The parts of the path of each file, below the log folder.
        fn found(&self) -> Vec<Vec<String>> {
            let root = self.0.join("logs");
            let found = find_files(&root).unwrap();
            found
                .files
                .iter()
                .map(|file| {
                    let relative = file.path.strip_prefix(&root).unwrap();
                    relative
                        .iter()
                        .map(|part| part.to_string_lossy().into_owned())
                        .collect()
                })
                .collect()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_path_that_is_not_behind_a_link_is_kept() {
        let Some(dir) = TempDir::with_links("direct") else {
            return;
        };
        dir.write("logs/-work-app/s1.jsonl");
        dir.write("logs/-work-app/s1/subagents/agent-a.jsonl");
        // Both links are smaller than the real path.
        dir.link("logs/-work-app", "logs/-work-a", To::Folder);
        dir.link("logs/-work-app/s1.jsonl", "logs/-work-0/s1.jsonl", To::File);
        assert_eq!(
            dir.found(),
            [
                &["-work-app", "s1", "subagents", "agent-a.jsonl"][..],
                &["-work-app", "s1.jsonl"],
            ]
        );
    }

    #[test]
    fn with_only_links_the_smallest_path_is_kept() {
        let Some(dir) = TempDir::with_links("smallest") else {
            return;
        };
        dir.write("disk/p/s1.jsonl");
        dir.write("disk/p/s1/subagents/agent-a.jsonl");
        dir.link("disk/p", "logs/-work-z", To::Folder);
        dir.link("disk/p", "logs/-work-b", To::Folder);
        dir.link("disk/p/s1.jsonl", "logs/-work-c/s1.jsonl", To::File);
        assert_eq!(
            dir.found(),
            [
                &["-work-b", "s1", "subagents", "agent-a.jsonl"][..],
                &["-work-b", "s1.jsonl"],
            ]
        );
    }

    #[test]
    fn a_file_in_a_linked_folder_and_behind_a_smaller_link_keeps_the_smaller() {
        let Some(dir) = TempDir::with_links("mixed") else {
            return;
        };
        dir.write("disk/p/s1.jsonl");
        dir.link("disk/p", "logs/-work-z", To::Folder);
        dir.link("disk/p/s1.jsonl", "logs/-work-a/s1.jsonl", To::File);
        assert_eq!(dir.found(), [["-work-a", "s1.jsonl"]]);
    }
}
