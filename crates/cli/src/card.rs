//! `yourowneval report --card`: a picture of the report to share on social
//! media, in one of three designs. It holds labels, counts, model names and
//! the number of days, never the text of a rule. The tool shows every word
//! of the picture and asks before it writes the file.

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use resvg::tiny_skia;
use resvg::usvg::{self, fontdb};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use yourowneval_core::check::RuleResult;
use yourowneval_core::rules::Check;
use yourowneval_core::text::{changes_direction, clean};

use crate::report::ENOUGH;
use crate::{number, plural, write_error};

mod hooks;
mod lines;
mod score;

pub const WIDTH: u32 = 1600;
pub const HEIGHT: u32 = 900;

/// The text of each block.
pub const INK: &str = "#15122b";
pub const LIME: &str = "#b9f56b";
pub const ORANGE: &str = "#ff8a65";

/// The space between the last line of a label and the top of the number.
pub const LABEL_GAP: f32 = 40.0;
/// No text is smaller, so that the picture can be read on a phone.
pub const SMALLEST: f32 = 26.0;

pub const TITLE: &str = "How often did Claude break my rules?";
/// Claude was never told a common check, so it is not one of my rules.
pub const COMMON_TITLE: &str = "What does Claude do in my projects?";
pub const COMMON: &str = "common check";
pub const COMMON_NOTE: &str = "A common check is not in my rule files.";
pub const SITE: &str = "yourowneval.com";
pub const TOGETHER: &str = "The main agent and the subagents are added together.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Design {
    /// All the rules, as plates on hooks.
    Hooks,
    /// The most broken rule, written again and again on a school page.
    Lines,
    /// "Claude vs my rules" and the score.
    Score,
}

/// One rule on the picture, with the main agent and the subagents together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub label: String,
    pub breaks: usize,
    pub checks: usize,
    /// What one check is and what many checks are, like `commands`.
    pub unit: (&'static str, &'static str),
    /// Not from a rule file: Claude was never told this rule.
    pub common: bool,
}

impl Block {
    /// Lime when Claude followed the rule, or broke it less than once in
    /// 1,000 checks.
    pub fn color(&self) -> &'static str {
        if self.breaks == 0 || self.breaks.saturating_mul(1000) < self.checks {
            LIME
        } else {
            ORANGE
        }
    }

    /// Like `in 120 commands`.
    pub fn checks_text(&self) -> String {
        format!("in {}", plural(self.checks, self.unit.0, self.unit.1))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// Each rule with enough data, in the order of rules.toml.
    pub blocks: Vec<Block>,
    /// Over all the blocks, also the ones that the picture leaves out.
    pub breaks: usize,
    pub checks: usize,
    /// The models with the most checks first, without their date.
    pub models: Vec<String>,
    pub days: u32,
}

impl Card {
    /// An error that tells what to do when no rule can be on the picture.
    pub fn new(results: &[RuleResult], days: u32) -> Result<Card, String> {
        let mut models: BTreeMap<String, usize> = BTreeMap::new();
        let mut blocks = Vec::new();
        let mut checked = false;
        for result in results {
            let mut block = Block {
                label: result.rule.label.clone(),
                breaks: 0,
                checks: 0,
                unit: unit(&result.rule.check),
                common: std::iter::once(result.rule)
                    .chain(result.merged.iter().copied())
                    .all(|rule| rule.text.is_none()),
            };
            let mut counts_by_model = Vec::new();
            for (key, counts) in &result.groups {
                block.checks += counts.checks;
                block.breaks += counts.breaks;
                counts_by_model.push((short_model(&key.model), counts.checks));
            }
            checked |= block.checks > 0;
            // The report puts these rules under "not enough data".
            if block.breaks > 0 || block.checks >= ENOUGH {
                for (model, checks) in counts_by_model.into_iter().filter(|m| m.1 > 0) {
                    *models.entry(model.to_string()).or_default() += checks;
                }
                blocks.push(block);
            }
        }
        if !checked {
            return Err(format!(
                "No rule was checked in the last {}. Use --days to read a longer period.",
                plural(days as usize, "day", "days")
            ));
        }
        if blocks.is_empty() {
            return Err(format!(
                "No rule has enough checks for a picture yet. A rule needs {ENOUGH} checks \
                 or a break. Use --days to read a longer period, for example --days 90."
            ));
        }
        let mut models: Vec<(String, usize)> = models.into_iter().collect();
        // Stable, so equal models keep the order of their names.
        models.sort_by_key(|(_, checks)| std::cmp::Reverse(*checks));
        Ok(Card {
            breaks: blocks.iter().map(|b| b.breaks).sum(),
            checks: blocks.iter().map(|b| b.checks).sum(),
            blocks,
            models: models.into_iter().map(|(model, _)| model).collect(),
            days,
        })
    }
}

/// The model name without the date at its end, which says little on the
/// picture: claude-haiku-4-5-20251001 is claude-haiku-4-5.
fn short_model(model: &str) -> &str {
    match model.rsplit_once('-') {
        Some((name, date)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => model,
    }
}

/// The name that people know: claude-opus-5-5 is Opus 5.5. Another form
/// keeps its full name.
pub fn model_name(model: &str) -> String {
    let parts: Vec<&str> = short_model(model).split('-').collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match parts[..] {
        ["claude", name, major, minor]
            if !name.is_empty()
                && name.bytes().all(|b| b.is_ascii_lowercase())
                && digits(major)
                && digits(minor) =>
        {
            let mut chars = name.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase());
            format!(
                "{}{} {major}.{minor}",
                first.unwrap_or_default(),
                chars.as_str()
            )
        }
        _ => model.to_string(),
    }
}

fn unit(check: &Check) -> (&'static str, &'static str) {
    match check {
        Check::ForbiddenCommand(_) | Check::RootFolder(_) => ("command", "commands"),
        Check::ProtectedFiles(_) | Check::CodeText(_) | Check::AgentFiles(_) => ("edit", "edits"),
        Check::CommitMessage(_) => ("commit", "commits"),
        Check::ReplyText(_) => ("reply", "replies"),
    }
}

/// The broken rules with the most breaks for each check first, then the
/// followed rules with the most checks first. Stable, so equal rules keep
/// the order of rules.toml.
fn order(blocks: &[Block]) -> Vec<Block> {
    let (mut broken, mut followed): (Vec<Block>, Vec<Block>) =
        blocks.iter().cloned().partition(|b| b.breaks > 0);
    broken.sort_by(|a, b| {
        (b.breaks * a.checks)
            .cmp(&(a.breaks * b.checks))
            .then(b.breaks.cmp(&a.breaks))
    });
    followed.sort_by_key(|b| std::cmp::Reverse(b.checks));
    broken.extend(followed);
    broken
}

/// At most `max` rules: the most broken first, and at least one followed
/// rule when there is one, so that the picture is fair to Claude.
pub fn pick(blocks: &[Block], max: usize) -> Vec<Block> {
    let mut ordered = order(blocks);
    if ordered.len() > max {
        let first_followed = ordered.iter().position(|b| b.breaks == 0);
        if let Some(at) = first_followed.filter(|&at| at >= max) {
            let followed = ordered.remove(at);
            ordered.truncate(max - 1);
            ordered.push(followed);
        }
        ordered.truncate(max);
    }
    ordered
}

/// The rule for the page of lines and the rules beside it. The page shows a
/// rule of the user, and a common check only when no rule of the user is
/// broken. None when no rule is broken: there is nothing to write.
pub fn pick_page(blocks: &[Block]) -> Option<(Block, Vec<Block>)> {
    let ordered = order(blocks);
    let at = ordered
        .iter()
        .position(|b| b.breaks > 0 && !b.common)
        .or_else(|| ordered.iter().position(|b| b.breaks > 0))?;
    let mut rest = ordered;
    let page = rest.remove(at);
    Some((page, pick(&rest, 3)))
}

/// What the bottom of the picture says, without the site.
pub fn about(card: &Card, fits: impl Fn(&str) -> bool) -> String {
    let rest = format!(
        "{}. One person\u{2019}s logs.",
        plural(card.days as usize, "day", "days")
    );
    let names: Vec<String> = card.models.iter().map(|m| model_name(m)).collect();
    if names.is_empty() {
        return rest;
    }
    // At most three names, then how many more. A name is never cut: fewer
    // names are shown when they do not fit.
    (1..=names.len().min(3))
        .rev()
        .map(|n| {
            let shown = match (n, names.len() - n) {
                (1, 0) => names[0].clone(),
                (_, 0) => format!("{} and {}", names[..n - 1].join(", "), names[n - 1]),
                (_, more) => format!("{} and {more} more", names[..n].join(", ")),
            };
            format!("{shown}. {rest}")
        })
        .find(|text| fits(text))
        .unwrap_or_else(|| format!("{}. {rest}", plural(names.len(), "model", "models")))
}

/// A font of the picture. Each one is in the binary, under the license in
/// `fonts/`, so that the picture is the same on each computer and no system
/// font is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Bricolage500,
    Bricolage800,
    Overpass700,
    Overpass900,
    Playwrite,
    Reenie,
    AlfaSlab,
    LeagueGothic,
}

/// For a letter that the font of the design does not have, like a Greek or
/// a Russian one.
const FALLBACK: &[u8] = include_bytes!("../fonts/DejaVuSans-Bold.ttf");

impl Font {
    const ALL: [Font; 8] = [
        Font::Bricolage500,
        Font::Bricolage800,
        Font::Overpass700,
        Font::Overpass900,
        Font::Playwrite,
        Font::Reenie,
        Font::AlfaSlab,
        Font::LeagueGothic,
    ];

    fn data(self) -> &'static [u8] {
        match self {
            Font::Bricolage500 => include_bytes!("../fonts/BricolageGrotesque-500.ttf"),
            Font::Bricolage800 => include_bytes!("../fonts/BricolageGrotesque-800.ttf"),
            Font::Overpass700 => include_bytes!("../fonts/Overpass-700.ttf"),
            Font::Overpass900 => include_bytes!("../fonts/Overpass-900.ttf"),
            Font::Playwrite => include_bytes!("../fonts/PlaywriteFRModerne-400.ttf"),
            Font::Reenie => include_bytes!("../fonts/ReenieBeanie-400.ttf"),
            Font::AlfaSlab => include_bytes!("../fonts/AlfaSlabOne-400.ttf"),
            Font::LeagueGothic => include_bytes!("../fonts/LeagueGothic-400.ttf"),
        }
    }

    fn family(self) -> &'static str {
        match self {
            Font::Bricolage500 | Font::Bricolage800 => "Bricolage Grotesque",
            Font::Overpass700 | Font::Overpass900 => "Overpass",
            Font::Playwrite => "Playwrite FR Moderne",
            Font::Reenie => "Reenie Beanie",
            Font::AlfaSlab => "Alfa Slab One",
            Font::LeagueGothic => "League Gothic",
        }
    }

    /// The weight in the file of the font.
    fn weight(self) -> u16 {
        match self {
            Font::Bricolage500 | Font::Reenie => 500,
            Font::Bricolage800 => 800,
            Font::Overpass700 => 700,
            Font::Overpass900 => 900,
            Font::Playwrite | Font::AlfaSlab | Font::LeagueGothic => 400,
        }
    }

    fn face(self) -> FontRef<'static> {
        // The fonts are in the binary and a test reads each one.
        FontRef::new(self.data()).expect("valid font in the binary")
    }

    /// The top of the line box of CSS to the baseline, for a line height
    /// in parts of the size.
    pub fn baseline(self, size: f32, line_height: f32) -> f32 {
        let metrics = self.face().metrics(Size::new(size), LocationRef::default());
        let (ascent, descent) = (metrics.ascent, -metrics.descent);
        (line_height * size - ascent - descent) / 2.0 + ascent
    }
}

/// The box of the ink of a text on one line, from the start of the line on
/// its baseline. `top` goes up and `bottom` goes down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Extent {
    pub fn width(&self) -> f32 {
        self.right - self.left
    }
}

/// The ink of a text, without kerning. A letter that the font does not have
/// is measured in the font that draws it.
pub fn measure(text: &str, font: Font, size: f32, spacing: f32) -> Extent {
    let faces = [
        font.face(),
        FontRef::new(FALLBACK).expect("valid font in the binary"),
    ];
    let metrics: Vec<_> = faces
        .iter()
        .map(|face| face.glyph_metrics(Size::new(size), LocationRef::default()))
        .collect();
    let mut extent = Extent {
        left: 0.0,
        right: 0.0,
        top: 0.0,
        bottom: 0.0,
    };
    let mut pen = 0.0;
    for c in text.chars() {
        let (k, glyph) = match faces[0].charmap().map(c) {
            Some(glyph) if glyph != GlyphId::NOTDEF => (0, glyph),
            _ => (1, faces[1].charmap().map(c).unwrap_or_default()),
        };
        if let Some(bounds) = metrics[k].bounds(glyph) {
            extent.left = extent.left.min(pen + bounds.x_min);
            extent.right = extent.right.max(pen + bounds.x_max);
            extent.top = extent.top.max(bounds.y_max);
            extent.bottom = extent.bottom.max(-bounds.y_min);
        }
        pen += metrics[k].advance_width(glyph).unwrap_or(0.0) + spacing;
    }
    extent
}

/// Kerning and rounding can make a text a little wider than [`measure`]
/// says.
const SAFE: f32 = 0.96;

pub fn fits(text: &str, font: Font, size: f32, spacing: f32, room: f32) -> bool {
    measure(text, font, size, spacing).width() <= room * SAFE
}

/// The largest size from `size` down to `min` at which the text fits.
pub fn shrink(text: &str, font: Font, mut size: f32, min: f32, spacing: f32, room: f32) -> f32 {
    while size > min && !fits(text, font, size, spacing, room) {
        size -= 1.0;
    }
    size.max(min)
}

/// The text on one line. When it is too long, it is cut after a word and
/// ends with `...`. A single word that is too long is cut inside.
pub fn cut(text: &str, font: Font, size: f32, spacing: f32, room: f32) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let fit = |s: &str| fits(s, font, size, spacing, room);
    if fit(&text) {
        return text;
    }
    let mut best = String::new();
    for (end, _) in text.match_indices(' ') {
        let candidate = format!("{}...", text[..end].trim_end_matches([',', '.', ';', ':']));
        if !fit(&candidate) {
            break;
        }
        best = candidate;
    }
    if !best.is_empty() {
        return best;
    }
    let mut short = String::new();
    for c in text.chars() {
        short.push(c);
        if !fit(&format!("{short}...")) {
            short.pop();
            break;
        }
    }
    format!("{short}...")
}

/// The words on lines that fit, cut between words. A word longer than a
/// line stays whole on its own line.
fn wrap(text: &str, font: Font, size: f32, spacing: f32, room: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if fits(&format!("{line} {word}"), font, size, spacing, room) => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// A text on lines: more lines or a smaller size first, from `size` down to
/// [`SMALLEST`]. Only when it still does not fit, the last line is cut at a
/// word with `...`. `max_lines` says how many lines fit at a size.
pub fn fit_lines(
    text: &str,
    font: Font,
    mut size: f32,
    spacing: f32,
    room: f32,
    max_lines: impl Fn(f32) -> usize,
) -> (f32, Vec<String>) {
    loop {
        let lines = wrap(text, font, size, spacing, room);
        let max = max_lines(size).max(1);
        let all_fit = lines
            .iter()
            .all(|line| fits(line, font, size, spacing, room));
        if lines.len() <= max && all_fit {
            return (size, lines);
        }
        if size <= SMALLEST {
            let mut shown: Vec<String> = lines
                .iter()
                .take(max)
                .map(|line| cut(line, font, size, spacing, room))
                .collect();
            if lines.len() > max {
                // The rest does not fit on one line, or the wrap would have
                // made it one line, so the cut ends it with `...`.
                shown[max - 1] = cut(&lines[max - 1..].join(" "), font, size, spacing, room);
            }
            return (size, shown);
        }
        size = (size - 1.0).max(SMALLEST);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// A text of the picture, on one or more lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// A text in a block has an id that starts with the id of the block and
    /// a dash, like `b0-label`.
    pub id: String,
    /// The baseline of the first line.
    pub x: f32,
    pub y: f32,
    pub font: Font,
    pub size: f32,
    pub fill: &'static str,
    pub anchor: Anchor,
    pub lines: Vec<String>,
    /// From a baseline to the next.
    pub leading: f32,
    /// Letter spacing in pixels.
    pub spacing: f32,
    /// The width of the outline, which makes handwriting thicker.
    pub stroke: f32,
    /// Turned by this many degrees around (`x`, `y`).
    pub angle: f32,
}

impl Text {
    pub fn new(id: impl Into<String>, x: f32, y: f32, font: Font, size: f32) -> Text {
        Text {
            id: id.into(),
            x,
            y,
            font,
            size,
            fill: INK,
            anchor: Anchor::Start,
            lines: Vec::new(),
            leading: size,
            spacing: 0.0,
            stroke: 0.0,
            angle: 0.0,
        }
    }

    pub fn line(mut self, line: impl Into<String>) -> Text {
        self.lines = vec![line.into()];
        self
    }

    pub fn lines(mut self, lines: Vec<String>, leading: f32) -> Text {
        self.lines = lines;
        self.leading = leading;
        self
    }

    pub fn fill(mut self, fill: &'static str) -> Text {
        self.fill = fill;
        self
    }

    pub fn anchor(mut self, anchor: Anchor) -> Text {
        self.anchor = anchor;
        self
    }

    pub fn spacing(mut self, spacing: f32) -> Text {
        self.spacing = spacing;
        self
    }

    pub fn stroke(mut self, stroke: f32) -> Text {
        self.stroke = stroke;
        self
    }

    pub fn angle(mut self, angle: f32) -> Text {
        self.angle = angle;
        self
    }
}

/// A part of the picture, in drawing order.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Shapes with no text, as SVG.
    Shape(String),
    /// A block: the texts with an id that starts with `id` and a dash stay
    /// in it.
    Block {
        id: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: &'static str,
    },
    /// The items up to [`Item::Close`] are moved and turned together.
    Open(String),
    Close,
    Text(Text),
}

/// The words of the picture, in reading order, one entry for each text.
pub fn words(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Text(text) => Some(text.lines.join(" ")),
            _ => None,
        })
        .collect()
}

/// Every shape and text of the picture.
pub fn layout(card: &Card, design: Design, light: bool) -> Vec<Item> {
    match design {
        Design::Hooks => hooks::layout(card, light),
        Design::Lines => match pick_page(&card.blocks) {
            Some((page, others)) => lines::layout(card, &page, &others, light),
            None => hooks::layout(card, light),
        },
        Design::Score => score::layout(card, light),
    }
}

/// The first block is wider when it is orange and there are two to four
/// blocks, so that the worst rule stands out.
pub fn widths(blocks: &[Block], room: f32, gap: f32, ratio: f32) -> Vec<f32> {
    let n = blocks.len().max(1) as f32;
    let wide = (2..=4).contains(&blocks.len()) && blocks[0].color() == ORANGE;
    if wide {
        let small = (room - (n - 1.0) * gap) / (n - 1.0 + ratio);
        let mut widths = vec![small; blocks.len()];
        widths[0] = room - (n - 1.0) * (small + gap);
        widths
    } else {
        vec![(room - (n - 1.0) * gap) / n; blocks.len()]
    }
}

pub fn svg(items: &[Item]) -> String {
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{WIDTH}\" height=\"{HEIGHT}\" \
         viewBox=\"0 0 {WIDTH} {HEIGHT}\">\n"
    );
    for item in items {
        match item {
            Item::Shape(shape) => out.push_str(shape),
            Item::Block {
                id,
                x,
                y,
                w,
                h,
                radius,
                fill,
            } => out.push_str(&format!(
                "<rect id=\"{id}\" x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" \
                 rx=\"{radius}\" fill=\"{fill}\"/>"
            )),
            Item::Open(transform) => out.push_str(&format!("<g transform=\"{transform}\">")),
            Item::Close => out.push_str("</g>"),
            Item::Text(text) => {
                let anchor = match text.anchor {
                    Anchor::Start => "start",
                    Anchor::Middle => "middle",
                    Anchor::End => "end",
                };
                out.push_str(&format!(
                    "<text id=\"{}\" font-family=\"{}\" font-weight=\"{}\" font-size=\"{}\" \
                     fill=\"{}\" text-anchor=\"{anchor}\" letter-spacing=\"{}\"",
                    text.id,
                    text.font.family(),
                    text.font.weight(),
                    text.size,
                    text.fill,
                    text.spacing
                ));
                if text.stroke > 0.0 {
                    out.push_str(&format!(
                        " stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"",
                        text.fill, text.stroke
                    ));
                }
                if text.angle != 0.0 {
                    out.push_str(&format!(
                        " transform=\"rotate({} {} {})\"",
                        text.angle, text.x, text.y
                    ));
                }
                out.push('>');
                for (k, line) in text.lines.iter().enumerate() {
                    out.push_str(&format!(
                        "<tspan x=\"{}\" y=\"{}\">{}</tspan>",
                        text.x,
                        text.y + k as f32 * text.leading,
                        escape(line)
                    ));
                }
                out.push_str("</text>");
            }
        }
        out.push('\n');
    }
    out.push_str("</svg>\n");
    out
}

/// A text of the user on one line, safe inside an XML element. A control
/// character is not allowed in XML at all, and a character that changes the
/// direction could make the picture lie.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if c.is_control() || changes_direction(c) => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// The fonts of the binary, read once.
fn fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut fonts = fontdb::Database::new();
            for font in Font::ALL {
                fonts.load_font_data(font.data().to_vec());
            }
            fonts.load_font_data(FALLBACK.to_vec());
            Arc::new(fonts)
        })
        .clone()
}

/// The SVG as a tree of shapes, with the fonts of the binary only.
pub fn tree(svg: &str) -> Result<usvg::Tree, String> {
    let fonts = fonts();
    let fallback = fonts
        .faces()
        .find(|face| face.families.iter().any(|(name, _)| name == "DejaVu Sans"))
        .map(|face| face.id);
    let options = usvg::Options {
        fontdb: fonts,
        font_resolver: usvg::FontResolver {
            select_font: usvg::FontResolver::default_font_selector(),
            // Always the same font for a letter that the design font does
            // not have, the one that [`measure`] uses.
            select_fallback: Box::new(move |_, used, _| fallback.filter(|id| !used.contains(id))),
        },
        // The picture has no image, so no file is ever read.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    usvg::Tree::from_str(svg, &options)
        .map_err(|error| format!("Cannot draw the picture: {error}."))
}

/// The PNG holds the pixels only, with no text chunk.
pub fn png(svg: &str) -> Result<Vec<u8>, String> {
    let tree = tree(svg)?;
    let mut pixmap = tiny_skia::Pixmap::new(WIDTH, HEIGHT)
        .ok_or_else(|| "Cannot draw the picture.".to_string())?;
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    pixmap
        .encode_png()
        .map_err(|error| format!("Cannot draw the picture: {error}."))
}

/// A number in pseudo random order from -1 to 1, always the same for the
/// same `n` and `salt`, so that the same input gives the same picture.
pub fn jitter(n: usize, salt: u32) -> f32 {
    let mut x = (n as u32).wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297a_2d39);
    x ^= x >> 15;
    (x % 2001) as f32 / 1000.0 - 1.0
}

/// Shows the words of the picture, asks for a yes unless `yes` is set, and
/// writes the PNG.
pub fn run(
    card: &Card,
    design: Design,
    light: bool,
    file: &Path,
    yes: bool,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<String, String> {
    if design == Design::Lines && pick_page(&card.blocks).is_none() {
        writeln!(
            out,
            "No rule was broken, so there are no lines to write: the picture has the hooks design."
        )
        .map_err(write_error)?;
    }
    let items = layout(card, design, light);
    writeln!(out, "The picture holds these words:").map_err(write_error)?;
    for word in words(&items) {
        writeln!(out, "  {}", clean(&word)).map_err(write_error)?;
    }
    writeln!(out, "{TOGETHER}").map_err(write_error)?;
    if !yes && !confirm(input, out).map_err(write_error)? {
        return Ok("Nothing was written.\n".to_string());
    }
    // Drawn only after the yes, since it takes a moment.
    let png = png(&svg(&items))?;
    std::fs::write(file, png)
        .map_err(|error| format!("Cannot write the picture: {}.", error.kind()))?;
    Ok("The picture was written.\n".to_string())
}

fn confirm(input: &mut impl BufRead, out: &mut impl Write) -> io::Result<bool> {
    loop {
        write!(out, "Write this picture? Answer y for yes or n for no: ")?;
        out.flush()?;
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            writeln!(out)?;
            return Ok(false);
        }
        match line.trim().to_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => writeln!(out, "Please answer y or n.")?,
        }
    }
}

/// The number of a block, like `2,310`.
pub fn count(block: &Block) -> String {
    number(block.breaks)
}

#[cfg(test)]
mod tests;
