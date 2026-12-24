//! The most broken rule as a page of a school book: the label is written by
//! hand once for each break, and a teacher circles the number. The other
//! rules are small blocks at the right.

use super::*;

const SIDE: f32 = 60.0;
/// A block beside the page taller than this has room for a larger number.
pub const TALL: f32 = 250.0;
const ROW_TOP: f32 = 166.0;
const ROW_HEIGHT: f32 = 616.0;
/// The row is shorter when the note on common checks needs a line.
const ROW_HEIGHT_WITH_NOTE: f32 = 572.0;
const GAP: f32 = 22.0;
const PAGE_WIDTH: f32 = 930.0;
/// From one written line to the next, as on the page of the design.
const LINE: f32 = 44.0;
/// The red line of the margin.
const MARGIN: f32 = 330.0;
/// Where the written lines start.
const WRITE: f32 = 351.0;

struct Colors {
    background: &'static str,
    title: &'static str,
    bottom: &'static str,
    site: &'static str,
}

const DARK: Colors = Colors {
    background: "#15122b",
    title: "#ffffff",
    bottom: "#c9c4e6",
    site: "#ffffff",
};

const LIGHT: Colors = Colors {
    background: "#efecfb",
    title: "#15122b",
    bottom: "#4a4470",
    site: "#15122b",
};

pub fn layout(card: &Card, page: &Block, others: &[Block], light: bool) -> Vec<Item> {
    let colors = if light { &LIGHT } else { &DARK };
    let mut items = vec![Item::Shape(format!(
        "<rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"{}\"/>",
        colors.background
    ))];
    let all_common = page.common && others.iter().all(|b| b.common);
    let any_common = page.common || others.iter().any(|b| b.common);
    let title = if all_common { COMMON_TITLE } else { TITLE };
    let room = WIDTH as f32 - 2.0 * SIDE;
    let size = shrink(title, Font::Bricolage800, 74.0, SMALLEST, -1.85, room);
    items.push(Item::Text(
        Text::new(
            "title",
            SIDE,
            52.0 + Font::Bricolage800.baseline(size, 1.0),
            Font::Bricolage800,
            size,
        )
        .line(title)
        .fill(colors.title)
        .spacing(-0.025 * size),
    ));

    let height = if any_common {
        ROW_HEIGHT_WITH_NOTE
    } else {
        ROW_HEIGHT
    };
    let page_width = if others.is_empty() { room } else { PAGE_WIDTH };
    items.push(Item::Open(format!("translate({SIDE} {ROW_TOP})")));
    items.extend(sheet(page, page_width, height));
    items.push(Item::Close);

    let column = SIDE + PAGE_WIDTH + GAP;
    let w = WIDTH as f32 - SIDE - column;
    let n = others.len() as f32;
    let h = (height - (n - 1.0) * GAP) / n;
    for (i, block) in others.iter().enumerate() {
        let top = ROW_TOP + i as f32 * (h + GAP);
        items.push(Item::Open(format!("translate({column} {top})")));
        if h > TALL {
            items.extend(tall(i + 1, block, w, h));
        } else {
            items.extend(small(i + 1, block, w, h));
        }
        items.push(Item::Close);
    }

    let right = WIDTH as f32 - SIDE;
    if any_common {
        items.push(Item::Text(
            Text::new(
                "note",
                SIDE,
                ROW_TOP + height + 16.0 + Font::Bricolage500.baseline(SMALLEST, 1.0),
                Font::Bricolage500,
                SMALLEST,
            )
            .line(COMMON_NOTE)
            .fill(colors.bottom),
        ));
    }
    let y = ROW_TOP + ROW_HEIGHT + 36.0 + Font::Bricolage500.baseline(30.0, 1.0);
    let site = measure(SITE, Font::Bricolage800, 30.0, 0.0).width();
    let about = about(card, |text| {
        fits(text, Font::Bricolage500, 30.0, 0.0, room - site - 40.0)
    });
    items.push(Item::Text(
        Text::new("about", SIDE, y, Font::Bricolage500, 30.0)
            .line(about)
            .fill(colors.bottom),
    ));
    items.push(Item::Text(
        Text::new("site", right, y, Font::Bricolage800, 30.0)
            .line(SITE)
            .fill(colors.site)
            .anchor(Anchor::End),
    ));
    items
}

/// How many label lines the page shows, and how many more lines it counts.
pub fn written(breaks: usize, rows: usize) -> (usize, usize) {
    if breaks <= rows {
        (breaks, 0)
    } else {
        (rows - 1, breaks - (rows - 1))
    }
}

/// The page at the origin.
fn sheet(page: &Block, w: f32, h: f32) -> Vec<Item> {
    // The label written by hand, at the size of the design when it fits.
    let line = match page.label.trim_end().chars().last() {
        Some('.' | '!' | '?') => page.label.trim_end().to_string(),
        _ => format!("{}.", page.label.trim_end()),
    };
    let room = w - WRITE - 30.0;
    let mut base = shrink(&line, Font::Playwrite, 30.0, SMALLEST + 0.4, 0.0, room);
    let line = cut(&line, Font::Playwrite, base, 0.0, room);
    // The lines are as far apart as in the design, or more when the tall
    // letters of a line would touch the low letters of the line above.
    let tall = |size: f32| {
        let extent = measure(&line, Font::Playwrite, size, 0.0);
        let more = measure("And 0123456789 more lines.", Font::Playwrite, size, 0.0);
        extent.top.max(more.top) + extent.bottom + 3.0
    };
    while base > SMALLEST + 0.4 && tall(base) > 50.0 {
        base -= 0.2;
    }
    let spacing = tall(base).max(LINE).ceil();
    let low = measure(&line, Font::Playwrite, base, 0.0).bottom;
    let rows = ((h - low - 8.0) / spacing) as usize;

    let mut grid = format!(
        "<clipPath id=\"page\"><rect width=\"{w}\" height=\"{h}\" rx=\"26\"/></clipPath>\
         <g clip-path=\"url(#page)\" stroke=\"{INK}\">"
    );
    // Four lines for each written line, and a darker one under it.
    for k in 1..=(4.0 * h / spacing) as usize {
        let (opacity, width) = if k % 4 == 0 { (0.3, 1.6) } else { (0.1, 1.0) };
        grid.push_str(&format!(
            "<path d=\"M0 {}H{w}\" stroke-opacity=\"{opacity}\" stroke-width=\"{width}\"/>",
            k as f32 * spacing / 4.0
        ));
    }
    let mut x = MARGIN + LINE;
    while x < w {
        grid.push_str(&format!("<path d=\"M{x} 0V{h}\" stroke-opacity=\"0.16\"/>"));
        x += LINE;
    }
    grid.push_str(&format!(
        "<path d=\"M{MARGIN} 0V{h}\" stroke-width=\"3\"/></g>\
         <path d=\"M168 90C80 84 24 136 26 208C28 284 98 326 172 320C252 314 306 260 300 192\
         C294 126 216 82 126 100\" fill=\"none\" stroke=\"{INK}\" stroke-width=\"8\" \
         stroke-linecap=\"round\"/>"
    ));
    let mut items = vec![
        Item::Block {
            id: "b0".into(),
            x: 0.0,
            y: 0.0,
            w,
            h,
            radius: 26.0,
            fill: page.color(),
        },
        Item::Shape(grid),
    ];

    if page.common {
        items.push(Item::Text(
            Text::new(
                "b0-common",
                36.0,
                24.0 + Font::Bricolage500.baseline(SMALLEST, 1.0),
                Font::Bricolage500,
                SMALLEST,
            )
            .line(COMMON),
        ));
    }

    // The teacher circles the number in the middle of the circle.
    let text = count(page);
    let size = shrink(&text, Font::Reenie, 208.0, SMALLEST, 0.0, 190.0);
    let extent = measure(&text, Font::Reenie, size, 0.0);
    let (cx, cy) = (163.0, 205.0);
    let y = cy + (extent.top - extent.bottom) / 2.0;
    items.push(Item::Text(
        Text::new("b0-number", cx, y, Font::Reenie, size)
            .line(text)
            .anchor(Anchor::Middle)
            .stroke(6.0)
            .angle(-5.0),
    ));

    let mut note = vec![
        format!("{} in", if page.breaks == 1 { "time" } else { "times" }),
        format!("{}.", plural(page.checks, page.unit.0, page.unit.1)),
    ];
    if page.breaks >= 2 {
        note.push("Again!".to_string());
    }
    let size = note
        .iter()
        .map(|line| {
            shrink(
                line,
                Font::Reenie,
                58.0,
                SMALLEST,
                0.0,
                MARGIN - 36.0 - 30.0,
            )
        })
        .fold(58.0, f32::min);
    items.push(Item::Text(
        Text::new(
            "b0-teacher",
            36.0,
            374.0 + Font::Reenie.baseline(size, 0.86),
            Font::Reenie,
            size,
        )
        .lines(note, 0.86 * size)
        .stroke(1.0)
        .angle(-4.0),
    ));

    // The small changes of each line depend on its number, so the same
    // input gives the same picture.
    let (shown, more) = written(page.breaks, rows);
    for k in 0..shown {
        let size = base - 0.2 * (jitter(k, 1) + 1.0);
        items.push(Item::Text(
            Text::new(
                format!("b0-line{k}"),
                WRITE + 3.5 * jitter(k, 2),
                spacing * (k + 1) as f32 + 0.4 * jitter(k, 3),
                Font::Playwrite,
                size,
            )
            .line(line.clone())
            .angle(0.08 * jitter(k, 4)),
        ));
    }
    if more > 0 {
        let text = format!(
            "And {} more {}.",
            number(more),
            if more == 1 { "line" } else { "lines" }
        );
        let size = shrink(&text, Font::Playwrite, base, SMALLEST, 0.0, room);
        items.push(Item::Text(
            Text::new(
                "b0-more",
                WRITE - 1.0,
                spacing * (shown + 1) as f32,
                Font::Playwrite,
                size,
            )
            .line(text),
        ));
    }
    items
}

/// A tall block at the origin, read from top to bottom: the label, the
/// number written by hand with the verdict beside it, and the checks at the
/// bottom. Text in the middle of a tall block would leave it empty.
fn tall(i: usize, block: &Block, w: f32, h: f32) -> Vec<Item> {
    let id = format!("b{i}");
    let mut items = vec![Item::Block {
        id: id.clone(),
        x: 0.0,
        y: 0.0,
        w,
        h,
        radius: 26.0,
        fill: block.color(),
    }];
    let (left, right, pad) = (32.0, w - 32.0, 26.0);
    let room = right - left;

    let detail = block.checks_text();
    let (detail_size, detail_lines) =
        fit_lines(&detail, Font::Bricolage500, 26.0, 0.0, room, |_| 2);
    let detail_height = detail_lines.len() as f32 * 1.2 * detail_size;
    let common = if block.common {
        SMALLEST * 1.2 + 4.0
    } else {
        0.0
    };
    // The label takes the lines left once the number has nearly half the
    // block, so a long label never makes the number small.
    let free = h - 2.0 * pad - common - LABEL_GAP - 0.45 * h;
    let (size, lines) = fit_lines(&block.label, Font::Bricolage800, 34.0, -0.34, room, |s| {
        ((free / (1.08 * s)) as usize).min(3)
    });

    let mut top = pad;
    if block.common {
        items.push(Item::Text(
            Text::new(
                format!("{id}-common"),
                left,
                top + Font::Bricolage500.baseline(SMALLEST, 1.2),
                Font::Bricolage500,
                SMALLEST,
            )
            .line(COMMON),
        ));
        top += common;
    }
    items.push(Item::Text(
        Text::new(
            format!("{id}-label"),
            left,
            top + Font::Bricolage800.baseline(size, 1.08),
            Font::Bricolage800,
            size,
        )
        .lines(lines.clone(), 1.08 * size)
        .spacing(-0.01 * size),
    ));
    let label_bottom = top
        + lines.len().saturating_sub(1) as f32 * 1.08 * size
        + Font::Bricolage800.baseline(size, 1.08)
        + lines
            .iter()
            .map(|line| measure(line, Font::Bricolage800, size, -0.01 * size).bottom)
            .fold(0.0, f32::max);

    let text = count(block);
    let full = if block.breaks == 0 { 430.0 } else { 500.0 };
    let angle: f32 = [-5.0, 3.0, 4.0][(i - 1) % 3];
    let good = "Very good.";
    let good_extent = measure(good, Font::Reenie, 48.0, 0.0);
    let good_width = if block.breaks == 0 {
        good_extent.width()
    } else {
        0.0
    };
    // How far the ink of the number goes above and below its baseline, once
    // turned and with its outline.
    let ink = |size: f32| {
        let e = measure(&text, Font::Reenie, size, 0.0);
        let (sin, cos) = angle.to_radians().sin_cos();
        let ys = [
            (e.left, -e.top),
            (e.right, -e.top),
            (e.left, e.bottom),
            (e.right, e.bottom),
        ]
        .map(|(x, y)| x * sin + y * cos);
        let up = -ys.iter().copied().fold(f32::MAX, f32::min);
        let down = ys.iter().copied().fold(f32::MIN, f32::max);
        (up + 4.0, down + 4.0)
    };
    // Twice the size of a number in a small block, or less to fit.
    let fit = |width: f32, height: f32| {
        let mut size = shrink(&text, Font::Reenie, full, SMALLEST, 0.0, width);
        while size > SMALLEST && ink(size).0 + ink(size).1 > height {
            size -= 1.0;
        }
        size
    };

    // The checks go under the number, or at its right when the number is
    // larger there: a short block has little height under the label, and a
    // long number needs the whole width.
    let number_top = label_bottom + LABEL_GAP;
    let detail_top = h - pad - detail_height;
    let stacked = fit(room - good_width - 28.0, detail_top - 12.0 - number_top);
    let side = measure(&detail, Font::Bricolage500, 26.0, 0.0)
        .width()
        .max(good_width);
    let beside = fit(room - side - 28.0, h - pad - number_top);
    let stacked_wins = stacked >= beside;
    let (number, baseline, column, detail_size, detail_lines) = if stacked_wins {
        let (up, down) = ink(stacked);
        let baseline = (number_top + detail_top - 12.0 + up - down) / 2.0;
        (stacked, baseline, left, detail_size, detail_lines)
    } else {
        let number = beside;
        let baseline = h - pad - ink(number).1;
        let column = left + measure(&text, Font::Reenie, number, 0.0).right + 34.0;
        let (size, lines) = fit_lines(
            &detail,
            Font::Bricolage500,
            26.0,
            0.0,
            right - column,
            |_| 2,
        );
        (number, baseline, column, size, lines)
    };
    let detail_top = h - pad - detail_lines.len() as f32 * 1.2 * detail_size;
    items.push(Item::Text(
        Text::new(format!("{id}-number"), left, baseline, Font::Reenie, number)
            .line(text.clone())
            .stroke(7.0)
            .angle(angle),
    ));
    if block.breaks == 0 {
        // On the baseline of the number, or above the checks when they are
        // beside it.
        let (x, y) = if stacked_wins {
            let right_of_number = measure(&text, Font::Reenie, number, 0.0).right;
            (left + right_of_number + 28.0, baseline)
        } else {
            (column, detail_top - 12.0 - good_extent.bottom)
        };
        items.push(Item::Text(
            Text::new(format!("{id}-good"), x, y, Font::Reenie, 48.0)
                .line(good)
                .stroke(0.8)
                .angle(-4.0),
        ));
    }
    items.push(Item::Text(
        Text::new(
            format!("{id}-checks"),
            column,
            detail_top + Font::Bricolage500.baseline(detail_size, 1.2),
            Font::Bricolage500,
            detail_size,
        )
        .lines(detail_lines, 1.2 * detail_size),
    ));
    items
}

/// A small block at the origin, with its label and checks at the left and a
/// number written by hand at the right.
fn small(i: usize, block: &Block, w: f32, h: f32) -> Vec<Item> {
    let id = format!("b{i}");
    let mut items = vec![Item::Block {
        id: id.clone(),
        x: 0.0,
        y: 0.0,
        w,
        h,
        radius: 26.0,
        fill: block.color(),
    }];
    let (left, right) = (32.0, w - 40.0);

    // "Very good." under a zero, at the bottom right.
    let mut free_bottom = h - 12.0;
    let mut column_end = right;
    if block.breaks == 0 {
        let text = "Very good.";
        let extent = measure(text, Font::Reenie, 48.0, 0.0);
        let y = h - 18.0 - extent.bottom;
        items.push(Item::Text(
            Text::new(format!("{id}-good"), w - 26.0, y, Font::Reenie, 48.0)
                .line(text)
                .anchor(Anchor::End)
                .stroke(0.8)
                .angle(-4.0),
        ));
        free_bottom = y - extent.top - 14.0;
        column_end = w - 26.0 - extent.width() - 16.0;
    }

    let text = count(block);
    let angle = [-5.0, 3.0, 4.0][(i - 1) % 3];
    let mut size = shrink(
        &text,
        Font::Reenie,
        if block.breaks == 0 { 215.0 } else { 250.0 },
        SMALLEST,
        0.0,
        190.0,
    );
    let tall = |size: f32| {
        let extent = measure(&text, Font::Reenie, size, 0.0);
        extent.top + extent.bottom + 12.0
    };
    while size > SMALLEST && tall(size) > free_bottom - 12.0 {
        size -= 1.0;
    }
    let extent = measure(&text, Font::Reenie, size, 0.0);
    let cy = (h / 2.0).min(free_bottom - tall(size) / 2.0);
    items.push(Item::Text(
        Text::new(
            format!("{id}-number"),
            right,
            cy + (extent.top - extent.bottom) / 2.0,
            Font::Reenie,
            size,
        )
        .line(text)
        .anchor(Anchor::End)
        .stroke(7.0)
        .angle(angle),
    ));

    let room = (right - extent.width() - 24.0)
        .min(column_end)
        .min(left + 330.0)
        - left;
    let common = if block.common {
        SMALLEST * 1.2 + 4.0
    } else {
        0.0
    };
    let detail = block.checks_text();
    let (detail_size, detail_lines) =
        fit_lines(&detail, Font::Bricolage500, 26.0, 0.0, room, |_| 2);
    let detail_height = detail_lines.len() as f32 * 1.2 * detail_size;
    let free = h - 24.0 - common - 6.0 - detail_height;
    let (size, lines) = fit_lines(&block.label, Font::Bricolage800, 34.0, -0.34, room, |s| {
        (free / (1.08 * s)) as usize
    });
    let label_height = lines.len() as f32 * 1.08 * size;
    let mut top = (h - common - label_height - 6.0 - detail_height) / 2.0;
    if block.common {
        items.push(Item::Text(
            Text::new(
                format!("{id}-common"),
                left,
                top + Font::Bricolage500.baseline(SMALLEST, 1.2),
                Font::Bricolage500,
                SMALLEST,
            )
            .line(COMMON),
        ));
        top += common;
    }
    items.push(Item::Text(
        Text::new(
            format!("{id}-label"),
            left,
            top + Font::Bricolage800.baseline(size, 1.08),
            Font::Bricolage800,
            size,
        )
        .lines(lines, 1.08 * size)
        .spacing(-0.01 * size),
    ));
    top += label_height + 6.0;
    items.push(Item::Text(
        Text::new(
            format!("{id}-checks"),
            left,
            top + Font::Bricolage500.baseline(detail_size, 1.2),
            Font::Bricolage500,
            detail_size,
        )
        .lines(detail_lines, 1.2 * detail_size),
    ));
    items
}
