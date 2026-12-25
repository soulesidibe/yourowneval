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
