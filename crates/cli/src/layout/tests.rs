use super::*;

const PLAIN: Style = Style { color: false };

#[test]
fn a_chinese_character_takes_two_columns() {
    assert_eq!(width("Never use npx"), 13);
    assert_eq!(width("不要使用"), 8);
    // Lam and alef are drawn as one letter.
    assert_eq!(width("لا تستخدم"), 8);
    assert_eq!(pad("不要", 6), "不要  ");
    assert_eq!(pad("too long", 3), "too long");
}

#[test]
fn a_long_text_is_cut_at_the_end_of_a_word() {
    let text =
        "Write the name of a component as a noun, and put the file in the folder of its page";
    let short = fit(text, 64);
    assert_eq!(
        short,
        "Write the name of a component as a noun, and put the file in..."
    );
    assert!(width(&short) <= 64);
    assert_eq!(fit("Keep functions short.", 64), "Keep functions short.");
    // A comma before the dots is dropped.
    assert_eq!(fit("one, two three", 10), "one...");
}

#[test]
fn a_text_without_spaces_is_cut_inside_its_word() {
    assert_eq!(fit("claude-haiku-4-5-20251001-long", 12), "claude-ha...");
    let chinese = "不要在生产环境中直接修改数据库的结构";
    let short = fit(chinese, 13);
    assert_eq!(short, "不要在生产...");
    assert!(width(&short) <= 13);
}

#[test]
fn the_marks_of_markdown_are_removed_from_the_short_text() {
    assert_eq!(plain("- **Never** use `npx`."), "Never use npx.");
    assert_eq!(plain("## Keep *functions* short"), "Keep functions short");
    assert_eq!(plain("1. Do not edit `dist/`."), "Do not edit dist/.");
    assert_eq!(plain("> No ~~WIP~~ commits"), "No WIP commits");
    // A glob and a name with `_` keep their marks.
    assert_eq!(
        plain("Never edit *.lock or my_file"),
        "Never edit *.lock or my_file"
    );
    assert_eq!(plain("Use _snake_case_ names"), "Use snake_case names");
    assert_eq!(plain("Keep\n  it\tshort"), "Keep it short");
}

#[test]
fn next_lists_each_step_with_its_command() {
    let steps = [
        ("See your report", "yourowneval".to_string()),
        ("Read a rule in full", "yourowneval show 17".to_string()),
    ];
    assert_eq!(
        next(&steps, PLAIN),
        "\nNext\n\
         \x20 See your report                 yourowneval\n\
         \x20 Read a rule in full             yourowneval show 17\n"
    );
    assert_eq!(
        next(&steps[..1], Style { color: true }),
        "\n\x1b[1mNext\x1b[0m\n  See your report                 \x1b[36myourowneval\x1b[0m\n"
    );
    assert_eq!(next(&[], PLAIN), "");
}

#[test]
fn a_rule_number_is_yellow_and_aligned_to_the_right() {
    assert_eq!(rule_number(7, 2, PLAIN), " 7");
    assert_eq!(rule_number(7, 1, Style { color: true }), "\x1b[33m7\x1b[0m");
    assert_eq!(digits(9), 1);
    assert_eq!(digits(1_200), 4);
}

#[test]
fn removing_the_codes_gives_the_text_without_color() {
    let style = Style { color: true };
    let text = format!(
        "{} {} {} {} {} {}",
        style.red("a"),
        style.green("b"),
        style.yellow("c"),
        style.cyan("d"),
        style.dim("e"),
        style.bold("f")
    );
    assert_eq!(strip(&text), "a b c d e f");
}
