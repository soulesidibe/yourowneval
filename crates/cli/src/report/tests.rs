use super::*;
use crate::layout::{strip, width};

const PLAIN: Style = Style { color: false };
const COLOR: Style = Style { color: true };

fn cell(breaks: usize, checks: usize) -> Cell {
    Cell {
        checks,
        breaks,
        empty: "no check",
    }
}

fn line(number: usize, label: &str, id: &str, main: Cell, subagents: Cell) -> Line {
    Line {
        number,
        label: label.to_string(),
        id: id.to_string(),
        common: false,
        hook: false,
        main,
        subagents,
        merged: Vec::new(),
        models: Vec::new(),
        texts: Vec::new(),
    }
}

/// Every case of the report: a rule broken by two models, a common check,
/// a rule that was not loaded for subagents, a followed rule and one with
/// too few checks. They are in the order of rules.toml.
fn sample() -> Vec<Line> {
    let mut followed = line(
        1,
        "Never edit generated files",
        "no-generated",
        cell(0, 341),
        cell(0, 1_204),
    );
    followed.hook = true;
    let few = line(2, "No WIP commits", "no-wip", cell(0, 3), cell(0, 5));
    let mut npx = line(4, "Never use npx", "no-npx", cell(9, 120), cell(2, 310));
    npx.hook = true;
    npx.models = vec![
        ("claude-opus-5-5".to_string(), cell(5, 80), cell(2, 300)),
        ("claude-sonnet-5-6".to_string(), cell(4, 40), cell(0, 10)),
    ];
    let mut dash = line(
        3,
        "No em dashes in replies",
        "no-em-dash",
        cell(4, 2_310),
        cell(0, 0),
    );
    dash.common = true;
    let mut shouting = line(5, "No shouting", "no-shouting", cell(1, 900), cell(0, 0));
    shouting.subagents.empty = "not loaded";
    vec![followed, few, dash, npx, shouting]
}

#[test]
fn full_report() {
    let text = render(&sample(), 8, 30, PLAIN);
    assert_eq!(
        text,
        "\
BROKEN                                           main agent     subagents
  4  Never use npx                               9 of 120       2 of 310
       claude-opus-5-5                           5 of 80        2 of 300
       claude-sonnet-5-6                         4 of 40        0 of 10
       A Claude Code hook can block this.
  3  No em dashes in replies (common check)      4 of 2,310     no check
  5  No shouting                                 1 of 900       not loaded

FOLLOWED
  1  Never edit generated files                  0 of 341       0 of 1,204

NOT ENOUGH DATA
  2  No WIP commits                              0 of 3         0 of 5

9 of 120 means 9 breaks in 120 checks.
A common check is not in your rule files. Claude was never told it.

Next
  See each break of a rule        yourowneval show 4
  Make a picture to share         yourowneval report --card my-rules.png
  See the 8 unchecked rules       yourowneval rules
"
    );
}

/// The report of the example: a broken rule with a hook, a rule broken by
/// two models, and a followed rule.
fn example() -> Vec<Line> {
    let mut npx = line(
        1,
        "Never use npx",
        "never-use-npx",
        cell(8, 140),
        cell(5, 20),
    );
    npx.models = vec![
        ("claude-opus-5-5".to_string(), cell(8, 140), cell(0, 0)),
        ("claude-sonnet-5-6".to_string(), cell(0, 0), cell(5, 20)),
    ];
    let mut log = line(
        3,
        "No console.log in TypeScript code",
        "no-console-log",
        cell(5, 40),
        cell(0, 0),
    );
    log.hook = true;
    let co_author = line(
        5,
        "No co-author line in commits",
        "no-co-author",
        cell(0, 20),
        cell(0, 0),
    );
    vec![npx, log, co_author]
}

const EXAMPLE: &str = "\
BROKEN                                           main agent     subagents
  3  No console.log in TypeScript code           5 of 40        no check
       A Claude Code hook can block this.
  1  Never use npx                               8 of 140       5 of 20
       claude-opus-5-5                           8 of 140       no check
       claude-sonnet-5-6                         no check       5 of 20

FOLLOWED
  5  No co-author line in commits                0 of 20        no check

5 of 40 means 5 breaks in 40 checks.

Next
  See each break of a rule        yourowneval show 3
  Make a picture to share         yourowneval report --card my-rules.png
  See the 12 unchecked rules      yourowneval rules
";

#[test]
fn the_example_report() {
    assert_eq!(render(&example(), 12, 30, PLAIN), EXAMPLE);
}

fn red(text: &str) -> String {
    format!("\x1b[1;31m{text}\x1b[0m")
}

fn green(text: &str) -> String {
    format!("\x1b[1;32m{text}\x1b[0m")
}

fn yellow(text: &str) -> String {
    format!("\x1b[33m{text}\x1b[0m")
}

fn cyan(text: &str) -> String {
    format!("\x1b[36m{text}\x1b[0m")
}

fn dim(text: &str) -> String {
    format!("\x1b[2m{text}\x1b[0m")
}

fn bold(text: &str) -> String {
    format!("\x1b[1m{text}\x1b[0m")
}

#[test]
fn the_example_report_in_color() {
    let gap = |n: usize| " ".repeat(n);
    let expected = [
        format!(
            "{}{}{}{}{}",
            red("BROKEN"),
            gap(43),
            dim("main agent"),
            gap(5),
            dim("subagents")
        ),
        format!(
            "  {}  No console.log in TypeScript code{}{}{}{}",
            yellow("3"),
            gap(11),
            red("5 of 40"),
            gap(8),
            dim("no check")
        ),
        "       A Claude Code hook can block this.".to_string(),
        format!(
            "  {}  Never use npx{}{}{}{}",
            yellow("1"),
            gap(31),
            red("8 of 140"),
            gap(7),
            red("5 of 20")
        ),
        format!(
            "       {}{}{}{}{}",
            dim("claude-opus-5-5"),
            gap(27),
            red("8 of 140"),
            gap(7),
            dim("no check")
        ),
        format!(
            "       {}{}{}{}{}",
            dim("claude-sonnet-5-6"),
            gap(25),
            dim("no check"),
            gap(7),
            red("5 of 20")
        ),
        String::new(),
        green("FOLLOWED"),
        format!(
            "  {}  No co-author line in commits{}{}{}{}",
            yellow("5"),
            gap(16),
            green("0 of 20"),
            gap(8),
            dim("no check")
        ),
        String::new(),
        dim("5 of 40 means 5 breaks in 40 checks."),
        String::new(),
        bold("Next"),
        format!(
            "  See each break of a rule        {}",
            cyan("yourowneval show 3")
        ),
        format!(
            "  Make a picture to share         {}",
            cyan("yourowneval report --card my-rules.png")
        ),
        format!(
            "  See the 12 unchecked rules      {}",
            cyan("yourowneval rules")
        ),
    ]
    .map(|line| line + "\n")
    .concat();
    let color = render(&example(), 12, 30, COLOR);
    assert_eq!(color, expected);
    assert_eq!(strip(&color), EXAMPLE);
}

#[test]
fn full_report_in_color_has_the_same_text() {
    let color = render(&sample(), 8, 30, COLOR);
    assert!(color.contains(&bold("NOT ENOUGH DATA")), "{color}");
    assert!(color.contains(&dim("not loaded")), "{color}");
    // The counts of a rule with too few checks are not green.
    assert!(
        color.contains(&format!("{}{}", "0 of 3", " ".repeat(9))),
        "{color}"
    );
    assert_eq!(strip(&color), render(&sample(), 8, 30, PLAIN));
}

#[test]
fn the_highest_share_of_breaks_comes_first() {
    let lines = vec![
        line(1, "Few of many", "a", cell(5, 1_000), cell(0, 0)),
        line(2, "Many of few", "b", cell(3, 10), cell(0, 0)),
        line(3, "Half", "c", cell(1, 2), cell(0, 0)),
    ];
    let text = render(&lines, 0, 30, PLAIN);
    let order: Vec<usize> = ["Half", "Many of few", "Few of many"]
        .iter()
        .map(|label| text.find(label).unwrap())
        .collect();
    assert!(order.is_sorted(), "{text}");
    assert!(
        text.contains("1 of 2 means 1 break in 2 checks.\n"),
        "{text}"
    );
    assert!(
        text.contains("  See each break of a rule        yourowneval show 3\n"),
        "{text}"
    );
    // With no unchecked rule, the last step is left out.
    assert!(
        text.ends_with("yourowneval report --card my-rules.png\n"),
        "{text}"
    );
}

#[test]
fn the_counts_of_the_first_broken_line_may_be_those_of_the_subagents() {
    let lines = vec![line(1, "Sub", "sub", cell(0, 7), cell(2, 3))];
    let text = render(&lines, 0, 30, PLAIN);
    assert!(
        text.contains("2 of 3 means 2 breaks in 3 checks.\n"),
        "{text}"
    );
}

#[test]
fn a_rule_with_one_break_is_broken_even_with_few_checks() {
    let lines = vec![line(1, "Once", "once", cell(1, 1), cell(0, 0))];
    let text = render(&lines, 0, 30, PLAIN);
    assert!(text.starts_with("BROKEN "), "{text}");
    assert!(!text.contains("NOT ENOUGH DATA"), "{text}");
}

#[test]
fn ten_checks_with_no_break_are_enough() {
    let lines = vec![
        line(1, "Ten", "ten", cell(0, 4), cell(0, 6)),
        line(2, "Nine", "nine", cell(0, 9), cell(0, 0)),
    ];
    let text = render(&lines, 1, 30, PLAIN);
    assert_eq!(
        text,
        "\
FOLLOWED                                         main agent     subagents
  1  Ten                                         0 of 4         0 of 6

NOT ENOUGH DATA
  2  Nine                                        0 of 9         no check

2 of 50 means 2 breaks in 50 checks.
No break. All 19 checks were followed.

Next
  Make a picture to share         yourowneval report --card my-rules.png
  See the 1 unchecked rule        yourowneval rules
"
    );
}

#[test]
fn no_check_at_all_tells_to_read_a_longer_period() {
    let lines = vec![line(1, "Nothing", "nothing", cell(0, 0), cell(0, 0))];
    let text = render(&lines, 1, 7, PLAIN);
    assert!(
        text.ends_with(
            "  1  Nothing                                     no check       no check\n\
             \n\
             No rule was checked in the last 7 days. Use --days to read a longer period.\n\
             \n\
             Next\n\
             \x20 See the 1 unchecked rule        yourowneval rules\n"
        ),
        "{text}"
    );
    // With nothing to do next, there is no section "Next".
    let text = render(&lines, 0, 7, PLAIN);
    assert!(text.ends_with("longer period.\n"), "{text}");
}

#[test]
fn every_line_fits_in_80_columns() {
    let long = "A very long label that goes on and on and does not stop anywhere soon";
    let arabic = "لا تستخدم npx أبدا في أي مشروع من مشاريع الشركة لأن الأوامر تختلف كثيرا";
    let chinese = "不要在生产环境中直接修改数据库的结构也不要删除任何表格";
    let mut lines = Vec::new();
    for n in 1..=1_200 {
        let label = [long, arabic, chinese][n % 3];
        let mut one = line(n, label, "long", cell(12_345, 123_456), cell(9_999, 99_999));
        one.common = n % 2 == 0;
        one.hook = true;
        one.models = vec![
            (label.to_string(), cell(1, 2), cell(3, 4)),
            ("claude-opus-5-5".to_string(), cell(1, 2), cell(3, 4)),
        ];
        lines.push(one);
    }
    let text = render(&lines, 1_200, 30, PLAIN);
    for row in text.lines() {
        assert!(width(row) <= 80, "{row}");
    }
    assert!(
        text.contains(
            "  1200  A very long label... (common check)    12,345 of 123,456 9,999 of 99,999\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("  See the 1,200 unchecked rules   yourowneval rules\n"),
        "{text}"
    );
    // The labels start in the same column, whatever their number.
    assert!(text.contains("\n     2  不要在生产环境"), "{text}");
}

#[test]
fn markdown_table() {
    let text = markdown(&sample(), 8, 30, 212, false);
    assert_eq!(
        text,
        format!(
            "\
Last 30 days, 212 sessions

| Result | Rule | Model | Main agent | Subagents |
| --- | --- | --- | --- | --- |
| Broken | Never use npx | All models | **9 of 120** | **2 of 310** |
| | | claude-opus-5-5 | **5 of 80** | **2 of 300** |
| | | claude-sonnet-5-6 | **4 of 40** | 0 of 10 |
| Broken | No em dashes in replies (common check) | All models | **4 of 2,310** | no check |
| Broken | No shouting | All models | **1 of 900** | not loaded |
| Followed | Never edit generated files | All models | 0 of 341 | 0 of 1,204 |
| Not enough data | No WIP commits | All models | 0 of 3 | 0 of 5 |

2 of 50 means 2 breaks in 50 checks.
A common check is not in your rule files. Claude was never told it.
8 rules are not checked, because a script cannot check them.

Made with yourowneval {}.
",
            env!("CARGO_PKG_VERSION")
        )
    );
}

#[test]
fn markdown_shows_the_rule_text_only_when_asked() {
    let mut lines = sample();
    lines[3].texts = vec![
        "never use npx, use pnpm".to_string(),
        "Do not run npx".to_string(),
    ];
    let without = markdown(&lines, 0, 30, 1, false);
    assert!(!without.contains("use pnpm"), "{without}");
    let with = markdown(&lines, 0, 30, 1, true);
    assert!(
        with.contains(
            "| Result | Rule | Rule text | Model | Main agent | Subagents |\n\
             | --- | --- | --- | --- | --- | --- |\n\
             | Broken | Never use npx | never use npx, use pnpm / Do not run npx | All models |"
        ),
        "{with}"
    );
    assert!(
        with.contains("| | | | claude-opus-5-5 | **5 of 80** |"),
        "{with}"
    );
    assert!(
        with.contains("| Broken | No em dashes in replies (common check) | | All models |"),
        "{with}"
    );
}

/// The `|` signs that end a cell: the ones without a `\` before them.
fn cells(row: &str) -> usize {
    let mut count = 0;
    let mut escaped = false;
    for c in row.chars() {
        if c == '|' && !escaped {
            count += 1;
        }
        escaped = c == '\\' && !escaped;
    }
    count
}

#[test]
fn a_label_with_a_bar_or_a_new_line_keeps_the_table() {
    let mut odd = line(
        1,
        "Never | pipe\nor\r\n  break <!-- here",
        "odd",
        cell(1, 2),
        cell(0, 0),
    );
    odd.texts = vec!["a | b\n\nc \\".to_string()];
    odd.models = vec![
        ("model|x".to_string(), cell(1, 1), cell(0, 0)),
        ("model\ny".to_string(), cell(0, 1), cell(0, 0)),
    ];
    for with_text in [false, true] {
        let text = markdown(std::slice::from_ref(&odd), 0, 30, 1, with_text);
        let rows: Vec<&str> = text.lines().filter(|row| row.starts_with('|')).collect();
        assert_eq!(rows.len(), 5, "{text}");
        let width = if with_text { 7 } else { 6 };
        for row in &rows {
            assert_eq!(cells(row), width, "{row}");
            assert!(row.ends_with(" |"), "{row}");
        }
        assert!(
            rows[2].contains("| Never \\| pipe or break &lt;!-- here |"),
            "{text}"
        );
        assert!(rows[3].contains("| model\\|x |"), "{text}");
        assert!(rows[4].contains("| model y |"), "{text}");
        if with_text {
            assert!(rows[2].contains("| a \\| b c \\\\ |"), "{text}");
        }
    }
}

#[test]
fn the_sentence_names_the_rules_with_the_same_check() {
    assert_eq!(same_check(&[]), None);
    assert_eq!(same_check(&[3]).as_deref(), Some("Same check as rule 3"));
    assert_eq!(
        same_check(&[3, 6, 9]).as_deref(),
        Some("Same check as rules 3, 6 and 9")
    );
    assert_eq!(
        same_check(&[3, 4, 5, 6, 7]).as_deref(),
        Some("Same check as rules 3, 4, 5, 6 and 7")
    );
    assert_eq!(
        same_check(&[3, 4, 5, 6, 7, 8, 9]).as_deref(),
        Some("Same check as rules 3, 4, 5, 6 and 3 more")
    );
}

/// A broken rule with a hook and two models, that shares its check with
/// the rules of `merged`.
fn merged(merged: &[usize]) -> Vec<Line> {
    let mut dash = line(2, "No em dashes in replies", "a", cell(5, 400), cell(0, 0));
    dash.hook = true;
    dash.merged = merged.to_vec();
    dash.models = vec![
        ("claude-opus-5-5".to_string(), cell(5, 400), cell(0, 0)),
        ("claude-sonnet-5-6".to_string(), cell(0, 0), cell(0, 0)),
    ];
    vec![dash]
}

#[test]
fn a_line_tells_the_rules_with_the_same_check_before_the_models() {
    // Two rules, four rules and eight rules with the same check.
    for (numbers, sentence) in [
        (&[3][..], "Same check as rule 3"),
        (&[3, 6, 9], "Same check as rules 3, 6 and 9"),
        (
            &[3, 4, 5, 6, 7, 8, 9],
            "Same check as rules 3, 4, 5, 6 and 3 more",
        ),
    ] {
        let text = render(&merged(numbers), 0, 30, PLAIN);
        let expected = format!(
            "\
BROKEN                                           main agent     subagents
  2  No em dashes in replies                     5 of 400       no check
       {sentence}
       claude-opus-5-5                           5 of 400       no check
       claude-sonnet-5-6                         no check       no check
       A Claude Code hook can block this.
"
        );
        assert!(text.starts_with(&expected), "{text}");
        for row in text.lines() {
            assert!(width(row) <= 80, "{row}");
        }

        let color = render(&merged(numbers), 0, 30, COLOR);
        assert!(
            color.contains(&format!("\n       \u{1b}[2m{sentence}\u{1b}[0m\n")),
            "{color}"
        );
        assert_eq!(strip(&color), text);
        for row in color.lines() {
            assert!(width(&strip(row)) <= 80, "{row}");
        }
    }
    // With many digits, the line still fits in 80 columns.
    let mut lines = merged(&[1_196, 1_197, 1_198, 1_199, 1_200, 1_201]);
    lines[0].number = 1_195;
    let text = render(&lines, 0, 30, PLAIN);
    assert!(
        text.contains("\n          Same check as rules 1196, 1197, 1198, 1199 and 2 more\n"),
        "{text}"
    );
}

#[test]
fn the_markdown_does_not_tell_the_rules_with_the_same_check() {
    let lines = merged(&[3]);
    assert!(!markdown(&lines, 0, 30, 1, false).contains("Same check"));
}
