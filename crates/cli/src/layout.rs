//! Lines that fit in a terminal of 80 columns. Each text is cleaned and
//! measured before its color is added, so that the columns stay in place.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use yourowneval_core::text::clean;

use crate::Style;

pub const COLUMNS: usize = 80;

/// Where the command of a step of "Next" starts.
const STEP: usize = 32;

/// The columns that a text takes in a terminal: a Chinese character takes
/// two, and a mark that joins the letter before it takes none.
pub fn width(text: &str) -> usize {
    text.width()
}

/// The text, then spaces up to `columns`.
pub fn pad(text: &str, columns: usize) -> String {
    format!("{text}{}", " ".repeat(columns.saturating_sub(width(text))))
}

/// At most `max` columns. A longer text is cut at the end of a word and ends
/// with `...`. A first word that is too long, as in Chinese, which has no
/// spaces, is cut inside.
pub fn fit(text: &str, max: usize) -> String {
    if width(text) <= max {
        return text.to_string();
    }
    let room = max.saturating_sub(3);
    let mut kept = String::new();
    for word in text.split(' ') {
        let longer = if kept.is_empty() {
            word.to_string()
        } else {
            format!("{kept} {word}")
        };
        if width(&longer) > room {
            break;
        }
        kept = longer;
    }
    if kept.is_empty() {
        let mut columns = 0;
        for c in text.chars() {
            columns += c.width().unwrap_or(0);
            if columns > room {
                break;
            }
            kept.push(c);
        }
    }
    format!("{}...", kept.trim_end_matches([' ', ',', ';', ':']))
}

/// A rule text on one line, without the marks of Markdown at its start and
/// around its words. Only the short text loses them: the full text is
/// printed as written.
pub fn plain(text: &str) -> String {
    let mut line = clean(text.trim());
    loop {
        let start = line.trim_start();
        let rest = ["- ", "* ", "+ ", "> "]
            .iter()
            .find_map(|mark| start.strip_prefix(mark))
            .or_else(|| heading(start))
            .or_else(|| numbered(start));
        match rest {
            Some(rest) => line = rest.trim_start().to_string(),
            None => break,
        }
    }
    let line = line
        .replace('`', "")
        .replace("**", "")
        .replace("__", "")
        .replace("~~", "");
    let words: Vec<String> = line.split_whitespace().map(unmark).collect();
    words.join(" ")
}

/// The text after `## `.
fn heading(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches('#');
    (rest.len() < text.len()).then_some(rest)?.strip_prefix(' ')
}

/// The text after `1. ` or `1) `.
fn numbered(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() == text.len() {
        return None;
    }
    rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))
}

/// A word without the `*` or `_` of an emphasis. A glob like `*.ts` or a
/// name like `my_file` keeps them.
fn unmark(word: &str) -> String {
    let mut word = word;
    if let Some(rest) = word.strip_prefix(['*', '_']) {
        if rest.starts_with(char::is_alphanumeric) {
            word = rest;
        }
    }
    let body = word.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
    let tail = &word[body.len()..];
    match body.strip_suffix(['*', '_']) {
        Some(body) if body.ends_with(char::is_alphanumeric) => format!("{body}{tail}"),
        _ => word.to_string(),
    }
}

/// The section "Next": what each step does, and its command to copy.
pub fn next(steps: &[(&str, String)], style: Style) -> String {
    if steps.is_empty() {
        return String::new();
    }
    let mut out = format!("\n{}\n", style.bold("Next"));
    for (what, command) in steps {
        out.push_str(&format!("  {}{}\n", pad(what, STEP), style.cyan(command)));
    }
    out
}

/// The number of a rule, on `digits` columns, so that the texts after the
/// numbers start in the same column.
pub fn rule_number(number: usize, digits: usize, style: Style) -> String {
    let text = number.to_string();
    format!(
        "{}{}",
        " ".repeat(digits.saturating_sub(text.len())),
        style.yellow(&text)
    )
}

/// The digits of a number, written without commas.
pub fn digits(n: usize) -> usize {
    n.to_string().len()
}

/// The text without its color codes.
#[cfg(test)]
pub fn strip(text: &str) -> String {
    let mut plain = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('\x1b') {
        plain.push_str(&rest[..start]);
        let end = rest[start..]
            .find('m')
            .map_or(rest.len(), |end| start + end + 1);
        rest = &rest[end..];
    }
    plain.push_str(rest);
    plain
}

#[cfg(test)]
mod tests;
