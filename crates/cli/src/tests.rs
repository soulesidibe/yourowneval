use super::*;

#[test]
fn color_only_on_a_terminal_without_no_color() {
    assert!(use_color(true, None));
    assert!(use_color(true, Some(OsString::new())));
    assert!(!use_color(true, Some(OsString::from("1"))));
    assert!(!use_color(false, None));
}

#[test]
fn numbers_have_a_comma_between_thousands() {
    assert_eq!(number(0), "0");
    assert_eq!(number(999), "999");
    assert_eq!(number(2_310), "2,310");
    assert_eq!(number(1_234_567), "1,234,567");
    assert_eq!(plural(1, "check", "checks"), "1 check");
    assert_eq!(plural(1_204, "check", "checks"), "1,204 checks");
}

#[test]
fn a_slow_reading_on_a_terminal_is_told_once() {
    let mut out = Vec::new();
    let (value, told) = tell_when_slow(Duration::from_millis(10), true, &mut out, || {
        std::thread::sleep(Duration::from_millis(300));
        7
    });
    assert_eq!(value, 7);
    assert!(told);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "Reading the logs. This can take some minutes on a slow disk.\n"
    );
}

#[test]
fn a_fast_reading_prints_nothing_and_does_not_wait() {
    let mut out = Vec::new();
    let start = std::time::Instant::now();
    let (value, told) = tell_when_slow(Duration::from_secs(30), true, &mut out, || 7);
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(value, 7);
    assert!(!told);
    assert!(out.is_empty());
}

#[test]
fn a_slow_reading_without_a_terminal_prints_nothing() {
    let mut out = Vec::new();
    let (value, told) = tell_when_slow(Duration::from_millis(10), false, &mut out, || {
        std::thread::sleep(Duration::from_millis(300));
        7
    });
    assert_eq!(value, 7);
    assert!(!told);
    assert!(out.is_empty());
}
