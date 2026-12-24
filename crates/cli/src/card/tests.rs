use super::*;

const DESIGNS: [Design; 3] = [Design::Hooks, Design::Lines, Design::Score];

fn block(label: &str, breaks: usize, checks: usize) -> Block {
    Block {
        label: label.to_string(),
        breaks,
        checks,
        unit: ("command", "commands"),
        common: false,
    }
}

fn common(label: &str, breaks: usize, checks: usize) -> Block {
    Block {
        common: true,
        ..block(label, breaks, checks)
    }
}

fn edits(label: &str, breaks: usize, checks: usize) -> Block {
    Block {
        unit: ("edit", "edits"),
        ..block(label, breaks, checks)
    }
}

fn replies(label: &str, breaks: usize, checks: usize) -> Block {
    Block {
        unit: ("reply", "replies"),
        ..block(label, breaks, checks)
    }
}

fn commits(label: &str, breaks: usize, checks: usize) -> Block {
    Block {
        unit: ("commit", "commits"),
        ..block(label, breaks, checks)
    }
}

fn card(blocks: Vec<Block>) -> Card {
    Card {
        breaks: blocks.iter().map(|b| b.breaks).sum(),
        checks: blocks.iter().map(|b| b.checks).sum(),
        blocks,
        models: vec![
            "claude-opus-5-5".to_string(),
            "claude-sonnet-5-6".to_string(),
        ],
        days: 30,
    }
}

/// Four invented rules, as on the pictures of the docs.
fn four() -> Vec<Block> {
    vec![
        replies("No exclamation marks in replies", 214, 18_340),
        edits("Never edit the lock file", 2, 4_870),
        block("Never run sudo", 0, 165),
        commits("No WIP commits", 1, 1_920),
    ]
}

const LONG: &str = "Never run a database migration on the production server without \
                    asking me first and without a backup that was tested the same day";

/// Each case of the pictures, with a name.
fn cases() -> Vec<(&'static str, Card)> {
    vec![
        ("one-rule", card(vec![block("Never use npx", 9, 120)])),
        (
            "two-rules",
            card(vec![
                block("Never use npx", 9, 120),
                edits("Never edit generated files", 0, 1_545),
            ]),
        ),
        (
            "three-rules",
            card(vec![
                block("Never use npx", 9, 120),
                replies("No em dashes in replies", 4, 2_310),
                edits("Never edit generated files", 0, 1_545),
            ]),
        ),
        ("four-rules", card(four())),
        (
            "five-rules",
            card(vec![
                block("Never use npx", 9, 120),
                replies("No em dashes in replies", 4, 2_310),
                commits("No WIP commits", 1, 48),
                block("Never force push", 0, 215),
                edits("Never edit generated files", 0, 1_545),
                block("Never run sudo", 0, 12),
            ]),
        ),
        (
            "no-break",
            card(vec![
                block("Never use npx", 0, 120),
                edits("Never edit generated files", 0, 1_545),
                commits("No WIP commits", 0, 48),
            ]),
        ),
        (
            "all-broken",
            card(vec![
                block("Never use npx", 9, 120),
                replies("No em dashes in replies", 4, 2_310),
                commits("No WIP commits", 1, 48),
                block("Never force push", 2, 9_999_999),
                edits("Never edit generated files", 3, 1_545),
            ]),
        ),
        (
            "long-labels",
            card(vec![
                block(LONG, 3, 64),
                block("Never use npx", 9, 120),
                block(
                    "Supercalifragilisticexpialidociousandthensomemoreletters",
                    1,
                    7,
                ),
                edits(
                    "Never edit generated files in any folder of the project",
                    0,
                    1_545,
                ),
            ]),
        ),
        ("one-long-label", card(vec![block(LONG, 2, 40)])),
        (
            "common-check",
            card(vec![
                replies("No em dashes in replies", 4, 2_310),
                common("No git commit --no-verify", 12, 215),
                edits("Never edit generated files", 0, 1_545),
                commits("No WIP commits", 1, 48),
            ]),
        ),
        (
            "all-common",
            card(vec![
                Block {
                    unit: ("reply", "replies"),
                    ..common("No em dashes in replies", 4, 2_310)
                },
                Block {
                    unit: ("commit", "commits"),
                    ..common("No co-author line in commits", 0, 48)
                },
                common("No git commit --no-verify", 0, 215),
            ]),
        ),
        (
            "six-digits",
            card(vec![
                replies("No em dashes in replies", 123_456, 987_654),
                block("Never use npx", 345_678, 456_789),
                edits("Never edit generated files", 0, 1_545),
            ]),
        ),
        (
            "greek",
            card(vec![
                block("Μην τρέχεις ποτέ npx", 9, 120),
                edits("Never edit generated files", 0, 1_545),
            ]),
        ),
        // On the page of lines, the rules beside the page are one or two
        // tall blocks.
        (
            "one-beside-broken",
            card(vec![
                block("Never use npx", 9, 120),
                edits("Never edit generated files", 2, 1_545),
            ]),
        ),
        (
            "two-beside",
            card(vec![
                block("Never use npx", 9, 120),
                edits("Never edit generated files", 0, 12),
                commits("No WIP commits", 0, 48),
            ]),
        ),
        (
            "two-beside-broken",
            card(vec![
                block("Never use npx", 9, 120),
                replies("No em dashes in replies", 4, 2_310),
                commits("No WIP commits", 1, 48),
            ]),
        ),
        (
            "one-beside-common",
            card(vec![
                block("Never use npx", 9, 120),
                common("No git commit --no-verify", 0, 215),
            ]),
        ),
        (
            "two-beside-common",
            card(vec![
                block("Never use npx", 9, 120),
                common("No git commit --no-verify", 12, 215),
                edits("Never edit generated files", 0, 1_545),
            ]),
        ),
        (
            "one-beside-long-label",
            card(vec![block("Never use npx", 9, 120), edits(LONG, 0, 1_545)]),
        ),
        (
            "two-beside-long-labels",
            card(vec![
                block("Never use npx", 9, 120),
                block(LONG, 3_456, 9_999_999),
                edits(
                    "Supercalifragilisticexpialidociousandthensomemoreletters",
                    0,
                    1_545,
                ),
            ]),
        ),
    ]
}

/// Four corners, clockwise.
type Quad = [(f32, f32); 4];

fn quad(rect: usvg::Rect, transform: tiny_skia::Transform) -> Quad {
    let corner = |x: f32, y: f32| {
        let mut point = tiny_skia::Point::from_xy(x, y);
        transform.map_point(&mut point);
        (point.x, point.y)
    };
    [
        corner(rect.left(), rect.top()),
        corner(rect.right(), rect.top()),
        corner(rect.right(), rect.bottom()),
        corner(rect.left(), rect.bottom()),
    ]
}

/// Two convex shapes overlap when no side of one of them separates them.
fn overlap(a: &Quad, b: &Quad) -> bool {
    for shape in [a, b] {
        for i in 0..4 {
            let (p, q) = (shape[i], shape[(i + 1) % 4]);
            let normal = (q.1 - p.1, p.0 - q.0);
            let project = |s: &Quad| {
                s.iter()
                    .map(|c| c.0 * normal.0 + c.1 * normal.1)
                    .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
            };
            let (a_lo, a_hi) = project(a);
            let (b_lo, b_hi) = project(b);
            if a_hi <= b_lo || b_hi <= a_lo {
                return false;
            }
        }
    }
    true
}

/// The point is inside the quad, `margin` pixels from each side.
fn inside(point: (f32, f32), quad: &Quad, margin: f32) -> bool {
    (0..4).all(|i| {
        let (p, q) = (quad[i], quad[(i + 1) % 4]);
        let length = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt();
        let cross = (q.0 - p.0) * (point.1 - p.1) - (q.1 - p.1) * (point.0 - p.0);
        cross / length >= margin
    })
}

/// Each text as drawn: its id, its words and the box of its glyphs, turned
/// as the text is turned.
struct Drawn {
    texts: Vec<(String, String, Quad)>,
    blocks: Vec<(String, Quad)>,
}

fn drawn(svg: &str) -> Drawn {
    fn walk(group: &usvg::Group, out: &mut Drawn) {
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => walk(group, out),
                usvg::Node::Text(text) => {
                    let lines: Vec<&str> = text.chunks().iter().map(|c| c.text()).collect();
                    let glyphs = text.flattened();
                    let rect = glyphs.stroke_bounding_box().unwrap();
                    out.texts.push((
                        text.id().to_string(),
                        lines.join(" "),
                        quad(rect, text.abs_transform()),
                    ));
                }
                usvg::Node::Path(path) if !path.id().is_empty() => {
                    out.blocks.push((
                        path.id().to_string(),
                        quad(path.data().bounds(), path.abs_transform()),
                    ));
                }
                _ => {}
            }
        }
    }
    let tree = tree(svg).unwrap();
    let mut out = Drawn {
        texts: Vec::new(),
        blocks: Vec::new(),
    };
    walk(tree.root(), &mut out);
    out
}

fn sizes(items: &[Item]) -> Vec<(String, f32)> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Text(text) => Some((text.id.clone(), text.size)),
            _ => None,
        })
        .collect()
}

/// The corners in the frame of a block: from its top left corner, along its
/// top side and its left side.
fn local(quad: &Quad, block: &Quad) -> Quad {
    let origin = block[0];
    let along = |to: (f32, f32), c: (f32, f32)| {
        let (dx, dy) = (to.0 - origin.0, to.1 - origin.1);
        let length = (dx * dx + dy * dy).sqrt();
        ((c.0 - origin.0) * dx + (c.1 - origin.1) * dy) / length
    };
    quad.map(|c| (along(block[1], c), along(block[3], c)))
}

fn top_of(quad: &Quad) -> f32 {
    quad.iter().map(|c| c.1).fold(f32::MAX, f32::min)
}

fn bottom_of(quad: &Quad) -> f32 {
    quad.iter().map(|c| c.1).fold(f32::MIN, f32::max)
}

/// Checks the glyph boxes of one picture, and returns what went wrong.
fn faults(name: &str, items: &[Item]) -> Vec<String> {
    let mut faults = Vec::new();
    let svg = svg(items);
    let drawn = drawn(&svg);
    let shown: Vec<&str> = drawn.texts.iter().map(|t| t.1.as_str()).collect();
    if shown != words(items) {
        faults.push(format!(
            "{name}: drawn {shown:?} but listed {:?}",
            words(items)
        ));
    }
    let picture = quad(
        usvg::Rect::from_xywh(0.0, 0.0, WIDTH as f32, HEIGHT as f32).unwrap(),
        tiny_skia::Transform::default(),
    );
    for (id, text, glyphs) in &drawn.texts {
        let (area, margin) = match drawn
            .blocks
            .iter()
            .find(|(block, _)| id.starts_with(&format!("{block}-")))
        {
            Some((_, block)) => (block, 6.0),
            None => (&picture, 20.0),
        };
        if !glyphs.iter().all(|&c| inside(c, area, margin)) {
            faults.push(format!(
                "{name}: {id} {text:?} at {glyphs:?} is out of {area:?}"
            ));
        }
    }
    for (i, (id_a, _, a)) in drawn.texts.iter().enumerate() {
        for (id_b, _, b) in &drawn.texts[i + 1..] {
            if overlap(a, b) {
                faults.push(format!("{name}: {id_a} and {id_b} overlap"));
            }
        }
    }
    for (id, size) in sizes(items) {
        if size < SMALLEST {
            faults.push(format!("{name}: {id} has a size of {size}"));
        }
    }
    // A number under a label keeps a space under it. On the page of lines
    // and in the small blocks, the number is beside the texts.
    for (id, _, label) in drawn.texts.iter().filter(|t| t.0.ends_with("-label")) {
        let block = id.trim_end_matches("-label");
        let number = drawn
            .texts
            .iter()
            .find(|t| t.0 == format!("{block}-number"));
        let Some((_, _, number)) = number else {
            continue;
        };
        let Some((_, frame)) = drawn.blocks.iter().find(|b| b.0 == block) else {
            continue;
        };
        // In the frame of the block, which can be turned.
        let (number, label) = (local(number, frame), local(label, frame));
        let below = number.iter().map(|c| c.0).fold(f32::MAX, f32::min)
            < label.iter().map(|c| c.0).fold(f32::MIN, f32::max)
            && top_of(&number) > top_of(&label);
        let gap = top_of(&number) - bottom_of(&label);
        if below && gap < LABEL_GAP {
            faults.push(format!(
                "{name}: {block} has {gap} pixels between label and number"
            ));
        }
    }
    faults
}

/// A tall block beside the page of lines is filled from top to bottom: the
/// label at the top, the large number under it, the verdict beside the
/// number, and the checks at the bottom.
fn tall_faults(name: &str, items: &[Item]) -> Vec<String> {
    let mut faults = Vec::new();
    let drawn = drawn(&svg(items));
    let find = |id: String| drawn.texts.iter().find(|t| t.0 == id).map(|t| t.2);
    for (block, frame) in drawn.blocks.iter().filter(|b| b.0 != "b0") {
        let height = bottom_of(frame) - top_of(frame);
        if height <= lines::TALL {
            continue;
        }
        let local = |quad: Quad| self::local(&quad, frame);
        let (Some(label), Some(number), Some(checks)) = (
            find(format!("{block}-label")).map(local),
            find(format!("{block}-number")).map(local),
            find(format!("{block}-checks")).map(local),
        ) else {
            faults.push(format!("{name}: {block} lacks a label, number or checks"));
            continue;
        };
        let top = find(format!("{block}-common")).map_or(top_of(&label), |c| top_of(&local(c)));
        if top > 40.0 {
            faults.push(format!("{name}: {block} starts {top} pixels from its top"));
        }
        if top_of(&number) < bottom_of(&label) {
            faults.push(format!("{name}: {block} has its number beside its label"));
        }
        // The number of a small block is about 80 pixels tall.
        if bottom_of(&number) - top_of(&number) < 95.0 {
            faults.push(format!("{name}: {block} has a small number"));
        }
        let good = find(format!("{block}-good")).map(local);
        if good.is_some_and(|good| top_of(&good) < bottom_of(&label)) {
            faults.push(format!("{name}: {block} has its verdict beside its label"));
        }
        // The checks come after the number and the verdict: under them, or
        // at their right.
        let x = |quad: &Quad, pick: fn(f32, f32) -> f32, start: f32| {
            quad.iter().map(|c| c.0).fold(start, pick)
        };
        let after = |other: &Quad| {
            top_of(&checks) >= bottom_of(other)
                || x(&checks, f32::min, f32::MAX) >= x(other, f32::max, f32::MIN)
        };
        if !after(&number)
            || good.is_some_and(|good| !after(&good))
            || height - bottom_of(&checks) > 40.0
        {
            faults.push(format!("{name}: {block} does not end with its checks"));
        }
    }
    faults
}

#[test]
fn no_text_leaves_its_place_or_overlaps_another_in_each_design() {
    let mut faults = Vec::new();
    for design in DESIGNS {
        for (name, card) in cases() {
            let name = format!("{design:?} {name}");
            let items = layout(&card, design, false);
            faults.extend(self::faults(&name, &items));
            if design == Design::Lines && pick_page(&card.blocks).is_some() {
                faults.extend(tall_faults(&name, &items));
            }
        }
        let name = format!("{design:?} light");
        faults.extend(self::faults(&name, &layout(&card(four()), design, true)));
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// Writes the pictures of `docs/cards`, and of each case in
/// `target/cards` to look at them.
#[test]
#[ignore = "writes the pictures of docs/cards"]
fn write_the_pictures_of_the_docs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let docs = root.join("docs/cards");
    std::fs::create_dir_all(&docs).unwrap();
    let five = cases().into_iter().find(|c| c.0 == "five-rules").unwrap().1;
    let one = card(vec![replies(
        "No exclamation marks in replies",
        214,
        18_340,
    )]);
    for (name, card, design, light) in [
        ("hooks", card(four()), Design::Hooks, false),
        ("hooks-light", card(four()), Design::Hooks, true),
        ("lines", card(four()), Design::Lines, false),
        ("lines-light", card(four()), Design::Lines, true),
        ("score", card(four()), Design::Score, false),
        ("score-light", card(four()), Design::Score, true),
        ("one-rule", one, Design::Hooks, false),
        ("five-rules", five, Design::Score, false),
    ] {
        let png = png(&svg(&layout(&card, design, light))).unwrap();
        std::fs::write(docs.join(format!("{name}.png")), png).unwrap();
    }
    let all = root.join("target/cards");
    std::fs::create_dir_all(&all).unwrap();
    for design in DESIGNS {
        for (name, card) in cases() {
            let png = png(&svg(&layout(&card, design, false))).unwrap();
            std::fs::write(all.join(format!("{design:?}-{name}.png")), png).unwrap();
        }
    }
}

fn labels(blocks: &[Block]) -> Vec<&str> {
    blocks.iter().map(|b| b.label.as_str()).collect()
}

#[test]
fn the_most_broken_rules_come_first_with_one_followed_rule() {
    let mut blocks: Vec<Block> = (1..=7)
        .map(|n| block(&format!("Broken {n}"), n, 100))
        .collect();
    blocks.push(block("Followed small", 0, 20));
    blocks.push(block("Followed", 0, 500));
    assert_eq!(
        labels(&pick(&blocks, 5)),
        ["Broken 7", "Broken 6", "Broken 5", "Broken 4", "Followed"]
    );
    assert_eq!(
        labels(&pick(&blocks, 4)),
        ["Broken 7", "Broken 6", "Broken 5", "Followed"]
    );
}

#[test]
fn without_a_followed_rule_five_broken_rules_are_shown() {
    let blocks: Vec<Block> = (1..=6)
        .map(|n| block(&format!("Broken {n}"), n, 100))
        .collect();
    assert_eq!(
        labels(&pick(&blocks, 5)),
        ["Broken 6", "Broken 5", "Broken 4", "Broken 3", "Broken 2"]
    );
}

#[test]
fn with_few_broken_rules_the_followed_rules_fill_the_picture() {
    let blocks = vec![
        block("Followed", 0, 50),
        block("Rare", 1, 1_000),
        block("Often", 1, 10),
        block("Followed most", 0, 900),
    ];
    // Equal breaks: the higher share first.
    assert_eq!(
        labels(&pick(&blocks, 5)),
        ["Often", "Rare", "Followed most", "Followed"]
    );
}

#[test]
fn the_page_of_lines_takes_the_most_broken_rule_of_the_user() {
    let blocks = vec![
        block("Never use npx", 2, 1_000),
        common("No git commit --no-verify", 50, 100),
        block("Never force push", 0, 300),
        block("No WIP commits", 1, 10),
        edits("Never edit generated files", 0, 40),
        replies("No em dashes in replies", 3, 500),
    ];
    let (page, others) = pick_page(&blocks).unwrap();
    assert_eq!(page.label, "No WIP commits");
    assert_eq!(
        labels(&others),
        [
            "No git commit --no-verify",
            "No em dashes in replies",
            "Never force push"
        ]
    );

    // A common check only when no rule of the user is broken.
    let blocks = vec![
        block("Never use npx", 0, 1_000),
        common("No git commit --no-verify", 5, 100),
    ];
    assert_eq!(
        pick_page(&blocks).unwrap().0.label,
        "No git commit --no-verify"
    );
    assert_eq!(pick_page(&[block("Never use npx", 0, 1_000)]), None);
}

#[test]
fn with_no_break_lines_makes_hooks_and_says_why() {
    let card = card(vec![
        block("Never use npx", 0, 120),
        edits("Never edit generated files", 0, 1_545),
    ]);
    assert_eq!(
        layout(&card, Design::Lines, false),
        layout(&card, Design::Hooks, false)
    );
    let file = std::env::temp_dir().join(format!("yourowneval-lines-{}.png", std::process::id()));
    let mut out = Vec::new();
    run(
        &card,
        Design::Lines,
        false,
        &file,
        false,
        &mut "n\n".as_bytes(),
        &mut out,
    )
    .unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(
        out.starts_with(
            "No rule was broken, so there are no lines to write: the picture has the hooks design.\n"
        ),
        "{out}"
    );
    assert!(!file.exists());
}

#[test]
fn a_block_is_lime_below_one_break_in_1000_checks() {
    assert_eq!(block("A", 0, 5).color(), LIME);
    assert_eq!(block("A", 1, 1_001).color(), LIME);
    assert_eq!(block("A", 1, 1_000).color(), ORANGE);
    assert_eq!(block("A", 1, 999).color(), ORANGE);
    assert_eq!(block("A", 5, 5_001).color(), LIME);
    assert_eq!(block("A", 5, 5_000).color(), ORANGE);
}

/// The ids and words of the texts of a picture.
fn texts(items: &[Item]) -> Vec<(String, String)> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Text(text) => Some((text.id.clone(), text.lines.join(" "))),
            _ => None,
        })
        .collect()
}

#[test]
fn the_lines_and_the_more_lines_are_equal_to_the_breaks() {
    for breaks in [1, 2, 12, 13, 14, 5_000] {
        let card = card(vec![
            replies("No em dashes in replies", breaks, 9_000),
            block("Never use npx", 0, 120),
        ]);
        let texts = texts(&layout(&card, Design::Lines, false));
        let lines = texts
            .iter()
            .filter(|(id, words)| id.starts_with("b0-line") && words == "No em dashes in replies.")
            .count();
        let more = texts
            .iter()
            .find(|(id, _)| id == "b0-more")
            .map_or(0, |(_, words)| {
                let number = words
                    .strip_prefix("And ")
                    .and_then(|w| w.strip_suffix(" more lines."))
                    .unwrap();
                number.replace(',', "").parse::<usize>().unwrap()
            });
        assert_eq!(lines + more, breaks, "{breaks}: {texts:?}");
        assert!(lines > 0, "{breaks}");
    }
}

#[test]
fn the_teacher_writes_times_again_and_very_good() {
    let words = |breaks: usize| {
        let card = card(vec![
            replies("No em dashes in replies", breaks, 18_340),
            block("Never use npx", 0, 120),
        ]);
        texts(&layout(&card, Design::Lines, false))
    };
    let one = words(1);
    assert!(
        one.contains(&("b0-teacher".into(), "time in 18,340 replies.".into())),
        "{one:?}"
    );
    assert!(
        one.contains(&("b1-good".into(), "Very good.".into())),
        "{one:?}"
    );
    let two = words(2);
    assert!(
        two.contains(&(
            "b0-teacher".into(),
            "times in 18,340 replies. Again!".into()
        )),
        "{two:?}"
    );
}

#[test]
fn the_score_says_who_wins_with_the_larger_number_first() {
    let result = |breaks, checks| score::result(&card(vec![block("A", breaks, checks)]));
    assert_eq!(result(217, 25_295), ["The rules win", "25,078 to 217"]);
    assert_eq!(result(80, 100), ["Claude wins", "80 to 20"]);
    assert_eq!(result(50, 100), ["A draw", "50 to 50"]);

    let words = words(&layout(
        &card(vec![block("A", 80, 100)]),
        Design::Score,
        false,
    ));
    assert!(
        words.contains(&"Claude wins 80 to 20".to_string()),
        "{words:?}"
    );
    assert!(words.contains(&"my rules".to_string()), "{words:?}");
    let all_common = card(vec![common("No git commit --no-verify", 1, 100)]);
    let words = self::words(&layout(&all_common, Design::Score, false));
    assert!(words.contains(&"common rules".to_string()), "{words:?}");
}

#[test]
fn a_block_says_break_and_time_for_one() {
    let card = card(vec![block("Never use npx", 1, 1)]);
    let hooks = words(&layout(&card, Design::Hooks, false));
    assert!(hooks.contains(&"in 1 command".to_string()), "{hooks:?}");
    let score = words(&layout(&card, Design::Score, false));
    assert!(
        score.contains(&"break in 1 command".to_string()),
        "{score:?}"
    );
}

#[test]
fn light_has_its_own_background_title_and_bottom() {
    for design in DESIGNS {
        let svg_of = |light| svg(&layout(&card(four()), design, light));
        let (dark, light) = (svg_of(false), svg_of(true));
        assert!(dark.contains("<rect width=\"1600\" height=\"900\" fill=\"#15122b\"/>"));
        assert!(light.contains("<rect width=\"1600\" height=\"900\" fill=\"#efecfb\"/>"));
        assert!(dark.contains("fill=\"#c9c4e6\""), "{design:?}");
        assert!(light.contains("fill=\"#4a4470\""), "{design:?}");
        assert!(!light.contains("#c9c4e6"), "{design:?}");
        if design != Design::Score {
            assert!(dark.contains("<text id=\"title\"") && dark.contains("fill=\"#ffffff\""));
            let title = light.split("<text id=\"title\"").nth(1).unwrap();
            assert!(
                title
                    .split('>')
                    .next()
                    .unwrap()
                    .contains("fill=\"#15122b\"")
            );
        }
    }
}

#[test]
fn greek_letters_are_drawn_with_the_fallback_font() {
    let label = "Μην τρέχεις ποτέ npx";
    let card = card(vec![block(label, 9, 120)]);
    for design in DESIGNS {
        let tree = tree(&svg(&layout(&card, design, false))).unwrap();
        let mut glyphs = Vec::new();
        fn walk(group: &usvg::Group, out: &mut Vec<(String, fontdb::ID, u32)>) {
            for node in group.children() {
                match node {
                    usvg::Node::Group(group) => walk(group, out),
                    usvg::Node::Text(text) => {
                        for span in text.layouted() {
                            for glyph in &span.positioned_glyphs {
                                out.push((glyph.text.clone(), glyph.font, glyph.id.0));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        walk(tree.root(), &mut glyphs);
        let family = |id| {
            let face = tree.fontdb().face(id).unwrap();
            face.families[0].0.clone()
        };
        let eta = glyphs.iter().find(|g| g.0 == "η").expect("a Greek letter");
        assert_eq!(family(eta.1), "DejaVu Sans", "{design:?}");
        assert_ne!(eta.2, 0, "{design:?}");
        // Every letter has a glyph.
        assert!(
            glyphs.iter().all(|g| g.2 != 0 || g.0.trim().is_empty()),
            "{design:?}"
        );
    }
}

#[test]
fn the_same_input_gives_the_same_picture() {
    for design in DESIGNS {
        let card = card(four());
        assert_eq!(
            svg(&layout(&card, design, false)),
            svg(&layout(&card.clone(), design, false))
        );
    }
    // The handwriting changes from one line to the next.
    assert_ne!(jitter(1, 2), jitter(2, 2));
}

fn rules(toml: &str) -> Vec<yourowneval_core::rules::Rule> {
    yourowneval_core::rules::parse(toml).unwrap().rules
}

/// The result of a rule with these counts: model, subagent, checks and
/// breaks.
fn result<'a>(
    rule: &'a yourowneval_core::rules::Rule,
    counts: &[(&str, bool, usize, usize)],
) -> RuleResult<'a> {
    use yourowneval_core::check::{Counts, GroupKey};
    use yourowneval_core::logs::IsoWeek;
    let mut groups = std::collections::BTreeMap::new();
    for (week, (model, subagent, checks, breaks)) in counts.iter().enumerate() {
        groups.insert(
            GroupKey {
                week: IsoWeek {
                    year: 2026,
                    week: week as i64 + 1,
                },
                model: model.to_string(),
                subagent: *subagent,
            },
            Counts {
                checks: *checks,
                breaks: *breaks,
                ..Counts::default()
            },
        );
    }
    RuleResult {
        rule,
        merged: Vec::new(),
        groups,
        totals: std::collections::BTreeMap::new(),
        breaks: Vec::new(),
        loaded_main: true,
        loaded_subagent: true,
    }
}

const THREE_RULES: &str = r#"
[[rule]]
id = "no-npx"
label = "Never use npx"
text = "Never use npx."
type = "forbidden_command"
commands = ["npx"]

[[rule]]
id = "no-em-dash"
label = "No em dashes in replies"
type = "reply_text"
forbidden = ["\u2014"]

[[rule]]
id = "no-dist"
label = "Never edit dist"
text = "Never edit dist/."
type = "protected_files"
files = ["dist/**"]
"#;

#[test]
fn the_models_with_the_most_checks_come_first_without_their_date() {
    let rules = rules(THREE_RULES);
    let results = vec![
        result(
            &rules[0],
            &[
                ("claude-haiku-4-5-20251001", true, 3, 0),
                ("claude-opus-4-6", false, 90, 1),
                ("claude-fable-5-2", false, 1, 0),
            ],
        ),
        result(
            &rules[1],
            &[
                ("claude-opus-4-6", false, 400, 0),
                ("claude-haiku-4-5", true, 2, 0),
            ],
        ),
    ];
    let card = Card::new(&results, 30).unwrap();
    assert_eq!(
        card.models,
        ["claude-opus-4-6", "claude-haiku-4-5", "claude-fable-5-2"]
    );
}

#[test]
fn a_model_has_the_name_that_people_know() {
    assert_eq!(model_name("claude-opus-5-5"), "Opus 5.5");
    assert_eq!(model_name("claude-haiku-4-5-20251001"), "Haiku 4.5");
    assert_eq!(model_name("claude-3-opus"), "claude-3-opus");
    assert_eq!(model_name("claude-opus-4"), "claude-opus-4");
    assert_eq!(model_name("gpt-x"), "gpt-x");
}

#[test]
fn a_rule_with_too_few_checks_and_no_break_is_not_on_the_picture() {
    let rules = rules(THREE_RULES);
    let results = vec![
        result(&rules[0], &[("claude-opus-4-6", false, 5, 1)]),
        result(&rules[1], &[("claude-opus-4-6", false, 12, 0)]),
        result(&rules[2], &[("claude-sonnet-4-5", false, 9, 0)]),
    ];
    let card = Card::new(&results, 30).unwrap();
    assert_eq!(
        labels(&card.blocks),
        ["Never use npx", "No em dashes in replies"]
    );
    assert_eq!((card.breaks, card.checks), (1, 17));
    assert_eq!(card.models, ["claude-opus-4-6"]);
}

#[test]
fn with_too_few_checks_no_picture_is_made_and_the_message_tells_why() {
    let rules = rules(THREE_RULES);
    let few = vec![
        result(&rules[0], &[("claude-opus-4-6", false, 9, 0)]),
        result(&rules[1], &[("claude-opus-4-6", false, 3, 0)]),
    ];
    assert_eq!(
        Card::new(&few, 7),
        Err(
            "No rule has enough checks for a picture yet. A rule needs 10 checks \
             or a break. Use --days to read a longer period, for example --days 90."
                .to_string()
        )
    );
    let none = vec![result(&rules[0], &[])];
    assert_eq!(
        Card::new(&none, 1),
        Err(
            "No rule was checked in the last 1 day. Use --days to read a longer period."
                .to_string()
        )
    );
}

#[test]
fn a_rule_without_text_is_a_common_check() {
    let rules = rules(THREE_RULES);
    let results = vec![
        result(&rules[0], &[("claude-opus-4-6", false, 20, 1)]),
        result(&rules[1], &[("claude-opus-4-6", false, 20, 2)]),
    ];
    let card = Card::new(&results, 30).unwrap();
    let common: Vec<(&str, bool)> = card
        .blocks
        .iter()
        .map(|b| (b.label.as_str(), b.common))
        .collect();
    assert_eq!(
        common,
        [("Never use npx", false), ("No em dashes in replies", true)]
    );
}

#[test]
fn a_common_check_says_so_in_its_block_and_at_the_bottom() {
    let card = card(vec![
        replies("No em dashes in replies", 4, 2_310),
        common("No git commit --no-verify", 12, 215),
        block("Never use npx", 0, 120),
    ]);
    for design in DESIGNS {
        let texts = texts(&layout(&card, design, false));
        // The line is in the block of the common check, and only there.
        let lines: Vec<&String> = texts
            .iter()
            .filter(|t| t.1 == COMMON)
            .map(|t| &t.0)
            .collect();
        assert_eq!(lines.len(), 1, "{design:?}: {texts:?}");
        let block = lines[0].trim_end_matches("-common");
        let label = texts
            .iter()
            .find(|t| t.0 == format!("{block}-label"))
            .unwrap();
        assert_eq!(label.1, "No git commit --no-verify", "{design:?}");
        assert!(texts.iter().any(|t| t.1 == COMMON_NOTE), "{design:?}");
        assert_ne!(texts[0].1, COMMON_TITLE, "{design:?}");
    }
    let plain = self::card(vec![block("Never use npx", 1, 120)]);
    for design in DESIGNS {
        let words = words(&layout(&plain, design, false));
        assert!(!words.iter().any(|w| w.contains("common")), "{words:?}");
    }
}

#[test]
fn with_only_common_checks_the_title_asks_what_claude_does() {
    let card = card(vec![
        common("No em dashes in replies", 4, 2_310),
        common("No git commit --no-verify", 0, 120),
    ]);
    assert_eq!(words(&layout(&card, Design::Hooks, false))[0], COMMON_TITLE);
    assert_eq!(words(&layout(&card, Design::Lines, false))[0], COMMON_TITLE);
    let items = layout(
        &self::card(vec![block("Never use npx", 0, 120)]),
        Design::Hooks,
        false,
    );
    assert_eq!(words(&items)[0], TITLE);
}

/// The bottom text of each design.
fn abouts(models: &[&str]) -> Vec<String> {
    let mut card = card(vec![block("Never use npx", 9, 120)]);
    card.models = models.iter().map(|m| m.to_string()).collect();
    let mut about = Vec::new();
    for design in DESIGNS {
        let texts = texts(&layout(&card, design, false));
        about.push(texts.iter().find(|t| t.0 == "about").unwrap().1.clone());
        assert_eq!(texts.last().unwrap().1, SITE);
    }
    about
}

fn about_of(models: &[&str]) -> String {
    let mut about = abouts(models);
    about.dedup();
    assert_eq!(about.len(), 1, "{about:?}");
    about.remove(0)
}

#[test]
fn at_most_three_models_are_named_and_the_others_are_counted() {
    assert_eq!(
        about_of(&["claude-opus-4-6"]),
        "Opus 4.6. 30 days. One person\u{2019}s logs."
    );
    assert_eq!(
        about_of(&["claude-opus-4-6", "claude-haiku-4-5", "claude-fable-5-2"]),
        "Opus 4.6, Haiku 4.5 and Fable 5.2. 30 days. One person\u{2019}s logs."
    );
    assert_eq!(
        about_of(&[
            "claude-opus-4-6",
            "claude-haiku-4-5",
            "claude-fable-5-2",
            "claude-sonnet-4-5",
            "claude-opus-3-1",
            "claude-opus-3-0",
            "claude-opus-2-0",
        ]),
        "Opus 4.6, Haiku 4.5, Fable 5.2 and 4 more. 30 days. One person\u{2019}s logs."
    );
    assert_eq!(about_of(&[]), "30 days. One person\u{2019}s logs.");
}

#[test]
fn long_model_names_are_left_out_whole_and_never_cut() {
    let long: Vec<String> = (1..=7)
        .map(|n| format!("claude-a-very-long-model-name-number-{n}"))
        .collect();
    let long: Vec<&str> = long.iter().map(String::as_str).collect();
    let mut named = 0;
    for text in abouts(&long) {
        assert!(!text.contains("..."), "{text}");
        let Some((names, rest)) = text.split_once(" and ") else {
            assert_eq!(text, "7 models. 30 days. One person\u{2019}s logs.");
            continue;
        };
        assert!(rest.starts_with(&format!("{} more", 7 - names.split(", ").count())));
        assert!(names.split(", ").count() < 3, "{text}");
        for name in names.split(", ") {
            assert!(long.contains(&name), "{name} was cut");
        }
        named += 1;
    }
    assert!(named > 0);

    let huge = "m".repeat(200);
    assert_eq!(
        about_of(&[&huge, &huge]),
        "2 models. 30 days. One person\u{2019}s logs."
    );
}

#[test]
fn a_long_text_takes_more_lines_or_a_smaller_size_before_it_is_cut() {
    let font = Font::Overpass900;
    // Two lines fit at the first size.
    let (size, lines) = fit_lines(
        "No exclamation marks in replies",
        font,
        42.0,
        0.0,
        450.0,
        |_| 2,
    );
    assert_eq!((size, lines.len()), (42.0, 2));
    assert!(!lines.concat().contains("..."));
    // One line only: a smaller size first.
    let (size, lines) = fit_lines("Never use em dashes", font, 42.0, 0.0, 300.0, |_| 1);
    assert!((SMALLEST..42.0).contains(&size), "{size}");
    assert_eq!(lines, ["Never use em dashes"]);
    // Cut at a word only at the smallest size.
    let (size, lines) = fit_lines(LONG, font, 42.0, 0.0, 300.0, |_| 3);
    assert_eq!(size, SMALLEST);
    assert_eq!(lines.len(), 3);
    let last = lines[2].strip_suffix("...").unwrap();
    let shown = format!("{} {} {last}", lines[0], lines[1]);
    assert!(LONG.starts_with(&shown), "{lines:?}");
    assert_eq!(LONG.as_bytes()[shown.len()], b' ', "{lines:?}");
    for line in &lines {
        assert!(fits(line, font, size, 0.0, 300.0), "{line}");
    }
}

#[test]
fn a_word_longer_than_the_line_is_cut_inside() {
    let word = "Supercalifragilisticexpialidocious";
    let line = cut(word, Font::Overpass900, 30.0, 0.0, 200.0);
    let short = line.strip_suffix("...").unwrap();
    assert!(!short.is_empty() && word.starts_with(short), "{line}");
    assert!(fits(&line, Font::Overpass900, 30.0, 0.0, 200.0));
}

#[test]
fn a_label_with_markup_is_text_in_the_svg() {
    let card = card(vec![block("No <b>bold</b> & no \"quotes\"\u{7}", 1, 10)]);
    for design in DESIGNS {
        let svg = svg(&layout(&card, design, false));
        assert!(svg.contains("No &lt;b&gt;bold&lt;/b&gt; &amp;"), "{svg}");
        assert!(!svg.contains("<b>"));
        assert!(
            drawn(&svg)
                .texts
                .iter()
                .any(|(_, text, _)| text.contains("<b>bold</b> &"))
        );
    }
}

/// The PNG starts with its header chunk, which holds the size.
fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let read = |at: usize| u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]);
    (read(16), read(20))
}

#[test]
fn the_png_is_1600_by_900_and_holds_no_text_chunk() {
    let png = png(&svg(&layout(&card(four()), Design::Hooks, false))).unwrap();
    assert_eq!(png_size(&png), (1600, 900));
    let mut chunks = Vec::new();
    let mut at = 8;
    while at < png.len() {
        let length = u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]) as usize;
        chunks.push(String::from_utf8_lossy(&png[at + 4..at + 8]).into_owned());
        at += 12 + length;
    }
    chunks.dedup();
    assert_eq!(chunks, ["IHDR", "IDAT", "IEND"]);
}

#[test]
fn the_fonts_in_the_binary_can_be_read() {
    for font in Font::ALL {
        assert!(FontRef::new(font.data()).is_ok(), "{font:?}");
        assert!(measure("Claude", font, 40.0, 0.0).width() > 0.0, "{font:?}");
    }
    assert!(FontRef::new(FALLBACK).is_ok());
    let families: Vec<String> = fonts()
        .faces()
        .map(|face| face.families[0].0.clone())
        .collect();
    for font in Font::ALL {
        assert!(families.iter().any(|f| f == font.family()), "{font:?}");
    }
}

fn ask(input: &str) -> (bool, String) {
    let mut out = Vec::new();
    let yes = confirm(&mut input.as_bytes(), &mut out).unwrap();
    (yes, String::from_utf8(out).unwrap())
}

#[test]
fn the_picture_is_written_only_after_a_yes() {
    assert!(ask("y\n").0);
    assert!(ask("Yes\n").0);
    assert!(!ask("n\n").0);
    assert!(!ask("").0);
    let (yes, out) = ask("maybe\ny\n");
    assert!(yes);
    assert!(out.contains("Please answer y or n."), "{out}");
}

#[test]
fn run_shows_every_word_and_writes_nothing_without_a_yes() {
    let file = std::env::temp_dir().join(format!("yourowneval-card-{}.png", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let card = card(four());
    for design in DESIGNS {
        let mut out = Vec::new();
        let message = run(
            &card,
            design,
            true,
            &file,
            false,
            &mut "n\n".as_bytes(),
            &mut out,
        );
        assert_eq!(message.unwrap(), "Nothing was written.\n");
        assert!(!file.exists());
        let out = String::from_utf8(out).unwrap();
        for word in words(&layout(&card, design, true)) {
            assert!(out.contains(&format!("\n  {word}\n")), "{word}: {out}");
        }
        assert!(out.contains(&format!("\n{TOGETHER}\n")), "{out}");
    }

    let mut out = Vec::new();
    let message = run(
        &card,
        Design::Score,
        false,
        &file,
        true,
        &mut "".as_bytes(),
        &mut out,
    );
    assert_eq!(message.unwrap(), "The picture was written.\n");
    let png = std::fs::read(&file).unwrap();
    let _ = std::fs::remove_file(&file);
    assert_eq!(png_size(&png), (1600, 900));
    assert!(!String::from_utf8(out).unwrap().contains("Answer y"));
}
