//! The code field of the plugin editor: colours, line numbers, the line an error is in, suggestions,
//! and the keys a code editor has. It knows nothing about plugins beyond what `complete` offers.

pub mod complete;
pub mod js;

use complete::Proposal;
use egui::text::{CCursor, CCursorRange};
use egui::{Color32, FontId, Id, Key, Modifiers, Pos2, Rect, Stroke, Vec2};
use std::ops::Range;

const FONT: f32 = 13.0;
/// How wide the line numbers are.
const GUTTER: f32 = 46.0;
const INDENT: &str = "  ";
/// The most entries the list shows.
const SHOWN: usize = 10;

#[derive(Default)]
pub struct Code {
    popup: Option<Popup>,
    /// A line to put the caret in, from 1.
    jump: Option<usize>,
    /// What the command takes that is being typed.
    pub hint: Option<String>,
}

struct Popup {
    proposal: Proposal,
    chosen: usize,
    /// Its lines on the screen, so a click can be told.
    lines: Vec<(usize, Rect)>,
}

impl Code {
    pub fn jump_to(&mut self, line: usize) {
        self.jump = Some(line);
        self.popup = None;
    }

    pub fn close_list(&mut self) {
        self.popup = None;
    }
}

/// What a key does to the text: the new text and the caret or selection, in characters.
type Edit = (String, Range<usize>);

fn byte(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(i, _)| i)
}

fn chars(text: &str, byte: usize) -> usize {
    text[..byte].chars().count()
}

/// The bytes of the lines the selection touches, without the last line break.
fn lines_of(text: &str, sel: &Range<usize>) -> Range<usize> {
    let (from, to) = (byte(text, sel.start), byte(text, sel.end));
    // a selection that ends at the start of a line does not touch that line
    let to = if to > from && text[..to].ends_with('\n') { to - 1 } else { to };
    text[..from].rfind('\n').map_or(0, |i| i + 1)..text[to..].find('\n').map_or(text.len(), |i| to + i)
}

/// Change each line of the selection; what was selected stays so.
fn each_line(text: &str, sel: &Range<usize>, f: impl Fn(&str) -> String) -> Edit {
    let range = lines_of(text, sel);
    let new: Vec<String> = text[range.clone()].split('\n').map(f).collect();
    let new = new.join("\n");
    let out = format!("{}{new}{}", &text[..range.start], &text[range.end..]);
    let start = chars(text, range.start);
    if sel.is_empty() {
        // the caret stays in front of the same character
        let moved = new.chars().count() as isize - text[range.clone()].chars().count() as isize;
        let at = (sel.start as isize + moved).max(start as isize) as usize;
        return (out, at..at);
    }
    (out, start..start + new.chars().count())
}

fn replace(text: &str, sel: &Range<usize>, with: &str) -> Edit {
    let (from, to) = (byte(text, sel.start), byte(text, sel.end));
    let at = sel.start + with.chars().count();
    (format!("{}{with}{}", &text[..from], &text[to..]), at..at)
}

fn tab(text: &str, sel: &Range<usize>) -> Edit {
    if sel.is_empty() {
        return replace(text, sel, INDENT);
    }
    each_line(text, sel, |l| if l.is_empty() { String::new() } else { format!("{INDENT}{l}") })
}

fn untab(text: &str, sel: &Range<usize>) -> Edit {
    each_line(text, sel, |l| l.strip_prefix(INDENT).or(l.strip_prefix(' ')).unwrap_or(l).to_string())
}

/// A new line, as far in as the one before; further behind an open bracket.
fn enter(text: &str, sel: &Range<usize>) -> Edit {
    let from = byte(text, sel.start);
    let line = &text[text[..from].rfind('\n').map_or(0, |i| i + 1)..from];
    let indent: String = line.chars().take_while(|c| *c == ' ').collect();
    let opens = line.trim_end().ends_with(['{', '[', '(']);
    let closes = text[byte(text, sel.end)..].starts_with(['}', ']', ')']);
    let inner = if opens { format!("{indent}{INDENT}") } else { indent.clone() };
    let (out, at) = replace(text, sel, &format!("\n{inner}"));
    if opens && closes {
        // between two brackets: the closing one gets a line of its own
        let b = byte(&out, at.start);
        return (format!("{}\n{indent}{}", &out[..b], &out[b..]), at);
    }
    (out, at)
}

/// A closing bracket alone in its line goes out to where its block began.
fn close(text: &str, sel: &Range<usize>, bracket: char) -> Option<Edit> {
    let from = byte(text, sel.start);
    let start = text[..from].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[start..from];
    if !sel.is_empty() || !line.ends_with(INDENT) || !line.chars().all(|c| c == ' ') {
        return None;
    }
    let mut cut = sel.clone();
    cut.start -= INDENT.len();
    Some(replace(text, &cut, &bracket.to_string()))
}

/// Comment the lines out, or in again when they all are.
fn comment(text: &str, sel: &Range<usize>) -> Edit {
    let range = lines_of(text, sel);
    let out = text[range].split('\n').filter(|l| !l.trim().is_empty()).all(|l| l.trim_start().starts_with("//"));
    each_line(text, sel, |l| {
        let (space, rest) = l.split_at(l.len() - l.trim_start().len());
        match rest {
            "" => l.to_string(),
            _ if out => format!("{space}{}", rest.trim_start_matches("//").strip_prefix(' ').unwrap_or(rest.trim_start_matches("//"))),
            _ => format!("{space}// {rest}"),
        }
    })
}

fn selection(ctx: &egui::Context, id: Id) -> Option<Range<usize>> {
    let r = egui::TextEdit::load_state(ctx, id)?.cursor.char_range()?;
    Some(r.primary.index.min(r.secondary.index)..r.primary.index.max(r.secondary.index))
}

fn select(ctx: &egui::Context, id: Id, sel: &Range<usize>) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(sel.start), CCursor::new(sel.end))));
        state.store(ctx, id);
    }
}

/// The field, filling `ui`. `error` is the line (from 1) something is wrong in.
pub fn code_ui(ui: &mut egui::Ui, id: Id, text: &mut String, code: &mut Code, error: Option<usize>, editable: bool) -> bool {
    let ctx = ui.ctx().clone();
    let mut asked = false;
    let mut changed = false;
    // a press on a line of the list, before the field sees it: that takes its focus away, and the
    // list closes
    let press = ctx.input(|i| if i.pointer.primary_pressed() { i.pointer.press_origin() } else { None });
    let hit = code.popup.as_ref().zip(press).and_then(|(p, at)| p.lines.iter().find(|(_, r)| r.contains(at)).map(|(i, _)| *i));
    if let Some(i) = hit {
        take(&ctx, id, text, code, i);
        changed = true;
    } else if code.popup.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        // Escape closes the list; egui has taken the focus from the field for it already
        code.popup = None;
        ctx.memory_mut(|m| m.request_focus(id));
    } else if editable && ctx.memory(|m| m.has_focus(id)) {
        (changed, asked) = keys(&ctx, id, text, code);
    }
    // a line the caret is sent to
    let jump = code.jump.take().map(|line| {
        let at = chars(text, text.split_inclusive('\n').take(line.saturating_sub(1)).map(str::len).sum());
        ctx.memory_mut(|m| m.request_focus(id));
        select(&ctx, id, &(at..at));
        line
    });
    egui::ScrollArea::both().id_salt(id.with("scroll")).auto_shrink([false, false]).show(ui, |ui| {
        let mut layouter = |ui: &egui::Ui, s: &str, _: f32| ui.fonts(|f| f.layout_job(js::highlight(s, FontId::monospace(FONT))));
        let size = ui.available_size();
        let edit = |buffer: &mut dyn egui::TextBuffer, ui: &mut egui::Ui, layouter: &mut dyn FnMut(&egui::Ui, &str, f32) -> std::sync::Arc<egui::Galley>| {
            egui::TextEdit::multiline(buffer)
                .id(id)
                .font(FontId::monospace(FONT))
                .margin(egui::Margin { left: GUTTER, right: 8.0, top: 6.0, bottom: 6.0 })
                .frame(false)
                .desired_width(size.x.max(200.0))
                .min_size(size)
                .lock_focus(true)
                .layouter(layouter)
                .show(ui)
        };
        let out = if editable { edit(text, ui, &mut layouter) } else { edit(&mut text.as_str(), ui, &mut layouter) };
        changed |= out.response.changed();
        paint_lines(ui, &out, error);
        if let Some(line) = jump {
            if let Some(row) = out.galley.rows.get(line - 1) {
                ui.scroll_to_rect(row.rect.translate(out.galley_pos.to_vec2()).expand(40.0), None);
            }
        }
        let caret = out.cursor_range.map(|r| byte(text, r.primary.ccursor.index));
        code.hint = caret.and_then(|c| complete::hint(text, c));
        if !editable {
            return;
        }
        // the list follows what is typed
        if let (Some(caret), true) = (caret, asked || changed) {
            let typed = asked || text[..caret].ends_with(|c: char| js::is_name(c) || matches!(c, '.' | '"' | '{' | ' '));
            code.popup = complete::propose(text, caret, asked).filter(|_| typed).map(|proposal| Popup { proposal, chosen: 0, lines: vec![] });
        } else if code.popup.as_ref().is_some_and(|p| caret != Some(p.proposal.replaces.end)) {
            code.popup = None;
        }
        let Some(p) = &mut code.popup else { return };
        let row = out.galley.pos_from_ccursor(CCursor::new(chars(text, p.proposal.replaces.start)));
        let at = out.galley_pos + row.left_bottom().to_vec2() + Vec2::new(0.0, 3.0);
        popup_ui(&ctx, id, p, at);
    });
    changed
}

/// The keys the code field has of its own. Returns whether the text changed, and whether the list
/// was asked for.
fn keys(ctx: &egui::Context, id: Id, text: &mut String, code: &mut Code) -> (bool, bool) {
    let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
    if let Some(p) = &mut code.popup {
        let n = p.proposal.items.len();
        if pressed(Modifiers::NONE, Key::ArrowDown) {
            p.chosen = (p.chosen + 1) % n;
        } else if pressed(Modifiers::NONE, Key::ArrowUp) {
            p.chosen = (p.chosen + n - 1) % n;
        } else if pressed(Modifiers::NONE, Key::Enter) || pressed(Modifiers::NONE, Key::Tab) {
            let chosen = p.chosen;
            take(ctx, id, text, code, chosen);
            return (true, false);
        }
    }
    let Some(sel) = selection(ctx, id) else { return (false, false) };
    // some systems send a space along with it
    if pressed(Modifiers::CTRL, Key::Space) {
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t == " ")));
        return (false, true);
    }
    let closing = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Text(t) if matches!(t.as_str(), "}" | "]" | ")") => t.chars().next(),
            _ => None,
        })
    });
    let edit = if pressed(Modifiers::SHIFT, Key::Tab) {
        Some(untab(text, &sel))
    } else if pressed(Modifiers::NONE, Key::Tab) {
        Some(tab(text, &sel))
    } else if pressed(Modifiers::NONE, Key::Enter) {
        Some(enter(text, &sel))
    } else if pressed(Modifiers::COMMAND, Key::Slash) {
        Some(comment(text, &sel))
    } else if let Some(edit) = closing.and_then(|c| close(text, &sel, c)) {
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
        Some(edit)
    } else {
        None
    };
    let Some((new, sel)) = edit else { return (false, false) };
    *text = new;
    select(ctx, id, &sel);
    code.popup = None;
    (true, false)
}

/// Put entry `i` of the list into the text.
fn take(ctx: &egui::Context, id: Id, text: &mut String, code: &mut Code, i: usize) {
    let Some(p) = code.popup.take() else { return };
    let (Some(item), range) = (p.proposal.items.get(i), p.proposal.replaces) else { return };
    if text.get(range.clone()).is_none() {
        return;
    }
    text.replace_range(range.clone(), &item.insert);
    let at = chars(text, range.start + item.insert.len());
    ctx.memory_mut(|m| m.request_focus(id));
    select(ctx, id, &(at..at));
}

fn popup_ui(ctx: &egui::Context, id: Id, p: &mut Popup, at: Pos2) {
    p.lines.clear();
    let first = p.chosen.saturating_sub(SHOWN - 1);
    egui::Area::new(id.with("list")).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).fill(crate::theme::surface()).show(ui, |ui| {
            ui.set_min_width(240.0);
            for (i, item) in p.proposal.items.iter().enumerate().skip(first).take(SHOWN) {
                let mut job = egui::text::LayoutJob::default();
                let mut put = |s: &str, size: f32, color: Color32, font: fn(f32) -> FontId, gap| job.append(s, gap, egui::TextFormat { font_id: font(size), color, ..Default::default() });
                put(&item.label, FONT, crate::theme::ink(), FontId::monospace, 0.0);
                put(&item.detail, 11.5, crate::theme::muted(), FontId::proportional, 12.0);
                let r = ui.selectable_label(i == p.chosen, job);
                p.lines.push((i, r.rect));
            }
        });
    });
}

/// The line numbers, and the mark of the line something is wrong in.
fn paint_lines(ui: &egui::Ui, out: &egui::text_edit::TextEditOutput, error: Option<usize>) {
    let painter = ui.painter();
    let left = ui.clip_rect().left();
    // text scrolled to the left does not run under the numbers
    painter.rect_filled(Rect::from_x_y_ranges(left..=left + GUTTER - 6.0, ui.clip_rect().y_range()), 0.0, crate::theme::panel());
    for (i, row) in out.galley.rows.iter().enumerate() {
        let r = row.rect.translate(out.galley_pos.to_vec2());
        if !ui.clip_rect().y_range().intersects(r.y_range()) {
            continue;
        }
        let wrong = error == Some(i + 1);
        let color = if wrong { crate::theme::error() } else { crate::theme::muted() };
        painter.text(Pos2::new(left + GUTTER - 12.0, r.center().y), egui::Align2::RIGHT_CENTER, i + 1, FontId::monospace(11.0), color);
        if wrong {
            painter.circle_filled(Pos2::new(left + 7.0, r.center().y), 3.5, color);
            let mut x = r.left();
            let end = r.right().max(r.left() + 24.0);
            while x < end {
                let y = r.bottom() - 1.0;
                painter.line_segment([Pos2::new(x, y), Pos2::new(x + 2.0, y - 2.0)], Stroke::new(1.0_f32, color));
                painter.line_segment([Pos2::new(x + 2.0, y - 2.0), Pos2::new(x + 4.0, y)], Stroke::new(1.0_f32, color));
                x += 4.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Event;

    /// Run an edit on a text with the selection marked by | (one for the caret), and mark it again.
    fn run(f: impl Fn(&str, &Range<usize>) -> Edit, marked: &str) -> String {
        let at: Vec<usize> = marked.chars().enumerate().filter(|(_, c)| *c == '|').map(|(i, _)| i).collect();
        let sel = at[0]..at.get(1).map_or(at[0], |b| b - 1);
        let (text, sel) = f(&marked.replace('|', ""), &sel);
        let mut out: Vec<char> = text.chars().collect();
        if !sel.is_empty() {
            out.insert(sel.end, '|');
        }
        out.insert(sel.start, '|');
        out.into_iter().collect()
    }

    #[test]
    fn the_keys_change_the_text_as_in_a_code_editor() {
        assert_eq!(run(tab, "a|b"), "a  |b");
        assert_eq!(run(tab, "ä\n|b\n\nc|\nd"), "ä\n|  b\n\n  c|\nd");
        assert_eq!(run(tab, "|a\n|b"), "|  a|\nb", "a line only touched at its start stays");
        assert_eq!(run(untab, "|  a\n b\nc|"), "|a\nb\nc|");
        assert_eq!(run(untab, "    a|"), "  a|");
        assert_eq!(run(enter, "  x = 1;|"), "  x = 1;\n  |");
        assert_eq!(run(enter, "  if (ä) {|"), "  if (ä) {\n    |");
        assert_eq!(run(enter, "  f({|})"), "  f({\n    |\n  })");
        assert_eq!(run(comment, "  a|"), "  // a|");
        assert_eq!(run(comment, "|  // a\n\n  //b|"), "|  a\n\n  b|");
        assert_eq!(run(comment, "|// a\nb|"), "|// // a\n// b|", "unless all of them are");
        assert_eq!(close("{\n    ", &(6..6), '}'), Some(("{\n  }".to_string(), 5..5)));
        assert_eq!(close("{ a", &(3..3), '}'), None);
    }

    struct Harness {
        ctx: egui::Context,
        text: String,
        code: Code,
    }

    impl Harness {
        fn new(text: &str) -> Harness {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx, false);
            let mut h = Harness { ctx, text: text.to_string(), code: Code::default() };
            h.frame(vec![]);
            let end = h.text.chars().count();
            h.ctx.memory_mut(|m| m.request_focus(Id::new("code")));
            h.frame(vec![]);
            select(&h.ctx, Id::new("code"), &(end..end));
            h.frame(vec![]);
            h
        }

        fn frame(&mut self, events: Vec<Event>) {
            let raw = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))), ..Default::default() };
            let (text, code) = (&mut self.text, &mut self.code);
            let _ = self.ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    code_ui(ui, Id::new("code"), text, code, Some(1), true);
                });
            });
        }

        fn write(&mut self, s: &str) {
            self.frame(vec![Event::Text(s.into())]);
            self.frame(vec![]);
        }

        fn press(&mut self, key: Key, modifiers: Modifiers) {
            self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
            self.frame(vec![]);
        }

        fn shown(&self) -> Vec<&str> {
            self.code.popup.iter().flat_map(|p| &p.proposal.items).map(|i| i.label.as_str()).collect()
        }
    }

    #[test]
    fn the_list_opens_while_typing_and_enter_takes_the_chosen_one() {
        let mut h = Harness::new("");
        h.write("cad.");
        assert_eq!(h.shown(), ["polygon", "polyline"]);
        h.press(Key::ArrowDown, Modifiers::NONE);
        h.press(Key::Enter, Modifiers::NONE);
        assert_eq!((h.text.as_str(), h.shown().len()), ("cad.polyline", 0));
        h.write("(");
        assert!(h.code.hint.as_deref().is_some_and(|t| t.starts_with("cad.polyline(name, points)")), "{:?}", h.code.hint);
    }

    #[test]
    fn a_click_takes_an_entry_and_escape_closes_the_list() {
        let mut h = Harness::new("");
        h.write("cad.");
        let at = h.code.popup.as_ref().unwrap().lines[1].1.center();
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        h.frame(vec![Event::PointerMoved(at)]);
        h.frame(vec![button(true)]);
        h.frame(vec![button(false)]);
        assert_eq!(h.text, "cad.polyline");
        let mut h = Harness::new("");
        h.write("pen.");
        h.press(Key::Escape, Modifiers::NONE);
        assert!(h.shown().is_empty());
        h.write("x");
        assert_eq!(h.text, "pen.x", "typing goes on");
    }

    #[test]
    fn the_keys_reach_the_field() {
        let mut h = Harness::new("f({");
        h.press(Key::Enter, Modifiers::NONE);
        assert_eq!(h.text, "f({\n  ");
        h.write("}");
        assert_eq!(h.text, "f({\n}");
        h.press(Key::Tab, Modifiers::NONE);
        assert_eq!(h.text, "f({\n}  ");
        h.press(Key::Tab, Modifiers::SHIFT);
        h.press(Key::Slash, Modifiers::COMMAND);
        assert!(h.text.starts_with("f({\n// }"), "{:?}", h.text);
        h.press(Key::Space, Modifiers::CTRL);
        assert!(h.shown().is_empty(), "nothing in a comment");
    }

    #[test]
    fn ctrl_space_asks_for_the_list() {
        let mut h = Harness::new("const radius = 5; ");
        h.frame(vec![Event::Key { key: Key::Space, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::CTRL }, Event::Text(" ".into())]);
        h.frame(vec![]);
        assert!(h.shown().contains(&"radius") && h.text.ends_with("5; "), "{:?} {:?}", h.shown(), h.text);
    }

    #[test]
    fn a_jump_puts_the_caret_in_the_line() {
        let mut h = Harness::new("ä\nb\nc");
        h.code.jump_to(3);
        h.frame(vec![]);
        h.frame(vec![]);
        h.write("X");
        assert_eq!(h.text, "ä\nb\nXc");
    }
}
