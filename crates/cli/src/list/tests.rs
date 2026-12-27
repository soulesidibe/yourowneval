use yourowneval_core::rules::parse;

use super::*;
use crate::layout::{strip, width};

const PLAIN: Style = Style { color: false };
const COLOR: Style = Style { color: true };

const CHECKED: &str = r#"[[rule]]
id = "never-use-npx"
label = "Never use npx"
text = "Never use npx, use pnpm."
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "do-not-edit-dist"
label = "Do not edit files in dist"
text = "Do not edit files in `dist/`."
type = "protected_files"
files = ["dist/**"]

[[rule]]
id = "no-console-log"
label = "No console.log in TypeScript code"
text = "No console.log in TypeScript code."
type = "code_text"
forbidden = ['\bconsole\.log\b']
files = ["*.ts"]

[[rule]]
id = "no-em-dash"
label = "No em dashes in replies"
type = "reply_text"
forbidden = ["\u2014"]

[[rule]]
id = "no-co-author"
label = "No co-author line in commits"
type = "commit_message"
forbidden = ["(?im)^co-authored-by:"]
"#;

fn file() -> RulesFile {
    let mut text = CHECKED.to_string();
    text.push_str("\n[[judgment]]\ntext = \"Keep functions short.\"\n");
    text.push_str(
        "\n[[judgment]]\ntext = \"Write the name of a component as a noun, and put the file \
         in the components folder.\"\n",
    );
    for n in 8..=17 {
        text.push_str(&format!(
            "\n[[judgment]]\ntext = \"**Rule** number {n}.\"\n"
        ));
    }
    parse(&text).unwrap()
}

const SHORT: &str = "\
CHECKED (5)
  1  Never use npx                               commands
  2  Do not edit files in dist                   file edits
  3  No console.log in TypeScript code           code
  4  No em dashes in replies                     replies
  5  No co-author line in commits                commit messages

NOT CHECKED YET (12)
   6  Keep functions short.
   7  Write the name of a component as a noun, and put the file in the...
   8  Rule number 8.
   9  Rule number 9.
  10  Rule number 10.
  11  Rule number 11.
  12  Rule number 12.
  13  Rule number 13.
  14  Rule number 14.
  15  Rule number 15.

Next
  List all of them                yourowneval rules --all
  Read a rule in full             yourowneval show 7
  Check more rules                yourowneval prompt
";

#[test]
fn the_rules_with_their_numbers() {
    assert_eq!(render(&file(), Mode::Short, PLAIN), SHORT);
}

#[test]
fn the_rules_in_color() {
    let color = render(&file(), Mode::Short, COLOR);
    let lines: Vec<&str> = color.lines().collect();
    assert_eq!(lines[0], "\x1b[1;32mCHECKED\x1b[0m (5)");
    assert_eq!(
        lines[1],
        format!(
            "  \x1b[33m1\x1b[0m  Never use npx{}\x1b[2mcommands\x1b[0m",
            " ".repeat(31)
        )
    );
    assert_eq!(lines[7], "\x1b[1mNOT CHECKED YET\x1b[0m (12)");
    assert_eq!(lines[8], "   \x1b[33m6\x1b[0m  Keep functions short.");
    assert_eq!(lines[19], "\x1b[1mNext\x1b[0m");
    assert_eq!(
        lines[21],
        "  Read a rule in full             \x1b[36myourowneval show 7\x1b[0m"
    );
    assert_eq!(strip(&color), SHORT);
}

#[test]
fn all_lists_each_rule_on_one_line() {
    let text = render(&file(), Mode::All, PLAIN);
    assert!(
        text.ends_with(
            "  16  Rule number 16.\n  17  Rule number 17.\n\n\
             Next\n  Read a rule in full             yourowneval show 7\n\
             \x20 Check more rules                yourowneval prompt\n"
        ),
        "{text}"
    );
    assert_eq!(strip(&render(&file(), Mode::All, COLOR)), text);
}

#[test]
fn full_prints_the_full_text_and_the_id() {
    let text = render(&file(), Mode::Full, PLAIN);
    assert!(
        text.starts_with(
            "\
CHECKED (5)
  1  Never use npx                               commands
       Id: never-use-npx
       Never use npx, use pnpm.
  2  Do not edit files in dist                   file edits
       Id: do-not-edit-dist
       Do not edit files in `dist/`.
"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "  4  No em dashes in replies                     replies\n\
             \x20      Id: no-em-dash\n\
             \x20      A common check, not from a rule file.\n"
        ),
        "{text}"
    );
    assert!(
        text.ends_with(
            "   7  Write the name of a component as a noun, and put the file in the components folder.\n\
             \x20  8  **Rule** number 8.\n\
             \x20  9  **Rule** number 9.\n\
             \x20 10  **Rule** number 10.\n\
             \x20 11  **Rule** number 11.\n\
             \x20 12  **Rule** number 12.\n\
             \x20 13  **Rule** number 13.\n\
             \x20 14  **Rule** number 14.\n\
             \x20 15  **Rule** number 15.\n\
             \x20 16  **Rule** number 16.\n\
             \x20 17  **Rule** number 17.\n"
        ),
        "{text}"
    );
    assert_eq!(strip(&render(&file(), Mode::Full, COLOR)), text);
}

#[test]
fn a_text_of_several_lines_keeps_its_lines_in_full() {
    let file = parse("[[judgment]]\ntext = \"Keep it short.\\n\\n  - Even tests.\"\n").unwrap();
    assert_eq!(
        render(&file, Mode::Full, PLAIN),
        "NOT CHECKED YET (1)\n  1  Keep it short.\n\n     - Even tests.\n"
    );
}

#[test]
fn each_type_has_simple_words() {
    let words: Vec<&str> = [
        "forbidden_command",
        "protected_files",
        "commit_message",
        "reply_text",
        "code_text",
        "agent_files",
        "root_folder",
    ]
    .iter()
    .map(|kind| kind_words(kind))
    .collect();
    assert_eq!(
        words,
        [
            "commands",
            "file edits",
            "commit messages",
            "replies",
            "code",
            "file edits",
            "folder of commands"
        ]
    );
}

#[test]
fn a_short_list_of_rules_has_no_step_to_list_all() {
    let file = parse(&format!(
        "{CHECKED}\n[[judgment]]\ntext = \"Keep functions short.\"\n"
    ))
    .unwrap();
    let text = render(&file, Mode::Short, PLAIN);
    assert!(
        text.ends_with(
            "NOT CHECKED YET (1)\n  6  Keep functions short.\n\n\
             Next\n  Read a rule in full             yourowneval show 6\n\
             \x20 Check more rules                yourowneval prompt\n"
        ),
        "{text}"
    );
    // With no unchecked rule, there is nothing to do next.
    let text = render(&parse(CHECKED).unwrap(), Mode::Short, PLAIN);
    assert!(text.ends_with("commit messages\n"), "{text}");
    assert_eq!(
        render(&RulesFile::default(), Mode::Short, PLAIN),
        "No rule in rules.toml yet.\n\nNext\n  Choose the rules to check       yourowneval init\n"
    );
}

#[test]
fn every_line_fits_in_80_columns() {
    let long = "A very long label that goes on and on and does not stop anywhere soon at all";
    let arabic = "لا تستخدم npx أبدا في أي مشروع من مشاريع الشركة لأن الأوامر تختلف كثيرا بين الأجهزة";
    let chinese = "不要在生产环境中直接修改数据库的结构也不要删除任何表格或者任何数据和索引";
    let mut text = String::new();
    for n in 0..600 {
        let label = [long, arabic, chinese][n % 3];
        text.push_str(&format!(
            "[[rule]]\nid = \"r{n}\"\nlabel = \"{label}\"\ntype = \"root_folder\"\n\n"
        ));
        text.push_str(&format!("[[judgment]]\ntext = \"{label} {n}\"\n\n"));
    }
    let file = parse(&text).unwrap();
    for mode in [Mode::Short, Mode::All] {
        let out = render(&file, mode, PLAIN);
        for line in out.lines() {
            assert!(width(line) <= 80, "{line}");
        }
    }
    let out = render(&file, Mode::All, PLAIN);
    assert!(
        out.contains("\n   601  A very long label that goes on and on and does"),
        "{out}"
    );
    assert!(out.contains("\n  1200  不要在生产环境"), "{out}");
}

#[test]
fn the_rules_for_a_person_have_their_own_section_after_the_others() {
    let text = format!(
        "{CHECKED}\n[[judgment]]\ntext = \"Write clear names.\"\nperson = true\n\n\
         [[judgment]]\ntext = \"Keep functions short.\"\n\n\
         [[judgment]]\ntext = \"The store keeps its data.\"\n\n\
         [[information]]\ntext = \"The store keeps its data.\"\n"
    );
    let file = parse(&text).unwrap();
    let out = render(&file, Mode::Short, PLAIN);
    assert!(
        out.ends_with(
            "\nNOT CHECKED YET (1)\n  6  Keep functions short.\n\n\
             A PERSON MUST JUDGE (1)\n\
             yourowneval cannot tell if Claude follows these rules.\n\
             \x20 7  Write clear names.\n\n\
             Next\n\
             \x20 Read a rule in full             yourowneval show 6\n\
             \x20 Check more rules                yourowneval prompt\n"
        ),
        "{out}"
    );
    assert_eq!(strip(&render(&file, Mode::Short, COLOR)), out);
    // The numbers are the same for show.
    assert_eq!(
        crate::show::find(&file, "7"),
        Ok(crate::show::Target::Unchecked(7, "Write clear names."))
    );

    // With only rules for a person, there is no section of rules not
    // checked yet, and nothing for Claude.
    let file = parse("[[judgment]]\ntext = \"Write clear names.\"\nperson = true\n").unwrap();
    assert_eq!(
        render(&file, Mode::Short, PLAIN),
        "A PERSON MUST JUDGE (1)\n\
         yourowneval cannot tell if Claude follows these rules.\n\
         \x20 1  Write clear names.\n\n\
         Next\n\
         \x20 Read a rule in full             yourowneval show 1\n"
    );
}
