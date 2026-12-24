//! All the rules, as plates that hang from two hooks on a sign with a border
//! and four screws.

use super::*;

const MAX_BLOCKS: usize = 5;
const SIDE: f32 = 92.0;
const TOP: f32 = 242.0;
const HEIGHT_OF_BLOCK: f32 = 470.0;
const GAP: f32 = 26.0;
/// The plates turn a little, as if they hang by hand.
const ANGLES: [f32; 5] = [-1.1, 1.0, -0.8, 1.3, -1.2];
/// Inside a plate.
const PAD: f32 = 26.0;
const PAD_TOP: f32 = 58.0;
const PAD_BOTTOM: f32 = 24.0;

struct Colors {
    background: &'static str,
    border: &'static str,
    screw: &'static str,
    slot: &'static str,
    title: &'static str,
    shadow: &'static str,
    hole: &'static str,
    hook: &'static str,
    bottom: &'static str,
    site: &'static str,
}

const DARK: Colors = Colors {
    background: "#15122b",
    border: "#ffffff",
    screw: "#c9d2de",
    slot: "#51627a",
    title: "#ffffff",
    shadow: "#07051a",
    hole: "#15122b",
    hook: "#c9d2de",
    bottom: "#c9c4e6",
    site: "#ffffff",
};

const LIGHT: Colors = Colors {
    background: "#efecfb",
    border: "#15122b",
    screw: "#6f6a92",
    slot: "#efecfb",
    title: "#15122b",
    shadow: "#c3bce0",
    hole: "#efecfb",
    hook: "#6f6a92",
    bottom: "#4a4470",
    site: "#15122b",
};

pub fn layout(card: &Card, light: bool) -> Vec<Item> {
    let colors = if light { &LIGHT } else { &DARK };
    let blocks = pick(&card.blocks, MAX_BLOCKS);
    let mut items = vec![Item::Shape(format!(
        "<rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"{}\"/>\
         <rect x=\"28\" y=\"28\" width=\"1544\" height=\"844\" rx=\"30\" fill=\"none\" \
         stroke=\"{}\" stroke-width=\"8\"/>",
        colors.background, colors.border
    ))];
    for (x, y, angle) in [
        (50.0, 50.0, 20.0),
        (1516.0, 50.0, -35.0),
        (50.0, 816.0, 70.0),
        (1516.0, 816.0, 8.0),
    ] {
        let (cx, cy) = (x + 17.0, y + 17.0);
        items.push(Item::Shape(format!(
            "<circle cx=\"{cx}\" cy=\"{cy}\" r=\"15\" fill=\"{}\"/>\
             <path d=\"M{} {cy}H{}\" stroke=\"{}\" stroke-width=\"5\" \
             transform=\"rotate({angle} {cx} {cy})\"/>",
            colors.screw,
            cx - 9.0,
            cx + 9.0,
            colors.slot
        )));
    }

    let room = WIDTH as f32 - 2.0 * SIDE;
    let all_common = blocks.iter().all(|b| b.common);
    let title = if all_common { COMMON_TITLE } else { TITLE };
    let size = shrink(title, Font::Overpass900, 78.0, SMALLEST, -1.95, room);
    items.push(Item::Text(
        Text::new(
            "title",
            SIDE,
            SIDE + Font::Overpass900.baseline(size, 1.0),
            Font::Overpass900,
            size,
        )
        .line(title)
        .fill(colors.title)
        .spacing(-0.025 * size),
    ));

    let widths = widths(&blocks, room, GAP, 496.0 / 280.0);
    let mut x = SIDE;
    for (i, (block, w)) in blocks.iter().zip(&widths).enumerate() {
        let angle = if blocks.len() == 1 { -0.5 } else { ANGLES[i] };
        items.push(Item::Open(format!(
            "translate({x} {TOP}) rotate({angle} {} 0)",
            w / 2.0
        )));
        items.push(Item::Shape(format!(
            "<rect y=\"12\" width=\"{w}\" height=\"{HEIGHT_OF_BLOCK}\" rx=\"16\" fill=\"{}\"/>",
            colors.shadow
        )));
        items.extend(plate(i, block, *w));
        for hook in [w * 0.2, w * 0.8] {
            items.push(Item::Shape(format!(
                "<circle cx=\"{hook}\" cy=\"26\" r=\"11\" fill=\"{}\"/>\
                 <path d=\"M{hook} 24V-20a10 10 0 0 1 20 0\" fill=\"none\" stroke=\"{}\" \
                 stroke-width=\"8\" stroke-linecap=\"round\"/>",
                colors.hole, colors.hook
            )));
        }
        items.push(Item::Close);
        x += w + GAP;
    }

    let left = 104.0;
    let right = WIDTH as f32 - 104.0;
    if blocks.iter().any(|b| b.common) {
        items.push(Item::Text(
            Text::new(
                "note",
                left,
                760.0 + Font::Overpass700.baseline(26.0, 1.0),
                Font::Overpass700,
                26.0,
            )
            .line(COMMON_NOTE)
            .fill(colors.bottom),
        ));
    }
    let y = 814.0 + Font::Overpass700.baseline(28.0, 1.0);
    let site = measure(SITE, Font::Overpass900, 28.0, 0.0).width();
    let about = about(card, |text| {
        fits(
            text,
            Font::Overpass700,
            28.0,
            0.0,
            right - left - site - 40.0,
        )
    });
    items.push(Item::Text(
        Text::new("about", left, y, Font::Overpass700, 28.0)
            .line(about)
            .fill(colors.bottom),
    ));
    items.push(Item::Text(
        Text::new("site", right, y, Font::Overpass900, 28.0)
            .line(SITE)
            .fill(colors.site)
            .anchor(Anchor::End),
    ));
    items
}

/// A plate wider than this has its number at the right, so that it is not
/// mostly empty.
const WIDE: f32 = 800.0;

/// One plate at the origin, with its label at the top, its checks at the
/// bottom, and its number above the checks or, on a very wide plate, at the
/// right.
fn plate(i: usize, block: &Block, w: f32) -> Vec<Item> {
    let id = format!("b{i}");
    let side = w > WIDE;
    // The sizes of the design for a wide plate and a narrow plate, and
    // larger ones for a very wide plate.
    let (label_size, number_size, checks_size): (f32, f32, f32) = if side {
        (60.0, 400.0, 40.0)
    } else if w > 450.0 {
        (42.0, 262.0, 34.0)
    } else {
        (34.0, 250.0, 26.0)
    };
    let mut items = vec![Item::Block {
        id: id.clone(),
        x: 0.0,
        y: 0.0,
        w,
        h: HEIGHT_OF_BLOCK,
        radius: 16.0,
        fill: block.color(),
    }];

    let text = count(block);
    let spacing = |s: f32| -0.04 * s;
    let mut number = number_size;
    let mut room = w - 2.0 * PAD;
    let mut beside = None;
    if side {
        number = shrink(
            &text,
            Font::Overpass900,
            number,
            SMALLEST,
            spacing(number),
            room * 0.55,
        );
        let extent = measure(&text, Font::Overpass900, number, spacing(number));
        // In the middle of the plate, from the hooks down.
        let y = (40.0 + HEIGHT_OF_BLOCK + extent.top - extent.bottom) / 2.0;
        beside = Some(Item::Text(
            Text::new(
                format!("{id}-number"),
                w - PAD - 10.0,
                y,
                Font::Overpass900,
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
        items.push(Item::Text(
            Text::new(
                format!("{id}-common"),
                PAD,
                top + Font::Overpass700.baseline(SMALLEST, 1.2),
                Font::Overpass700,
                SMALLEST,
            )
            .line(COMMON),
        ));
        top += SMALLEST * 1.2 + 4.0;
    }

    let (checks_size, checks) = fit_lines(
        &block.checks_text(),
        Font::Overpass700,
        checks_size,
        0.0,
        room,
        |_| 2,
    );
    let checks_top = HEIGHT_OF_BLOCK - PAD_BOTTOM - checks.len() as f32 * 1.2 * checks_size;
    let checks = Item::Text(
        Text::new(
            format!("{id}-checks"),
            PAD,
            checks_top + Font::Overpass700.baseline(checks_size, 1.2),
            Font::Overpass700,
            checks_size,
        )
        .lines(checks, 1.2 * checks_size),
    );

    // Beside the number, the label can go down to the checks.
    let label_room = if side {
        checks_top - 40.0 - top
    } else {
        150.0 - (top - PAD_TOP)
    };
    let (size, lines) = fit_lines(
        &block.label,
        Font::Overpass900,
        label_size,
        0.0,
        room,
        |s| (label_room / (1.12 * s)) as usize,
    );
    let label_y = top + Font::Overpass900.baseline(size, 1.12);
    let label_bottom = label_y
        + (lines.len() - 1) as f32 * 1.12 * size
        + lines
            .iter()
            .map(|line| measure(line, Font::Overpass900, size, 0.0).bottom)
            .fold(0.0, f32::max);
    items.push(Item::Text(
        Text::new(format!("{id}-label"), PAD, label_y, Font::Overpass900, size)
            .lines(lines, 1.12 * size),
    ));
    if side {
        items.extend(beside);
        items.push(checks);
        return items;
    }

    // The number stands on the checks, as large as the room above it lets.
    number = shrink(
        &text,
        Font::Overpass900,
        number,
        SMALLEST,
        spacing(number),
        room,
    );
    let baseline = |s: f32| checks_top - 14.0 - 0.8 * s + Font::Overpass900.baseline(s, 0.8);
    while number > SMALLEST
        && baseline(number) - measure(&text, Font::Overpass900, number, spacing(number)).top
            < label_bottom + LABEL_GAP
    {
        number -= 1.0;
    }
    items.push(Item::Text(
        Text::new(
            format!("{id}-number"),
            PAD - 6.0,
            baseline(number),
            Font::Overpass900,
            number,
        )
        .line(text)
        .spacing(spacing(number)),
    ));
    items.push(checks);
    items
}
