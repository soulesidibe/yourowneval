use super::*;

const PLAIN: Style = Style { color: false };

fn cell(breaks: usize, checks: usize) -> Cell {
    Cell {
        checks,
        breaks,
        empty: "no check",
    }
}

fn line(label: &str, id: &str, main: Cell, subagents: Cell) -> Line {
    Line {
        label: label.to_string(),
        id: id.to_string(),
        common: false,
        hook: false,
        main,
        subagents,
        models: Vec::new(),
        texts: Vec::new(),
    }
}

/// Every case of the report: a rule broken by two models, a common check,
/// a rule that was not loaded for subagents, a followed rule and one with
/// too few checks. They are in the order of rules.toml.
fn sample() -> Vec<Line> {
    let mut followed = line(
        "Never edit generated files",
        "no-generated",
        cell(0, 341),
        cell(0, 1_204),
    );
    followed.hook = true;
    let few = line("No WIP commits", "no-wip", cell(0, 3), cell(0, 5));
    let mut npx = line("Never use npx", "no-npx", cell(9, 120), cell(2, 310));
    npx.hook = true;
    npx.models = vec![
        ("claude-opus-5-5".to_string(), cell(5, 80), cell(2, 300)),
        ("claude-sonnet-5-6".to_string(), cell(4, 40), cell(0, 10)),
    ];
    let mut dash = line(
        "No em dashes in replies",
        "no-em-dash",
        cell(4, 2_310),
        cell(0, 0),
    );
    dash.common = true;
    let mut shouting = line("No shouting", "no-shouting", cell(1, 900), cell(0, 0));
    shouting.subagents.empty = "not loaded";
    vec![followed, few, dash, npx, shouting]
}

#[test]
fn full_report() {
    let text = render(&sample(), 8, 30, PLAIN);
    assert_eq!(
        text,
        "\
BROKEN                                        main agent        subagents
  Never use npx                               9 of 120          2 of 310
    claude-opus-5-5                           5 of 80           2 of 300
    claude-sonnet-5-6                         4 of 40           0 of 10
    A Claude Code hook can block this.
  No em dashes in replies (common check)      4 of 2,310        no check
  No shouting                                 1 of 900          not loaded
FOLLOWED
  Never edit generated files                  0 of 341          0 of 1,204
NOT ENOUGH DATA
  No WIP commits                              0 of 3            0 of 5

2 of 50 means 2 breaks in 50 checks.
A common check is not in your rule files. Claude was never told it.
8 rules are not checked, because a script cannot check them: yourowneval rules
See each break: yourowneval show no-npx
"
    );
}

#[test]
fn full_report_in_color_has_the_same_text() {
    let color = render(&sample(), 8, 30, Style { color: true });
    assert!(color.contains("\x1b[1;31mBROKEN\x1b[0m"), "{color}");
    assert!(color.contains("\x1b[1;32mFOLLOWED\x1b[0m"), "{color}");
    assert!(color.contains("\x1b[1;31m9 of 120\x1b[0m"), "{color}");
    let mut plain = String::new();
    let mut rest = color.as_str();
    while let Some(start) = rest.find('\x1b') {
        plain.push_str(&rest[..start]);
        let end = rest[start..].find('m').unwrap();
        rest = &rest[start + end + 1..];
    }
    plain.push_str(rest);
    assert_eq!(plain, render(&sample(), 8, 30, PLAIN));
}

#[test]
fn the_highest_share_of_breaks_comes_first() {
    let lines = vec![
        line("Few of many", "a", cell(5, 1_000), cell(0, 0)),
        line("Many of few", "b", cell(3, 10), cell(0, 0)),
        line("Half", "c", cell(1, 2), cell(0, 0)),
    ];
    let text = render(&lines, 0, 30, PLAIN);
    let order: Vec<usize> = ["Half", "Many of few", "Few of many"]
        .iter()
        .map(|label| text.find(label).unwrap())
        .collect();
    assert!(order.is_sorted(), "{text}");
    assert!(
        text.ends_with("See each break: yourowneval show c\n"),
        "{text}"
    );
}

#[test]
fn a_rule_with_one_break_is_broken_even_with_few_checks() {
    let lines = vec![line("Once", "once", cell(1, 1), cell(0, 0))];
    let text = render(&lines, 0, 30, PLAIN);
    assert!(text.starts_with("BROKEN "), "{text}");
    assert!(!text.contains("NOT ENOUGH DATA"), "{text}");
}

#[test]
fn ten_checks_with_no_break_are_enough() {
    let lines = vec![
        line("Ten", "ten", cell(0, 4), cell(0, 6)),
        line("Nine", "nine", cell(0, 9), cell(0, 0)),
    ];
    let text = render(&lines, 0, 30, PLAIN);
    assert_eq!(
        text,
        "\
FOLLOWED                                      main agent        subagents
  Ten                                         0 of 4            0 of 6
NOT ENOUGH DATA
  Nine                                        0 of 9            no check

2 of 50 means 2 breaks in 50 checks.
No break. All 19 checks were followed.
"
    );
}

#[test]
fn no_check_at_all_tells_to_read_a_longer_period() {
    let lines = vec![line("Nothing", "nothing", cell(0, 0), cell(0, 0))];
    let text = render(&lines, 1, 7, PLAIN);
    assert!(
        text.ends_with(
            "1 rule is not checked, because a script cannot check it: yourowneval rules\n\
             No rule was checked in the last 7 days. Use --days to read a longer period.\n"
        ),
        "{text}"
    );
}

#[test]
fn every_line_fits_in_80_columns() {
    let long = "A very long label that goes on and on and does not stop anywhere soon";
    let mut lines = vec![line(
        long,
        "long",
        cell(12_345, 123_456),
        cell(9_999, 99_999),
    )];
    lines[0].common = true;
    lines[0].hook = true;
    lines[0].models = vec![
        (long.to_string(), cell(1, 2), cell(3, 4)),
        ("claude-opus-5-5".to_string(), cell(1, 2), cell(3, 4)),
    ];
    let text = render(&lines, 1_000, 30, PLAIN);
    for row in text.lines() {
        assert!(row.chars().count() <= 80, "{row}");
    }
    assert!(
        text.contains("  A very long label that go... (common check) 12,345 of 123,456 9,999"),
        "{text}"
    );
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
