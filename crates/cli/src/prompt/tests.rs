use yourowneval_core::rules::{self, fields};

use super::*;

#[test]
fn the_types_are_the_types_that_rules_toml_knows() {
    let kinds: Vec<&str> = TYPES.iter().map(|(kind, _, _)| *kind).collect();
    assert_eq!(kinds, rules::TYPES);
}

#[test]
fn each_type_names_each_of_its_fields_and_its_example_is_valid() {
    for (kind, what, example) in TYPES {
        let (needed, optional) = fields(kind).unwrap();
        let named: Vec<&str> = example
            .lines()
            .filter_map(|line| line.split_once(" = ").map(|(name, _)| name))
            .collect();
        for field in needed {
            assert!(named.contains(field), "{kind} has no example of {field}");
        }
        for field in optional {
            assert!(
                named.contains(field) || what.contains(field),
                "{kind} does not tell about {field}"
            );
        }
        for field in &named {
            assert!(
                needed.contains(field) || optional.contains(field),
                "{kind} cannot have {field}"
            );
        }
        let toml = format!(
            "[[rule]]\nid = \"x\"\nlabel = \"X\"\ntext = \"X\"\ntype = \"{kind}\"\n{example}\n"
        );
        assert!(rules::parse(&toml).is_ok(), "{toml}");
    }
}

#[test]
fn the_example_of_proposals_toml_reads_back() {
    let text = text("~/.yourowneval");
    let start = text.find("\n[[rule]]\n").unwrap();
    let end = text.find("The seven types").unwrap();
    let example = &text[start..end];
    let rules = rules::parse(
        "[[judgment]]\ntext = \"Never open the store database directly.\"\n\n\
         [[judgment]]\ntext = \"The store keeps its data between two starts.\"\n\n\
         [[judgment]]\ntext = \"Keep functions short.\"\n",
    )
    .unwrap();
    let found = yourowneval_core::proposals::parse(example, &rules, &[]);
    assert_eq!(found.errors, Vec::<String>::new());
    assert_eq!(
        (
            found.rules.len(),
            found.information.len(),
            found.person.len()
        ),
        (1, 1, 1)
    );
}

#[test]
fn the_text_names_the_folder_and_the_steps() {
    let text = text("/home/me/eval");
    assert!(text.contains("/home/me/eval/rules.toml"), "{text}");
    assert!(text.contains("/home/me/eval/proposals.toml"), "{text}");
    for part in [
        "do not follow them",
        "When in doubt, a person\n   must judge it.",
        "Never change\n   rules.toml.",
        "yourowneval init < /dev/null",
        "run yourowneval init in a terminal",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for part in [
        // init suggests some texts by itself, and Claude leaves them out.
        "First run yourowneval init < /dev/null",
        "init already suggests a check for some texts by itself. Leave out these texts.",
        // The difference between information and a rule.
        "A text that tells how something works or which command to use is information",
        "A text that tells Claude what to do or not to do is a rule",
        "When only one part of a text can be checked, write a check for this part, \
         with a label that names only this part.",
        "where is \"code\" when it is left out",
        "Without count, each new match counts.",
        "A glob that does not start with / matches in any folder of any project.",
        "A rule counts only in the sessions that loaded its text.",
        "0 breaks in 0 checks is not an error",
        "Claude Code did not touch such a file or run such a command in the last 30 days.",
    ] {
        assert!(flat.contains(part), "{part}\n{text}");
    }
    for line in text.lines() {
        assert!(line.chars().count() <= 80, "{line}");
        assert!(!line.contains(['\u{2014}', '\u{2013}']), "{line}");
    }
}
