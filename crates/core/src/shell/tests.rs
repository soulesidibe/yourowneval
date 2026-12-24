use super::*;

fn cmd(words: &[&str]) -> Command {
    Command {
        words: words.iter().map(|w| w.to_string()).collect(),
        heredoc: None,
    }
}

fn doc(words: &[&str], heredoc: &str) -> Command {
    Command {
        heredoc: Some(heredoc.to_string()),
        ..cmd(words)
    }
}

const COMMIT: &str =
    "git commit -m \"$(cat <<'EOF'\nRemove npx\n\nUse the local binary.\nEOF\n)\" && git push";

/// Text, expected commands, expected `partial`.
fn table() -> Vec<(&'static str, Vec<Command>, bool)> {
    vec![
        // Separators.
        ("ls", vec![cmd(&["ls"])], false),
        ("", vec![], false),
        (
            "cd a && npx x",
            vec![cmd(&["cd", "a"]), cmd(&["npx", "x"])],
            false,
        ),
        ("a || b", vec![cmd(&["a"]), cmd(&["b"])], false),
        ("a; b", vec![cmd(&["a"]), cmd(&["b"])], false),
        (
            "a | b | c",
            vec![cmd(&["a"]), cmd(&["b"]), cmd(&["c"])],
            false,
        ),
        ("a & b", vec![cmd(&["a"]), cmd(&["b"])], false),
        ("a\nb", vec![cmd(&["a"]), cmd(&["b"])], false),
        ("a &&\n  b", vec![cmd(&["a"]), cmd(&["b"])], false),
        ("a |& b", vec![cmd(&["a"]), cmd(&["b"])], false),
        ("a\r\nb", vec![cmd(&["a"]), cmd(&["b"])], false),
        // Quotes and escapes.
        ("echo \"npx\"", vec![cmd(&["echo", "npx"])], false),
        ("echo 'a && b'", vec![cmd(&["echo", "a && b"])], false),
        (
            "echo \"a; b\" | wc -l",
            vec![cmd(&["echo", "a; b"]), cmd(&["wc", "-l"])],
            false,
        ),
        ("echo a\\ b", vec![cmd(&["echo", "a b"])], false),
        (
            "echo \"say \\\"hi\\\" \\$HOME\"",
            vec![cmd(&["echo", "say \"hi\" $HOME"])],
            false,
        ),
        ("echo 'it'\\''s'", vec![cmd(&["echo", "it's"])], false),
        ("echo $'a\\tb'", vec![cmd(&["echo", "a\tb"])], false),
        ("echo \"a\\nb\"", vec![cmd(&["echo", "a\\nb"])], false),
        ("echo \"\"", vec![cmd(&["echo", ""])], false),
        ("grep npx file", vec![cmd(&["grep", "npx", "file"])], false),
        (
            "git commit -m \"remove npx\"",
            vec![cmd(&["git", "commit", "-m", "remove npx"])],
            false,
        ),
        // Line continuation and comments.
        ("npm \\\n  install", vec![cmd(&["npm", "install"])], false),
        ("# npx", vec![], false),
        ("ls # npx x", vec![cmd(&["ls"])], false),
        ("echo a#b", vec![cmd(&["echo", "a#b"])], false),
        ("# first\nls", vec![cmd(&["ls"])], false),
        // Heredocs.
        (
            "cat <<EOF\nnpx x\nEOF",
            vec![doc(&["cat"], "npx x\n")],
            false,
        ),
        (
            "cat <<'EOF' > /work/f.txt\n$(npx x)\nEOF\nls",
            vec![doc(&["cat"], "$(npx x)\n"), cmd(&["ls"])],
            false,
        ),
        (
            "cat <<-EOF\n\tnpx\n\tEOF\necho done",
            vec![doc(&["cat"], "npx\n"), cmd(&["echo", "done"])],
            false,
        ),
        (
            "cat <<\"END\" | grep a\nb\nEND",
            vec![doc(&["cat"], "b\n"), cmd(&["grep", "a"])],
            false,
        ),
        (
            "python3 - <<EOF\nprint(1)\nEOF",
            vec![doc(&["python3", "-"], "print(1)\n")],
            false,
        ),
        (
            "cat <<EOF\nnever closed",
            vec![doc(&["cat"], "never closed\n")],
            true,
        ),
        (
            COMMIT,
            vec![
                cmd(&["git", "commit", "-m", "Remove npx\n\nUse the local binary."]),
                doc(&["cat"], "Remove npx\n\nUse the local binary.\n"),
                cmd(&["git", "push"]),
            ],
            false,
        ),
        (
            "echo \"$(cat <<EOF\nhi\nEOF)\"",
            vec![cmd(&["echo", "hi"]), doc(&["cat"], "hi\n")],
            false,
        ),
        // Subshells, groups and substitutions.
        ("(npx x)", vec![cmd(&["npx", "x"])], false),
        (
            "echo $(npx x)",
            vec![cmd(&["echo", "$(npx x)"]), cmd(&["npx", "x"])],
            false,
        ),
        (
            "echo `npx x`",
            vec![cmd(&["echo", "`npx x`"]), cmd(&["npx", "x"])],
            false,
        ),
        ("{ a; b; }", vec![cmd(&["a"]), cmd(&["b"])], false),
        (
            "(cd /work/app && make) | tee log",
            vec![
                cmd(&["cd", "/work/app"]),
                cmd(&["make"]),
                cmd(&["tee", "log"]),
            ],
            false,
        ),
        (
            "echo \"$(date +%s)\"",
            vec![cmd(&["echo", "$(date +%s)"]), cmd(&["date", "+%s"])],
            false,
        ),
        ("a=$(npx x)", vec![cmd(&["npx", "x"])], false),
        (
            "diff <(ls a) <(ls b)",
            vec![
                cmd(&["diff", "<(ls a)", "<(ls b)"]),
                cmd(&["ls", "a"]),
                cmd(&["ls", "b"]),
            ],
            false,
        ),
        ("echo $((1 + 2))", vec![cmd(&["echo", "$((1 + 2))"])], false),
        (
            "echo ${HOME:-/home/me}",
            vec![cmd(&["echo", "${HOME:-/home/me}"])],
            false,
        ),
        (
            "echo $(echo $(npx x))",
            vec![
                cmd(&["echo", "$(echo $(npx x))"]),
                cmd(&["echo", "$(npx x)"]),
                cmd(&["npx", "x"]),
            ],
            false,
        ),
        (
            "echo \"`echo \\\"a\\\"`\"",
            vec![cmd(&["echo", "`echo \\\"a\\\"`"]), cmd(&["echo", "a"])],
            false,
        ),
        // Assignments and wrappers.
        ("CI=1 npx x", vec![cmd(&["npx", "x"])], false),
        (
            "A=1 B=\"two words\" C+=x make test",
            vec![cmd(&["make", "test"])],
            false,
        ),
        ("A=1", vec![], false),
        ("echo A=1", vec![cmd(&["echo", "A=1"])], false),
        ("\"A=1\" x", vec![cmd(&["A=1", "x"])], false),
        ("sudo -u root npx x", vec![cmd(&["npx", "x"])], false),
        ("sudo -E npx x", vec![cmd(&["npx", "x"])], false),
        ("env -i PATH=/bin npx x", vec![cmd(&["npx", "x"])], false),
        ("command npx x", vec![cmd(&["npx", "x"])], false),
        (
            "command -v npx",
            vec![cmd(&["command", "-v", "npx"])],
            false,
        ),
        ("time -p npx x", vec![cmd(&["npx", "x"])], false),
        ("nohup npx x &", vec![cmd(&["npx", "x"])], false),
        ("exec -a name npx x", vec![cmd(&["npx", "x"])], false),
        ("sudo env A=1 nohup npx x", vec![cmd(&["npx", "x"])], false),
        // Shells with a command string.
        (
            "bash -c \"npx x\"",
            vec![cmd(&["bash", "-c", "npx x"]), cmd(&["npx", "x"])],
            false,
        ),
        (
            "sh -c 'cd /work && npx x'",
            vec![
                cmd(&["sh", "-c", "cd /work && npx x"]),
                cmd(&["cd", "/work"]),
                cmd(&["npx", "x"]),
            ],
            false,
        ),
        (
            "zsh -lc \"npx x\"",
            vec![cmd(&["zsh", "-lc", "npx x"]), cmd(&["npx", "x"])],
            false,
        ),
        (
            "/bin/bash -e -c 'a | b'",
            vec![
                cmd(&["/bin/bash", "-e", "-c", "a | b"]),
                cmd(&["a"]),
                cmd(&["b"]),
            ],
            false,
        ),
        ("bash run.sh", vec![cmd(&["bash", "run.sh"])], false),
        (
            "sudo bash -c \"npx x\"",
            vec![cmd(&["bash", "-c", "npx x"]), cmd(&["npx", "x"])],
            false,
        ),
        // Keywords.
        (
            "if true; then npx x; fi",
            vec![cmd(&["true"]), cmd(&["npx", "x"])],
            false,
        ),
        (
            "if ! grep -q a f; then echo no; else echo yes; fi",
            vec![
                cmd(&["grep", "-q", "a", "f"]),
                cmd(&["echo", "no"]),
                cmd(&["echo", "yes"]),
            ],
            false,
        ),
        (
            "for f in *.rs; do rustfmt $f; done",
            vec![cmd(&["rustfmt", "$f"])],
            false,
        ),
        (
            "while read l; do echo $l; done < list.txt",
            vec![cmd(&["read", "l"]), cmd(&["echo", "$l"])],
            false,
        ),
        (
            "until false; do sleep 1; done",
            vec![cmd(&["false"]), cmd(&["sleep", "1"])],
            false,
        ),
        (
            "case $x in a|b) npx x ;; *) echo no ;; esac",
            vec![cmd(&["npx", "x"]), cmd(&["echo", "no"])],
            false,
        ),
        (
            "case \"$1\" in\n  (start)\n    run\n    ;;\nesac",
            vec![cmd(&["run"])],
            false,
        ),
        ("f() { npx x; }", vec![cmd(&["npx", "x"])], false),
        ("function f { npx x; }", vec![cmd(&["npx", "x"])], false),
        (
            "for ((i=0; i<3; i++)); do echo $i; done",
            vec![cmd(&["echo", "$i"])],
            false,
        ),
        ("! npx x", vec![cmd(&["npx", "x"])], false),
        (
            "[[ -f a ]] && npx x",
            vec![cmd(&["[[", "-f", "a", "]]"]), cmd(&["npx", "x"])],
            false,
        ),
        // Redirections.
        ("npx x > out.txt 2>&1", vec![cmd(&["npx", "x"])], false),
        (
            "cargo test &> /dev/null",
            vec![cmd(&["cargo", "test"])],
            false,
        ),
        (
            "grep a < in.txt >> out.txt",
            vec![cmd(&["grep", "a"])],
            false,
        ),
        ("cat <<< 'npx'", vec![cmd(&["cat"])], false),
        // Text that cannot be fully read.
        ("echo \"open", vec![cmd(&["echo", "open"])], true),
        ("echo 'open", vec![cmd(&["echo", "open"])], true),
        (
            "echo $(npx x",
            vec![cmd(&["echo", "$(npx x"]), cmd(&["npx", "x"])],
            true,
        ),
        ("a )", vec![cmd(&["a"])], true),
        ("(a", vec![cmd(&["a"])], true),
        ("{ a", vec![cmd(&["a"])], true),
        ("echo >", vec![cmd(&["echo"])], true),
    ]
}

#[test]
fn table_gives_the_expected_commands() {
    let table = table();
    assert!(table.len() >= 60);
    let mut failures = Vec::new();
    for (text, commands, partial) in table {
        let expected = Commands { commands, partial };
        let found = split(text);
        if found != expected {
            failures.push(format!(
                "text: {text:?}\n  expected: {expected:?}\n  found:    {found:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn runs_npx(text: &str) -> bool {
    split(text)
        .commands
        .iter()
        .any(|c| c.words.first().is_some_and(|w| w == "npx"))
}

#[test]
fn text_that_only_mentions_npx_does_not_run_it() {
    for text in [
        "echo \"npx\"",
        "grep npx file",
        "cat <<EOF\nnpx x\nEOF",
        "# npx",
        "git commit -m \"remove npx\"",
    ] {
        assert!(!runs_npx(text), "{text:?}");
    }
}

#[test]
fn text_that_runs_npx_gives_it() {
    for text in [
        "cd a && npx x",
        "CI=1 npx x",
        "(npx x)",
        "echo $(npx x)",
        "bash -c \"npx x\"",
        "if true; then npx x; fi",
    ] {
        assert!(runs_npx(text), "{text:?}");
    }
}

#[test]
fn deep_nesting_stops_without_overflow() {
    for text in [
        "$(".repeat(100_000),
        "(".repeat(100_000),
        "{ ".repeat(100_000),
        "echo \"$(".repeat(50_000),
        "case a in a) ".repeat(50_000),
    ] {
        assert!(split(&text).partial);
    }
}

#[test]
fn nested_backticks_stop_without_overflow() {
    let mut text = String::from("npx x");
    for _ in 0..12 {
        text = format!("echo `{}`", text.replace('\\', "\\\\").replace('`', "\\`"));
    }
    let found = split(&text);
    assert!(!found.partial);
    assert_eq!(found.commands.len(), 13);
}
