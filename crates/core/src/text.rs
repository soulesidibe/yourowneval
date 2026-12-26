//! Makes a text from a log or a rule file safe to print in a terminal.

/// One line that cannot drive the terminal: each run of white space becomes
/// one space, and each other control character, or character that changes
/// the direction of the text, becomes `?`.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !space {
                out.push(' ');
            }
            space = true;
            continue;
        }
        space = false;
        out.push(if c.is_control() || changes_direction(c) {
            '?'
        } else {
            c
        });
    }
    out
}

/// A character that changes the direction of the text, so that a text can
/// look like another one.
pub fn changes_direction(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests;
