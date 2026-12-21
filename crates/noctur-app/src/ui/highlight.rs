//! Colours for YAML and for a PAC script, in the colours of 1.5's editor (Monaco's own dark and light
//! themes). A line is coloured on its own, as the editor asks for one line at a time.

use std::ops::Range;

use iced::Color;
use iced::advanced::text::Highlighter;

use crate::editor::Kind;
use crate::ui::look::rgb;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub kind: Kind,
    pub dark: bool,
    /// For the changes view: each line kept, removed or added, coloured whole.
    pub changes: Option<std::sync::Arc<Vec<crate::editor::Change>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Key,
    Text,
    Number,
    Word,
    Comment,
    Mark,
}

impl Token {
    fn color(self, dark: bool) -> Color {
        rgb(match (self, dark) {
            (Token::Key, true) => 0x4ec9b0,
            (Token::Text, true) => 0xce9178,
            (Token::Number, true) => 0xb5cea8,
            (Token::Word, true) => 0x569cd6,
            (Token::Comment, true) => 0x6a9955,
            (Token::Mark, true) => 0xd4d4d4,
            (Token::Key, false) => 0x267f99,
            (Token::Text, false) => 0x0451a5,
            (Token::Number, false) => 0x098658,
            (Token::Word, false) => 0x0000ff,
            (Token::Comment, false) => 0x008000,
            (Token::Mark, false) => 0x000000,
        })
    }
}

pub struct Colours {
    settings: Settings,
    line: usize,
}

impl Highlighter for Colours {
    type Settings = Settings;
    type Highlight = Color;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Color)>;

    fn new(settings: &Settings) -> Self {
        Colours { settings: settings.clone(), line: 0 }
    }

    fn update(&mut self, settings: &Settings) {
        self.settings = settings.clone();
        self.line = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.line = self.line.min(line);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let at = self.line;
        self.line += 1;
        if let Some(changes) = &self.settings.changes {
            use crate::editor::Change;
            let color = match changes.get(at) {
                Some(Change::Removed) => Some(rgb(if self.settings.dark { 0xf47067 } else { 0xcf222e })),
                Some(Change::Added) => Some(rgb(if self.settings.dark { 0x57ab5a } else { 0x1a7f37 })),
                _ => None,
            };
            return color.map(|color| (0..line.len(), color)).into_iter().collect::<Vec<_>>().into_iter();
        }
        let tokens = match self.settings.kind {
            Kind::Yaml => yaml(line),
            Kind::Script => script(line),
            Kind::Text => Vec::new(),
        };
        let dark = self.settings.dark;
        // Brackets in Monaco's three colours by how deep they are, as its bracket pairs show them.
        let pairs: [u32; 3] =
            if dark { [0xffd700, 0xda70d6, 0x179fff] } else { [0x0431fa, 0x319331, 0x7b3814] };
        let mut depth = 0usize;
        let bytes = line.as_bytes();
        tokens
            .into_iter()
            .map(|(range, token)| {
                let color = match (token, bytes.get(range.start)) {
                    (Token::Mark, Some(b'{' | b'[' | b'(')) => {
                        depth += 1;
                        rgb(pairs[(depth - 1) % 3])
                    }
                    (Token::Mark, Some(b'}' | b']' | b')')) if depth > 0 => {
                        depth -= 1;
                        rgb(pairs[depth % 3])
                    }
                    _ => token.color(dark),
                };
                (range, color)
            })
            .collect::<Vec<_>>()
            .into_iter()
    }

    fn current_line(&self) -> usize {
        self.line
    }
}

fn scalar(word: &str) -> Token {
    let number =
        word.parse::<f64>().is_ok() || word.starts_with("0x") && i64::from_str_radix(&word[2..], 16).is_ok();
    match word {
        _ if number => Token::Number,
        "true" | "false" | "True" | "False" | "TRUE" | "FALSE" | "null" | "Null" | "NULL" | "~" | "yes"
        | "no" => Token::Word,
        _ => Token::Text,
    }
}

/// The end of a quoted text that starts at `start`, past its closing quote.
fn quoted(line: &str, start: usize) -> usize {
    let bytes = line.as_bytes();
    let quote = bytes[start];
    let mut at = start + 1;
    while at < bytes.len() {
        if bytes[at] == b'\\' && quote == b'"' {
            at += 2;
            continue;
        }
        if bytes[at] == quote {
            // '' inside single quotes is a quote.
            if quote == b'\'' && bytes.get(at + 1) == Some(&b'\'') {
                at += 2;
                continue;
            }
            return at + 1;
        }
        at += 1;
    }
    bytes.len()
}

/// A line of YAML: list marks, a key, and a value, which may be a flow list or mapping.
fn yaml(line: &str) -> Vec<(Range<usize>, Token)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut at = 0;
    let skip_spaces = |at: &mut usize| {
        while *at < bytes.len() && bytes[*at] == b' ' {
            *at += 1;
        }
    };
    skip_spaces(&mut at);
    while at < bytes.len() && bytes[at] == b'-' && (at + 1 == bytes.len() || bytes[at + 1] == b' ') {
        out.push((at..at + 1, Token::Mark));
        at += 1;
        skip_spaces(&mut at);
    }
    if at < bytes.len() && bytes[at] == b'#' {
        out.push((at..bytes.len(), Token::Comment));
        return out;
    }
    // A key: text before ": " or a final ":".
    let key_end = if at < bytes.len() && (bytes[at] == b'"' || bytes[at] == b'\'') {
        let end = quoted(line, at);
        (bytes.get(end) == Some(&b':')).then_some(end)
    } else {
        line[at..]
            .find(": ")
            .map(|found| at + found)
            .or_else(|| line.ends_with(':').then(|| line.len() - 1))
            .filter(|end| !line[at..*end].contains(['{', '[', '"', '\'', '#']))
    };
    if let Some(end) = key_end
        && end > at
    {
        out.push((at..end, Token::Key));
        out.push((end..end + 1, Token::Mark));
        at = end + 1;
    }
    flow(line, at, &mut out);
    out
}

/// A value, plain or in a flow list or mapping, from `at` to the end of the line.
fn flow(line: &str, mut at: usize, out: &mut Vec<(Range<usize>, Token)>) {
    let bytes = line.as_bytes();
    while at < bytes.len() {
        match bytes[at] {
            b' ' | b'\t' => at += 1,
            b'#' if at == 0 || bytes[at - 1] == b' ' => {
                out.push((at..bytes.len(), Token::Comment));
                return;
            }
            b'"' | b'\'' => {
                let end = quoted(line, at);
                let token = if bytes.get(end) == Some(&b':') { Token::Key } else { Token::Text };
                out.push((at..end, token));
                at = end;
            }
            b'{' | b'}' | b'[' | b']' | b',' | b':' | b'|' | b'>' | b'&' | b'*' | b'!' => {
                out.push((at..at + 1, Token::Mark));
                at += 1;
            }
            _ => {
                let start = at;
                // A plain value runs to the end of the line, or to the next mark inside a flow.
                let inside = out
                    .iter()
                    .any(|(range, token)| *token == Token::Mark && matches!(bytes[range.start], b'{' | b'['));
                while at < bytes.len() {
                    let c = bytes[at];
                    if inside && matches!(c, b',' | b'}' | b']') {
                        break;
                    }
                    if c == b':' && (at + 1 == bytes.len() || bytes[at + 1] == b' ') {
                        break;
                    }
                    if c == b'#' && bytes[at - 1] == b' ' {
                        break;
                    }
                    at += 1;
                }
                let word = line[start..at].trim_end();
                let end = start + word.len();
                let token = if bytes.get(at) == Some(&b':') { Token::Key } else { scalar(word) };
                if end > start {
                    out.push((start..end, token));
                }
            }
        }
    }
}

const KEYWORDS: [&str; 24] = [
    "function",
    "return",
    "var",
    "let",
    "const",
    "if",
    "else",
    "for",
    "while",
    "do",
    "switch",
    "case",
    "break",
    "continue",
    "new",
    "typeof",
    "in",
    "of",
    "true",
    "false",
    "null",
    "undefined",
    "this",
    "default",
];

/// A line of a PAC script, which is JavaScript.
fn script(line: &str) -> Vec<(Range<usize>, Token)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let c = bytes[at];
        if c == b'/' && bytes.get(at + 1) == Some(&b'/') {
            out.push((at..bytes.len(), Token::Comment));
            break;
        }
        if c == b'/' && bytes.get(at + 1) == Some(&b'*') {
            let end = line[at + 2..].find("*/").map_or(bytes.len(), |found| at + 2 + found + 2);
            out.push((at..end, Token::Comment));
            at = end;
        } else if matches!(c, b'"' | b'\'' | b'`') {
            let end = quoted(line, at);
            out.push((at..end, Token::Text));
            at = end;
        } else if c.is_ascii_alphanumeric() || c == b'_' || c == b'$' {
            let start = at;
            while at < bytes.len()
                && (bytes[at].is_ascii_alphanumeric() || matches!(bytes[at], b'_' | b'$' | b'.'))
            {
                at += 1;
            }
            let word = &line[start..at];
            if word.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                out.push((start..at, Token::Number));
            } else if KEYWORDS.contains(&word) {
                out.push((start..at, Token::Word));
            }
        } else {
            at += line[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(line: &str) -> Vec<(&str, Token)> {
        yaml(line)
            .into_iter()
            .map(|(range, token)| (&line[range], token))
            .filter(|(_, token)| *token != Token::Mark)
            .collect()
    }

    // Guards against colours that read the line wrongly: a key, a list item's key, a comment after a
    // value, a number and a quoted text with a colon in it.
    #[test]
    fn yaml_lines_are_split_into_their_parts() {
        assert_eq!(
            tokens("mixed-port: 7890 # the port"),
            [("mixed-port", Token::Key), ("7890", Token::Number), ("# the port", Token::Comment)]
        );
        assert_eq!(tokens("  - name: \"a: b\""), [("name", Token::Key), ("\"a: b\"", Token::Text)]);
        assert_eq!(
            tokens("  - DOMAIN-SUFFIX,example.com,DIRECT"),
            [("DOMAIN-SUFFIX,example.com,DIRECT", Token::Text)]
        );
        assert_eq!(
            tokens("tun: {enable: true}"),
            [("tun", Token::Key), ("enable", Token::Key), ("true", Token::Word)]
        );
    }
}
