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
    assert_eq!(source.subagent, Some(AgentId("a/b/agent-x.jsonl".into())));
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
