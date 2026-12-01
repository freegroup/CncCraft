//! JavaScript cut into words, for the colours and the suggestions. Just enough of it: nothing here
//! decides what a plugin does, the engine does that.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Comment,
    Text,
    Number,
    Keyword,
    Name,
    Sign,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub kind: Kind,
    pub at: Range<usize>,
    /// A comment or text that is not closed: the caret right behind it is still inside.
    pub open: bool,
}

pub const KEYWORDS: &[&str] = &["break", "case", "const", "continue", "default", "else", "export", "false", "for", "function", "if", "in", "let", "new", "null", "of", "return", "switch", "this", "throw", "true", "typeof", "undefined", "while"];

pub fn words(text: &str) -> Vec<Word> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let start = text.len() - rest.len();
        let (kind, len, open) = if rest.starts_with("//") {
            (Kind::Comment, rest.find('\n').unwrap_or(rest.len()), true)
        } else if rest.starts_with("/*") {
            let end = rest[2..].find("*/").map(|i| i + 4);
            (Kind::Comment, end.unwrap_or(rest.len()), end.is_none())
        } else if matches!(c, '"' | '\'' | '`') {
            let (len, closed) = quoted(rest, c);
            (Kind::Text, len, !closed)
        } else if c.is_ascii_digit() || (c == '.' && rest[1..].starts_with(|d: char| d.is_ascii_digit())) {
            (Kind::Number, rest.find(|d: char| !(d.is_ascii_alphanumeric() || d == '.')).unwrap_or(rest.len()), false)
        } else if is_name(c) {
            let len = rest.find(|d| !is_name(d)).unwrap_or(rest.len());
            (if KEYWORDS.contains(&&rest[..len]) { Kind::Keyword } else { Kind::Name }, len, false)
        } else if c.is_whitespace() {
            rest = &rest[c.len_utf8()..];
            continue;
        } else {
            (Kind::Sign, c.len_utf8(), false)
        };
        out.push(Word { kind, at: start..start + len, open });
        rest = &rest[len..];
    }
    out
}

pub fn is_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// How long a text in quotes is, and whether it is closed. Only ` goes over several lines.
fn quoted(s: &str, quote: char) -> (usize, bool) {
    let mut escaped = false;
    for (i, c) in s.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '\n' if quote != '`' => return (i, false),
            c if c == quote => return (i + 1, true),
            _ => {}
        }
    }
    (s.len(), false)
}

/// The text in colours; nothing is added or left out.
pub fn highlight(text: &str, font: egui::FontId) -> egui::text::LayoutJob {
    use crate::theme;
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let mut put = |s: &str, color| job.append(s, 0.0, TextFormat { font_id: font.clone(), color, ..Default::default() });
    let mut done = 0;
    for w in words(text) {
        put(&text[done..w.at.start], theme::ink());
        let color = match w.kind {
            Kind::Comment => theme::gcode_comment(),
            Kind::Text => theme::gcode_placeholder(),
            Kind::Number => theme::gcode_num(),
            Kind::Keyword => theme::gcode_cmd(),
            Kind::Name if matches!(&text[w.at.clone()], "cad" | "pen" | "Math") => theme::icon_line(),
            Kind::Name | Kind::Sign => theme::ink(),
        };
        put(&text[w.at.clone()], color);
        done = w.at.end;
    }
    put(&text[done..], theme::ink());
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(Kind, &str)> {
        words(text).into_iter().map(|w| (w.kind, &text[w.at])).collect()
    }

    #[test]
    fn it_knows_comments_texts_numbers_and_names() {
        use Kind::*;
        assert_eq!(kinds("const a1 = 2.5e3; // \"x\"\n'it\\'s' /* 1\n2 */ `a\nb`"), [(Keyword, "const"), (Name, "a1"), (Sign, "="), (Number, "2.5e3"), (Sign, ";"), (Comment, "// \"x\""), (Text, "'it\\'s'"), (Comment, "/* 1\n2 */"), (Text, "`a\nb`")]);
        assert_eq!(kinds("größe.x"), [(Name, "größe"), (Sign, "."), (Name, "x")]);
    }

    #[test]
    fn colouring_keeps_every_character_whatever_is_typed() {
        crate::theme::apply(&egui::Context::default(), false);
        let sources = [cnc_plugins::library::TEMPLATE, "\"offen\nlet x", "/* offen", "`offen ${", "ä–→ 'x\\", ""];
        for text in sources {
            assert_eq!(highlight(text, egui::FontId::monospace(12.0)).text, text);
            // also at every place it may be cut off while it is typed
            for (i, _) in text.char_indices().step_by(7) {
                assert_eq!(highlight(&text[..i], egui::FontId::monospace(12.0)).text, &text[..i]);
            }
        }
    }
}
