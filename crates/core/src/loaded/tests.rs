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
