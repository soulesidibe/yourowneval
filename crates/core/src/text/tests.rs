use super::*;

#[test]
fn white_space_becomes_one_space_and_other_controls_become_a_question_mark() {
    for (text, clean_text) in [
        ("Never use npx", "Never use npx"),
        ("a\nb", "a b"),
        ("a \r\n\t b", "a b"),
        (" a ", " a "),
        ("\n\na\n", " a "),
        ("a\u{1b}]0;title\u{7}b", "a?]0;title?b"),
        ("\u{1b}[31mred\u{1b}[0m", "?[31mred?[0m"),
        ("a\u{7f}b", "a?b"),
        ("a\u{80}b\u{9b}c\u{9f}", "a?b?c?"),
        ("a\u{85}b", "a b"),
        ("a\u{0}b", "a?b"),
    ] {
        assert_eq!(clean(text), clean_text, "{text:?}");
    }
}

#[test]
fn characters_that_change_the_direction_become_a_question_mark() {
    for c in ('\u{202a}'..='\u{202e}').chain('\u{2066}'..='\u{2069}') {
        assert!(changes_direction(c), "{c:?}");
        assert_eq!(clean(&format!("a{c}b")), "a?b", "{c:?}");
    }
    for c in ['\u{2029}', '\u{2065}', '\u{206a}', '\u{200d}', 'a'] {
        assert!(!changes_direction(c), "{c:?}");
    }
}

#[test]
fn letters_of_all_languages_and_joined_emoji_stay_the_same() {
    for text in [
        "\u{c9}vitez les tirets, \u{e7}a co\u{fb}te",
        "\u{644}\u{627} \u{62a}\u{633}\u{62a}\u{62e}\u{62f}\u{645} npx",
        "\u{4e0d}\u{8981}\u{4f7f}\u{7528} npx",
        "\u{41d}\u{438}\u{43a}\u{43e}\u{433}\u{434}\u{430} npx",
        // A family, a hand with a skin tone, a flag and a keycap.
        "\u{1f469}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466} family",
        "\u{1f44d}\u{1f3fd} and \u{1f1f8}\u{1f1f3}",
        "1\u{fe0f}\u{20e3} first",
        "e\u{301} with an accent",
    ] {
        assert_eq!(clean(text), text, "{text:?}");
    }
}
