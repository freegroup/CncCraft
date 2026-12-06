//! What to suggest while a plugin is typed, and the hint about the command the caret is in. Plain
//! functions of the text and the caret, so they are tested without a window.

use super::js::{is_name, words, Kind, Word, KEYWORDS};
use cnc_plugins::api::{self, Entry};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub insert: String,
    pub detail: String,
}

/// Suggestions, and what of the text the one taken replaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub replaces: Range<usize>,
    pub items: Vec<Item>,
}

const MATH: &[&str] = &["PI", "abs", "acos", "asin", "atan", "atan2", "ceil", "cos", "floor", "hypot", "max", "min", "pow", "random", "round", "sign", "sin", "sqrt", "tan", "trunc"];

/// A bracket that is open at the caret, and what stands before it: `params` before `params: {`,
/// `cad.polygon` before `cad.polygon(`.
struct Open {
    bracket: char,
    before: String,
}

fn open_at(text: &str, words: &[Word], caret: usize) -> Vec<Open> {
    let mut stack: Vec<Open> = vec![];
    let signs: Vec<&Word> = words.iter().filter(|w| w.kind != Kind::Comment && w.at.end <= caret).collect();
    for (i, w) in signs.iter().enumerate() {
        match &text[w.at.clone()] {
            c @ ("{" | "(" | "[") if w.kind == Kind::Sign => {
                // the name before it, past a colon; with the object it belongs to
                let mut k = i;
                let word = |k: usize| k.checked_sub(1).map(|j| &text[signs[j].at.clone()]);
                if word(k) == Some(":") {
                    k -= 1;
                }
                let mut before = word(k).filter(|s| s.starts_with(is_name)).unwrap_or_default().to_string();
                if !before.is_empty() && word(k - 1) == Some(".") && k >= 3 {
                    before = format!("{}.{before}", &text[signs[k - 3].at.clone()]);
                }
                stack.push(Open { bracket: c.chars().next().unwrap_or('('), before });
            }
            "}" | ")" | "]" if w.kind == Kind::Sign => drop(stack.pop()),
            _ => {}
        }
    }
    stack
}

/// The list at `caret`. `asked` when the person asked for it: then also with nothing typed yet.
pub fn propose(text: &str, caret: usize, asked: bool) -> Option<Proposal> {
    let all = words(text);
    let inside = all.iter().find(|w| w.at.start < caret && (caret < w.at.end || (w.open && caret == w.at.end)));
    let stack = open_at(text, &all, caret);
    if let Some(w) = inside.filter(|w| w.kind == Kind::Text) {
        // the one text with fixed values: what `type` may be
        let typed = text[w.at.start + 1..caret].to_string();
        let key = text[..w.at.start].trim_end().strip_suffix(':').map(|s| s.trim_end().ends_with("type"));
        if key != Some(true) || stack.len() < 2 {
            return None;
        }
        return finish(w.at.start + 1..caret, &typed, api::TYPES.iter().map(|e| entry(e, false)).collect());
    }
    if inside.is_some_and(|w| w.kind == Kind::Comment) {
        return None;
    }
    let start = text[..caret].rfind(|c| !is_name(c)).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
    let typed = &text[start..caret];
    if typed.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let replaces = start..caret;
    if let Some(before) = text[..start].strip_suffix('.') {
        let object = &before[before.rfind(|c| !is_name(c)).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8))..];
        let items = match object {
            "cad" => api::CAD.iter().map(|e| entry(e, false)).collect(),
            "pen" => api::PEN.iter().map(|e| entry(e, false)).collect(),
            "Math" => MATH.iter().map(|m| plain(m)).collect(),
            _ => return None,
        };
        return finish(replaces, typed, items);
    }
    // a key stands right behind its bracket or a comma
    let at_key = text[..start].trim_end().ends_with(['{', ',']) || {
        let last = all.iter().rfind(|w| w.kind != Kind::Comment && w.at.end <= start);
        last.is_some_and(|w| matches!(&text[w.at.clone()], "{" | ","))
    };
    if at_key && stack.last().is_some_and(|o| o.bracket == '{') {
        let names: Vec<&str> = stack.iter().map(|o| o.before.as_str()).collect();
        let keys = match names[..] {
            ["default"] => Some(api::PLUGIN),
            ["default", "params", _] => Some(api::PARAM),
            _ if names.iter().any(|n| matches!(*n, "cad.polygon" | "cad.polyline")) => Some(api::POINT),
            _ => None,
        };
        if let Some(keys) = keys {
            return finish(replaces, typed, keys.iter().map(|e| entry(e, true)).collect());
        }
    }
    if typed.is_empty() && !asked {
        return None;
    }
    // any name that is in the text already, and what is always there
    let mut names: Vec<&str> = all.iter().filter(|w| w.kind == Kind::Name && w.at != replaces).map(|w| &text[w.at.clone()]).chain(KEYWORDS.iter().copied()).chain(["Math", "cad", "pen"]).collect();
    names.sort();
    names.dedup();
    finish(replaces, typed, names.into_iter().map(plain).collect())
}

fn plain(name: &str) -> Item {
    Item { label: name.to_string(), insert: name.to_string(), detail: String::new() }
}

fn entry(e: &Entry, key: bool) -> Item {
    let function = e.signature.starts_with('(');
    let insert = if key && !function { format!("{}: ", e.name) } else { e.name.to_string() };
    Item { label: e.name.to_string(), insert, detail: format!("{}  {}", e.signature, t!(e.help)).trim().to_string() }
}

/// The entries that go with what is typed, those that start with it first. A list of just what is
/// there already is none.
fn finish(replaces: Range<usize>, typed: &str, items: Vec<Item>) -> Option<Proposal> {
    let low = typed.to_lowercase();
    let mut items: Vec<Item> = items.into_iter().filter(|i| i.label.to_lowercase().contains(&low)).collect();
    items.sort_by_key(|i| !i.label.to_lowercase().starts_with(&low));
    if items.is_empty() || (items.len() == 1 && items[0].label == typed) {
        return None;
    }
    Some(Proposal { replaces, items })
}

/// What the command is whose arguments are being typed.
pub fn hint(text: &str, caret: usize) -> Option<String> {
    let open = open_at(text, &words(text), caret);
    open.iter().rev().filter(|o| o.bracket == '(').find_map(|o| {
        let (object, name) = o.before.split_once('.')?;
        let list = match object {
            "cad" => api::CAD,
            "pen" => api::PEN,
            _ => return None,
        };
        list.iter().find(|e| e.name == name).map(|e| format!("{object}.{}{}   {}", e.name, e.signature, t!(e.help)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The labels proposed at the `|` in the text.
    fn at(text: &str) -> Vec<String> {
        let caret = text.find('|').expect("a caret");
        propose(&text.replace('|', ""), caret, false).map(|p| p.items.into_iter().map(|i| i.label).collect()).unwrap_or_default()
    }

    #[test]
    fn the_commands_of_cad_and_pen() {
        assert_eq!(at("draw(v, cad) { cad.|"), ["polygon", "polyline", "circle", "slot"]);
        assert_eq!(at("cad.polyl|"), ["polyline"]);
        assert_eq!(at("cad.line|"), ["polyline"], "any part of the name");
        assert!(at("pen.|").contains(&"rrect".to_string()));
        assert_eq!(at("Math.sq|"), ["sqrt"]);
        assert!(at("other.|").is_empty() && at("cad.polygon|").is_empty(), "nothing to add");
    }

    #[test]
    fn the_keys_that_fit_where_the_caret_is() {
        assert_eq!(at("export default { |"), ["name", "help", "params", "icon", "draw"]);
        assert_eq!(at("export default {\n  name: \"x\",\n  // params {\n  pa|"), ["params"]);
        assert_eq!(at("export default { params: { width: { la|"), ["label"]);
        assert_eq!(at("export default { params: { width: { label: \"B\", m|"), ["min", "max", "number"].into_iter().filter(|n| *n != "number").collect::<Vec<_>>());
        assert_eq!(at("export default { params: { a: { min: 1 }, b: { def|"), ["default"]);
        assert_eq!(at("cad.polygon(\"a\", [[0, 0], { x: 1, te|"), ["tension"]);
    }

    #[test]
    fn the_types_of_a_field() {
        assert_eq!(at("export default { params: { a: { type: \"leng|\" } } }"), ["length"]);
        assert_eq!(at("export default { params: { a: { type: \"|").len(), 7);
        assert!(at("export default { params: { a: { label: \"le|\" } } }").is_empty(), "other texts are free");
    }

    #[test]
    fn names_from_the_text_and_nothing_in_comments_texts_or_numbers() {
        assert_eq!(at("const radius = 5; ra|"), ["radius"]);
        assert!(at("const radius = 5; // ra|").is_empty());
        assert!(at("const radius = 5; \"ra|\"").is_empty());
        assert!(at("const a1 = 5; 1|").is_empty());
        assert!(at("const a = 5; |").is_empty(), "nothing typed, nothing asked");
        assert!(propose("const a = 5; ", 13, true).is_some());
    }

    #[test]
    fn taking_one_replaces_what_was_typed() {
        let p = propose("cad.polyg", 9, false).unwrap();
        assert_eq!((p.replaces, p.items[0].insert.as_str()), (4..9, "polygon"));
        assert_eq!(propose("export default { na", 19, false).unwrap().items[0].insert, "name: ");
        assert_eq!(propose("export default { dr", 19, false).unwrap().items[0].insert, "draw");
    }

    #[test]
    fn the_hint_says_what_the_command_takes() {
        let hint_at = |text: &str| hint(&text.replace('|', ""), text.find('|').unwrap());
        assert!(hint_at("cad.polygon(\"a\", [[0, |").unwrap().starts_with("cad.polygon(name, points)"));
        assert!(hint_at("pen.solid(pen.disc(0, |").unwrap().starts_with("pen.disc(x, y, r)"), "the innermost");
        assert!(hint_at("pen.solid(pen.disc(0, 0, 1)|").unwrap().starts_with("pen.solid"));
        assert!(hint_at("Math.max(1, |").is_none() && hint_at("cad.polygon(\"a\", []);|").is_none());
    }

    #[test]
    fn no_caret_in_no_text_is_a_problem() {
        for text in [cnc_plugins::library::TEMPLATE, "export default { name: \"Größe – ä\", `x", "}}))]]", ".", "a.b.c(", ": {"] {
            for (i, _) in text.char_indices().chain([(text.len(), ' ')]) {
                let _ = (propose(text, i, true), propose(text, i, false), hint(text, i));
            }
        }
    }
}
