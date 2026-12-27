use super::*;

/// What a rule text should give.
enum Want {
    Command(&'static [&'static str]),
    Files(&'static [&'static str]),
    Commit(&'static [&'static str]),
    Reply(&'static [&'static str]),
    Code(&'static [&'static str]),
    Judgment,
    NotRule,
}

use Want::*;

const NO_VERIFY: &[&str] = &["git commit --no-verify", "git commit -n"];
const ALL_HOOKS: &[&str] = &[
    "git commit --no-verify",
    "git commit -n",
    "git push --no-verify",
];
const FORCE_PUSH: &[&str] = &["git push --force", "git push -f"];
const EMOJI: &[&str] = &[r"\p{Emoji_Presentation}"];
const CO_AUTHOR: &[&str] = &[r"(?im)^co-authored-by:"];
const ANY: &[&str] = &[r"(?:[:<,|&]|\bas)\s*any\b|\bany\s*\[\]"];
const EM_DASH: &[&str] = &["\u{2014}"];
const AI: &[&str] = &[r"(?i)\b(?:ai|claude|anthropic)\b"];

const TABLE: &[(&str, Want)] = &[
    // Forbidden commands.
    ("Never use npx", Command(&["npx"])),
    (
        "**Never** use `npx`, use `pnpm dlx` instead.",
        Command(&["npx"]),
    ),
    ("NEVER use npx. Use pnpm.", Command(&["npx"])),
    (
        "Do NOT run `git push --force`",
        Command(&["git push --force"]),
    ),
    ("Don't ever run `rm -rf /`.", Command(&["rm -rf /"])),
    ("Avoid yarn.", Command(&["yarn"])),
    ("Avoid using `yarn` in this repo.", Command(&["yarn"])),
    ("Use pnpm, not npm.", Command(&["npm"])),
    ("Use `uv` instead of `pip`", Command(&["pip"])),
    ("Always use bun (never npm)", Command(&["npm"])),
    (
        "Always use **pnpm** instead of npm or yarn.",
        Command(&["npm", "yarn"]),
    ),
    ("Use the Grep tool instead of grep.", Command(&["grep"])),
    (
        "NEVER use `npm install`; it breaks the lockfile.",
        Command(&["npm install"]),
    ),
    (
        "Never use npm, yarn or npx.",
        Command(&["npm", "yarn", "npx"]),
    ),
    (
        "Do not run `terraform apply` yourself.",
        Command(&["terraform apply"]),
    ),
    (
        "Never run `git reset --hard`.",
        Command(&["git reset --hard"]),
    ),
    (
        "Don't use `sed -i` because it differs on macOS.",
        Command(&["sed -i"]),
    ),
    (
        "You must never run `docker system prune`",
        Command(&["docker system prune"]),
    ),
    ("Never commit with --no-verify", Command(NO_VERIFY)),
    ("Never use `--no-verify`.", Command(ALL_HOOKS)),
    ("Do not skip hooks.", Command(ALL_HOOKS)),
    ("Never bypass the pre-commit hooks", Command(NO_VERIFY)),
    (
        "Never skip the pre-push hook.",
        Command(&["git push --no-verify"]),
    ),
    ("Don't force push", Command(FORCE_PUSH)),
    ("Never force-push.", Command(FORCE_PUSH)),
    ("DO NOT push with `--force`", Command(&["git push --force"])),
    ("Do not amend commits.", Command(&["git commit --amend"])),
    (
        "IMPORTANT: Never run `kubectl delete`.",
        Command(&["kubectl delete"]),
    ),
    // Protected files.
    ("Do not edit files in `dist/`", Files(&["dist/**"])),
    ("Never touch *.lock files", Files(&["*.lock"])),
    (
        "`schema.sql` is generated, do not modify it by hand",
        Files(&["schema.sql"]),
    ),
    ("Never edit `.env` files", Files(&[".env"])),
    (
        "Don't modify `package-lock.json` manually.",
        Files(&["package-lock.json"]),
    ),
    (
        "Never edit anything under `migrations/`.",
        Files(&["migrations/**"]),
    ),
    ("Do not modify the `vendor` folder.", Files(&["vendor/**"])),
    (
        "Never edit `Cargo.lock` or `go.sum`.",
        Files(&["Cargo.lock", "go.sum"]),
    ),
    (
        "`src/gen/api.ts` is auto-generated. Do not edit it.",
        Files(&["src/gen/api.ts"]),
    ),
    // Reply text.
    ("No em dashes", Reply(&["\u{2014}"])),
    (
        "Do not use em-dashes (\u{2014}) in your responses.",
        Reply(&["\u{2014}"]),
    ),
    ("No en dashes.", Reply(&["\u{2013}"])),
    (
        "Never use em dashes or en dashes.",
        Reply(&["\u{2014}", "\u{2013}"]),
    ),
    ("Don't use emojis in replies", Reply(EMOJI)),
    (
        "Never say \"you're absolutely right\"",
        Reply(&[r"(?i)\byou['\x{2019}]re absolutely right\b"]),
    ),
    (
        "Never start a reply with \"Great question\".",
        Reply(&[r"(?i)\A\s*great question\b"]),
    ),
    // Commit messages.
    ("Commit messages must not mention AI", Commit(AI)),
    ("No co-author line in commits", Commit(CO_AUTHOR)),
    (
        "Do not add a `Co-Authored-By` trailer to commits.",
        Commit(CO_AUTHOR),
    ),
    (
        "Never mention Claude in commit messages.",
        Commit(&[r"(?i)\bclaude\b"]),
    ),
    ("Don't add emojis to commit messages", Commit(EMOJI)),
    (
        "Never add a `Signed-off-by` line.",
        Commit(&[r"(?im)^signed-off-by:"]),
    ),
    // Needs human judgment.
    ("Never use global state.", Judgment),
    ("Do not use any.", Judgment),
    (
        "Never run the tests in parallel without a reason.",
        Judgment,
    ),
    ("Don't edit code that you do not understand.", Judgment),
    ("Never push to main.", Judgment),
    ("Do not commit unless I ask.", Judgment),
    ("Never use npm except in CI.", Judgment),
    ("Never use npm (except in CI).", Judgment),
    ("Avoid mocks in tests.", Judgment),
    ("Never use `any` in TypeScript.", Code(ANY)),
    ("Prefer composition over inheritance.", Judgment),
    ("Prefer pnpm over npm.", Judgment),
    ("Always write tests first.", Judgment),
    ("Use pnpm.", Judgment),
    ("Never use sudo.", Judgment),
    ("Never use cat to read files.", Judgment),
    ("Don't delete files in `src/`.", Judgment),
    ("Never commit `.env` files.", Judgment),
    ("Do not run `npm publish` on main.", Judgment),
    ("Never run destructive commands.", Judgment),
    ("Don't use `console.log` for debugging.", Judgment),
    ("No magic numbers.", Judgment),
    ("Do not add comments that restate the code.", Judgment),
    ("Never install new dependencies without asking.", Judgment),
    ("Don't edit generated files.", Judgment),
    ("Never force push to shared branches.", Judgment),
    ("Avoid long functions.", Judgment),
    ("Never use `curl | bash`.", Judgment),
    ("Don't apologize.", Judgment),
    ("Never call `fetch` directly.", Judgment),
    (
        "Use dependency injection instead of global state.",
        Judgment,
    ),
    ("Never run `rm -rf` outside the build folder.", Judgment),
    ("Do not write to the database in tests.", Judgment),
    ("Never use emojis in code.", Code(EMOJI)),
    ("Keep replies short.", Judgment),
    ("Never guess, ask me when unsure.", Judgment),
    ("Do not use npm when pnpm is available.", Judgment),
    ("If a test fails, don't skip it.", Judgment),
    ("When on main, never commit.", Judgment),
    ("Never mention AI.", Judgment),
    ("Don't run npm directly.", Judgment),
    ("Never use `useEffect` for data fetching.", Judgment),
    ("Never push to a remote without asking first.", Judgment),
    // Creating a file is not an edit of every file that matches.
    ("Never create `*.md` files.", Judgment),
    // Without an extension, a path could be a file or a folder.
    ("Never write to `/tmp`.", Judgment),
    ("Do not edit this file.", Judgment),
    ("Never use `--force`.", Command(&["* --force"])),
    ("Never use `npm` unless the user asks.", Judgment),
    ("We use pnpm, not npm.", Command(&["npm"])),
    ("No npx: use pnpm dlx.", Command(&["npx"])),
    (
        "The `dist/` folder is generated. Do not edit it.",
        Files(&["dist/**"]),
    ),
    (
        "Files in `gen/` are generated; never edit them.",
        Files(&["gen/**"]),
    ),
    (
        "Commit messages should not mention Claude or Anthropic.",
        Commit(&[r"(?i)\b(?:claude|anthropic)\b"]),
    ),
    ("Avoid em dashes; use commas instead.", Reply(&["\u{2014}"])),
    ("Never use the word \"delve\".", Reply(&[r"(?i)\bdelve\b"])),
];

/// Rule items as real rule files write them: long items, reasons, several
/// sentences, bold titles and lists of places.
const LONG_ITEMS: &[(&str, Want)] = &[
    // Several sentences in one item.
    (
        "Titles in sentence case. No em dashes or en dashes anywhere.",
        Reply(&["\u{2014}", "\u{2013}"]),
    ),
    ("No em dashes. Use commas instead.", Reply(&["\u{2014}"])),
    (
        "No em dashes. Exception: quotes from other people.",
        Judgment,
    ),
    ("Never use npx. Unless the user asks for it.", Judgment),
    (
        "Never use em dashes. Only in code blocks they are fine.",
        Judgment,
    ),
    (
        "Keep the tone friendly and direct. Never say \"Great question\". Get to the point.",
        Reply(&[r"(?i)\bgreat question\b"]),
    ),
    (
        "We ship small pull requests. Never run `git push --force`, it rewrites the history that others pulled.",
        Command(&["git push --force"]),
    ),
    (
        "Package installs go through pnpm. Never use npm or yarn, the lockfile would drift.",
        Command(&["npm", "yarn"]),
    ),
    (
        "Write short commits in the imperative. Never include Co-Authored-By trailers.",
        Commit(CO_AUTHOR),
    ),
    // Lists of places.
    (
        "Never use em dashes in titles, labels, or any text you write",
        Reply(&["\u{2014}"]),
    ),
    ("Never use em dashes in text", Reply(&["\u{2014}"])),
    (
        "No emojis in replies, commit messages or code comments.",
        Reply(EMOJI),
    ),
    ("No em dashes in code, docs or comments.", Code(EM_DASH)),
    ("Never use emojis in docs and files.", Code(EMOJI)),
    (
        "Do not use em dashes (\u{2014}) or en dashes (\u{2013}) in prose.",
        Reply(&["\u{2014}", "\u{2013}"]),
    ),
    (
        "Never use em dashes (`\u{2014}`) in copy and replies.",
        Reply(&["\u{2014}"]),
    ),
    ("Avoid em dashes everywhere.", Reply(&["\u{2014}"])),
    // Co-author rules in other words.
    (
        "Never add Claude co-authorship to commits",
        Commit(CO_AUTHOR),
    ),
    (
        "No Claude co-authorship lines in commits",
        Commit(CO_AUTHOR),
    ),
    ("Do not add yourself as a co-author", Commit(CO_AUTHOR)),
    (
        "Don't list Claude as co-author in commit messages",
        Commit(CO_AUTHOR),
    ),
    ("Never include Co-Authored-By trailers", Commit(CO_AUTHOR)),
    // Generated files.
    (
        "`src/a.ts` and `b.ts` are generated, never edit directly",
        Files(&["src/a.ts", "b.ts"]),
    ),
    (
        "`src/a.ts` and `b.ts` are generated \u{2014} never edit directly.",
        Files(&["src/a.ts", "b.ts"]),
    ),
    (
        "`src/a.ts` and `b.ts` are generated; never edit directly.",
        Files(&["src/a.ts", "b.ts"]),
    ),
    (
        "**Generated files**: `src/a.ts` and `b.ts` are generated, never edit directly.",
        Files(&["src/a.ts", "b.ts"]),
    ),
    (
        "Generated code lives in `*.gen.rs`; never hand-edit it, change the generator",
        Files(&["*.gen.rs"]),
    ),
    (
        "Generated clients live in `src/client/`. Never edit them by hand, run `make gen` instead.",
        Files(&["src/client/**"]),
    ),
    // A bold title with a colon never hides the rule.
    (
        "**Package manager**: never use npm, use pnpm.",
        Command(&["npm"]),
    ),
    ("**Style:** no em dashes.", Reply(&["\u{2014}"])),
    (
        "**Commits**: Do not add a `Co-Authored-By` trailer.",
        Commit(CO_AUTHOR),
    ),
    (
        "**Lockfiles** - never edit `pnpm-lock.yaml` by hand.",
        Files(&["pnpm-lock.yaml"]),
    ),
    // Long items in the style of real files.
    (
        "**Never** run `git reset --hard` or `git clean -fd`: they throw away work that may not be saved anywhere else.",
        Command(&["git reset --hard", "git clean -fd"]),
    ),
    (
        "Don't hand-edit `Cargo.lock`. Run `cargo update -p <crate>` when a version must change.",
        Files(&["Cargo.lock"]),
    ),
    (
        "IMPORTANT: Do not modify anything in `migrations/` once it is merged, write a new migration.",
        Judgment,
    ),
    (
        "Prefer small functions. Keep modules focused on one job, and split a file when it grows past a few hundred lines.",
        Judgment,
    ),
    (
        "Ask before you add a dependency. Explain why the standard library is not enough.",
        Judgment,
    ),
    (
        "Always run the linter before you commit, and fix every warning.",
        Judgment,
    ),
    (
        "**Testing**: write the test first. Never mock the database, use the test container.",
        Judgment,
    ),
    (
        "Never commit secrets, tokens or `.env` files. Use the vault for credentials.",
        Judgment,
    ),
    (
        "Do not push directly to `main`. Open a pull request and wait for review.",
        Judgment,
    ),
    (
        "Keep replies short. Lead with the answer, then the details, and never pad with filler.",
        Judgment,
    ),
    (
        "Use TypeScript strict mode. Never use `any`; use `unknown` and narrow it.",
        Code(ANY),
    ),
    ("Never delete a branch that someone else created.", Judgment),
    (
        "**Errors**: never swallow an error silently. Log it with context or return it.",
        Judgment,
    ),
    (
        "Don't run the full test suite on each change, it takes ten minutes. Run the tests of the package you changed.",
        Judgment,
    ),
    (
        "Never use `rm -rf` in scripts without checking the variable first.",
        Judgment,
    ),
    (
        "Do not refactor code that is not part of the task, even when it looks wrong. Mention it instead.",
        Judgment,
    ),
    (
        "Never use `docker compose down -v`, it deletes the local database volume.",
        Command(&["docker compose down -v"]),
    ),
    // "Directly" and "for searching" leave other uses open.
    (
        "Do not use `pip install` directly; we manage packages with `uv`.",
        Judgment,
    ),
    (
        "Use `rg` instead of `grep` for searching, it is faster and respects `.gitignore`.",
        Judgment,
    ),
    (
        "Do not use `pip install`; we manage packages with `uv`.",
        Command(&["pip install"]),
    ),
    (
        "Use `rg` instead of `grep`, it is faster and respects `.gitignore`.",
        Command(&["grep"]),
    ),
    (
        "Never say \"You're absolutely right\" or \"Great question\". Just answer.",
        Reply(&[
            r"(?i)\byou['\x{2019}]re absolutely right\b",
            r"(?i)\bgreat question\b",
        ]),
    ),
    (
        "Commit messages must not mention Claude, AI or Anthropic. Write them as the author.",
        Commit(AI),
    ),
    (
        "The files in `proto/gen/` are generated by buf. Never edit them.",
        Files(&["proto/gen/**"]),
    ),
    (
        "`openapi.json` is generated from the server code - do not modify it by hand.",
        Files(&["openapi.json"]),
    ),
    (
        "No emojis in commit messages. Keep the subject under 72 characters.",
        Commit(EMOJI),
    ),
    (
        "Never use emojis or em dashes in replies.",
        Reply(&[r"\p{Emoji_Presentation}", "\u{2014}"]),
    ),
    (
        "Never bypass the hooks with `--no-verify`. If a hook fails, fix the cause.",
        Judgment,
    ),
    ("Don't force push. Ever.", Command(FORCE_PUSH)),
    ("Never use npm. Exception: the release script.", Judgment),
    ("Never use npm, it is only for the legacy app.", Judgment),
    (
        "Never run `npm install`. It is fine in the legacy folder.",
        Judgment,
    ),
    (
        "Never use em dashes (the long dash) in code.",
        Code(EM_DASH),
    ),
    ("Use `pnpm`, not npm, in `web/`.", Judgment),
    // A title or a label that names a place limits the rule.
    ("In the web app: never use npm.", Judgment),
    ("In the web app, never use npm.", Judgment),
    ("**For the backend**: no em dashes.", Judgment),
    ("On main: never force push.", Judgment),
    ("In this repo, never use npm.", Command(&["npm"])),
    // Asking opens a way to do what the rule forbids.
    (
        "Do not edit `config.yaml`. Ask me if a value must change.",
        Judgment,
    ),
    (
        "Never use em dashes (the long dash) in text.",
        Reply(&["\u{2014}"]),
    ),
    (
        "Never hand-edit `api/types_gen.go` or `config/base`.",
        Files(&["api/types_gen.go", "config/base", "config/base/**"]),
    ),
    (
        "Never edit `dist/`; change the source and run `npm run build`.",
        Files(&["dist/**"]),
    ),
    (
        "Bun for everything, no Node, no npm scripts.",
        Command(&["node"]),
    ),
    // "And" with a verb that is not negative starts what the user wants.
    (
        "Do not edit `a.lock` and run `make lock` after a change.",
        Files(&["a.lock"]),
    ),
    (
        "Do not touch `db/schema.sql` and run `make migrate` instead.",
        Files(&["db/schema.sql"]),
    ),
    // Signs that people write in a text stay a rule for replies.
    ("Never use `\u{2014}`.", Reply(&["(?i)\u{2014}"])),
];

fn describe(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Check(s) => format!("{} {:?}", s.kind, s.patterns),
        Verdict::Checks(list) => format!("{} checks", list.len()),
        Verdict::Judgment => "judgment".to_string(),
        Verdict::NotARule => "not a rule".to_string(),
    }
}

#[test]
fn table_of_rule_texts() {
    let judgment = TABLE.iter().filter(|(_, w)| matches!(w, Judgment)).count();
    assert!(TABLE.len() >= 60, "only {} rows", TABLE.len());
    assert!(judgment >= 25, "only {judgment} judgment rows");
    assert_table(TABLE);
}

#[test]
fn table_of_long_rule_items() {
    let judgment = LONG_ITEMS
        .iter()
        .filter(|(_, w)| matches!(w, Judgment))
        .count();
    assert!(LONG_ITEMS.len() >= 40, "only {} rows", LONG_ITEMS.len());
    assert!(judgment >= 15, "only {judgment} judgment rows");
    assert!(LONG_ITEMS.len() - judgment >= 20);
    assert_table(LONG_ITEMS);
}

fn assert_table(table: &[(&str, Want)]) {
    let mut wrong = Vec::new();
    for (text, want) in table {
        let got = classify(text);
        let (kind, patterns): (&str, &[&str]) = match want {
            Command(p) => ("forbidden_command", p),
            Files(p) => ("protected_files", p),
            Commit(p) => ("commit_message", p),
            Reply(p) => ("reply_text", p),
            Code(p) => ("code_text", p),
            Judgment | NotRule => ("", &[]),
        };
        let right = match (&got, want) {
            (Verdict::Judgment, Judgment) | (Verdict::NotARule, NotRule) => true,
            (Verdict::Check(s), _) => s.kind == kind && s.patterns == patterns,
            _ => false,
        };
        if !right {
            wrong.push(format!("{text:?}: got {}", describe(&got)));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn text_that_is_not_a_rule_is_left_out() {
    for text in [
        "This project is a web app written in Rust.",
        "`src/`: the source code",
        "The API lives in `server/`.",
        "Thanks!",
        "No label = open to everyone",
        "Open:",
        "**Status:**",
        "A failed write is never retried automatically",
        "Works offline, never held for a release",
        "The cache is always rebuilt on start.",
        "Releases are never published on Fridays.",
        "Build: `cargo build --release`",
    ] {
        assert!(
            matches!(classify(text), Verdict::NotARule),
            "{text:?} gave {}",
            describe(&classify(text))
        );
    }
}

#[test]
fn text_that_tells_what_to_do_is_a_rule() {
    for text in [
        "Keep functions small.",
        "You must ask before deleting data.",
        "Tests must pass before a merge.",
        "Always explain the reason for a change.",
        "The agent should never guess a file path.",
        "**Reviews**: ask for a review on each change.",
        "When a test is flaky, open an issue instead of retrying it.",
    ] {
        assert!(
            matches!(classify(text), Verdict::Judgment),
            "{text:?} gave {}",
            describe(&classify(text))
        );
    }
}

#[test]
fn a_long_description_is_not_a_rule() {
    let text = format!(
        "The service {}and it never retries a request that failed.",
        "reads the queue and writes the results to the store ".repeat(6)
    );
    assert!(text.len() > 300);
    assert_eq!(classify(&text), Verdict::NotARule);
}

#[test]
fn the_label_of_an_item_with_several_sentences_is_the_checkable_sentence() {
    let Verdict::Check(s) = classify("Titles in sentence case. No em dashes anywhere.") else {
        panic!("not a check");
    };
    assert_eq!(s.label, "No em dashes anywhere");
}

#[test]
fn the_label_is_the_rule_without_the_reason() {
    let Verdict::Check(s) = classify("**Never** use `npx`, because it is slow.") else {
        panic!("not a check");
    };
    assert_eq!(s.label, "Never use `npx`");
    assert_eq!(s.looks_for, "Bash commands that run npx");

    let Verdict::Check(s) = classify("no em dashes") else {
        panic!("not a check");
    };
    assert_eq!(s.label, "No em dashes");
}

#[test]
fn a_label_longer_than_40_characters_is_made_from_what_the_check_looks_for() {
    for (text, label) in [
        (
            "Never use em dashes or en dashes in copy you write.",
            "No em or en dashes",
        ),
        (
            "Never add Claude Code co-authorship to git commits.",
            "No co-author line in commits",
        ),
        (
            "Never use `npm install` or `npm ci`, `npm audit fix` or `npm update`",
            "Never run npm install and 3 more",
        ),
        (
            "Never edit `CHANGELOG.md`, `RELEASES.md` or `docs/generated/` in this repo",
            "Never edit CHANGELOG.md and 2 more",
        ),
        (
            "Never edit `CHANGELOG.md` or `dist/` in this repository",
            "Never edit CHANGELOG.md or dist/",
        ),
        (
            "Never use emojis or em dashes in commit messages or commit titles",
            "No em dashes or emojis in commits",
        ),
    ] {
        let Verdict::Check(s) = classify(text) else {
            panic!("{text:?} is not a check");
        };
        assert!(s.label.chars().count() <= 40, "{text:?}: {:?}", s.label);
        assert_eq!(s.label, label, "{text:?}");
    }
}

#[test]
fn a_label_of_40_characters_or_fewer_stays() {
    let text = "Never use em dashes or en dashes in copy";
    assert_eq!(text.chars().count(), 40);
    let Verdict::Check(s) = classify(text) else {
        panic!("not a check");
    };
    assert_eq!(s.label, text);
}

#[test]
fn every_suggestion_is_a_valid_rule() {
    for (text, _) in TABLE.iter().chain(LONG_ITEMS) {
        if let Verdict::Check(s) = classify(text) {
            let toml = crate::rules::rule_toml(
                "x",
                &s.label,
                Some(text),
                s.kind,
                &s.patterns,
                s.scope.as_ref(),
            );
            let parsed = crate::rules::parse(&toml);
            assert!(parsed.is_ok(), "{text:?}: {parsed:?}");
        }
    }
}

#[test]
fn splits_a_file_into_list_items_and_sentences() {
    let file = "\
# Rules

Use pnpm. Never use npx, e.g. for scripts,
and this line joins the sentence above.

- Never edit `dist/`
  because it is built.
* Do not run `make deploy`
1. No em dashes

```sh
npx never-run-this
```

~~~
- not a rule either
~~~

| Command | Use |
|---|---|
| npm | never |

<!-- Never use yarn -->
> Avoid bun.
";
    assert_eq!(
        candidates(file),
        [
            "Use pnpm.",
            "Never use npx, e.g. for scripts, and this line joins the sentence above.",
            "Never edit `dist/` because it is built.",
            "Do not run `make deploy`",
            "No em dashes",
            "Avoid bun.",
        ]
    );
}

#[test]
fn the_same_rule_written_with_small_differences_has_the_same_key() {
    assert_eq!(key("**Never** use `npx`."), key("never use npx"));
    assert_ne!(key("never use npx"), key("never use yarn"));
}

/// Items of a rule file that a script cannot check, judged as a whole: an
/// entry of a task list, a fact or a description is not a rule, even when one
/// of its sentences looks like one.
const WHOLE_ITEMS: &[(&str, Want)] = &[
    // Entries of an issue list or a task list.
    (
        "042 search field loses focus on rotate [done]. Blocks on: 040. Must land before 051.",
        NotRule,
    ),
    (
        "118 export to CSV [[#77](https://example.com/issues/77)]. Blocks on: 90. Filed 2026-03-02: never writes the header row.",
        NotRule,
    ),
    (
        "[x] Add the settings page, do not forget the French text",
        NotRule,
    ),
    (
        "All shipped, nothing left here: 007 sign in, 012 sign out.",
        NotRule,
    ),
    ("[ ] Move the upload button to the toolbar", NotRule),
    ("[x] Never show the banner twice on the same day", NotRule),
    ("[X] Write the release notes for 3.2", NotRule),
    (
        "#231 dark mode flickers on start [open]. Do not close it until the fix ships.",
        NotRule,
    ),
    (
        "305 offline sync drops edits [in progress]. Depends on: 299.",
        NotRule,
    ),
    (
        "Login screen crash on old phones [blocked]. Waits on: the vendor patch.",
        NotRule,
    ),
    (
        "077 crash report upload [wontfix]. Never reproduced after the March build.",
        NotRule,
    ),
    (
        "Profile photo upload [done] (2026-05-11). Always resizes to 512 pixels now.",
        NotRule,
    ),
    (
        "091 [done] Make the search case-insensitive. Must ship with 092.",
        NotRule,
    ),
    (
        "Closed 2026-01-15: the timer keeps running after logout, fixed by resetting it on exit.",
        NotRule,
    ),
    (
        "Status 2026-04-02: blocked, waiting for the new keys. Do not start the migration yet.",
        NotRule,
    ),
    (
        "214 push notifications on tablets. Blocked by: 210. Must use the new token format.",
        NotRule,
    ),
    (
        "All done for the beta: 101 onboarding, 102 billing, 105 invites.",
        NotRule,
    ),
    (
        "Nothing open for the release: 140 and 141 merged, 142 dropped.",
        NotRule,
    ),
    (
        "160 rename the export menu [review]. Keep the old label for one release.",
        NotRule,
    ),
    (
        "Archive view [todo]. Blocks on: 171. Should reuse the list screen.",
        NotRule,
    ),
    (
        "088 make the onboarding shorter. Filed 2026-02-10 by support: users skip step three, so never add a fourth step. Blocks on: 85 and the new copy from design, which should land in the second week of March at the latest.",
        NotRule,
    ),
    // Facts that start with "No" or "All".
    (
        "No desktop issue carries the `night` label; the last attempt was cancelled.",
        NotRule,
    ),
    (
        "All entries keep their old numbers, so a gap is a closed issue.",
        NotRule,
    ),
    ("No user has reported the bug since the fix.", NotRule),
    ("All screens share the same header component.", NotRule),
    ("No build of the app reached the store in May.", NotRule),
    ("All logs are kept for 30 days on the server.", NotRule),
    ("No release has shipped from this branch yet.", NotRule),
    (
        "All prices in the app come from the same table, so a change shows everywhere.",
        NotRule,
    ),
    ("No one owns the old billing code anymore.", NotRule),
    ("All the icons were drawn by hand for version 1.", NotRule),
    // Descriptions of a file, a folder, a tool or a past event.
    (
        "`tools/demo/` makes a sample shop with a fake account, for the pictures. Nothing in it is released.",
        NotRule,
    ),
    ("Pure Go, no cgo, runs on Linux and macOS", NotRule),
    (
        "Based on the March numbers: of 200 new users, 12 came back, so do not read rates.",
        NotRule,
    ),
    (
        "`scripts/seed.sh` fills the local database with fake orders. It never runs in production.",
        NotRule,
    ),
    (
        "The `docs/` folder holds the design notes from 2025, no longer kept up to date.",
        NotRule,
    ),
    (
        "Small, fast, no runtime dependencies, works offline.",
        NotRule,
    ),
    (
        "Written in Kotlin, no Java left, builds with Gradle 8.",
        NotRule,
    ),
    (
        "`api/` is the public HTTP layer. Each handler maps to one route.",
        NotRule,
    ),
    (
        "Last year we moved from the hosted database to our own server; the move took two months, so do not expect old data before May.",
        NotRule,
    ),
    (
        "In 2025 the team tried a single repository for all apps and went back after a month.",
        NotRule,
    ),
    (
        "According to the crash logs, 3 of 10 crashes come from the image cache, so do not trust the old report.",
        NotRule,
    ),
    (
        "The `legacy/` folder: old payment screens, no tests, kept for the audit.",
        NotRule,
    ),
    (
        "Self-hosted, no telemetry, runs on a single small server.",
        NotRule,
    ),
    (
        "The release tool reads the tag, builds the app and uploads it to the store.",
        NotRule,
    ),
    (
        "Last week the build broke twice because of the cache, and no one could reproduce it.",
        NotRule,
    ),
    // An option that no program may get.
    (
        "Never pass `--fast`. It removes the signature, and the store refuses the file.",
        Command(&["* --fast"]),
    ),
    // Rules that need human judgment.
    (
        "`VERSION` comes from git. Do not edit it by hand unless the tag is missing.",
        Judgment,
    ),
    (
        "Old caches hide the failure. The nightly job must start from an empty folder.",
        Judgment,
    ),
    (
        "All payment data goes through the gateway. Never read the card table directly.",
        Judgment,
    ),
    (
        "Always add Spanish text when you add a new string",
        Judgment,
    ),
    (
        "Every screen must pass its `source` when it opens the price page",
        Judgment,
    ),
    (
        "When an issue changes state, update the list in the same commit.",
        Judgment,
    ),
    ("Read issue 42 before you change the parser.", Judgment),
    ("Fix #12 style bugs with a test first.", Judgment),
    ("Keep functions short.", Judgment),
    ("No magic numbers in the layout code.", Judgment),
    ("Keep lines under 120 characters.", Judgment),
    (
        "All strings go through the translation helper. Never hardcode a label.",
        Judgment,
    ),
    ("Every migration must be reversible.", Judgment),
    (
        "No direct calls to the payment API from the views.",
        Judgment,
    ),
    ("Prefer small pull requests.", Judgment),
    ("Ask before you add a new dependency.", Judgment),
    ("When a test is flaky, open an issue.", Judgment),
    (
        "Write the changelog entry in the same commit as the change.",
        Judgment,
    ),
    (
        "Do not rename public functions without a deprecation note.",
        Judgment,
    ),
    (
        "`schema.sql` is the source of truth. Update it before you write a migration.",
        Judgment,
    ),
    (
        "The app runs on old phones. Keep the bundle under 2 MB.",
        Judgment,
    ),
    (
        "Tests use a fake clock. Do not call the real time in a test.",
        Judgment,
    ),
    ("Keep the issue list sorted by number.", Judgment),
    ("Close the issue in the commit that fixes it.", Judgment),
    ("Mark an entry [done] only when its test passes.", Judgment),
    ("Never mark an issue as done before the review.", Judgment),
    ("Write dates as 2026-03-02 in the changelog.", Judgment),
    (
        "Add a `Blocks on:` line to each entry of the issue list.",
        Judgment,
    ),
    (
        "Before a release, read the open issues with the `blocker` label.",
        Judgment,
    ),
    (
        "If a build fails on CI, do not retry it more than once.",
        Judgment,
    ),
    ("Name each screen after its route.", Judgment),
    ("All public functions must have a doc comment.", Judgment),
    (
        "Every change to the price page must get a review from design.",
        Judgment,
    ),
    ("Answer in French when the user writes in French.", Judgment),
    (
        "Do not start a new task while one is in progress.",
        Judgment,
    ),
    ("Keep each entry of the task list to one line.", Judgment),
    (
        "Check the status of the issue before you start work on it.",
        Judgment,
    ),
    ("Explain each change in one short sentence.", Judgment),
    (
        "The importer is slow on big files. Split each file into parts of 10 MB before you run it.",
        Judgment,
    ),
    (
        "Logs are noisy. Filter them with the request id when you debug.",
        Judgment,
    ),
    (
        "Remember that the staging server resets each night.",
        Judgment,
    ),
    ("No new screens without a design review.", Judgment),
    (
        "Always write a migration for each change to the schema, keep it small, and test it on a copy of the production data before you merge, because a broken migration blocks every deploy for the whole team until someone fixes it by hand, and that has happened twice this year already, so take the time.",
        Judgment,
    ),
    (
        "The sync service owns the local database. Other modules read it through the store and never open the file themselves, and a module that needs a new query adds it to the store with a test, so ask before you change the shape of a table.",
        Judgment,
    ),
    // Entries with a title after the number, or a second status in brackets.
    (
        "305 Linux menu cannot be opened twice [linux] [done]. Done 2026-03-05 with 290.",
        NotRule,
    ),
    (
        "112 Theme colours. Hand-written `Theme` ported from the old app; 120 should follow this pattern.",
        NotRule,
    ),
    (
        "210 Settings sync. Ported from the web app; the phone side should reuse it.",
        NotRule,
    ),
    ("Onboarding v2 [paused] [ios]. Picks up after 215.", NotRule),
    // Facts with "cannot" about a thing, and what follows from them.
    (
        "A new machine cannot answer the request until the service is up, so the installer tries again later.",
        NotRule,
    ),
    (
        "The cache cannot hold more than 50 images, so old ones drop first.",
        NotRule,
    ),
    (
        "The sync job runs every hour and cannot touch a locked row, so it skips it.",
        NotRule,
    ),
    // Reports with a date or with numbers of people.
    (
        "Taken from the 2026-02-10 survey: of about 90 people, 7 came back; the rest never opened the page.",
        NotRule,
    ),
    (
        "From the January survey: 5 of 12 people asked for a dark theme.",
        NotRule,
    ),
    (
        "Measured on 2026-04-01: cold start takes 1.8 s on the oldest phone.",
        NotRule,
    ),
    // The state or the order of planned work.
    (
        "The beta stays on hold until both of these are true: 31 is closed and 33 is tested.",
        NotRule,
    ),
    (
        "Build order (checked 2026-03-01): take 31, 33, 34, then 40, with 41 alongside.",
        NotRule,
    ),
    (
        "Release plan: 2.4 ships after 61 and 62, then 2.5 with the widget.",
        NotRule,
    ),
    ("The store review stays open until 44 is merged.", NotRule),
    ("Next up: 52 then 53; 54 waits for the design.", NotRule),
    // Facts about a list.
    (
        "Old entries keep their first number, so a gap is a closed issue.",
        NotRule,
    ),
    (
        "Numbers in the list are never reused, so 17 stays empty.",
        NotRule,
    ),
    // Descriptions with "no" or "not" inside them.
    // A short list with "no" in it can be a rule for the text. Only a part
    // with a verb that tells a fact makes it a description.
    ("Pure Go, no cgo", Judgment),
    (
        "Pure functions, no browser calls: src/parse.js, src/score.js",
        Judgment,
    ),
    (
        "`tools/demo/` makes a sample shop with a fake account, for the pictures. No Go in it and none of it is released. The steps are in its README.",
        NotRule,
    ),
    (
        "Links: `open app://day/{year}`. The parts are in local time, not UTC.",
        NotRule,
    ),
    (
        "Store pictures: `npm run pictures` makes 5 for each language; the text lives in `pictures/text.js`",
        NotRule,
    ),
    (
        "Single binary, no config file, not tied to one shell.",
        NotRule,
    ),
    (
        "`web/` is the public site. Not part of the app build.",
        NotRule,
    ),
    (
        "Deep links: `app://item/{id}`. Ids are strings, not numbers.",
        NotRule,
    ),
    (
        "Screenshots: `make shots` renders each screen in 3 sizes; the frames live in `shots/frames/`",
        NotRule,
    ),
    ("Zero dependencies, no network, no telemetry.", Judgment),
    (
        "`ios/Widget` shows the next event. No data is shared with the main app beyond the group store.",
        NotRule,
    ),
    // Rules that look like the texts above.
    ("Uses `Signal`, not `Event`", Judgment),
    ("Uses `async` and `await`, not callbacks", Judgment),
    (
        "No `fetch` in views: the data layer loads everything",
        Judgment,
    ),
    (
        "No inline styles: the theme file has every colour",
        Judgment,
    ),
    (
        "Price lives in `price.js`. Read it, never copy the number here.",
        Judgment,
    ),
    (
        "`icons/` holds the icon files. Read its README before you change one.",
        Judgment,
    ),
    (
        "`db/` holds the migrations. Add a new file, never edit an old one.",
        Judgment,
    ),
    (
        "Acceptance for a new parser: a fuzz test, then two green builds.",
        Judgment,
    ),
    (
        "Commit messages: one short line, then a blank line.",
        Judgment,
    ),
    (
        "Small fixes ship when they are ready. Work without a build never holds a release.",
        Judgment,
    ),
    ("API keys cannot be stored in the repository.", Judgment),
    ("Tokens cannot be logged, even in debug builds.", Judgment),
    ("You cannot push without a review.", Judgment),
    ("We cannot ship on Fridays.", Judgment),
    (
        "Status 9 means the disk is full. Print the free space and never retry in a loop.",
        Judgment,
    ),
    (
        "Background state does not survive a restart: use the storage API",
        Judgment,
    ),
    (
        "Dates are UTC in the API. Convert them only in the view.",
        Judgment,
    ),
    // "Every Go file is written by the `go-expert` agent. Delegate it." was
    // here. It is now an `agent_files` check, in the tests of this type.
    ("The cache is shared. Clear only your own keys.", Judgment),
    ("Keep the widget code apart from the app code.", Judgment),
    (
        "Each pull request needs one approval before merge.",
        Judgment,
    ),
    ("A new screen needs a snapshot test.", Judgment),
    ("Run the linter before each commit.", Judgment),
    ("Prefer composition over inheritance.", Judgment),
    (
        "New strings go in `strings.json`. Do not hardcode text in a view.",
        Judgment,
    ),
    (
        "Ask the owner before you change the release script.",
        Judgment,
    ),
];

/// Texts in the style of real rule files, written after the code that reads
/// them, to see that it is general.
const MORE_ITEMS: &[(&str, Want)] = &[
    (
        "214 Offline banner [android] [open]. Should show after 5 s without network.",
        NotRule,
    ),
    (
        "098 Payment sheet. Rewritten with the new SDK; 101 and 102 should use it too.",
        NotRule,
    ),
    (
        "The watch app cannot read the phone keychain, so it asks for a code once.",
        NotRule,
    ),
    (
        "Survey of 2026-05-03: 40 of 300 users use the widget daily.",
        NotRule,
    ),
    (
        "Launch waits until 70 and 71 are merged and the store text is approved.",
        NotRule,
    ),
    (
        "Order of work: 80, then 82 and 83 together, then 85.",
        NotRule,
    ),
    (
        "Closed entries stay in the list with their number, so the list only grows.",
        NotRule,
    ),
    ("Plain HTML, no framework, no build step", Judgment),
    (
        "`scripts/` holds one-off helpers. None of them run in CI.",
        NotRule,
    ),
    (
        "Push messages: `send.ts` builds the payload; the keys live in the vault.",
        NotRule,
    ),
    (
        "Fast path: the parser skips comments, not strings.",
        NotRule,
    ),
    ("Native code, no web views, works on tablets", NotRule),
    (
        "The export cannot include photos larger than 20 MB, so the app shrinks them first.",
        NotRule,
    ),
    (
        "Last checked 2026-06-12: the old endpoint still answers, with no traffic.",
        NotRule,
    ),
    (
        "`legacy/` was the first version of the sync. Not used anymore.",
        NotRule,
    ),
    (
        "Never call `print` in library code. Use the logger.",
        Judgment,
    ),
    ("Secrets cannot be committed, even for a test.", Judgment),
    ("Uses `Result`, not exceptions", Judgment),
    (
        "No network calls in unit tests: use the fake server",
        Judgment,
    ),
    (
        "The store is the only source of data. Read from it, never from the API directly.",
        Judgment,
    ),
    (
        "`migrations/` holds the schema history. Never rename a file in it.",
        Judgment,
    ),
    (
        "Definition of done: tests pass, docs updated, changelog entry.",
        Judgment,
    ),
    ("Every endpoint needs an auth check.", Judgment),
    (
        "Each new table requires a migration and a rollback.",
        Judgment,
    ),
    ("Prefer plain functions over classes.", Judgment),
    ("Ask before you delete a branch.", Judgment),
    (
        "Translate every new string into French and Spanish.",
        Judgment,
    ),
    ("Build with `--release` for the store.", Judgment),
    ("Agents cannot merge their own pull requests.", Judgment),
    (
        "Feature flags live in `flags.ts`. Remove a flag once it is on for everyone.",
        Judgment,
    ),
];

#[test]
fn table_of_more_items() {
    assert_table(MORE_ITEMS);
}

#[test]
fn an_item_of_a_task_list_keeps_its_checkbox_and_is_not_a_rule() {
    let file = "\
## Work

- [x] Add the settings page, do not forget the French text
- [ ] Never show the banner twice on the same day
* [X] Write the release notes
";
    let texts = candidates(file);
    assert_eq!(
        texts,
        [
            "[x] Add the settings page, do not forget the French text",
            "[ ] Never show the banner twice on the same day",
            "[X] Write the release notes",
        ]
    );
    for text in &texts {
        assert_eq!(classify(text), Verdict::NotARule, "{text:?}");
    }
    assert_eq!(
        key("[x] Write the release notes"),
        key("Write the release notes")
    );
}

/// A text that gives a check gives the same check as a whole item judged
/// on its own, even in a task list.
#[test]
fn a_checkbox_does_not_change_a_check() {
    for (text, want) in TABLE.iter().chain(LONG_ITEMS) {
        let in_list = format!("[ ] {text}");
        let (plain, boxed) = (classify(text), classify(&in_list));
        if matches!(want, Judgment) {
            assert_ne!(boxed, Verdict::Judgment, "{in_list:?}");
        } else {
            assert_eq!(plain, boxed, "{in_list:?}");
        }
    }
}

#[test]
fn table_of_whole_items() {
    let rules = WHOLE_ITEMS
        .iter()
        .filter(|(_, w)| matches!(w, Judgment))
        .count();
    let not_rules = WHOLE_ITEMS.len() - rules;
    let long = |rule: bool| {
        WHOLE_ITEMS
            .iter()
            .filter(|(text, w)| matches!(w, Judgment) == rule && text.chars().count() > 200)
            .count()
    };
    assert!(rules >= 40, "only {rules} rules");
    assert!(not_rules >= 40, "only {not_rules} texts that are not rules");
    assert!(long(true) >= 2 && long(false) >= 1);
    assert_table(WHOLE_ITEMS);
}

/// Texts where one word looks like a verb or an instruction, and texts
/// close to them.
const NEAR_MISSES: &[(&str, Want)] = &[
    // An instruction after a title and a code span is a rule.
    (
        "Packager: `.map` files must be left out and added again with `phase: none`",
        Judgment,
    ),
    (
        "Bundler: `*.d.ts` types must never be edited by hand",
        Judgment,
    ),
    (
        "Scripts: `bin/` scripts should be run from the root",
        Judgment,
    ),
    (
        "Config: `.env` keys must stay out of the repository",
        Judgment,
    ),
    // A short list with "no" in it, as a rule for the text.
    ("short sentences, no slang, few long words", Judgment),
    ("plain words, no jargon", Judgment),
    ("Small commits, no mixed changes", Judgment),
    // A modal in the reason does not make the rule; the first part does.
    (
        "Never rename an id, because clients cannot follow",
        Judgment,
    ),
    (
        "Never drop a column, since old builds cannot read the new shape.",
        Judgment,
    ),
    // A report with its source and a date at the start.
    (
        "Taken from the 2026-02-10 survey: of about 90 people, 7 came back; half left at the tour, and the 3 who stayed opened their own page, never the sample page (45).",
        NotRule,
    ),
    // "always" before a word that is not a verb is read as in "X, always
    // Y", so a report without a source at its start stays listed.
    (
        "Of the 40 testers, 9 kept the app; most opened it once, always at the end of the day.",
        Judgment,
    ),
    (
        "Build order (checked 2026-03-01; one writer for each folder): take 31, 33, then 40, with 41 alongside; then 52 (after 40, never in parallel with it).",
        NotRule,
    ),
    (
        "Release plan (agreed 2026-05-12): 70 first, then 71 and 72, always in this order.",
        NotRule,
    ),
    // A dated note in brackets after a label starts a plan, even when an
    // instruction follows.
    (
        "Merge order (checked 2026-03-01): merge 31 first, then 33 and 40.",
        NotRule,
    ),
    (
        "Launch steps (set 2026-06-20, two people for each step): ship 12, then write the notes for 14.",
        NotRule,
    ),
    // A label with a note that is not dated stays a rule.
    (
        "Merge order (for every release): merge the schema first.",
        Judgment,
    ),
    // A modal only in the reason of a fact.
    (
        "The beta waits until each of these is true: 31 is closed; and the ids of 33 are in place before the store is set up, since printed codes cannot be corrected.",
        NotRule,
    ),
    (
        "The old importer stays in the tree because some users cannot upgrade yet.",
        NotRule,
    ),
    // "No ... in it" after a sentence that describes a file or a folder.
    (
        "`tools/demo/` makes a sample shop with a fake account, for the pictures. No Go in it and none of it is released. The steps are in its README.",
        NotRule,
    ),
    (
        "`docs/old/` keeps the first design notes. No code in it, and nothing there is up to date.",
        NotRule,
    ),
    (
        "The `vendor` folder has copies of two parsers. No tests in them, and none of them are built in CI.",
        NotRule,
    ),
    // Without a verb that tells a fact, "No ... in it" can be a rule.
    (
        "`src/gen/` holds generated code. No hand edits in it.",
        Judgment,
    ),
    (
        "`fixtures/` holds the sample logs. No real names in it.",
        Judgment,
    ),
    (
        "`build/` holds the output. Never edit files in it.",
        Judgment,
    ),
    // A word that is not a verb after "always" or "never" in a rule.
    ("Always one change per commit.", Judgment),
    ("Never any secrets in the logs.", Judgment),
    // A modal before the reason keeps the rule.
    (
        "Commit messages should be short because reviewers read many.",
        Judgment,
    ),
    (
        "Use UTC in the logs, because servers cannot agree on local time.",
        Judgment,
    ),
    (
        "Keep the old route, since old apps cannot update.",
        Judgment,
    ),
    // A code span and a plural noun before an instruction.
    ("API: `api/` routes must return JSON.", Judgment),
    ("Docs: `README.md` sections should stay short.", Judgment),
    ("Tests: `e2e/` tests must run one at a time.", Judgment),
    // A title and a code span with a verb that tells a fact.
    (
        "Fonts: `npm run fonts` copies the files into `public/`.",
        NotRule,
    ),
    // A comma list with a verb that tells a fact.
    (
        "Plain C, no allocations, builds with any compiler.",
        NotRule,
    ),
    ("Clear names, no abbreviations", Judgment),
    // Still rules.
    ("Always run the tests before a commit.", Judgment),
    ("Never commit to main directly.", Judgment),
    ("Use the logger, never the console.", Judgment),
    ("No real names in the fixtures.", Judgment),
    // "run" after a modal is what to do, after "has never" a fact.
    ("Slow tests must run in the nightly job.", Judgment),
    (
        "The nightly job has never run on Windows, so its numbers are for Linux.",
        NotRule,
    ),
];

#[test]
fn table_of_near_misses() {
    assert_table(NEAR_MISSES);
}

/// "X, never Y" and "X, always Y" tell where or how a thing is done.
const NEVER_IN_THE_MIDDLE: &[(&str, Want)] = &[
    (
        "Widgets can import helpers, never other widgets from the same page",
        Judgment,
    ),
    (
        "Views read from the store, never from the network",
        Judgment,
    ),
    ("Logs go to stderr, never to stdout", Judgment),
    ("Dates are stored in UTC, never in local time", Judgment),
    ("Secrets live in the vault, never in the code", Judgment),
    (
        "Tests talk to the fake server, never to the real one",
        Judgment,
    ),
    (
        "Styles come from the theme, never from inline values",
        Judgment,
    ),
    (
        "Errors go through `Result`, never through `panic!`",
        Judgment,
    ),
    (
        "Config is read once at start, never at each request",
        Judgment,
    ),
    ("Migrations run in CI, always before the deploy", Judgment),
    (
        "Strings come from `strings.xml`, always through `getString`",
        Judgment,
    ),
    ("Commands run in the container, never on the host", Judgment),
    ("Imports use the `@/` alias, never relative paths", Judgment),
    ("Money is kept in cents, never in floats", Judgment),
    ("Shell: `zsh`, always with `set -e`", Judgment),
    ("Run `make test`, never `cargo test` directly", Judgment),
    ("Write to the log, never to the console", Judgment),
    ("Keep state in the store, always in one place", Judgment),
    (
        "Components get data from props, never from globals",
        Judgment,
    ),
    (
        "Requests go through the client, never with raw `fetch`",
        Judgment,
    ),
    ("Tokens stay in memory, never in local storage", Judgment),
    (
        "Branches start from main, always with a ticket name",
        Judgment,
    ),
    (
        "Deploy with `make ship`, never with `kubectl apply`",
        Judgment,
    ),
    ("Push to your fork, never to upstream", Judgment),
    ("Users see the error text, never the stack trace", Judgment),
    ("The cache lives in `~/.cache`, never in the repo", Judgment),
    ("Tags are cut by the release job, never by hand", Judgment),
    (
        "Taken from the shared kit: never edit these files",
        Judgment,
    ),
    ("Types: `unknown`, never `any`", Code(ANY)),
    ("Package manager: `pnpm`, never `npm`", Command(&["npm"])),
    ("Always use `pnpm`, never `npm`", Command(&["npm"])),
    (
        "Always use `@agent-a` - never `@agent-b`. This applies to all cases:",
        Code(&[r"@agent\-b\b"]),
    ),
    (
        "Formatter: `prettier`, never `eslint --fix`",
        Command(&["eslint --fix"]),
    ),
    ("Runner: `vitest`, never `jest`", Command(&["jest"])),
    ("Use `rg`, never `grep`", Command(&["grep"])),
    (
        "Use `uv run`, never `pip install`",
        Command(&["pip install"]),
    ),
    // A report that starts with its source and a date or a number.
    (
        "Taken from the 2026-02-10 survey: of about 90 people, 7 came back; half left at the tour, and the 3 who stayed opened their own page, never the sample page (45).",
        NotRule,
    ),
    (
        "Sourced from 12 answers: most people never open the settings, always the home page.",
        NotRule,
    ),
    // A plan with a dated label.
    (
        "Build order (checked 2026-03-01; one writer for each folder): take 31, 33, then 40, with 41 alongside; then 52 (after 40, never in parallel with it).",
        NotRule,
    ),
];

#[test]
fn table_of_never_in_the_middle_of_a_sentence() {
    assert_table(NEVER_IN_THE_MIDDLE);
}

#[test]
fn the_label_of_a_choice_has_no_comma() {
    for (text, label) in [
        (
            "Always use `pnpm`, never `npm`",
            "Always use `pnpm` never `npm`",
        ),
        ("Use `rg`, never `grep`", "Use `rg` never `grep`"),
        ("Types: `unknown`, never `any`", "Never `any`"),
        ("Package manager: `pnpm`, never `npm`", "Never `npm`"),
    ] {
        let Verdict::Check(s) = classify(text) else {
            panic!("{text:?} is not a check");
        };
        assert_eq!(s.label, label, "{text:?}");
    }
}
