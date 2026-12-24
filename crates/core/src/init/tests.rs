use super::*;

#[test]
fn an_id_is_made_of_the_first_words_of_the_label() {
    assert_eq!(slug("Never use `npx`"), "never-use-npx");
    assert_eq!(
        slug("No em dashes (\u{2014}) in replies!"),
        "no-em-dashes-in-replies"
    );
    assert_eq!(slug("\u{2014}"), "rule");
    let long = slug("Never edit any of the files in the generated folder of the web app");
    assert_eq!(long, "never-edit-any-of-the-files-in-the");
    assert!(long.len() <= 40);
}

#[test]
fn a_taken_id_gets_a_number() {
    let ids: HashSet<String> = ["a".to_string(), "a-2".to_string()].into();
    assert_eq!(unique_id("a", &ids), "a-3");
    assert_eq!(unique_id("b", &ids), "b");
}
