//! Splits the text of a Bash call into its simple commands.
//!
//! This is not a full shell parser. It reads enough of the Bash syntax to
//! tell which programs a call runs, so that `echo "npx"` does not count as a
//! run of `npx`. It never runs anything and never expands a variable. When
//! the text cannot be read, the result holds what was found and `partial`
//! is set.

/// One simple command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Words after quote removal, without leading assignments, without the
    /// wrappers `sudo`, `env`, `command`, `time`, `nohup` and `exec`, and
    /// without redirections. A `$( ... )` or backtick word keeps its source
    /// text, except `$(cat <<EOF ... EOF)`, which gives the heredoc text.
    pub words: Vec<String>,
    /// Text of the heredocs of the command.
    pub heredoc: Option<String>,
    /// Targets of the output redirections `>`, `>>`, `>|`, `&>` and `&>>`,
    /// in the order of the text.
    pub writes: Vec<String>,
    /// One value for each word: the word holds an expansion, such as `$HOME`
    /// or `$(date)`, so its real value is not known.
    pub expanded: Vec<bool>,
    /// One value for each word: the word starts with the home folder, as an
    /// unquoted `~`, `$HOME` or `${HOME}`, and holds no other expansion.
    pub home: Vec<bool>,
    /// The subshells around the command, outermost first, each by a number
    /// of its own in the call. `( ... )`, `$( ... )`, `<( ... )`, a
    /// backtick and `bash -c` are subshells, so a `cd` in one ends with it.
    pub subshells: Vec<usize>,
    /// The command is in a `$( ... )`, `<( ... )` or backtick, so its output
    /// is a value for another command.
    pub in_value: bool,
    /// The words `NAME=value` before the program, also those given to
    /// `env`: the values that the command gets.
    pub assigns: Vec<String>,
    /// One value for each word: the word starts with a quote, so it is a
    /// text, like the message of a commit, and not an option.
    pub quoted: Vec<bool>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Commands {
    /// In the order of the text. A command comes before the commands found
    /// inside its words.
    pub commands: Vec<Command>,
    /// The text could not be fully read.
    pub partial: bool,
}

pub fn split(text: &str) -> Commands {
    let mut parser = Parser::new(text, 0);
    parser.run();
    Commands {
        commands: parser.commands,
        partial: parser.partial,
    }
}

/// Each nested list costs stack, so random text like `$($($(` must stop.
const MAX_DEPTH: usize = 40;

#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Text,
    Paren,
    Brace,
    Case,
}

struct Word {
    text: String,
    /// No quote, escape or expansion: the word can be a keyword.
    plain: bool,
    /// Starts with `NAME=` or `NAME+=` outside quotes.
    assign: bool,
    /// Starts with a quote.
    quoted: bool,
    expanded: bool,
    /// Starts with the home folder and holds no other expansion.
    home: bool,
}

struct Heredoc {
    owner: usize,
    delimiter: String,
    strip_tabs: bool,
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    depth: usize,
    /// Number of open `(` around the current position.
    parens: usize,
    next_id: usize,
    commands: Vec<Command>,
    /// Id of each command, to attach a heredoc body read after the command.
    ids: Vec<usize>,
    pending: Vec<Heredoc>,
    /// Heredoc bodies read before their command was finished.
    orphans: Vec<(usize, String)>,
    partial: bool,
    /// The subshells around the current position, outermost first.
    subshells: Vec<usize>,
    next_subshell: usize,
    in_value: bool,
}

impl Parser {
    fn new(text: &str, depth: usize) -> Parser {
        Parser {
            chars: text.chars().collect(),
            pos: 0,
            depth,
            parens: 0,
            next_id: 0,
            commands: Vec::new(),
            ids: Vec::new(),
            pending: Vec::new(),
            orphans: Vec::new(),
            partial: false,
            subshells: Vec::new(),
            next_subshell: 0,
            in_value: false,
        }
    }

    fn run(&mut self) {
        self.list(End::Text);
        if !self.pending.is_empty() {
            self.partial = true;
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(i, c)| self.peek_at(i) == Some(c))
    }

    /// The reserved word is at the position and ends there.
    fn at_reserved(&self, word: &str) -> bool {
        self.starts_with(word)
            && matches!(
                self.peek_at(word.chars().count()),
                None | Some(' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | ')' | '<' | '>')
            )
    }

    fn give_up(&mut self) {
        self.partial = true;
        self.pos = self.chars.len();
    }

    /// Skips blanks, line continuations and comments, then peeks.
    fn skip_blanks(&mut self) -> Option<char> {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r') => self.pos += 1,
                Some('\\') if self.peek_at(1) == Some('\n') => self.pos += 2,
                Some('#') => {
                    while !matches!(self.peek(), None | Some('\n')) {
                        self.pos += 1;
                    }
                }
                other => return other,
            }
        }
    }

    fn list(&mut self, end: End) {
        if self.depth >= MAX_DEPTH {
            self.give_up();
            return;
        }
        self.depth += 1;
        while let Some(c) = self.skip_blanks() {
            match c {
                '\n' => self.newline(),
                ')' if self.parens > 0 => break,
                ')' => {
                    self.partial = true;
                    self.pos += 1;
                }
                ';' if end == End::Case && matches!(self.peek_at(1), Some(';' | '&')) => break,
                ';' | '&' | '|' => self.pos += 1,
                _ if end == End::Brace && self.at_reserved("}") => break,
                _ if end == End::Case && self.at_reserved("esac") => break,
                _ => {
                    let start = self.pos;
                    self.command();
                    if self.pos == start {
                        self.partial = true;
                        self.pos += 1;
                    }
                }
            }
        }
        self.depth -= 1;
    }

    fn newline(&mut self) {
        self.pos += 1;
        self.read_heredocs();
    }

    fn read_heredocs(&mut self) {
        for doc in std::mem::take(&mut self.pending) {
            let mut body = String::new();
            let mut closed = false;
            while self.pos < self.chars.len() {
                let mut end = self.pos;
                while end < self.chars.len() && self.chars[end] != '\n' {
                    end += 1;
                }
                let mut start = self.pos;
                if doc.strip_tabs {
                    while start < end && self.chars[start] == '\t' {
                        start += 1;
                    }
                }
                let line: String = self.chars[start..end].iter().collect();
                let line = line.trim_end_matches('\r');
                if line == doc.delimiter {
                    self.pos = (end + 1).min(self.chars.len());
                    closed = true;
                    break;
                }
                // Bash also ends the body at `EOF)` inside `$( ... )`.
                if self.parens > 0
                    && line
                        .strip_prefix(doc.delimiter.as_str())
                        .is_some_and(|rest| rest.trim_start().starts_with(')'))
                {
                    self.pos = start + doc.delimiter.chars().count();
                    closed = true;
                    break;
                }
                body.push_str(line);
                body.push('\n');
                self.pos = (end + 1).min(self.chars.len());
            }
            if !closed {
                self.partial = true;
            }
            match self.ids.iter().position(|&id| id == doc.owner) {
                Some(i) => add_heredoc(&mut self.commands[i].heredoc, &body),
                None => self.orphans.push((doc.owner, body)),
            }
        }
    }

    fn command(&mut self) {
        let id = self.next_id;
        self.next_id += 1;
        let slot = self.commands.len();
        let mut words: Vec<Word> = Vec::new();
        let mut writes: Vec<String> = Vec::new();
        // After `for` and `select`, the words are a list of values.
        let mut skip_words = false;
        // After `function`, the next word is a name.
        let mut skip_name = false;
        while let Some(c) = self.skip_blanks() {
            let first = words.is_empty() && !skip_words;
            match c {
                '\n' | ';' | '|' | ')' => break,
                '&' if self.peek_at(1) != Some('>') => break,
                '&' => writes.extend(self.redirect(id)),
                '<' | '>' if self.peek_at(1) != Some('(') => writes.extend(self.redirect(id)),
                '(' if self.peek_at(1) == Some('(') && (first || skip_words) => {
                    self.raw_balanced();
                }
                '(' if first => self.group(End::Paren),
                '(' if words.len() == 1 && self.next_after_blanks(1) == Some(')') => {
                    // A function definition: `name() { ...; }`.
                    while self.peek() != Some(')') {
                        self.pos += 1;
                    }
                    self.pos += 1;
                    words.clear();
                }
                '(' => {
                    self.partial = true;
                    self.pos += 1;
                }
                '{' if first && self.at_reserved("{") => self.group(End::Brace),
                _ => {
                    let start = self.pos;
                    let word = self.word();
                    if self.pos == start {
                        self.partial = true;
                        self.pos += 1;
                        continue;
                    }
                    let is_fd = word.plain
                        && word.text.chars().all(|c| c.is_ascii_digit())
                        && matches!(self.peek(), Some('<' | '>'));
                    if is_fd || skip_words {
                        continue;
                    }
                    if skip_name {
                        skip_name = false;
                        continue;
                    }
                    if first && word.plain {
                        match word.text.as_str() {
                            "if" | "then" | "else" | "elif" | "fi" | "do" | "done" | "while"
                            | "until" | "!" | "}" | "esac" | "in" | "coproc" => continue,
                            "for" | "select" => {
                                skip_words = true;
                                continue;
                            }
                            "function" => {
                                skip_name = true;
                                continue;
                            }
                            "case" => {
                                self.case();
                                continue;
                            }
                            _ => {}
                        }
                    }
                    words.push(word);
                }
            }
        }
        self.finish(slot, id, words, writes);
    }

    fn next_after_blanks(&self, mut offset: usize) -> Option<char> {
        while matches!(self.peek_at(offset), Some(' ' | '\t')) {
            offset += 1;
        }
        self.peek_at(offset)
    }

    fn finish(&mut self, slot: usize, id: usize, words: Vec<Word>, writes: Vec<String>) {
        let mut heredoc = None;
        self.orphans.retain(|(owner, body)| {
            if *owner == id {
                add_heredoc(&mut heredoc, body);
            }
            *owner != id
        });
        let start = strip_wrappers(&words);
        if start >= words.len() {
            return;
        }
        let assigns = words[..start]
            .iter()
            .filter(|w| w.assign)
            .map(|w| w.text.clone())
            .collect();
        let mut texts = Vec::new();
        let mut quoted = Vec::new();
        let mut expanded = Vec::new();
        let mut home = Vec::new();
        for word in words.into_iter().skip(start) {
            texts.push(word.text);
            expanded.push(word.expanded);
            home.push(word.home);
            quoted.push(word.quoted);
        }
        let words = texts;
        let script = shell_script(&words).map(str::to_owned);
        self.commands.insert(
            slot,
            Command {
                words,
                heredoc,
                writes,
                expanded,
                home,
                subshells: self.subshells.clone(),
                in_value: self.in_value,
                assigns,
                quoted,
            },
        );
        self.ids.insert(slot, id);
        if let Some(script) = script {
            self.sub_parse(&script, false);
        }
    }

    /// Reads text that is code of its own, like a backtick or `bash -c`.
    fn sub_parse(&mut self, text: &str, value: bool) {
        let mut sub = Parser::new(text, self.depth + 1);
        sub.subshells = self.subshells.clone();
        sub.subshells.push(self.next_subshell);
        sub.next_subshell = self.next_subshell + 1;
        sub.in_value = self.in_value || value;
        sub.run();
        self.next_subshell = sub.next_subshell;
        self.partial |= sub.partial;
        // These commands are complete, so no heredoc must find them.
        self.ids
            .extend(std::iter::repeat_n(usize::MAX, sub.commands.len()));
        self.commands.extend(sub.commands);
    }

    /// Reads `( ... )` or `{ ...; }` from its opening character.
    fn group(&mut self, end: End) {
        self.pos += 1;
        let close = if end == End::Paren {
            self.parens += 1;
            self.subshells.push(self.next_subshell);
            self.next_subshell += 1;
            ')'
        } else {
            '}'
        };
        self.list(end);
        if end == End::Paren {
            self.parens -= 1;
            self.subshells.pop();
        }
        if self.peek() == Some(close) {
            self.pos += 1;
        } else {
            self.partial = true;
        }
    }

    /// Reads `case WORD in PATTERN) LIST ;; ... esac` after `case`.
    fn case(&mut self) {
        loop {
            match self.skip_blanks() {
                None | Some(';' | '&' | '|' | ')' | '(' | '<' | '>') => {
                    self.partial = true;
                    return;
                }
                Some('\n') => self.newline(),
                Some(_) if self.at_reserved("in") => {
                    self.pos += 2;
                    break;
                }
                Some(_) => self.skip_word(),
            }
        }
        loop {
            match self.skip_blanks() {
                None => {
                    self.partial = true;
                    return;
                }
                Some('\n') => self.newline(),
                Some(_) if self.at_reserved("esac") => {
                    self.pos += 4;
                    return;
                }
                Some(c) => {
                    if c == '(' {
                        self.pos += 1;
                    }
                    loop {
                        match self.skip_blanks() {
                            None | Some('\n' | ';' | '&' | '(' | '<' | '>') => {
                                self.partial = true;
                                return;
                            }
                            Some(')') => {
                                self.pos += 1;
                                break;
                            }
                            Some('|') => self.pos += 1,
                            Some(_) => self.skip_word(),
                        }
                    }
                    self.list(End::Case);
                    if self.starts_with(";;&") {
                        self.pos += 3;
                    } else if self.starts_with(";;") || self.starts_with(";&") {
                        self.pos += 2;
                    } else if !self.at_reserved("esac") {
                        self.partial = true;
                        return;
                    }
                }
            }
        }
    }

    fn skip_word(&mut self) {
        let start = self.pos;
        self.word();
        if self.pos == start {
            self.partial = true;
            self.pos += 1;
        }
    }

    /// Reads one redirection, and gives its target when it sends the output
    /// to a file.
    fn redirect(&mut self, owner: usize) -> Option<String> {
        const OPERATORS: [&str; 12] = [
            "<<<", "<<-", "<<", "<>", "<&", "<", "&>>", "&>", ">>", ">&", ">|", ">",
        ];
        let Some(op) = OPERATORS.into_iter().find(|op| self.starts_with(op)) else {
            self.partial = true;
            self.pos += 1;
            return None;
        };
        self.pos += op.len();
        match self.skip_blanks() {
            None | Some('\n' | ';' | '|' | '&' | ')' | '(') => {
                self.partial = true;
                return None;
            }
            Some('<' | '>') if self.peek_at(1) != Some('(') => {
                self.partial = true;
                return None;
            }
            _ => {}
        }
        let target = self.word();
        match op {
            "<<" | "<<-" => {
                self.pending.push(Heredoc {
                    owner,
                    delimiter: target.text,
                    strip_tabs: op == "<<-",
                });
                None
            }
            ">" | ">>" | ">|" | "&>" | "&>>" => Some(target.text),
            _ => None,
        }
    }

    fn word(&mut self) -> Word {
        let mut text = String::new();
        let mut plain = true;
        let mut assign = false;
        let mut expanded = false;
        // The text so far can be a variable name.
        let quoted = matches!(self.peek(), Some('\'' | '"'));
        let mut name = true;
        // A home folder as `$HOME` counts as an expansion, as before, but
        // not as one that hides the value.
        let home = self.home(&mut text);
        if let Some((dollar, rest)) = home {
            name = false;
            plain &= !dollar;
            expanded = rest;
        }
        while let Some(c) = self.peek() {
            match c {
                ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | ')' => break,
                '<' | '>' if text.is_empty() && plain && self.peek_at(1) == Some('(') => {
                    self.pos += 1;
                    // The value is a path such as `/dev/fd/63`.
                    let (value, _) = self.substitution();
                    text.push_str(&value);
                    plain = false;
                    expanded = true;
                }
                '<' | '>' => break,
                '(' if assign && text.ends_with('=') => {
                    let value = self.raw_balanced();
                    text.push_str(&value);
                    plain = false;
                }
                '(' => break,
                '\'' => {
                    self.pos += 1;
                    self.single_quoted(&mut text);
                    plain = false;
                }
                '"' => {
                    self.pos += 1;
                    expanded |= self.double_quoted(&mut text);
                    plain = false;
                }
                '\\' => {
                    self.pos += 1;
                    match self.peek() {
                        Some('\n') => self.pos += 1,
                        Some(c) => {
                            text.push(c);
                            self.pos += 1;
                            plain = false;
                        }
                        None => {}
                    }
                }
                '$' => {
                    expanded |= self.dollar(&mut text, false);
                    plain = false;
                }
                '`' => {
                    self.pos += 1;
                    let value = self.backtick(false);
                    text.push_str(&value);
                    plain = false;
                    expanded = true;
                }
                '=' if name && !assign && !text.is_empty() => {
                    assign = true;
                    text.push(c);
                    self.pos += 1;
                }
                '+' if name && !assign && !text.is_empty() && self.peek_at(1) == Some('=') => {
                    assign = true;
                    text.push_str("+=");
                    self.pos += 2;
                }
                _ => {
                    name &= c == '_'
                        || c.is_ascii_alphabetic()
                        || (!text.is_empty() && c.is_ascii_digit());
                    text.push(c);
                    self.pos += 1;
                }
            }
            if !plain && !assign {
                name = false;
            }
        }
        let (home, expanded) = match home {
            Some((dollar, _)) => (!expanded, expanded || dollar),
            None => (false, expanded),
        };
        Word {
            text,
            plain,
            assign,
            quoted,
            expanded,
            home,
        }
    }

    /// Reads the home folder at the start of a word: `~` without quotes and
    /// before `/` or the end of the word, or `$HOME` or `${HOME}`, also in
    /// double quotes. Gives whether it is a variable and whether the rest of
    /// the quotes holds an expansion, or `None`.
    fn home(&mut self, text: &mut String) -> Option<(bool, bool)> {
        let ends = |c: Option<char>| {
            c.is_none_or(|c| {
                matches!(
                    c,
                    '/' | ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | ')' | '<' | '>'
                )
            })
        };
        if self.peek() == Some('~') && ends(self.peek_at(1)) {
            text.push('~');
            self.pos += 1;
            return Some((false, false));
        }
        let quoted = self.peek() == Some('"');
        let start = self.pos + usize::from(quoted);
        let starts_with = |word: &str| {
            word.chars()
                .enumerate()
                .all(|(at, c)| self.chars.get(start + at) == Some(&c))
        };
        let name = if starts_with("${HOME}") {
            "${HOME}"
        } else if starts_with("$HOME")
            && !self
                .chars
                .get(start + 5)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            "$HOME"
        } else {
            return None;
        };
        text.push_str(name);
        self.pos = start + name.len();
        let rest = quoted && self.double_quoted(text);
        Some((true, rest))
    }

    fn single_quoted(&mut self, text: &mut String) {
        loop {
            match self.peek() {
                None => {
                    self.partial = true;
                    return;
                }
                Some('\'') => {
                    self.pos += 1;
                    return;
                }
                Some(c) => {
                    text.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    /// Reads `$'...'` after the opening quote.
    fn ansi_quoted(&mut self, text: &mut String) {
        loop {
            match self.peek() {
                None => {
                    self.partial = true;
                    return;
                }
                Some('\'') => {
                    self.pos += 1;
                    return;
                }
                Some('\\') => {
                    let escaped = match self.peek_at(1) {
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some('r') => '\r',
                        Some(c @ ('\\' | '\'' | '"')) => c,
                        _ => {
                            text.push('\\');
                            self.pos += 1;
                            continue;
                        }
                    };
                    text.push(escaped);
                    self.pos += 2;
                }
                Some(c) => {
                    text.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    /// Reads `"..."` after the opening quote, and tells whether it holds an
    /// expansion.
    fn double_quoted(&mut self, text: &mut String) -> bool {
        let mut expanded = false;
        loop {
            match self.peek() {
                None => {
                    self.partial = true;
                    return expanded;
                }
                Some('"') => {
                    self.pos += 1;
                    return expanded;
                }
                Some('\\') => match self.peek_at(1) {
                    Some('\n') => self.pos += 2,
                    Some(c @ ('$' | '`' | '"' | '\\')) => {
                        text.push(c);
                        self.pos += 2;
                    }
                    _ => {
                        text.push('\\');
                        self.pos += 1;
                    }
                },
                Some('$') => expanded |= self.dollar(text, true),
                Some('`') => {
                    self.pos += 1;
                    let value = self.backtick(true);
                    text.push_str(&value);
                    expanded = true;
                }
                Some(c) => {
                    text.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    /// Reads what starts with `$`, and tells whether it is an expansion.
    fn dollar(&mut self, text: &mut String, quoted: bool) -> bool {
        match self.peek_at(1) {
            Some('(') if self.peek_at(2) == Some('(') => {
                self.pos += 1;
                text.push('$');
                let value = self.raw_balanced();
                text.push_str(&value);
                true
            }
            Some('(') => {
                self.pos += 1;
                let (value, expanded) = self.substitution();
                text.push_str(&value);
                expanded
            }
            Some('{') => {
                self.pos += 1;
                text.push('$');
                let value = self.raw_balanced();
                text.push_str(&value);
                true
            }
            Some('\'') if !quoted => {
                self.pos += 2;
                self.ansi_quoted(text);
                false
            }
            // `$"..."`: the caller reads the double quotes next.
            Some('"') if !quoted => {
                self.pos += 1;
                false
            }
            next => {
                text.push('$');
                self.pos += 1;
                // The name of the variable is read next as plain text.
                next.is_some_and(|c| c.is_ascii_alphanumeric() || "_@*#?$!-".contains(c))
            }
        }
    }

    /// Reads `$( ... )`, `<( ... )` or `>( ... )` from the `(`, and gives the
    /// value of the word and whether this value is not known.
    fn substitution(&mut self) -> (String, bool) {
        let start = self.pos - 1;
        let first = self.commands.len();
        let outer = self.in_value;
        self.in_value = true;
        self.group(End::Paren);
        self.in_value = outer;
        // Claude writes commit messages as `"$(cat <<'EOF' ... EOF)"`.
        if self.commands.len() == first + 1 && self.commands[first].words == ["cat"] {
            if let Some(body) = &self.commands[first].heredoc {
                return (body.trim_end_matches('\n').to_string(), false);
            }
        }
        (self.chars[start..self.pos].iter().collect(), true)
    }

    /// Reads a backtick substitution after the opening backtick, gives its
    /// source text, and reads its commands.
    fn backtick(&mut self, quoted: bool) -> String {
        let start = self.pos - 1;
        let mut inner = String::new();
        loop {
            match self.peek() {
                None => {
                    self.partial = true;
                    break;
                }
                Some('`') => {
                    self.pos += 1;
                    break;
                }
                Some('\\') => match self.peek_at(1) {
                    Some(c @ ('`' | '$' | '\\')) => {
                        inner.push(c);
                        self.pos += 2;
                    }
                    Some('"') if quoted => {
                        inner.push('"');
                        self.pos += 2;
                    }
                    _ => {
                        inner.push('\\');
                        self.pos += 1;
                    }
                },
                Some(c) => {
                    inner.push(c);
                    self.pos += 1;
                }
            }
        }
        self.sub_parse(&inner, true);
        self.chars[start..self.pos].iter().collect()
    }

    /// Reads `( ... )` or `{ ... }` as text from its opening character, for
    /// arithmetic, `${ ... }` and arrays, which hold no command.
    fn raw_balanced(&mut self) -> String {
        let start = self.pos;
        let (open, close) = if self.peek() == Some('{') {
            ('{', '}')
        } else {
            ('(', ')')
        };
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            self.pos += 1;
            match c {
                '\\' => self.pos = (self.pos + 1).min(self.chars.len()),
                '\'' | '"' => {
                    while self.peek().is_some_and(|q| q != c) {
                        if c == '"' && self.peek() == Some('\\') {
                            self.pos += 1;
                        }
                        self.pos = (self.pos + 1).min(self.chars.len());
                    }
                    self.pos = (self.pos + 1).min(self.chars.len());
                }
                c if c == open => depth += 1,
                c if c == close => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return self.chars[start..self.pos].iter().collect();
                    }
                }
                _ => {}
            }
        }
        self.partial = true;
        self.chars[start..].iter().collect()
    }
}

fn add_heredoc(heredoc: &mut Option<String>, body: &str) {
    heredoc.get_or_insert_with(String::new).push_str(body);
}

/// Gives the index of the first word after assignments and wrappers.
fn strip_wrappers(words: &[Word]) -> usize {
    let mut i = 0;
    loop {
        while words.get(i).is_some_and(|w| w.assign) {
            i += 1;
        }
        let Some(word) = words.get(i) else {
            return i;
        };
        i = match word.text.as_str() {
            "sudo" => skip_options(words, i + 1, "ugCDprtTU"),
            "env" => skip_options(words, i + 1, "uCSP"),
            "command" => {
                // `command -v x` only looks for `x`, it does not run it.
                let looks_only = words[i + 1..]
                    .iter()
                    .take_while(|w| w.text.starts_with('-') && w.text != "--")
                    .any(|w| w.text.contains(['v', 'V']));
                if looks_only {
                    return i;
                }
                skip_options(words, i + 1, "")
            }
            "time" => skip_options(words, i + 1, "fo"),
            "nohup" => skip_options(words, i + 1, ""),
            "exec" => skip_options(words, i + 1, "a"),
            _ => return i,
        };
    }
}

/// Skips the options of a wrapper. `with_value` lists the letters of the
/// options that take the next word as their value.
fn skip_options(words: &[Word], mut i: usize, with_value: &str) -> usize {
    while let Some(word) = words.get(i) {
        let text = word.text.as_str();
        if text == "--" {
            return i + 1;
        }
        if text == "-" || text.starts_with("--") {
            i += 1;
            continue;
        }
        let Some(letters) = text.strip_prefix('-').filter(|l| !l.is_empty()) else {
            return i;
        };
        // A value letter at the end takes the next word, else the value is
        // attached, like `-uroot`.
        let value_next = letters
            .char_indices()
            .find(|(_, c)| with_value.contains(*c))
            .is_some_and(|(k, c)| k + c.len_utf8() == letters.len());
        i += if value_next { 2 } else { 1 };
    }
    i
}

/// Gives the index of the subcommand of a `git` command, after the options
/// of git itself, like `git -C ../web push`. `None` when the program is not
/// git. The index can be past the end when there is no subcommand.
pub fn git_subcommand(words: &[String]) -> Option<usize> {
    if words.first()?.rsplit('/').next() != Some("git") {
        return None;
    }
    let mut i = 1;
    while let Some(word) = words.get(i).filter(|w| w.starts_with('-')) {
        // The options that take the next word as their value. `--exec-path`
        // takes one only with `=`, and the form with `=` is a single word.
        let value_next = matches!(
            word.as_str(),
            "-C" | "-c"
                | "--git-dir"
                | "--work-tree"
                | "--namespace"
                | "--super-prefix"
                | "--config-env"
                | "--attr-source"
        );
        i += if value_next { 2 } else { 1 };
    }
    Some(i)
}

/// Gives the command string of `bash -c`, `sh -c` or `zsh -c`.
fn shell_script(words: &[String]) -> Option<&str> {
    let name = words.first()?.rsplit('/').next()?;
    if !matches!(name, "bash" | "sh" | "zsh") {
        return None;
    }
    let mut has_c = false;
    let mut rest = words[1..].iter();
    while let Some(word) = rest.next() {
        match word.as_str() {
            "--" | "-" => return rest.next().filter(|_| has_c).map(String::as_str),
            "-o" | "+o" | "-O" | "+O" | "--rcfile" | "--init-file" => {
                rest.next();
            }
            w if w.starts_with("--") => {}
            w if w.len() > 1 && w.starts_with('-') => has_c |= w.contains('c'),
            w if w.len() > 1 && w.starts_with('+') => {}
            w => return has_c.then_some(w),
        }
    }
    None
}

#[cfg(test)]
mod tests;
