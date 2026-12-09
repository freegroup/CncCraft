//! The plugin gallery on the website, the one place the program gets plugins from outside: it is
//! fetched live (the file `make docs` writes next to it) in the background, by [`fetch`], and
//! read for what is asked of it — the plugins by topic for the import in the plugin window
//! ([`offers`]), or the sources of plugins a document needs that are not installed
//! ([`sources_for`]). Writing a plugin into the folder is the plugin window's business
//! (`PluginWindow::install`).

use super::*;
use crate::theme::{ink, muted};
use cnc_plugins::Plugin;
use serde::Deserialize;
use std::sync::mpsc;

/// The gallery's data, as the website has it.
const GALLERY_JSON: &str = "https://freegroup.github.io/CncCraft/assets/plugins/gallery.json";

#[derive(Deserialize)]
pub(super) struct Data {
    categories: Vec<Category>,
    plugins: Vec<Entry>,
}

#[derive(Deserialize)]
struct Category {
    id: String,
    title: String,
    title_en: String,
}

#[derive(Deserialize)]
struct Entry {
    /// The plugin's key: the one a document names it by.
    #[serde(default)]
    key: String,
    category: String,
    title: String,
    title_en: String,
    help: String,
    help_en: String,
    source: String,
}

/// One plugin of the gallery, in the program's language, with its icon when it loads here.
pub(super) struct Offer {
    title: String,
    help: String,
    source: String,
    icon: Option<Vec<cnc_plugins::icon::Stroke>>,
    /// What it draws with its defaults; empty when it can't draw without the program's variables.
    drawn: Vec<cnc_plugins::Outline>,
}

/// The gallery by topic, each topic with its title.
pub(super) type Gallery = Vec<(String, Vec<Offer>)>;

/// The gallery as far as it is fetched.
#[derive(Default)]
pub(super) enum State {
    #[default]
    Unasked,
    Loading(mpsc::Receiver<Result<Gallery, String>>),
    Ready(Gallery),
    Failed(String),
}

/// The import: whether it is shown, and what it shows.
#[derive(Default)]
pub(super) struct Import {
    pub(super) open: bool,
    state: State,
}

impl Import {
    /// Show the import; the gallery is fetched the first time, and again after it failed.
    pub(super) fn open(&mut self, ctx: &egui::Context) {
        self.open = true;
        if matches!(self.state, State::Unasked | State::Failed(_)) {
            self.fetch(ctx);
        }
    }

    fn fetch(&mut self, ctx: &egui::Context) {
        // WHY: the gallery is German and English only; every other language reads the English
        let english = crate::lang::Lang::current() != crate::lang::Lang::De;
        self.state = State::Loading(fetch(Some(ctx.clone()), move |data| Ok(offers(data, english))));
    }

    /// The import in place of the plugin window's contents, so it moves and resizes with the
    /// window; returns the source of the plugin chosen. "Back" at the bottom (or Esc) shows the window as it was.
    pub(super) fn ui(&mut self, ui: &mut egui::Ui, have: &[String]) -> Option<String> {
        if let State::Loading(rx) = &self.state {
            match poll(rx) {
                Some(Ok(gallery)) => self.state = State::Ready(gallery),
                Some(Err(e)) => self.state = State::Failed(e),
                None => {}
            }
        }
        let mut chosen = None;
        let mut again = false;
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
        }
        // the buttons at the bottom right, as in every dialog
        egui::TopBottomPanel::bottom("plugin_import_bar").frame(egui::Frame::none()).show_separator_line(false).show_inside(ui, |ui| {
            dialogs::dialog_buttons(ui, |ui| {
                if ui.add(egui::Button::new(t!("Zurück")).min_size(Vec2::new(110.0, 28.0)).rounding(4.0)).clicked() {
                    self.open = false;
                }
            });
        });
        ui.label(egui::RichText::new(t!("Plugin importieren")).size(16.0).strong().color(ink()));
        ui.add_space(6.0);
        match &self.state {
            State::Unasked | State::Loading(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(egui::RichText::new(t!("Die Galerie wird geladen …")).color(muted()));
                });
            }
            State::Failed(e) => {
                ui.label(egui::RichText::new(t!("Die Galerie ließ sich nicht laden: %{e}", e = e)).color(crate::theme::warning()));
                ui.add_space(6.0);
                again = ui.button(t!("Erneut versuchen")).clicked();
            }
            State::Ready(gallery) => {
                ui.label(egui::RichText::new(t!("Ein Klick übernimmt das Plugin in Ihre Plugins.")).color(muted()));
                ui.add_space(6.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    for (topic, offers) in gallery {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(topic).strong().color(ink()));
                        ui.add_space(4.0);
                        for offer in offers {
                            if card(ui, offer, have.contains(&offer.source)) {
                                chosen = Some(offer.source.clone());
                            }
                            ui.add_space(GAP);
                        }
                    }
                });
            }
        }
        if again {
            self.fetch(ui.ctx());
        }
        if chosen.is_some() {
            self.open = false;
        }
        chosen
    }
}

/// The size of a card's picture, and the room between cards.
const CARD: f32 = 200.0;
const GAP: f32 = 8.0;

/// One plugin of the gallery as a card over the whole width: on the left what it draws with its
/// defaults (its icon where it draws nothing without the program), on the right its name and help;
/// returns whether it was clicked.
fn card(ui: &mut egui::Ui, offer: &Offer, there: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), CARD), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, crate::theme::hover());
    }
    let picture = Rect::from_min_size(rect.min, Vec2::splat(CARD));
    ui.painter().rect_filled(picture, 6.0, crate::theme::field_bg());
    if resp.hovered() {
        ui.painter().rect_stroke(picture, 6.0, Stroke::new(1.5_f32, ACCENT));
    }
    if !offer.drawn.is_empty() {
        super::plugin_window::paint_outlines(&ui.painter().with_clip_rect(picture), picture.shrink(14.0), &offer.drawn, false);
    } else if let Some(icon) = &offer.icon {
        icons::paint_plugin_icon(ui.painter(), picture.center(), icon, 80.0);
    }
    // the text in a place of its own beside the picture, wrapped to its width
    let text = Rect::from_min_max(Pos2::new(picture.right() + 14.0, rect.top() + 6.0), Pos2::new(rect.right() - 8.0, rect.bottom() - 6.0));
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(text).id_salt(&offer.title));
    ui.add(egui::Label::new(egui::RichText::new(&offer.title).size(15.0).strong().color(ink())).selectable(false));
    ui.add_space(4.0);
    ui.add(egui::Label::new(egui::RichText::new(&offer.help).color(muted())).wrap().selectable(false));
    if there {
        ui.add_space(6.0);
        crate::widgets::done_note(ui, &t!("vorhanden"), 12.0, muted());
    }
    resp.clicked()
}

/// Fetch the gallery from the website.
/// A gallery answer on its way from the background.
pub(super) type Pending<T> = mpsc::Receiver<Result<T, String>>;

/// Fetch the gallery in the background and work `make` out of it there; the window is drawn again
/// when it is in. Read the answer with [`poll`].
pub(super) fn fetch<T: Send + 'static>(ctx: Option<egui::Context>, make: impl FnOnce(&Data) -> Result<T, String> + Send + 'static) -> Pending<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(download().and_then(|body| parse(&body)).and_then(|data| make(&data)));
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    });
    rx
}

/// The answer, once it is in.
pub(super) fn poll<T>(pending: &Pending<T>) -> Option<Result<T, String>> {
    match pending.try_recv() {
        Ok(answer) => Some(answer),
        Err(mpsc::TryRecvError::Disconnected) => Some(Err(t!("Abgebrochen"))),
        Err(mpsc::TryRecvError::Empty) => None,
    }
}

/// The gallery's data from the website.
fn download() -> Result<String, String> {
    ureq::get(GALLERY_JSON)
        .set("User-Agent", "CncCraft")
        .timeout(std::time::Duration::from_secs(15))
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())
}

fn parse(body: &str) -> Result<Data, String> {
    serde_json::from_str(body).map_err(|e| e.to_string())
}

/// The plugins among `keys` the gallery has, each with its source, in the order of `keys`.
pub(super) fn sources_for(data: &Data, keys: &[String]) -> Vec<(String, String)> {
    keys.iter()
        .filter_map(|key| {
            // WHY: a plugin taken over from the gallery gets its key from its name, so an entry
            // is found by that too, not only by the key it has in the gallery
            let named = |p: &&Entry| Plugin::load(&p.source).is_ok_and(|pl| cnc_plugins::library::key_for(&pl.name, &|_| false) == *key);
            data.plugins.iter().find(|p| p.key == *key).or_else(|| data.plugins.iter().find(named)).map(|p| (key.clone(), p.source.clone()))
        })
        .collect()
}

/// The gallery by topic in the website's order, each plugin in the program's language.
fn offers(data: &Data, english: bool) -> Gallery {
    let mut gallery = Gallery::new();
    for c in &data.categories {
        let offers: Vec<Offer> = data
            .plugins
            .iter()
            .filter(|p| p.category == c.id)
            .map(|p| Offer {
                title: if english { p.title_en.clone() } else { p.title.clone() },
                help: if english { p.help_en.clone() } else { p.help.clone() },
                source: p.source.clone(),
                icon: Plugin::load(&p.source).ok().map(|p| p.icon),
                drawn: Plugin::load(&p.source).and_then(|p| p.draw(&cnc_plugins::Values::new())).unwrap_or_default(),
            })
            .collect();
        if !offers.is_empty() {
            gallery.push((if english { c.title_en.clone() } else { c.title.clone() }, offers));
        }
    }
    gallery
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gallery_is_read_by_topic_in_the_language_asked_for() {
        let source = "export default { name: 'Ring', help: 'Ein Ring.', draw(v, cad) { cad.circle('c', 0, 0, 5); } };";
        let body = serde_json::json!({
            "categories": [{ "id": "a", "title": "Grundlagen", "title_en": "Basics" }, { "id": "empty", "title": "Leer", "title_en": "Empty" }],
            "plugins": [{ "key": "ring", "category": "a", "title": "Ring", "title_en": "Ring EN", "help": "Ein Ring.", "help_en": "A ring.", "source": source }],
            "template": "",
        })
        .to_string();
        let de = offers(&parse(&body).unwrap(), false);
        assert_eq!(de.len(), 1, "a topic without plugins is left out");
        assert_eq!((de[0].0.as_str(), de[0].1[0].title.as_str()), ("Grundlagen", "Ring"));
        assert!(de[0].1[0].icon.is_some() && de[0].1[0].source == source);
        assert_eq!(de[0].1[0].drawn.len(), 1, "drawn with its defaults, for the preview");
        let en = offers(&parse(&body).unwrap(), true);
        assert_eq!((en[0].0.as_str(), en[0].1[0].title.as_str(), en[0].1[0].help.as_str()), ("Basics", "Ring EN", "A ring."));
        assert!(parse("not json").is_err());
    }

    #[test]
    fn a_missing_plugin_is_found_in_the_gallery_by_its_key() {
        let ring = "export default { name: 'Ring', draw(v, cad) { cad.circle('c', 0, 0, 5); } };";
        let star = "export default { name: 'Großer Stern', draw(v, cad) { cad.circle('c', 0, 0, 5); } };";
        let body = serde_json::json!({
            "categories": [],
            "plugins": [
                { "key": "ring", "category": "a", "title": "", "title_en": "", "help": "", "help_en": "", "source": ring },
                { "category": "a", "title": "", "title_en": "", "help": "", "help_en": "", "source": star },
            ],
        })
        .to_string();
        let keys = ["gear".to_string(), "grosser-stern".to_string(), "ring".to_string()];
        let found = sources_for(&parse(&body).unwrap(), &keys);
        assert_eq!(found, vec![("grosser-stern".to_string(), star.to_string()), ("ring".to_string(), ring.to_string())]);
    }

    #[test]
    fn every_plugin_of_the_gallery_on_disk_is_offered() {
        // the file make docs writes, when it is there
        let Ok(body) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/assets/plugins/gallery.json")) else { return };
        let gallery = offers(&parse(&body).unwrap(), false);
        assert!(gallery.iter().flat_map(|(_, o)| o).all(|o| o.icon.is_some()), "every plugin loads");
        let blank: Vec<&str> = gallery.iter().flat_map(|(_, o)| o).filter(|o| o.drawn.is_empty()).map(|o| o.title.as_str()).collect();
        assert!(blank.len() <= 3, "only those that need the program's variables draw nothing here: {blank:?}");
    }
}
