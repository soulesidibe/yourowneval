use std::time::Instant;

use super::*;

/// The code of `text` read from the start of a file, with the comments and
/// strings as spaces.
fn code(path: &str, text: &str) -> String {
    let lang = language(path).expect("known language");
    let scan = scan(text, lang, Start::Code);
    assert!(scan.plausible, "{text:?} is not plausible");
    scan.code
}

#[test]
fn keeps_the_length_and_the_lines() {
    let text = "let a = \"caf\u{e9}\"; // \u{e9}t\u{e9}\nlet b = 1;";
    let out = code("a.ts", text);
    assert_eq!(out.len(), text.len());
    assert_eq!(out.lines().count(), 2);
    assert_eq!(out.lines().nth(1), Some("let b = 1;"));
}

#[test]
fn leaves_out_c_style_comments_and_strings() {
    let out = code(
        "a.ts",
        "a(); // console.log\n/* console.log\n */ b(\"console.log\", 'console.log');",
    );
    assert!(!out.contains("console"), "{out:?}");
    assert!(out.contains("a();") && out.contains("b("));
}

#[test]
fn reads_the_code_inside_a_template_string() {
    let out = code(
        "a.ts",
        "const s = `x console.log ${console.log(`y ${z}`)} w`;",
    );
    assert_eq!(out.matches("console.log").count(), 1, "{out:?}");
    assert!(out.contains('z'));
    assert!(!out.contains('w'));
}

#[test]
fn a_brace_inside_the_code_of_a_template_does_not_end_it() {
    let out = code("a.ts", "`${ {a: 1}.a } after` ; done()");
    assert!(!out.contains("after"), "{out:?}");
    assert!(out.contains("done()"));
}

#[test]
fn reads_hash_comments_and_python_triple_quotes() {
    let out = code(
        "a.py",
        "x = 1  # print(x)\n\"\"\"print(y)\n\"\"\"\ns = '''print(z)'''\nprint(w)",
    );
    assert_eq!(out.matches("print").count(), 1, "{out:?}");
    assert!(out.contains("print(w)"));
}

#[test]
fn reads_dash_comments() {
    let out = code(
        "a.sql",
        "SELECT 1; -- DROP TABLE x\n/* DROP */ SELECT 'DROP';",
    );
    assert!(!out.contains("DROP"), "{out:?}");
    let out = code("a.lua", "--[[ print(1)\n]] x = 1 -- print(2)\nprint(3)");
    assert_eq!(out.matches("print").count(), 1, "{out:?}");
}

#[test]
fn a_rust_lifetime_is_not_a_string() {
    let out = code(
        "a.rs",
        "fn f<'a>(x: &'a str) -> &'a str { x.unwrap() }\nlet c = 'x'; let d = '\\n'; y.unwrap();",
    );
    assert_eq!(out.matches("unwrap").count(), 2, "{out:?}");
    assert!(!out.contains("'x'"));
}

#[test]
fn reads_rust_raw_strings_and_nested_comments() {
    let out = code(
        "a.rs",
        "let s = r#\"a \"quoted\" unwrap()\"#; /* a /* b */ unwrap() */ z.unwrap();",
    );
    assert_eq!(out.matches("unwrap").count(), 1, "{out:?}");
}

#[test]
fn reads_go_raw_strings_and_csharp_verbatim_strings() {
    let out = code("a.go", "s := `panic(\"x\")\n` ; panic(1)");
    assert_eq!(out.matches("panic").count(), 1, "{out:?}");
    let out = code("a.cs", "var s = @\"dynamic \"\"x\"\" dynamic\"; dynamic d;");
    assert_eq!(out.matches("dynamic").count(), 1, "{out:?}");
}

#[test]
fn a_hash_in_a_shell_word_is_not_a_comment() {
    let out = code("a.sh", "echo ${#list} # rm -rf\nrm -rf x");
    assert!(out.contains("${#list}"));
    assert_eq!(out.matches("rm -rf").count(), 1, "{out:?}");
}

#[test]
fn a_php_attribute_is_code() {
    let out = code("a.php", "#[Route] var_dump($a); # var_dump\n// var_dump");
    assert_eq!(out.matches("var_dump").count(), 1, "{out:?}");
    assert!(out.contains("#[Route]"));
}

#[test]
fn an_unknown_file_has_no_language() {
    assert!(language("README.md").is_none());
    assert!(language("/work/app/Makefile").is_none());
    assert!(language("/work/app/src/a.TSX").is_some());
}

#[test]
fn a_closing_comment_in_the_code_tells_that_the_text_started_in_a_comment() {
    let lang = language("a.ts").expect("known");
    let text = " console.log is old\n */\nrun();";
    assert!(!scan(text, lang, Start::Code).plausible);
    let inside = scan(text, lang, Start::Comment);
    assert!(inside.plausible);
    assert!(!inside.code.contains("console"));
}

#[test]
fn a_line_that_starts_with_a_star_is_a_comment_line() {
    let lang = language("a.ts").expect("known");
    let text = " * Never call console.log here.\n * Second line.";
    assert!(!scan(text, lang, Start::Code).plausible);
}

#[test]
fn a_string_cut_by_a_new_line_tells_that_the_text_started_in_a_string() {
    let lang = language("a.ts").expect("known");
    let text = "console.log is not called\",\n  next: 1,";
    assert!(!scan(text, lang, Start::Code).plausible);
    assert!(scan(text, lang, Start::Double).plausible);
    assert!(!scan(text, lang, Start::Single).plausible);
}

#[test]
fn a_text_can_end_inside_a_string_or_a_comment() {
    let lang = language("a.ts").expect("known");
    let comment = scan("run(); /* start", lang, Start::Code);
    assert!(comment.plausible && comment.open);
    let string = scan("run(\"start", lang, Start::Code);
    assert!(string.plausible && string.open);
    assert!(!scan("run();", lang, Start::Code).open);
}

#[test]
fn scans_five_megabytes_quickly_and_without_a_stack_overflow() {
    let line = "const a = `x ${b({c: \"d\"})} e`; // console.log\n/* f */ g('h', /[/]i\\//);\n";
    let mut text = line.repeat(5_000_000 / line.len());
    text.push_str(&"`${".repeat(100_000));
    let lang = language("a.ts").expect("known");
    let start = Instant::now();
    let out = scan(&text, lang, Start::Code);
    let took = start.elapsed();
    assert_eq!(out.code.len(), text.len());
    // A debug build is much slower than a release build.
    let limit = if cfg!(debug_assertions) { 20.0 } else { 1.0 };
    assert!(took.as_secs_f64() < limit, "took {took:?}");

    // An edit is read from each possible start, in its old and new text.
    let forbidden = [Regex::new(r"\bconsole\.log\b").expect("valid pattern")];
    let start = Instant::now();
    let edit = change("", &text, Some(lang), false, &forbidden);
    let took = start.elapsed();
    assert_eq!(edit.added, 0);
    assert!(took.as_secs_f64() < limit, "an edit took {took:?}");
}

/// The matches of `pattern` in a whole new file, as a `Write` counts them.
fn written(path: &str, pattern: &str, text: &str) -> isize {
    let lang = language(path).expect("known language");
    let forbidden = [Regex::new(pattern).expect("valid pattern")];
    change("", text, Some(lang), true, &forbidden).added
}

/// Whole files with difficult lines first and one real break at the end.
const FILES: &[(&str, &str, &str)] = &[
    (
        "a.ts",
        r"\bconsole\.log\b",
        "const q = /[\"']/;\n\
         const id = s.match(/id=\"([^\"]*)\"/);\n\
         const slash = /\\/*x/g.test(p) ? a / b / c : 0;\n\
         function f() { return /it's/.test(t); }\n\
         const half = total / 2; const r = /\\/'/;\n\
         console.log(id);\n",
    ),
    (
        "a.js",
        r"\bconsole\.log\b",
        "if (typeof /\"/ === 'object') { x = [/'/, /\"/]; }\n\
         switch (k) { case /'/.source: break; }\n\
         const glob = /src\\/**\\/*.js/;\n\
         console.log(glob);\n",
    ),
    (
        "a.tsx",
        r"\bconsole\.log\b",
        "export function A() {\n\
         \x20 return <p>Don't stop, it's {count} o'clock</p>;\n\
         }\n\
         console.log(1);\n",
    ),
    (
        "a.vue",
        r"\bconsole\.log\b",
        "<template>\n  <p>Don't stop. We're here.</p>\n  <!-- it's a note -->\n</template>\n\
         <script setup>\nconst q = /'/;\nconsole.log(q);\n</script>\n",
    ),
    (
        "a.svelte",
        r"\bconsole\.log\b",
        "<p>You haven't saved, it's lost</p>\n<script>\n  console.log(x);\n</script>\n",
    ),
    (
        "a.html",
        r"\bconsole\.log\b",
        "<p>Don't stop</p>\n<p>It's here</p>\n<script>console.log(1);</script>\n",
    ),
    (
        "a.css",
        r"!important",
        "a::after { content: \"it's\"; }\n/* don't */\na[href*='x'] { color: red; }\n\
         p { color: red !important; }\n",
    ),
    (
        "a.rs",
        r"\.unwrap\(\)",
        "fn f<'a>(x: &'a str) -> &'static str { 'outer: loop { break 'outer; } }\n\
         let c = '\\''; let d = b'\"'; let s = r#\"it's \"x\"\"#;\n\
         /// Don't call it.\n\
         let v = x.unwrap();\n",
    ),
    (
        "a.py",
        r"\bprint\(",
        "s = \"it's\"\nt = 'say \"hi\"'\nu = f\"{d['k']}\"\nr = r'\\d'  # don't\n\
         w = \"\"\"it's \\\"\"\" quoted\"\"\"\n\
         print(s)\n",
    ),
    (
        "a.go",
        r"\bpanic\(",
        "r := '\"'\nq := '\\''\ns := `it's \"raw\"`\n// don't\npanic(err)\n",
    ),
    (
        "a.swift",
        r"\btry!",
        "func `the user's cart is empty`() {}\n\
         let s = \"\"\"\n  it's \\\"\"\" still\n  \"\"\"\n\
         let t = \"don't\"\n\
         let y = try! load()\n",
    ),
    (
        "a.kt",
        r"!!",
        "@Test fun `the user's cart is empty`() {}\n\
         val a = \"\"\"a\\\"\"\"\nval c = '\\''\n\
         val b = \"it's\"\n\
         val n = x!!.length\n",
    ),
    (
        "a.scala",
        r"\bprintln\(",
        "test(\"it's\") {}\ndef `the user's cart`() = 1\nval a = \"\"\"a\\\"\"\"\n\
         println(a)\n",
    ),
    (
        "a.php",
        r"\bvar_dump\(",
        "<?php\n#[Route('/a')]\n$a = \"it's\" . 'say \"hi\"'; // don't\n# it's\n\
         var_dump($a);\n",
    ),
    (
        "a.cs",
        r"\bdynamic\b",
        "var p = @\"C:\\dir\\\";\nvar s = $\"{a} it's\";\nvar c = '\\'';\n// don't\n\
         dynamic d = x;\n",
    ),
];

#[test]
fn whole_files_with_difficult_lines_still_give_the_break_at_the_end() {
    let mut wrong = Vec::new();
    for &(path, pattern, text) in FILES {
        let found = written(path, pattern, text);
        if found != 1 {
            wrong.push(format!("{path}: {found} breaks in\n{text}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

#[test]
fn a_regular_expression_literal_is_not_code_but_a_division_is() {
    let out = code(
        "a.ts",
        "const q = /console.log/;\nconst h = a / console.log(b) / 2;",
    );
    assert_eq!(out.matches("console.log").count(), 1, "{out:?}");
    let out = code("a.ts", "x = [/a\\/b/, /[/]console/];\ny = 1;");
    assert!(!out.contains("console"), "{out:?}");
}

#[test]
fn a_name_in_backticks_is_not_code_in_kotlin_scala_and_swift() {
    let out = code("a.kt", "fun `never call x!! here`() { y!! }");
    assert_eq!(out.matches("!!").count(), 1, "{out:?}");
}

#[test]
fn a_kotlin_string_of_three_quotes_has_no_escapes_but_a_swift_one_does() {
    let out = code("a.kt", "val a = \"\"\"a\\\"\"\"; x!!");
    assert!(out.contains("x!!"), "{out:?}");
    let out = code(
        "a.swift",
        "let a = \"\"\"\na\\\"\"\" try! b\n\"\"\"\ntry! c",
    );
    assert_eq!(out.matches("try!").count(), 1, "{out:?}");
}

#[test]
fn only_the_line_with_an_open_quote_is_in_doubt() {
    // Each match on the line in doubt is left out, the others count.
    let text = "console.log(1); const s = 'open\nconsole.log(2);\nconsole.log(3);\n";
    assert_eq!(written("a.ts", r"\bconsole\.log\b", text), 2);
    let forbidden = [Regex::new(r"\bconsole\.log\b").expect("valid pattern")];
    let lang = language("a.ts").expect("known language");
    let edit = change("run();", text, Some(lang), false, &forbidden);
    assert_eq!(edit.added, 2);
}

#[test]
fn a_whole_file_with_a_stray_end_of_comment_loses_only_that_line() {
    let text = "a(); */ console.log(1);\nconsole.log(2);\n";
    assert_eq!(written("a.ts", r"\bconsole\.log\b", text), 1);
    // An edit with the same text started inside a comment.
    let forbidden = [Regex::new(r"\bconsole\.log\b").expect("valid pattern")];
    let lang = language("a.ts").expect("known language");
    let edit = change("run();", text, Some(lang), false, &forbidden);
    assert_eq!(edit.added, 2);
}
