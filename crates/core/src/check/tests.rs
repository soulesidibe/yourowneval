use super::*;

fn messages(text: &str) -> Vec<Option<String>> {
    commit_messages(text)
}

fn one(text: &str) -> Option<String> {
    let found = messages(text);
    assert_eq!(found.len(), 1, "{text:?} gave {found:?}");
    found.into_iter().next().flatten()
}

fn readable(text: &str, message: &str) {
    assert_eq!(one(text).as_deref(), Some(message), "{text:?}");
}

fn not_readable(text: &str) {
    assert_eq!(one(text), None, "{text:?}");
}

#[test]
fn message_from_short_and_long_options() {
    readable("git commit -m \"Fix the parser\"", "Fix the parser");
    readable("git commit -m'Fix the parser'", "Fix the parser");
    readable("git commit -am \"Fix it\"", "Fix it");
    readable("git commit -a -m Fix", "Fix");
    readable("git commit --message \"Fix it\"", "Fix it");
    readable("git commit --message=\"Fix it\"", "Fix it");
    readable("git commit -m \"Fix it\" -- src/main.rs", "Fix it");
}

#[test]
fn several_messages_are_paragraphs() {
    readable(
        "git commit -m \"Fix the parser\" -m \"It read one word too many.\"",
        "Fix the parser\n\nIt read one word too many.",
    );
}

#[test]
fn message_from_a_heredoc() {
    readable(
        "git commit -m \"$(cat <<'EOF'\nFix the parser\n\nIt read one word too many.\nEOF\n)\"",
        "Fix the parser\n\nIt read one word too many.",
    );
    readable(
        "git commit -F - <<'EOF'\nFix the parser\nEOF",
        "Fix the parser",
    );
    readable(
        "git commit --file=- <<EOF\nFix the parser\nEOF",
        "Fix the parser",
    );
}

#[test]
fn message_from_a_file_written_by_the_same_call() {
    readable(
        "cat > /work/msg.txt <<'EOF'\nFix the parser\nEOF\ngit commit -F /work/msg.txt",
        "Fix the parser",
    );
    readable(
        "cat <<'EOF' > /work/msg.txt && git commit --file /work/msg.txt\nFix the parser\nEOF",
        "Fix the parser",
    );
    readable(
        "echo \"Fix the parser\" > /work/msg.txt && git commit -F/work/msg.txt",
        "Fix the parser",
    );
}

#[test]
fn other_messages_cannot_be_read() {
    // A file that this call did not write.
    not_readable("git commit -F /work/msg.txt");
    // A file written in a way that is not read.
    not_readable("printf 'Fix\\n' > /work/msg.txt && git commit -F /work/msg.txt");
    // A file written after the commit.
    not_readable("git commit -F /work/msg.txt; cat > /work/msg.txt <<'EOF'\nFix\nEOF");
    // Values that are only known when the shell runs.
    not_readable("git commit -m \"$MESSAGE\"");
    not_readable("git commit -m \"$(cat /work/msg.txt)\"");
    not_readable("git commit -m \"Fix $(date)\"");
    not_readable("git commit -m \"Fix\" -m \"$BODY\"");
    not_readable("git commit -F -");
    // The message of another commit.
    not_readable("git commit -C HEAD");
    not_readable("git commit --reuse-message=HEAD~1");
    // An option without its value.
    not_readable("git commit -m");
}

#[test]
fn a_commit_without_a_message_option_is_left_out() {
    assert!(messages("git commit").is_empty());
    assert!(messages("git commit --amend --no-edit").is_empty());
    assert!(messages("git commit --author \"Me <me@example.com>\" -a").is_empty());
    assert!(messages("git status && git log -m").is_empty());
    assert!(messages("echo git commit -m x").is_empty());
}

#[test]
fn each_commit_of_a_call_is_read() {
    assert_eq!(
        messages("git commit -m One && git -C /work/lib commit -m Two && git commit -F /work/x"),
        [Some("One".to_string()), Some("Two".to_string()), None]
    );
}

#[test]
fn the_options_of_git_itself_are_stepped_over_for_a_commit() {
    readable("git -c user.name=Me commit -m Fix", "Fix");
    readable("git --git-dir /work/app/.git commit -m Fix", "Fix");
    readable(
        "git --git-dir=/work/app/.git --no-pager commit -m Fix",
        "Fix",
    );
    readable("git --config-env a.b=C commit -m Fix", "Fix");
    assert!(messages("git -C commit status -m x").is_empty());
}

#[test]
fn an_option_value_is_not_read_as_an_option() {
    readable("git commit --author \"-m x\" -m Fix", "Fix");
    readable("git commit -m \"-F\" -a", "-F");
    readable("/usr/bin/git commit -m Fix", "Fix");
}
