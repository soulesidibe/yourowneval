use super::*;

const ALL_TYPES: &str = r#"
# Rules confirmed by the user.
[[rule]]
id = "no-npx"
label = "Never use npx"
text = "never use npx, use pnpm"
type = "forbidden_command"
commands = ["npx", "git commit --no-verify"]

[[rule]]
id = "no-env"
label = "Do not edit env files"
text = "never edit .env files"
type = "protected_files"
files = [".env", "/work/app/secrets/**"]

[[rule]]
id = "no-wip"
label = "No WIP commits"
text = "never write WIP in a commit message"
type = "commit_message"
forbidden = ["(?i)\\bwip\\b"]

[[rule]]
id = "no-em-dash"
label = "No dashes"
type = "reply_text"
forbidden = ["\u2014", "\u2013"]
"#;

fn invalid(text: &str) -> (usize, String) {
    match parse(text) {
        Err(Error::Invalid { line, reason }) => (line, reason),
        other => panic!("expected an invalid file, got {other:?}"),
    }
}

#[test]
fn reads_the_four_types() {
    let rules = parse(ALL_TYPES).unwrap().rules;
    let ids: Vec<&str> = rules.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["no-npx", "no-env", "no-wip", "no-em-dash"]);
    assert_eq!(rules[0].label, "Never use npx");
    assert_eq!(rules[0].text.as_deref(), Some("never use npx, use pnpm"));
    let Check::ForbiddenCommand(commands) = &rules[0].check else {
        panic!("wrong check: {:?}", rules[0].check);
    };
    assert_eq!(commands.len(), 2);
    assert!(matches!(&rules[1].check, Check::ProtectedFiles(files) if files.len() == 2));
    assert!(matches!(&rules[2].check, Check::CommitMessage(forbidden) if forbidden.len() == 1));
    assert!(matches!(&rules[3].check, Check::ReplyText(forbidden) if forbidden.len() == 2));
}

#[test]
fn a_rule_without_text_has_none() {
    let rules = parse(ALL_TYPES).unwrap().rules;
    assert_eq!(rules[3].text, None);
}

#[test]
fn an_empty_file_has_no_rule() {
    assert!(parse("").unwrap().rules.is_empty());
    assert!(parse("# nothing yet\n").unwrap().rules.is_empty());
}

#[test]
fn a_syntax_error_gives_its_line() {
    let (line, reason) = invalid("[[rule]]\nid = \"a\"\nlabel = \"A\n");
    assert_eq!(line, 3);
    assert!(!reason.is_empty());
}

#[test]
fn each_wrong_value_gives_its_line_and_reason() {
    let rule = |body: &str| format!("[[rule]]\nid = \"a\"\nlabel = \"A\"\n{body}\n");
    let cases = [
        (
            rule("type = \"forbidden_command\"\ncommands = [\"npx\"]\nfiles = [\"x\"]"),
            6,
            "A rule of type forbidden_command cannot have files.",
        ),
        (
            rule("type = \"nope\"\ncommands = [\"npx\"]"),
            4,
            "The type nope is not known. Use forbidden_command, protected_files, commit_message, reply_text, code_text, agent_files or root_folder.",
        ),
        (
            rule("type = \"protected_files\""),
            1,
            "A rule of type protected_files needs files.",
        ),
        (
            rule("type = \"reply_text\"\nforbidden = []"),
            5,
            "The list forbidden is empty.",
        ),
        (
            rule("type = \"commit_message\"\nforbidden = [\n  \"ok\",\n  \"(open\",\n]"),
            7,
            "This regular expression is not valid: unclosed group.",
        ),
        (
            rule("type = \"protected_files\"\nfiles = [\"a/***\"]"),
            5,
            "This glob is not valid: wildcards are either regular `*` or recursive `**`.",
        ),
        (
            rule("type = \"forbidden_command\"\ncommands = [\"--no-verify\"]"),
            5,
            "This command must start with a program name.",
        ),
        (
            rule("type = \"protected_files\"\nfiles = \"/home/me/hidden\""),
            5,
            "Invalid type: a string, expected a sequence.",
        ),
        (
            rule("type = \"forbidden_command\"\ncommands = [\"  \"]"),
            5,
            "A command is empty.",
        ),
        (
            rule("type = \"forbidden_command\"\ncommands = [\"sudo\"]"),
            5,
            "The command sudo cannot be checked, because the tool reads the command that sudo runs.",
        ),
        (
            rule("type = \"reply_text\"\nforbidden = [\"x\"]\ntext = \"  \""),
            6,
            "The text is empty.",
        ),
        (
            rule(
                "type = \"code_text\"\nforbidden = [\"x\"]\nfiles = [\"*\"]\nwhere = \"comments\"",
            ),
            7,
            "The value of where can be code or all.",
        ),
        (
            rule("type = \"code_text\"\nforbidden = [\"x\"]"),
            1,
            "A rule of type code_text needs files.",
        ),
        (
            rule("type = \"code_text\"\nfiles = [\"*.ts\"]"),
            1,
            "A rule of type code_text needs forbidden.",
        ),
        (
            rule("type = \"code_text\"\nforbidden = [\"(any\"]\nfiles = [\"*.ts\"]"),
            5,
            "This regular expression is not valid: unclosed group.",
        ),
        (
            rule(
                "type = \"code_text\"\nforbidden = [\"x\"]\nfiles = [\"*.ts\"]\nexcept_files = []",
            ),
            7,
            "The list except_files is empty.",
        ),
        (
            rule("type = \"reply_text\"\nforbidden = [\"x\"]\nwhere = \"all\""),
            6,
            "A rule of type reply_text cannot have where.",
        ),
        (
            rule("type = \"reply_text\"\nforbidden = [\"x\"]\nexcept_files = [\"a\"]"),
            6,
            "A rule of type reply_text cannot have except_files.",
        ),
        (
            rule("type = \"reply_text\"\nforbidden = [\"x\"]\ncount = \"changes\""),
            6,
            "A rule of type reply_text cannot have count.",
        ),
        (
            rule("type = \"code_text\"\nforbidden = [\"x\"]\nfiles = [\"*\"]\ncount = \"all\""),
            7,
            "The value of count can only be changes.",
        ),
        (
            rule("type = \"forbidden_command\"\ncommands = [\"*\"]"),
            5,
            "A command for any program needs an option or a value, like * --force.",
        ),
        (
            rule("type = \"forbidden_command\"\ncommands = [\"A=1 make\"]"),
            5,
            "This command must start with a program name.",
        ),
    ];
    for (text, line, reason) in cases {
        assert_eq!(invalid(&text), (line, reason.to_string()), "{text}");
    }
}

#[test]
fn a_wrong_id_or_label_gives_its_line() {
    let rule = |id: &str, label: &str| {
        format!(
            "[[rule]]\nid = \"{id}\"\nlabel = \"{label}\"\ntype = \"reply_text\"\nforbidden = [\"x\"]\n"
        )
    };
    let reason = "The id No_Npx can use only small letters, digits and the sign -.";
    assert_eq!(invalid(&rule("No_Npx", "A")), (2, reason.to_string()));
    let reason = "The id can use only small letters, digits and the sign -.";
    assert_eq!(invalid(&rule("", "A")), (2, reason.to_string()));
    assert_eq!(
        invalid(&rule("a", " ")),
        (3, "The label is empty.".to_string())
    );
    let twice = format!("{}{}", rule("a", "A"), rule("a", "B"));
    assert_eq!(
        invalid(&twice),
        (7, "The id a is used by two rules.".to_string())
    );
}

#[test]
fn a_missing_or_unknown_field_is_refused() {
    let (line, reason) =
        invalid("[[rule]]\nid = \"a\"\ntype = \"reply_text\"\nforbidden = [\"x\"]\n");
    assert_eq!(line, 1);
    assert!(reason.contains("label"), "{reason}");
    let (line, reason) = invalid(
        "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"reply_text\"\nforbidden = [\"x\"]\ncolor = \"red\"\n",
    );
    assert_eq!(line, 6);
    assert!(reason.contains("color"), "{reason}");
    let (line, _) = invalid("[[rules]]\nid = \"a\"\n");
    assert_eq!(line, 1);
}

#[test]
fn errors_tell_the_line_and_never_the_folder() {
    let error = Error::Invalid {
        line: 4,
        reason: "The list forbidden is empty.".to_string(),
    };
    assert_eq!(
        error.to_string(),
        "Cannot use rules.toml. Line 4: The list forbidden is empty."
    );
    assert_eq!(
        Error::Missing.to_string(),
        "Cannot find rules.toml in the folder of yourowneval."
    );
}

#[test]
fn read_finds_the_file_in_the_folder() {
    let folder = std::env::temp_dir().join(format!("yourowneval-rules-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    assert_eq!(read(&folder).unwrap_err(), Error::Missing);
    fs::write(folder.join("rules.toml"), ALL_TYPES).unwrap();
    assert_eq!(read(&folder).unwrap().rules.len(), 4);
    fs::write(folder.join("rules.toml"), [0xff, 0xfe]).unwrap();
    assert!(matches!(read(&folder), Err(Error::Invalid { line: 1, .. })));
    let _ = fs::remove_dir_all(&folder);
}

fn words(text: &str) -> Vec<String> {
    text.split(' ').map(String::from).collect()
}

fn command(text: &str) -> CommandPattern {
    CommandPattern::new(text).unwrap()
}

#[test]
fn a_command_matches_its_first_words() {
    let npx = command("npx");
    assert!(npx.matches(&words("npx vitest")));
    assert!(npx.matches(&words("npx")));
    assert!(npx.matches(&words("/usr/local/bin/npx vitest")));
    assert!(!npx.matches(&words("npxx vitest")));
    assert!(!npx.matches(&words("pnpm npx")));
    assert!(!npx.matches(&[]));
}

#[test]
fn an_option_can_be_in_any_place_after_the_first_words() {
    let no_verify = command("git commit --no-verify");
    assert!(no_verify.matches(&words("git commit -m x --no-verify")));
    assert!(no_verify.matches(&words("git commit --no-verify -m x")));
    assert!(!no_verify.matches(&words("git commit -m x")));
    assert!(!no_verify.matches(&words("git push --no-verify")));
    assert!(!no_verify.matches(&words("git --no-verify commit")));
    let force = command("git push --force origin main");
    assert!(force.matches(&words("git push origin main --force")));
    assert!(!force.matches(&words("git push --force origin dev")));
}

#[test]
fn the_options_of_git_itself_are_stepped_over() {
    let push = command("git push");
    assert!(push.matches(&words("git -C ../web push origin main")));
    assert!(push.matches(&words("git -c http.postBuffer=1 push")));
    assert!(push.matches(&words("git --git-dir /work/app/.git push")));
    assert!(push.matches(&words("git --git-dir=/work/app/.git push")));
    assert!(push.matches(&words("git --work-tree /work/app --namespace n push")));
    assert!(push.matches(&words("git --config-env a.b=C --super-prefix p/ push")));
    assert!(push.matches(&words("git --exec-path=/work/libexec push")));
    assert!(push.matches(&words("git --no-pager -p --bare --literal-pathspecs push")));
    assert!(!push.matches(&words("git --no-pager log")));
    // Here push is the folder of -C.
    assert!(!push.matches(&words("git -C push status")));
    // Without `=`, --exec-path takes no value, so status is the subcommand.
    assert!(!push.matches(&words("git --exec-path status push")));
    let no_verify = command("git commit --no-verify");
    assert!(no_verify.matches(&words("git -C ../web commit --no-verify")));
    assert!(!no_verify.matches(&words("git -C ../web commit -m x")));
    let force = command("git push --force");
    assert!(!force.matches(&words("git --git-dir --force push")));
}

#[test]
fn a_rule_can_name_an_option_of_git_itself() {
    let other_folder = command("git -C");
    assert!(other_folder.matches(&words("git -C ../web push")));
    assert!(other_folder.matches(&words("git -C ../web status")));
    assert!(!other_folder.matches(&words("git push")));
    let no_pager = command("git --no-pager");
    assert!(no_pager.matches(&words("git --no-pager log")));
    assert!(!no_pager.matches(&words("git log")));
}

fn glob(text: &str) -> FileGlob {
    FileGlob::new(text).unwrap()
}

#[test]
fn a_glob_without_a_leading_slash_matches_the_end_of_the_path() {
    let env = glob(".env");
    assert!(env.matches("/work/app/.env"));
    assert!(env.matches(".env"));
    assert!(!env.matches("/work/app/.envrc"));
    assert!(!env.matches("/work/app/my.env"));
    let sql = glob("migrations/*.sql");
    assert!(sql.matches("/work/app/db/migrations/1.sql"));
    assert!(!sql.matches("/work/app/db/migrations/old/1.sql"));
    let pem = glob("*.pem");
    assert!(pem.matches("/home/me/keys/a.pem"));
    let deep = glob("secrets/**");
    assert!(deep.matches("/work/app/secrets/a/b.txt"));
    assert!(glob("C:/work/app/.env").matches("C:\\work\\app\\.env"));
}

#[test]
fn a_glob_with_a_leading_slash_matches_the_whole_path() {
    let lock = glob("/work/app/*.lock");
    assert!(lock.matches("/work/app/pnpm.lock"));
    assert!(!lock.matches("/other/work/app/pnpm.lock"));
    assert!(!lock.matches("/work/app/sub/pnpm.lock"));
}

#[test]
fn reads_the_judgment_rules_and_the_refused_suggestions() {
    let file = parse(
        "[[judgment]]\ntext = \"never use global state\"\n\n[[declined]]\ntext = \"avoid yarn\"\n\n[[declined]]\nid = \"no-em-dash\"\n",
    )
    .unwrap();
    assert_eq!(file.judgment, ["never use global state"]);
    assert_eq!(
        file.declined,
        [
            Declined::Text("avoid yarn".to_string()),
            Declined::Id("no-em-dash".to_string())
        ]
    );
    assert_eq!(
        invalid("[[declined]]\ntext = \"a\"\nid = \"b\"\n"),
        (
            1,
            "A declined entry needs a text or an id, not both.".to_string()
        )
    );
    assert_eq!(
        invalid("[[judgment]]\ntext = \" \"\n"),
        (2, "The text is empty.".to_string())
    );
}

#[test]
fn written_entries_read_back_the_same() {
    let label = "Never say \"ok\\\\\" \u{2014} or a tab\t";
    let patterns = ["(?i)\\bok\\b".to_string(), "\u{7f}".to_string()];
    let text = rule_toml(
        "no-ok",
        label,
        Some("line one\nline two"),
        "reply_text",
        &patterns,
        None,
    ) + &judgment_toml("never \"guess\"")
        + &declined_toml(&Declined::Id("no-em-dash".to_string()))
        + &declined_toml(&Declined::Text("avoid yarn".to_string()));
    let file = parse(&text).unwrap();
    assert_eq!(file.rules[0].label, label);
    assert_eq!(file.rules[0].text.as_deref(), Some("line one\nline two"));
    let Check::ReplyText(forbidden) = &file.rules[0].check else {
        panic!("wrong check");
    };
    assert!(forbidden[0].is_match("OK then"));
    assert_eq!(file.judgment, ["never \"guess\""]);
    assert_eq!(file.declined.len(), 2);
}

#[test]
fn append_keeps_the_text_of_the_user_and_creates_the_folder() {
    let folder = std::env::temp_dir()
        .join(format!("yourowneval-append-{}", std::process::id()))
        .join("eval");
    let _ = fs::remove_dir_all(&folder);
    append(&folder, &[]).unwrap();
    assert!(!folder.exists(), "nothing to write creates nothing");

    append(&folder, &[judgment_toml("never use global state")]).unwrap();
    let mut text = fs::read_to_string(folder.join("rules.toml")).unwrap();
    text.push_str("# My own note.\n");
    fs::write(folder.join("rules.toml"), &text).unwrap();
    let rule = rule_toml(
        "no-npx",
        "Never use npx",
        None,
        "forbidden_command",
        &["npx".to_string()],
        None,
    );
    append(&folder, &[rule]).unwrap();
    let text = fs::read_to_string(folder.join("rules.toml")).unwrap();
    assert!(text.contains("# My own note.\n\n[[rule]]\n"), "{text}");
    let file = parse(&text).unwrap();
    assert_eq!(file.rules.len(), 1);
    assert_eq!(file.judgment.len(), 1);

    let wrong = rule_toml(
        "no-npx",
        "Again",
        None,
        "forbidden_command",
        &["npx".to_string()],
        None,
    );
    // Another init saved the same rule since this one read the file.
    assert!(matches!(append(&folder, &[wrong]), Err(SaveError::Changed)));
    assert_eq!(fs::read_to_string(folder.join("rules.toml")).unwrap(), text);
    let names: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["rules.toml"]);
    let _ = fs::remove_dir_all(folder.parent().unwrap());
}

#[test]
fn two_rules_have_the_same_check_with_the_same_type_and_patterns() {
    let file = parse(
        r#"
[[rule]]
id = "a"
label = "A"
type = "forbidden_command"
commands = ["npx", "git  commit --no-verify"]

[[rule]]
id = "b"
label = "B"
type = "forbidden_command"
commands = ["git commit --no-verify", "npx", "npx"]

[[rule]]
id = "c"
label = "C"
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "d"
label = "D"
type = "reply_text"
forbidden = ["npx"]
"#,
    )
    .unwrap();
    let check = |id: &str| &file.rules.iter().find(|r| r.id == id).unwrap().check;
    assert!(check("a").same_as(check("b")));
    assert!(!check("a").same_as(check("c")));
    assert!(!check("c").same_as(check("d")));
    assert_eq!(check("d").kind(), "reply_text");
}

#[test]
fn reads_a_rule_of_code_text() {
    let file = parse(
        r#"
[[rule]]
id = "no-console-log"
label = "No console.log"
type = "code_text"
forbidden = ['\bconsole\.log\b']
files = ["*.ts", "*.tsx"]
except_files = ["*.test.ts"]

[[rule]]
id = "no-emoji"
label = "No emojis in code"
type = "code_text"
forbidden = ['\p{Emoji_Presentation}']
files = ["*"]
where = "all"
"#,
    )
    .unwrap();
    let Check::CodeText(code) = &file.rules[0].check else {
        panic!("wrong check");
    };
    assert!(code.forbidden[0].is_match("console.log(1)"));
    assert!(code.covers("/work/app/src/a.ts"));
    assert!(!code.covers("/work/app/src/a.test.ts"));
    assert!(!code.covers("/work/app/src/a.js"));
    assert!(!code.everywhere);
    assert_eq!(file.rules[0].check.kind(), "code_text");
    let Check::CodeText(emoji) = &file.rules[1].check else {
        panic!("wrong check");
    };
    assert!(emoji.everywhere);
    assert!(emoji.covers("/work/app/README.md"));
}

#[test]
fn the_files_and_the_place_are_part_of_a_code_check() {
    let rule = |files: &str, place: &str| {
        let text = format!(
            "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"code_text\"\nforbidden = [\"x\"]\nfiles = [{files}]\n{place}"
        );
        parse(&text).unwrap().rules.remove(0).check
    };
    let base = rule("\"*.ts\"", "");
    assert!(base.same_as(&rule("\"*.ts\"", "where = \"code\"")));
    assert!(!base.same_as(&rule("\"*.js\"", "")));
    assert!(!base.same_as(&rule("\"*.ts\"", "where = \"all\"")));
    assert!(!base.same_as(&rule("\"*.ts\"", "except_files = [\"*.test.ts\"]")));
    // A new way to count gives a new version of the rule.
    assert!(!base.same_as(&rule("\"*.ts\"", "count = \"changes\"")));
}

#[test]
fn a_value_after_the_program_can_be_in_any_place() {
    let signing = command("buildtool SIGNING=off");
    assert!(signing.matches(&words("buildtool -scheme App SIGNING=off")));
    assert!(signing.matches(&words("buildtool SIGNING=off build")));
    assert!(!signing.matches(&words("buildtool SIGNING=on")));
    let any = command("* SIGNING=off");
    assert!(any.matches(&words("make SIGNING=off")));
    assert!(!any.matches(&words("grep SIGNING=off notes.txt")));
}

#[test]
fn a_written_rule_that_counts_the_changes_reads_back_the_same() {
    let scope = CodeScope {
        files: vec!["*.yml".to_string()],
        except_files: Vec::new(),
        everywhere: true,
        changes: true,
    };
    let text = rule_toml(
        "no-hand-edit-version-name",
        "Never hand-edit VERSION_NAME",
        Some("Never hand-edit `VERSION_NAME`."),
        "code_text",
        &[r"(?m)^\s*VERSION_NAME\s*[:=].*$".to_string()],
        Some(&scope),
    );
    assert!(
        text.ends_with("where = \"all\"\ncount = \"changes\"\n"),
        "{text}"
    );
    let file = parse(&text).unwrap();
    let Check::CodeText(code) = &file.rules[0].check else {
        panic!("wrong check: {text}");
    };
    assert!(code.changes && code.everywhere);
}

#[test]
fn a_written_code_rule_reads_back_the_same() {
    let scope = CodeScope {
        files: vec!["*.ts".to_string()],
        except_files: vec!["*.test.ts".to_string(), "tests/**".to_string()],
        everywhere: true,
        changes: false,
    };
    let text = rule_toml(
        "no-any",
        "No any",
        Some("never use `any`"),
        "code_text",
        &[r"\bany\b".to_string()],
        Some(&scope),
    );
    let file = parse(&text).unwrap();
    let Check::CodeText(code) = &file.rules[0].check else {
        panic!("wrong check: {text}");
    };
    assert!(code.everywhere);
    assert!(code.covers("/work/app/a.ts"));
    assert!(!code.covers("/work/app/tests/a.ts"));
    assert_eq!(code.forbidden[0].as_str(), r"\bany\b");
}

const AGENT_FILES: &str = r#"
[[rule]]
id = "go-files-by-go-expert"
label = "Go files only by go-expert"
text = "Go files are written by the `go-expert` agent."
type = "agent_files"
files = ["*.go", "go.mod", "server/**"]
except_files = ["*_gen.go"]
agents = ["go-expert", "my-plugin:test-expert"]
"#;

#[test]
fn reads_a_rule_of_agent_files() {
    let file = parse(AGENT_FILES).unwrap();
    let rule = &file.rules[0];
    assert_eq!(rule.check.kind(), "agent_files");
    let Check::AgentFiles(agents) = &rule.check else {
        panic!("wrong check: {:?}", rule.check);
    };
    assert!(agents.covers("/work/app/main.go"));
    assert!(agents.covers("/work/app/go.mod"));
    assert!(agents.covers("/work/app/server/static/app.js"));
    assert!(!agents.covers("/work/app/api_gen.go"));
    assert!(!agents.covers("/work/app/README.md"));
    assert!(agents.allows("go-expert"));
    assert!(agents.allows("other-plugin:go-expert"));
    assert!(agents.allows("my-plugin:test-expert"));
    assert!(!agents.allows("test-expert"));
    assert!(!agents.allows("other:test-expert"));
    assert!(!agents.allows("general-purpose"));
    assert!(!agents.allows("go-expert-2"));
    assert!(!agents.allows("my-go-expert"));
}

#[test]
fn a_wrong_rule_of_agent_files_gives_its_line_and_reason() {
    let rule = |body: &str| {
        format!("[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"agent_files\"\n{body}\n")
    };
    let cases = [
        (
            rule("files = [\"*.go\"]"),
            1,
            "A rule of type agent_files needs agents.",
        ),
        (
            rule("agents = [\"go-expert\"]"),
            1,
            "A rule of type agent_files needs files.",
        ),
        (
            rule("files = [\"*.go\"]\nagents = []"),
            6,
            "The list agents is empty.",
        ),
        (
            rule("files = []\nagents = [\"go-expert\"]"),
            5,
            "The list files is empty.",
        ),
        (
            rule("files = [\"*.go\"]\nagents = [\"go expert\"]"),
            6,
            "The name of an agent cannot be empty or have a space.",
        ),
        (
            rule("files = [\"*.go\"]\nagents = [\" \"]"),
            6,
            "The name of an agent cannot be empty or have a space.",
        ),
        (
            rule("files = [\"*.go\"]\nagents = [\"go-expert\"]\nforbidden = [\"x\"]"),
            7,
            "A rule of type agent_files cannot have forbidden.",
        ),
        (
            rule("files = [\"*.go\"]\nagents = [\"go-expert\"]\nwhere = \"all\""),
            7,
            "A rule of type agent_files cannot have where.",
        ),
        (
            "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"code_text\"\nforbidden = [\"x\"]\n\
             files = [\"*\"]\nagents = [\"go-expert\"]\n"
                .to_string(),
            7,
            "A rule of type code_text cannot have agents.",
        ),
    ];
    for (text, line, reason) in cases {
        assert_eq!(invalid(&text), (line, reason.to_string()), "{text}");
    }
}

#[test]
fn the_files_and_the_agents_are_part_of_an_agent_check() {
    let rule = |agents: &str, files: &str| {
        let text = format!(
            "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"agent_files\"\n\
             files = [{files}]\nagents = [{agents}]\n"
        );
        parse(&text).unwrap().rules.remove(0).check
    };
    let base = rule("\"go-expert\"", "\"*.go\"");
    assert!(base.same_as(&rule("\"go-expert\"", "\"*.go\"")));
    assert!(!base.same_as(&rule("\"web-dev\"", "\"*.go\"")));
    assert!(!base.same_as(&rule("\"go-expert\"", "\"*.ts\"")));
    // An agent name is not a file.
    assert!(!rule("\"x\"", "\"y\"").same_as(&rule("\"y\"", "\"x\"")));
}

#[test]
fn a_written_agent_rule_reads_back_the_same() {
    let scope = CodeScope {
        files: vec!["*.go".to_string(), "go.mod".to_string()],
        except_files: vec!["*_gen.go".to_string()],
        everywhere: false,
        changes: false,
    };
    let text = rule_toml(
        "go-files-by-go-expert",
        "Go files only by go-expert",
        Some("Go files are written by the `go-expert` agent."),
        "agent_files",
        &["go-expert".to_string()],
        Some(&scope),
    );
    assert_eq!(
        text,
        "[[rule]]\nid = \"go-files-by-go-expert\"\nlabel = \"Go files only by go-expert\"\n\
         text = \"Go files are written by the `go-expert` agent.\"\ntype = \"agent_files\"\n\
         files = [\"*.go\", \"go.mod\"]\nexcept_files = [\"*_gen.go\"]\nagents = [\"go-expert\"]\n"
    );
    let first = parse(&text).unwrap().rules.remove(0).check;
    let swapped = text.replace("[\"*.go\", \"go.mod\"]", "[\"go.mod\", \"*.go\"]");
    assert!(first.same_as(&parse(&swapped).unwrap().rules[0].check));
}

#[test]
fn a_judgment_text_that_is_also_a_rule_text_is_not_a_rule_that_is_not_checked() {
    let text = format!(
        "{AGENT_FILES}\n[[judgment]]\ntext = \"Go files are written by the go-expert agent\"\n\n\
         [[judgment]]\ntext = \"Keep functions short.\"\n"
    );
    let file = parse(&text).unwrap();
    assert_eq!(file.judgment.len(), 2, "the file keeps both");
    assert_eq!(file.unchecked(), vec!["Keep functions short."]);
}

const ROOT_FOLDER: &str = r#"
[[rule]]
id = "run-from-root"
label = "Run commands from the root"
text = "Run commands from the repo root."
type = "root_folder"

[[rule]]
id = "never-cd-into-packages"
label = "Never cd into packages"
text = "Never `cd` into `packages/`."
type = "root_folder"
folders = ["packages/**", "/work/shop/tools"]
"#;

#[test]
fn reads_a_rule_of_root_folder() {
    let file = parse(ROOT_FOLDER).unwrap();
    assert_eq!(file.rules[0].check.kind(), "root_folder");
    let Check::RootFolder(all) = &file.rules[0].check else {
        panic!("wrong check: {:?}", file.rules[0].check);
    };
    assert!(all.covers("packages/app", "/work/shop/packages/app"));
    assert!(all.covers("docs", "/work/shop/docs"));

    let Check::RootFolder(some) = &file.rules[1].check else {
        panic!("wrong check: {:?}", file.rules[1].check);
    };
    assert!(some.covers("packages", "/work/shop/packages"));
    assert!(some.covers("packages/app", "/work/shop/packages/app"));
    assert!(some.covers("packages/app/src", "/work/shop/packages/app/src"));
    assert!(!some.covers("apps/web", "/work/shop/apps/web"));
    assert!(!some.covers("packagesx", "/work/shop/packagesx"));
    // A glob with a leading slash matches the whole path.
    assert!(some.covers("tools", "/work/shop/tools"));
    assert!(!some.covers("apps/tools", "/work/shop/apps/tools"));
}

#[test]
fn a_wrong_rule_of_root_folder_gives_its_line_and_reason() {
    let rule = |body: &str| {
        format!("[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"root_folder\"\n{body}\n")
    };
    let cases = [
        (rule("folders = []"), 5, "The list folders is empty."),
        (
            rule("files = [\"a/**\"]"),
            5,
            "A rule of type root_folder cannot have files.",
        ),
        (
            rule("folders = [\"[a\"]"),
            5,
            "This glob is not valid: invalid range pattern.",
        ),
    ];
    for (text, line, reason) in cases {
        assert_eq!(invalid(&text), (line, reason.to_string()), "{text}");
    }
    // folders belongs to root_folder only.
    let text = "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntype = \"protected_files\"\nfiles = [\"a\"]\nfolders = [\"b\"]\n";
    assert_eq!(
        invalid(text),
        (
            6,
            "A rule of type protected_files cannot have folders.".to_string()
        )
    );
}

#[test]
fn the_folders_are_part_of_a_root_check() {
    let file = parse(ROOT_FOLDER).unwrap();
    assert!(!file.rules[0].check.same_as(&file.rules[1].check));
    assert_eq!(
        file.rules[1].check.options(),
        [
            "root_folder",
            "folders: /work/shop/tools",
            "folders: packages/**"
        ]
    );
}

#[test]
fn a_written_root_rule_reads_back_the_same() {
    let all = rule_toml(
        "run-from-root",
        "Run commands from the root",
        Some("Run commands from the repo root."),
        "root_folder",
        &[],
        None,
    );
    assert_eq!(
        all,
        "[[rule]]\nid = \"run-from-root\"\nlabel = \"Run commands from the root\"\n\
         text = \"Run commands from the repo root.\"\ntype = \"root_folder\"\n"
    );
    let some = rule_toml(
        "never-cd-into-packages",
        "Never cd into packages",
        None,
        "root_folder",
        &["packages/**".to_string()],
        None,
    );
    assert!(
        some.ends_with("type = \"root_folder\"\nfolders = [\"packages/**\"]\n"),
        "{some}"
    );
    assert_eq!(parse(&all).unwrap().rules[0].check.kind(), "root_folder");
    assert_eq!(
        parse(&some).unwrap().rules[0].check.options(),
        ["root_folder", "folders: packages/**"]
    );
}

#[test]
fn a_save_tells_what_to_do_when_it_cannot_be_done() {
    let busy = SaveError::from(io::Error::new(io::ErrorKind::WouldBlock, "busy"));
    assert_eq!(
        busy.to_string(),
        "Another yourowneval is still running, so nothing was saved. Try again when it ends."
    );
    assert_eq!(
        SaveError::Changed.to_string(),
        "rules.toml changed while init was running, so nothing was saved. Run yourowneval init again."
    );
    let other = SaveError::from(io::Error::from(io::ErrorKind::PermissionDenied));
    assert_eq!(
        other.to_string(),
        "Cannot save rules.toml: permission denied."
    );
}

#[test]
fn the_texts_for_a_person_and_the_information_are_kept_apart() {
    let file = parse(
        "[[rule]]\nid = \"a\"\nlabel = \"A\"\ntext = \"Never use npx.\"\ntype = \"forbidden_command\"\ncommands = [\"npx\"]\n\n\
         [[judgment]]\ntext = \"Never use npx.\"\n\n\
         [[judgment]]\ntext = \"Keep functions short.\"\n\n\
         [[judgment]]\ntext = \"Write clear names.\"\nperson = true\n\n\
         [[judgment]]\ntext = \"The store keeps its data.\"\n\n\
         [[information]]\ntext = \"The store keeps its data.\"\n",
    )
    .unwrap();
    assert_eq!(file.person, ["Write clear names."]);
    assert_eq!(file.information, ["The store keeps its data."]);
    assert_eq!(file.unchecked(), ["Keep functions short."]);
    assert_eq!(file.for_person(), ["Write clear names."]);
    assert_eq!(
        file.not_checked(),
        ["Keep functions short.", "Write clear names."]
    );
    assert_eq!(
        invalid("[[information]]\ntext = \" \"\n"),
        (2, "The text is empty.".to_string())
    );
    assert_eq!(
        information_toml("a \"b\""),
        "[[information]]\ntext = \"a \\\"b\\\"\"\n"
    );
}

#[test]
fn save_marks_the_texts_for_a_person_in_place() {
    let folder = std::env::temp_dir()
        .join(format!("yourowneval-person-{}", std::process::id()))
        .join("eval");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let text = "# My note.\n[[judgment]]\ntext = \"Keep functions short.\"\n\n\
                [[judgment]]\ntext = \"Write clear names.\" # kept\n";
    fs::write(folder.join("rules.toml"), text).unwrap();
    save(
        &folder,
        &[information_toml("The store keeps its data.")],
        &["Write clear names.".to_string()],
    )
    .unwrap();
    let saved = fs::read_to_string(folder.join("rules.toml")).unwrap();
    assert!(
        saved.starts_with(
            "# My note.\n[[judgment]]\ntext = \"Keep functions short.\"\n\n\
             [[judgment]]\ntext = \"Write clear names.\"\nperson = true # kept\n"
        ),
        "{saved}"
    );
    let file = parse(&saved).unwrap();
    assert_eq!(file.person, ["Write clear names."]);
    assert_eq!(file.information, ["The store keeps its data."]);
    // A text marked again is left as it is.
    save(&folder, &[], &["Write clear names.".to_string()]).unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("rules.toml")).unwrap(),
        saved
    );
    let _ = fs::remove_dir_all(folder.parent().unwrap());
}
