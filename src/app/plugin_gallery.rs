//! Importing a plugin from the gallery on the website: the plugin window fetches the gallery live
//! (the file `make docs` writes next to it), shows its plugins by topic, and a click takes one over
//! as a new plugin that is not saved yet, so nothing that is there already is written over.

use super::*;
use crate::app::tooltip::{Tip, WithTip};
use crate::theme::{ink, muted};
use cnc_plugins::Plugin;
use serde::Deserialize;
use std::sync::mpsc;

/// The gallery's data, as the website has it.
const GALLERY_JSON: &str = "https://freegroup.github.io/CncCraft/assets/plugins/gallery.json";

#[derive(Deserialize)]
struct Data {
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

/// The import dialog: whether it is open, and what it shows.
#[derive(Default)]
pub(super) struct Import {
    pub(super) open: bool,
    state: State,
}

impl Import {
    /// Open the dialog; the gallery is fetched the first time, and again after it failed.
    pub(super) fn open(&mut self, ctx: &egui::Context) {
        self.open = true;
        if matches!(self.state, State::Unasked | State::Failed(_)) {
            self.fetch(ctx);
        }
    }

    fn fetch(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let english = &*rust_i18n::locale() == "en";
        std::thread::spawn(move || {
            let _ = tx.send(fetch(english));
            ctx.request_repaint();
        });
        self.state = State::Loading(rx);
    }

    /// The dialog; returns the source of the plugin chosen.
    pub(super) fn ui(&mut self, ctx: &egui::Context, have: &[String]) -> Option<String> {
        if let State::Loading(rx) = &self.state {
            match rx.try_recv() {
                Ok(Ok(gallery)) => self.state = State::Ready(gallery),
                Ok(Err(e)) => self.state = State::Failed(e),
                Err(mpsc::TryRecvError::Disconnected) => self.state = State::Failed(t!("Abgebrochen")),
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if !self.open {
            return None;
        }
        let mut chosen = None;
        let mut again = false;
        dialogs::window("plugin_import", ctx).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.set_width(520.0);
            if dialogs::header(ui, &t!("Plugin importieren")) {
                self.open = false;
            }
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
                    ui.label(egui::RichText::new(t!("Ein Klick übernimmt das Plugin als neues; gespeichert wird es mit „Speichern“.")).color(muted()));
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(480.0).auto_shrink([false, true]).show(ui, |ui| {
                        for (topic, offers) in gallery {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(topic).strong().color(ink()));
                            for offer in offers {
                                if offer_row(ui, offer, have.contains(&offer.source)) {
                                    chosen = Some(offer.source.clone());
                                }
                            }
                        }
                    });
                }
            }
        });
        if again {
            self.fetch(ctx);
        }
        if chosen.is_some() {
            self.open = false;
        }
        chosen
    }
}

/// One plugin of the gallery: its icon, name and help; returns whether it was clicked.
fn offer_row(ui: &mut egui::Ui, offer: &Offer, there: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, crate::theme::hover());
    }
    if let Some(icon) = &offer.icon {
        icons::paint_plugin_icon(ui.painter(), Pos2::new(rect.left() + 20.0, rect.center().y), icon, 24.0);
    }
    let left = rect.left() + 42.0;
    let room = rect.right() - left - if there { 90.0 } else { 8.0 };
    let line = |text: &str, size: f32, color: egui::Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(size), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(10.0));
        ui.fonts(|f| f.layout_job(job))
    };
    ui.painter().galley(Pos2::new(left, rect.top() + 5.0), line(&offer.title, 14.0, ink()), ink());
    ui.painter().galley(Pos2::new(left, rect.top() + 24.0), line(&offer.help, 12.0, muted()), muted());
    if there {
        ui.painter().text(Pos2::new(rect.right() - 8.0, rect.center().y), egui::Align2::RIGHT_CENTER, t!("✓ vorhanden"), FontId::proportional(12.0), muted());
    }
    resp.tip(&Tip::new(offer.title.clone(), offer.help.clone())).clicked()
}

/// Fetch the gallery from the website.
fn fetch(english: bool) -> Result<Gallery, String> {
    let body = ureq::get(GALLERY_JSON)
        .set("User-Agent", "CncCraft")
        .timeout(std::time::Duration::from_secs(15))
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    read(&body, english)
}

/// The gallery from its data: by topic in the website's order, each plugin in the program's language.
fn read(body: &str, english: bool) -> Result<Gallery, String> {
    let data: Data = serde_json::from_str(body).map_err(|e| e.to_string())?;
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
            })
            .collect();
        if !offers.is_empty() {
            gallery.push((if english { c.title_en.clone() } else { c.title.clone() }, offers));
        }
    }
    Ok(gallery)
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
        let de = read(&body, false).unwrap();
        assert_eq!(de.len(), 1, "a topic without plugins is left out");
        assert_eq!((de[0].0.as_str(), de[0].1[0].title.as_str()), ("Grundlagen", "Ring"));
        assert!(de[0].1[0].icon.is_some() && de[0].1[0].source == source);
        let en = read(&body, true).unwrap();
        assert_eq!((en[0].0.as_str(), en[0].1[0].title.as_str(), en[0].1[0].help.as_str()), ("Basics", "Ring EN", "A ring."));
        assert!(read("not json", false).is_err());
    }

    #[test]
    fn every_plugin_of_the_gallery_on_disk_is_offered() {
        // the file make docs writes, when it is there
        let Ok(body) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/assets/plugins/gallery.json")) else { return };
        let gallery = read(&body, false).unwrap();
        assert!(gallery.iter().flat_map(|(_, o)| o).all(|o| o.icon.is_some()), "every plugin loads");
    }
}
