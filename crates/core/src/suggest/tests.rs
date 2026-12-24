use super::*;

/// What a rule text should give.
enum Want {
    Command(&'static [&'static str]),
    Files(&'static [&'static str]),
    Commit(&'static [&'static str]),
    Reply(&'static [&'static str]),
    Code(&'static [&'static str]),
    Judgment,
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
    ("Never use `--force`.", Judgment),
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
            Judgment => ("", &[]),
        };
        let right = match (&got, want) {
            (Verdict::Judgment, Judgment) => true,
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
