//! "Claude vs my rules" in very large letters, the score, and one block for
//! each rule.

use super::*;

const MAX_BLOCKS: usize = 5;
const SIDE: f32 = 60.0;
const TOP: f32 = 414.0;
const HEIGHT_OF_BLOCK: f32 = 394.0;
/// The blocks are shorter when the note on common checks needs a line.
const HEIGHT_WITH_NOTE: f32 = 344.0;
const GAP: f32 = 16.0;
const PAD: f32 = 26.0;
const PAD_TOP: f32 = 22.0;
const PAD_BOTTOM: f32 = 20.0;

struct Colors {
    background: &'static str,
    claude: &'static str,
    badge: &'static str,
    rules: &'static str,
    score: &'static str,
    bottom: &'static str,
    site: &'static str,
}

const DARK: Colors = Colors {
    background: "#15122b",
    claude: "#ff8a65",
    badge: "#ffffff",
    rules: "#b9f56b",
    score: "#ffffff",
    bottom: "#c9c4e6",
    site: "#ffffff",
};

const LIGHT: Colors = Colors {
    background: "#efecfb",
    claude: "#e2431a",
    badge: "#b9f56b",
    rules: "#15122b",
    score: "#15122b",
    bottom: "#4a4470",
    site: "#15122b",
};

/// Who wins, then the larger number first.
pub fn result(card: &Card) -> [String; 2] {
    let followed = card.checks.saturating_sub(card.breaks);
    let (winner, high, low) = match followed.cmp(&card.breaks) {
        std::cmp::Ordering::Greater => ("The rules win", followed, card.breaks),
        std::cmp::Ordering::Less => ("Claude wins", card.breaks, followed),
        std::cmp::Ordering::Equal => ("A draw", followed, card.breaks),
    };
    [
        winner.to_string(),
        format!("{} to {}", number(high), number(low)),
    ]
}

pub fn layout(card: &Card, light: bool) -> Vec<Item> {
    let colors = if light { &LIGHT } else { &DARK };
    let blocks = pick(&card.blocks, MAX_BLOCKS);
    let any_common = blocks.iter().any(|b| b.common);
    let all_common = blocks.iter().all(|b| b.common);
    let right = WIDTH as f32 - SIDE;
    let mut items = vec![Item::Shape(format!(
        "<rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"{}\"/>\
         <circle cx=\"136\" cy=\"300\" r=\"74\" fill=\"{}\"/>",
        colors.background, colors.badge
    ))];

    let big = 212.0;
    let claude = measure("Claude", Font::AlfaSlab, big, -0.02 * big);
    let claude_y = 22.0 + claude.top;
    items.push(Item::Text(
        Text::new("claude", 52.0, claude_y, Font::AlfaSlab, big)
            .line("Claude")
            .fill(colors.claude)
            .spacing(-0.02 * big),
    ));
    let claude_end = 52.0 + claude.right;

    items.push(Item::Open("rotate(-8 136 300)".into()));
    let extent = measure("vs", Font::AlfaSlab, 74.0, 0.0);
    items.push(Item::Text(
        Text::new(
            "vs",
            136.0,
            300.0 + (extent.top - extent.bottom) / 2.0,
            Font::AlfaSlab,
            74.0,
        )
        .line("vs")
        .anchor(Anchor::Middle),
    ));
    items.push(Item::Close);

    let rules = if all_common {
        "common rules"
    } else {
        "my rules"
    };
    let size = shrink(
        rules,
        Font::AlfaSlab,
        big,
        SMALLEST,
        -0.02 * big,
        right - 236.0,
    );
    items.push(Item::Text(
        Text::new(
            "rules",
            right,
            claude_y + claude.bottom + 4.0 + measure(rules, Font::AlfaSlab, size, -0.02 * size).top,
            Font::AlfaSlab,
            size,
        )
        .line(rules)
        .fill(colors.rules)
        .anchor(Anchor::End)
        .spacing(-0.02 * size),
    ));

    let result = result(card);
    let room = right - claude_end - 40.0;
    let size = result
        .iter()
        .map(|line| shrink(line, Font::LeagueGothic, 74.0, SMALLEST, 0.0, room))
        .fold(74.0, f32::min);
    items.push(Item::Text(
        Text::new(
            "score",
            right,
            32.0 + Font::LeagueGothic.baseline(size, 0.96),
            Font::LeagueGothic,
            size,
        )
        .lines(result.to_vec(), 0.96 * size)
        .fill(colors.score)
        .anchor(Anchor::End),
    ));

    let h = if any_common {
        HEIGHT_WITH_NOTE
    } else {
        HEIGHT_OF_BLOCK
    };
    let widths = widths(&blocks, right - SIDE, GAP, 540.0 / 296.67);
    let mut x = SIDE;
    for (i, (block, w)) in blocks.iter().zip(&widths).enumerate() {
        items.push(Item::Open(format!("translate({x} {TOP})")));
        items.extend(square(i, block, *w, h));
        items.push(Item::Close);
        x += w + GAP;
    }

    if any_common {
        items.push(Item::Text(
            Text::new(
                "note",
                SIDE,
                TOP + h + 10.0 + Font::LeagueGothic.baseline(34.0, 1.0),
                Font::LeagueGothic,
                34.0,
            )
            .line(COMMON_NOTE)
            .fill(colors.bottom),
        ));
    }
    let y = 826.0 + Font::LeagueGothic.baseline(46.0, 1.0);
    let site = measure(SITE, Font::LeagueGothic, 46.0, 0.0).width();
    let about = about(card, |text| {
        fits(
            text,
            Font::LeagueGothic,
            46.0,
            0.0,
            right - SIDE - site - 40.0,
        )
    });
    items.push(Item::Text(
        Text::new("about", SIDE, y, Font::LeagueGothic, 46.0)
            .line(about)
            .fill(colors.bottom),
    ));
    items.push(Item::Text(
        Text::new("site", right, y, Font::LeagueGothic, 46.0)
            .line(SITE)
            .fill(colors.site)
            .anchor(Anchor::End),
    ));
    items
}

/// A block wider than this has its number at the right, so that it is not
/// mostly empty.
const WIDE: f32 = 800.0;

/// One block at the origin, with its label at the top, its checks at the
/// bottom, and its number above the checks or, on a very wide block, at the
/// right.
fn square(i: usize, block: &Block, w: f32, h: f32) -> Vec<Item> {
    let id = format!("b{i}");
    let side = w > WIDE;
    let (label_size, number_size): (f32, f32) = if side {
        (64.0, 300.0)
    } else if w > 450.0 {
        (54.0, 196.0)
    } else {
        (48.0, 176.0)
    };
    let mut items = vec![Item::Block {
        id: id.clone(),
        x: 0.0,
        y: 0.0,
        w,
        h,
        radius: 0.0,
        fill: block.color(),
    }];

    let text = count(block);
    let spacing = |s: f32| -0.02 * s;
    let mut number = number_size;
    let mut room = w - 2.0 * PAD;
    let mut beside = None;
    if side {
        number = shrink(
            &text,
            Font::AlfaSlab,
            number,
            SMALLEST,
            spacing(number),
            room * 0.5,
        );
        let extent = measure(&text, Font::AlfaSlab, number, spacing(number));
        beside = Some(Item::Text(
            Text::new(
                format!("{id}-number"),
                w - PAD,
                (h + extent.top - extent.bottom) / 2.0,
                Font::AlfaSlab,
                number,
            )
            .line(text.clone())
            .anchor(Anchor::End)
            .spacing(spacing(number)),
        ));
        room -= extent.width() + 60.0;
    }

    let mut top = PAD_TOP;
    if block.common {
        let size = 30.0;
        items.push(Item::Text(
            Text::new(
                format!("{id}-common"),
                PAD,
                top + Font::LeagueGothic.baseline(size, 1.0),
                Font::LeagueGothic,
                size,
            )
            .line(COMMON),
        ));
        top += size + 6.0;
    }

    let detail = format!(
        "{} {}",
        if block.breaks == 1 { "break" } else { "breaks" },
        block.checks_text()
    );
    let (detail_size, detail_lines) =
        fit_lines(&detail, Font::LeagueGothic, 42.0, 0.0, room, |_| 2);
    let detail_top = h - PAD_BOTTOM - detail_lines.len() as f32 * detail_size;

    // The label keeps room for the number under it, or beside it the label
    // can go down to the checks.
    let label_room = if side {
        detail_top - 30.0 - top
    } else {
        h - 250.0 - (top - PAD_TOP)
    };
    let (size, lines) = fit_lines(
        &block.label,
        Font::LeagueGothic,
        label_size,
        0.0,
        room,
        |s| (label_room / s) as usize,
    );
    let label_y = top + Font::LeagueGothic.baseline(size, 1.0);
    let label_bottom = label_y
        + (lines.len() - 1) as f32 * size
        + lines
            .iter()
            .map(|line| measure(line, Font::LeagueGothic, size, 0.0).bottom)
            .fold(0.0, f32::max);
    items.push(Item::Text(
        Text::new(
            format!("{id}-label"),
            PAD,
            label_y,
            Font::LeagueGothic,
            size,
        )
        .lines(lines, size),
    ));
    if side {
        items.extend(beside);
    } else {
        number = shrink(
            &text,
            Font::AlfaSlab,
            number,
            SMALLEST,
            spacing(number),
            room,
        );
        let baseline = |size: f32| detail_top - 12.0 - 0.07 * size;
        while number > SMALLEST
            && baseline(number) - measure(&text, Font::AlfaSlab, number, spacing(number)).top
                < label_bottom + LABEL_GAP
        {
            number -= 1.0;
        }
        items.push(Item::Text(
            Text::new(
                format!("{id}-number"),
                PAD,
                baseline(number),
                Font::AlfaSlab,
                number,
            )
            .line(text)
            .spacing(spacing(number)),
        ));
    }
    items.push(Item::Text(
        Text::new(
            format!("{id}-checks"),
            PAD,
            detail_top + Font::LeagueGothic.baseline(detail_size, 1.0),
            Font::LeagueGothic,
            detail_size,
        )
        .lines(detail_lines, detail_size),
    ));
    items
}
