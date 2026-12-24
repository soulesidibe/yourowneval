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
