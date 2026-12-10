//! The tool column on the left, grouped by what the tools are for, with the form a tool can open
//! beside it.

use crate::app::{icon_button_tip, App, DrawTool, Icon, Tip, ViewMode};
use crate::theme::{ink, muted};
use egui::{Stroke, Vec2};
use crate::app::tooltip::WithTip;

/// A tool that opens a form beside the tool column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app) enum ToolForm {
    /// Move and size the selection by numbers (the selected shape's properties).
    Transform,
    /// The distance for welding loose ends together (the Join operation).
    Join,
    /// The radius of the corner tools (rounded corners and ears); shown while one of them is on.
    Corner,
}

/// The tool column's groups, top to bottom, by what they are for: the mode, making shapes, changing
/// one shape, operations on paths, combining shapes, grouping, and the picture tools. A thin line
/// stands between those (see [`LINE_AFTER`]); folded, each group is one button.
const GROUPS: [&[Icon]; GROUP_COUNT] = [
    &[Icon::Draw(DrawTool::Select), Icon::Transform, Icon::Draw(DrawTool::NodeEdit)],
    &[Icon::Draw(DrawTool::Polyline), Icon::Draw(DrawTool::Spline), Icon::Draw(DrawTool::Slot)],
    &[Icon::Draw(DrawTool::Rect), Icon::Draw(DrawTool::Circle), Icon::Draw(DrawTool::Arc), Icon::Draw(DrawTool::Ellipse), Icon::Draw(DrawTool::Polygon), Icon::ImportDxf, Icon::ImportSvg, Icon::ScanOutline],
    &[Icon::Draw(DrawTool::Text)],
    &[Icon::MirrorH, Icon::MirrorV, Icon::RotateLeft, Icon::RotateRight],
    &[Icon::Curves],
    &[Icon::Offset, Icon::Array, Icon::ArrayCircle],
    &[Icon::Draw(DrawTool::Trim), Icon::Draw(DrawTool::Erase), Icon::Draw(DrawTool::Connect), Icon::Draw(DrawTool::Blend), Icon::Join, Icon::Draw(DrawTool::FilletOuter), Icon::Draw(DrawTool::FilletInner), Icon::Draw(DrawTool::Chamfer)],
    &[Icon::Union, Icon::Subtract, Icon::Intersect],
    &[Icon::Group, Icon::Ungroup],
    &[Icon::AlignLeft, Icon::AlignRight, Icon::AlignTop, Icon::AlignBottom],
    &[Icon::InsertImage, Icon::Calibrate],
];

/// How many groups the tool column has (one remembered choice each when folded).
pub(in crate::app) const GROUP_COUNT: usize = 12;

/// The groups after which a section ends: the mode | making shapes | changing one shape | paths |
/// combining | grouping and lining up | pictures.
const LINE_AFTER: [usize; 6] = [0, 3, 6, 7, 8, 10];

/// What each group is, for the folded column's tooltips.
const GROUP_NAMES: [crate::lang::Tr; GROUP_COUNT] = [tr!("Modus"), tr!("Linien zeichnen"), tr!("Formen zeichnen"), tr!("Text"), tr!("Spiegeln"), tr!("Umwandeln"), tr!("Versatz und Vervielfältigen"), tr!("Vektoroperationen"), tr!("Boolesche Operationen"), tr!("Gruppieren"), tr!("Ausrichten"), tr!("Bildwerkzeuge")];

/// Icons per row in the expanded column, and the size of one icon cell.
const ROW: usize = 5;

const CELL: f32 = 38.0;

pub(super) const GAP: f32 = 4.0;

/// The thin lines between the sections: one goes before a group when a section ended since the last
/// group shown, and never before the first.
#[derive(Default)]
struct Line {
    shown: bool,
    ended: bool,
}

impl Line {
    /// Before group `g`: draw the line it needs; returns whether the group is `visible` at all.
    fn before(&mut self, ui: &mut egui::Ui, g: usize, visible: bool) -> bool {
        if visible {
            if self.shown && self.ended {
                ui.add_space(2.0);
                ui.separator();
            }
            (self.shown, self.ended) = (true, false);
        }
        self.ended |= LINE_AFTER.contains(&g);
        visible
    }
}

/// The command key as the person's keyboard writes it.
fn cmd(key: &str) -> String {
    if cfg!(target_os = "macos") { format!("⌘{key}") } else { format!("Strg+{key}") }
}

/// The tip of a tool column icon: what it is called (with its key), what it does in one or two
/// short sentences, and, while it can't be used, what it needs first.
pub(in crate::app) fn tool_tip(icon: Icon) -> Tip {
    let pick_two = t!("Erst mindestens zwei Formen auswählen.");
    let pick_one = t!("Erst eine Form auswählen.");
    let pick_two_closed = t!("Erst mindestens zwei geschlossene Formen auswählen. Offene Linien rechnen nicht mit und bleiben, wie sie sind.");
    let tip = match icon {
        Icon::Draw(DrawTool::Select) => Tip::new(t!("Auswählen"), t!("Formen anklicken oder mit einem Rahmen wählen und verschieben. Mit Umschalt kommen weitere dazu.")).shortcut("S"),
        Icon::Draw(DrawTool::NodeEdit) => Tip::new(t!("Knoten bearbeiten"), t!("Die Punkte eines Vektors ziehen. Doppelklick auf eine Linie fügt einen Punkt ein, Entf löscht ihn.")).shortcut("N"),
        Icon::Draw(DrawTool::Polyline) => Tip::new(t!("Linie"), t!("Gerade Linien Punkt für Punkt. Doppelklick oder Enter beendet, Tab schließt den Linienzug.")).shortcut("L"),
        Icon::Draw(DrawTool::Spline) => Tip::new(t!("Spline"), t!("Eine weiche Kurve durch die geklickten Punkte. Doppelklick oder Enter beendet, ein Klick auf den Anfang schließt sie.")).shortcut("P"),
        Icon::Draw(DrawTool::Slot) => Tip::new(t!("Langloch"), t!("Die Mittellinie wie eine Linie zeichnen (Doppelklick oder Enter beendet). Das Langloch ist die Mittellinie mit einem Radius ringsum; den Radius unter „Eigenschaften“ einstellen. Punkte und Constraints gehen wie bei einer Linie.")),
        Icon::Draw(DrawTool::Rect) => Tip::new(t!("Rechteck"), t!("Von Ecke zu Ecke aufziehen. Breite und Höhe lassen sich danach genau eintippen.")).shortcut("R"),
        Icon::Draw(DrawTool::Circle) => Tip::new(t!("Kreis"), t!("Vom Mittelpunkt aus aufziehen. Den Durchmesser danach genau eintippen.")).shortcut("C"),
        Icon::Draw(DrawTool::Arc) => Tip::new(t!("Kreissegment"), t!("Vom Mittelpunkt aus aufziehen; es entsteht ein halber Bogen. Radius, Start- und Endwinkel danach unter „Eigenschaften“ einstellen.")),
        Icon::Draw(DrawTool::Ellipse) => Tip::new(t!("Ellipse"), t!("Von Ecke zu Ecke aufziehen. Breite und Höhe danach genau eintippen.")),
        Icon::Draw(DrawTool::Polygon) => Tip::new(t!("Polygon"), t!("Ein regelmäßiges Vieleck vom Mittelpunkt aus aufziehen. Die Zahl der Ecken unter \u{201e}Eigenschaften\u{201c} ändern.")),
        Icon::Draw(DrawTool::Text) => Tip::new(t!("Text"), t!("Ein Klick setzt einen Text; den Inhalt unter \u{201e}Eigenschaften\u{201c} ändern. Die Buchstaben lassen sich fräsen oder gravieren.")),
        Icon::Draw(DrawTool::Trim) => Tip::new(t!("Trennen"), t!("Einen Vektor anklicken: Er wird an jeder Kreuzung mit anderen Vektoren geteilt.")).shortcut("T"),
        Icon::Draw(DrawTool::Erase) => Tip::new(t!("Vektor löschen"), t!("Einen Vektor oder ein getrenntes Stück anklicken: Es wird gelöscht.")),
        Icon::Draw(DrawTool::Connect) => Tip::new(t!("Verbinden"), t!("Zwei Punkte nacheinander anklicken: Sie werden mit einer Linie verbunden. Beide Enden eines Linienzugs schließen ihn.")),
        Icon::Draw(DrawTool::Blend) => Tip::new(t!("Übergang"), t!("Ein offenes Ende anklicken, dann ein anderes Ende oder einen freien Punkt: Dazwischen entsteht eine weiche Kurve, die die Linien ohne Knick fortsetzt. Die Linien werden mit ihr zu einem Spline.")),
        Icon::Join => Tip::new(t!("Zusammenfügen"), t!("Fügt die ausgewählten Vektoren zu einer Form zusammen: Enden, die näher als der eingestellte Abstand beieinander liegen, verschmelzen zu einem Punkt in ihrer Mitte. Liegen die Enden einer einzelnen Form so nah, schließt sie sich. Ein Bogen wird dabei zu einem feinen Linienzug. Anders als „Verbinden“ zieht es keine neue Linie.")).when_disabled(pick_one),
        Icon::Draw(DrawTool::FilletOuter) => Tip::new(t!("Ohr"), t!("Eine Ecke anklicken: Sie bekommt einen Kreis um den Eckpunkt, damit ein runder Fräser ganz in die Ecke kommt. Radius im Formular links.")),
        Icon::Draw(DrawTool::FilletInner) => Tip::new(t!("Abrunden"), t!("Eine Ecke anklicken: Sie wird mit dem Radius aus dem Formular links abgerundet. Der Radius bleibt jederzeit änderbar.")),
        Icon::Draw(DrawTool::Chamfer) => Tip::new(t!("Fase"), t!("Eine Ecke anklicken: Sie wird gerade abgeschnitten, entlang beider Kanten gleich weit. Ein langer Druck auf den Wert ändert die Länge; der Eckpunkt bleibt erhalten.")),
        Icon::Transform => Tip::new(t!("Eigenschaften"), t!("Die Eigenschaften der Auswahl eintippen: Lage, Größe und – je nach Form – Radius, Winkel, Eckenzahl oder Text.")),
        Icon::Offset => Tip::new(t!("Versetzen"), t!("Eine neue Kontur im festen Abstand außen oder innen um die Auswahl.")).shortcut("O"),
        Icon::ArrayCircle => Tip::new(t!("Kreismuster"), t!("Eine Form anklicken, dann den Mittelpunkt: die Mitte einer anderen Form, die Kreuzung zweier Hilfslinien oder einen freien Punkt. Die Kopien drehen sich um ihn; sie folgen der Form und dem Mittelpunkt, wenn diese sich bewegen.")),
        Icon::Array => Tip::new(t!("Vervielfältigen"), t!("Eine Form anklicken: Sie wird ein rechteckiges Muster aus verbundenen Kopien. Doppelklick auf das Muster-Zeichen ändert es wieder.")),
        Icon::MirrorH => Tip::new(t!("Waagrecht spiegeln"), t!("Eine Form anklicken: Sie wird an ihrer senkrechten Mitte gespiegelt (links wird rechts).")),
        Icon::MirrorV => Tip::new(t!("Senkrecht spiegeln"), t!("Eine Form anklicken: Sie wird an ihrer waagrechten Mitte gespiegelt (oben wird unten).")),
        Icon::RotateLeft => Tip::new(t!("90° nach links drehen"), t!("Eine Form anklicken: Sie dreht sich um ihre Mitte eine Vierteldrehung gegen den Uhrzeigersinn, mit jedem Klick weiter. Kleinere Winkel: die ausgewählte Form noch einmal anklicken und am Griff drehen.")),
        Icon::RotateRight => Tip::new(t!("90° nach rechts drehen"), t!("Eine Form anklicken: Sie dreht sich um ihre Mitte eine Vierteldrehung im Uhrzeigersinn, mit jedem Klick weiter. Kleinere Winkel: die ausgewählte Form noch einmal anklicken und am Griff drehen.")),
        Icon::Curves => Tip::new(t!("In Kurven umwandeln"), t!("Eine Form anklicken: Rechteck, Kreis, Text und Co. werden frei bearbeitbare Vektoren. Ihre Maße lassen sich danach nicht mehr eintippen.")),
        Icon::Union => Tip::new(t!("Vereinen"), t!("Macht aus sich überlappenden Formen eine gemeinsame Umrissform.")).when_disabled(pick_two_closed.clone()),
        Icon::Subtract => Tip::new(t!("Abziehen"), t!("Die zuerst gewählte Form minus alle anderen.")).when_disabled(pick_two_closed.clone()),
        Icon::Intersect => Tip::new(t!("Schnittmenge"), t!("Behält nur die Fläche, die alle gewählten Formen gemeinsam haben.")).when_disabled(pick_two_closed),
        Icon::Group => Tip::new(t!("Gruppieren"), t!("Die Auswahl wird eine Gruppe: Ein Klick wählt dann alles. Gruppen lassen sich wieder gruppieren.")).shortcut(cmd("G")).when_disabled(pick_two),
        Icon::AlignLeft => Tip::new(t!("Links ausrichten"), t!("Die gewählten Formen und Gruppen rücken mit ihrer linken Kante an die am weitesten links liegende.")).when_disabled(pick_two),
        Icon::AlignRight => Tip::new(t!("Rechts ausrichten"), t!("Die gewählten Formen und Gruppen rücken mit ihrer rechten Kante an die am weitesten rechts liegende.")).when_disabled(pick_two),
        Icon::AlignTop => Tip::new(t!("Oben ausrichten"), t!("Die gewählten Formen und Gruppen rücken mit ihrer oberen Kante an die oberste.")).when_disabled(pick_two),
        Icon::AlignBottom => Tip::new(t!("Unten ausrichten"), t!("Die gewählten Formen und Gruppen rücken mit ihrer unteren Kante an die unterste.")).when_disabled(pick_two),
        Icon::Ungroup => Tip::new(t!("Gruppe auflösen"), t!("Eine Gruppe anklicken: Ihre äußerste Ebene wird aufgelöst, eine je Klick.")).shortcut(cmd("⇧G")),
        Icon::ImportDxf => Tip::new(t!("DXF importieren"), t!("Holt eine Zeichnung aus einer DXF-Datei (R12, R14 und neuer) als eine Gruppe. Unter „Eigenschaften“ lässt sie sich neu von der Platte laden.")),
        Icon::ScanOutline => Tip::new(t!("Kontur scannen"), t!("Holt den Umriss eines Gegenstands mit der Kamera, in Originalgröße – etwa für ein Shadowboard. Der Gegenstand liegt dazu auf dem Kalibrierblatt, die Kamera schaut von oben darauf.")),
        Icon::ImportSvg => Tip::new(t!("SVG importieren"), t!("Holt eine Zeichnung aus einer SVG-Datei (Inkscape, Illustrator …) als eine Gruppe; Text darin vorher in Pfade umwandeln. Unter „Eigenschaften“ lässt sie sich neu von der Platte laden.")),
        Icon::Job => Tip::new(t!("Werkstück einrichten"), t!("Größe und Dicke der Platte, Material und wo der Nullpunkt liegt.")),
        Icon::Variables => Tip::new(t!("Variablen"), t!("Benannte Werte wie \u{201e}breite\u{201c}, die Ma\u{00df}e, Tiefen und Abst\u{00e4}nde verwenden. \u{00c4}ndert man den Wert, folgt alles.")),
        Icon::InsertImage => Tip::new(t!("Bild einfügen"), t!("Ein Bild (PNG, JPEG) als transparente Vorlage auf die Bild-Ebene laden.")),
        Icon::Calibrate => Tip::new(t!("Bild kalibrieren"), t!("Zwei Punkte im Bild anklicken und den echten Abstand eingeben. Das Bild wird danach so skaliert, dass es 1:1 zum Arbeitskoordinatensystem passt.")),
        Icon::Slot => Tip::new(t!("Nut"), t!("Fräst eine Nut entlang der gewählten Vektoren: auf der Linie, links oder rechts davon versetzt.")),
        _ => Tip::new(String::new(), String::new()),
    };
    tip.icon(icon)
}

impl App {
    /// Whether a tool icon is available on the active layer. On an image layer only Select, Job,
    /// Variables and the image tools are shown; all vector drawing / editing tools are hidden.
    fn icon_available_on_layer(&self, icon: Icon) -> bool {
        if self.doc.layers.active_can_place_vectors() {
            return !matches!(icon, Icon::InsertImage | Icon::Calibrate);
        }
        matches!(icon, Icon::Draw(DrawTool::Select) | Icon::Job | Icon::Variables | Icon::InsertImage | Icon::Calibrate)
    }

    /// The tool column. Expanded, it shows every tool, grouped in rows of up to five. Folded, it
    /// is one narrow column with one button per group, showing the group's current tool; a
    /// group of several tools opens them to the right, so the folded column never scrolls.
    pub(in crate::app) fn tool_column(&mut self, ctx: &egui::Context) {
        let per_row = if self.tools_open { ROW } else { 1 };
        let width = 14.0 + per_row as f32 * (CELL + GAP);
        let mut clicked = None;
        let mut plugin = None;
        egui::SidePanel::left("tool_column")
            .exact_width(width)
            .resizable(false)
            .frame(egui::Frame::none().fill(crate::theme::panel()).inner_margin(egui::Margin { left: 6.0, right: 6.0, top: 6.0, bottom: 6.0 }).stroke(Stroke::new(1.0_f32, crate::theme::separator())))
            .show(ctx, |ui| {
                // WHY: an open dialog is modal: nothing behind it may change the drawing
                if crate::app::dialogs::any_open(ui.ctx()) {
                    ui.disable();
                }
                ui.spacing_mut().item_spacing = Vec2::splat(GAP);
                let chevron = if self.tools_open { "‹" } else { "›" };
                let hint = if self.tools_open { t!("Werkzeugleiste verkleinern") } else { t!("Werkzeugleiste erweitern") };
                let fold = ui.add(egui::Button::new(egui::RichText::new(chevron).size(16.0).color(ink())).min_size(Vec2::new(26.0, 22.0)).rounding(4.0)).tip(&Tip::new(hint, ""));
                // where it is, for the panel commands that click it with the visible mouse
                self.control_rects.insert("panel.tools", fold.rect);
                if fold.clicked() {
                    self.tools_open = !self.tools_open;
                    self.flyout = None;
                }
                if self.tools_open {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let mut line = Line::default();
                        for (g, group) in GROUPS.iter().enumerate() {
                            let visible: Vec<Icon> = group.iter().copied().filter(|&i| self.icon_available_on_layer(i)).collect();
                            if !line.before(ui, g, !visible.is_empty()) { continue; }
                            ui.add_space(4.0);
                            for row in visible.chunks(per_row) {
                                ui.horizontal(|ui| {
                                    for &icon in row {
                                        if self.column_icon(ui, icon).clicked() {
                                            clicked = Some(icon);
                                        }
                                    }
                                });
                            }
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        // job setup and, next to it, the variables dialog (f(x))
                        ui.horizontal(|ui| {
                            if self.column_icon(ui, Icon::Job).clicked() {
                                clicked = Some(Icon::Job);
                            }
                            if self.column_icon(ui, Icon::Variables).clicked() {
                                clicked = Some(Icon::Variables);
                            }
                        });
                        // the plugins at the very end, behind a line of their own
                        plugin = self.plugin_buttons(ui, per_row);
                    });
                } else {
                    let mut line = Line::default();
                    for (g, group) in GROUPS.iter().enumerate() {
                        let visible: Vec<Icon> = group.iter().copied().filter(|&i| self.icon_available_on_layer(i)).collect();
                        if !line.before(ui, g, !visible.is_empty()) { continue; }
                        ui.add_space(2.0);
                        let shown = self.group_icon(g);
                        let resp = self.column_icon(ui, shown);
                        if visible.len() > 1 {
                            // a small corner mark: this button holds more tools
                            let r = resp.rect;
                            ui.painter().add(egui::Shape::convex_polygon(vec![r.right_bottom() - Vec2::new(2.0, 2.0), r.right_bottom() - Vec2::new(8.0, 2.0), r.right_bottom() - Vec2::new(2.0, 8.0)], ink(), Stroke::NONE));
                        }
                        // an open flyout stays beside its button
                        if let Some((open, at)) = &mut self.flyout {
                            if *open == g {
                                *at = resp.rect.right_top() + Vec2::new(6.0, 0.0);
                            }
                        }
                        if resp.clicked() {
                            if group.len() == 1 {
                                clicked = Some(shown);
                            } else {
                                self.flyout = if self.flyout.is_some_and(|(open, _)| open == g) { None } else { Some((g, resp.rect.right_top() + Vec2::new(6.0, 0.0))) };
                            }
                        }
                    }
                    ui.add_space(6.0);
                    ui.separator();
                    if self.column_icon(ui, Icon::Job).clicked() {
                        clicked = Some(Icon::Job);
                    }
                    if self.column_icon(ui, Icon::Variables).clicked() {
                        clicked = Some(Icon::Variables);
                    }
                    plugin = self.plugin_buttons(ui, per_row);
                }
            });
        if !self.tools_open {
            if let Some(icon) = self.flyout_ui(ctx) {
                clicked = Some(icon);
            }
        }
        if let Some(icon) = clicked {
            self.column_click(icon);
        }
        if let Some(key) = plugin {
            self.pick_plugin(&key);
        }
    }

    /// The tool a folded group shows: the one in use if it belongs to the group, else the one
    /// last picked from it.
    fn group_icon(&self, g: usize) -> Icon {
        let group = GROUPS[g];
        let active = group.iter().copied().find(|&icon| match icon {
            Icon::Draw(t) => self.tool == t && t != DrawTool::Select,
            Icon::Transform => self.tool_form == Some(ToolForm::Transform),
            Icon::Offset => self.offset_mode(),
            _ => false,
        });
        active.unwrap_or(group[self.tool_choice[g].min(group.len() - 1)])
    }

    /// The open group's tools beside the folded column; returns the one picked. A press
    /// anywhere else closes it.
    fn flyout_ui(&mut self, ctx: &egui::Context) -> Option<Icon> {
        let (g, at) = self.flyout?;
        let mut picked = None;
        let area = egui::Area::new(egui::Id::new("tool_flyout")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(crate::theme::surface()).rounding(5.0).show(ui, |ui| {
                ui.label(egui::RichText::new(GROUP_NAMES[g].get()).small().color(muted()));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    for (k, &icon) in GROUPS[g].iter().enumerate() {
                        if self.column_icon(ui, icon).clicked() {
                            picked = Some((k, icon));
                        }
                    }
                });
            });
        });
        if let Some((k, icon)) = picked {
            // the import is an action, not a tool: the folded button keeps showing the last tool
            if !matches!(icon, Icon::ImportDxf | Icon::ImportSvg | Icon::ScanOutline) {
                self.tool_choice[g] = k;
            }
            self.flyout = None;
            return Some(icon);
        }
        let pressed_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p) && p.x > at.x));
        if pressed_outside {
            self.flyout = None;
        }
        None
    }

    /// Whether a tool column icon is switched on, and whether it can be used now.
    pub(in crate::app) fn icon_state(&self, icon: Icon) -> (bool, bool) {
        if !self.icon_available_on_layer(icon) {
            return (false, false);
        }
        let any = !self.edit.selection.is_empty();
        match icon {
            // a picking mode (D, H, K, G) owns the clicks and sets its own cursor: no draw tool —
            // not even Select, which the mode holds under the hood — shows as active meanwhile
            Icon::Draw(t) => (self.tool == t && !self.picking_mode(), true),
            Icon::Transform => (self.tool_form == Some(ToolForm::Transform), true),
            Icon::Offset => (self.offset_mode(), true),
            Icon::Array => (self.tool == DrawTool::Array, true),
            Icon::ArrayCircle => (self.tool == DrawTool::ArrayCircle, true),
            Icon::MirrorH => (self.tool == DrawTool::MirrorH, true),
            Icon::MirrorV => (self.tool == DrawTool::MirrorV, true),
            Icon::RotateLeft => (self.tool == DrawTool::RotateLeft, true),
            Icon::RotateRight => (self.tool == DrawTool::RotateRight, true),
            Icon::Curves => (self.tool == DrawTool::Curves, true),
            Icon::Union | Icon::Subtract | Icon::Intersect => (false, self.boolean_inputs().len() >= 2),
            Icon::Join => (self.tool_form == Some(ToolForm::Join), !self.edit.selection.is_empty()),
            Icon::Group => (false, self.selection_can_group()),
            Icon::AlignLeft | Icon::AlignRight | Icon::AlignTop | Icon::AlignBottom => (false, self.selection_can_group()),
            Icon::Ungroup => (self.tool == DrawTool::Ungroup, true),
            Icon::Job | Icon::ImportDxf | Icon::ImportSvg | Icon::ScanOutline | Icon::InsertImage => (false, true),
            Icon::Calibrate => {
                let has_image = self.doc.layers.get(self.doc.layers.active)
                    .and_then(|l| l.as_image())
                    .is_some_and(|ib| !ib.image.bytes.is_empty());
                (false, has_image)
            }
            Icon::Variables => (self.vars_open, true),
            _ => (false, any),
        }
    }

    fn column_icon(&self, ui: &mut egui::Ui, icon: Icon) -> egui::Response {
        let (selected, enabled) = self.icon_state(icon);
        let resp = ui.add_enabled_ui(enabled, |ui| icon_button_tip(ui, icon, selected, tool_tip(icon))).inner;
        if icon == Icon::Union {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("cnccraft_union_button"), resp.rect));
        }
        resp
    }

    pub(in crate::app) fn column_click(&mut self, icon: Icon) {
        self.flyout = None;
        match icon {
            Icon::Draw(t) => {
                self.tool = t;
                self.poly.clear();
                self.vops.connect_from = None;
                self.vops.picked = None;
                self.mode = ViewMode::TwoD;
            }
            Icon::Transform => {
                let form = ToolForm::Transform;
                self.tool_form = if self.tool_form == Some(form) { None } else { Some(form) };
                self.tool = DrawTool::Select;
                self.mode = ViewMode::TwoD;
            }
            Icon::Offset => {
                // Offset is now a constraint tool like D: it opens no panel, only a +/− value field
                self.tool_form = None;
                self.toggle_offset_mode();
            }
            // one object at a time: the tool is chosen, then each object clicked takes it
            Icon::Array | Icon::ArrayCircle | Icon::MirrorH | Icon::MirrorV | Icon::RotateLeft | Icon::RotateRight | Icon::Curves | Icon::Ungroup => {
                self.tool = match icon {
                    Icon::Array => DrawTool::Array,
                    Icon::ArrayCircle => DrawTool::ArrayCircle,
                    Icon::MirrorH => DrawTool::MirrorH,
                    Icon::MirrorV => DrawTool::MirrorV,
                    Icon::RotateLeft => DrawTool::RotateLeft,
                    Icon::RotateRight => DrawTool::RotateRight,
                    Icon::Curves => DrawTool::Curves,
                    _ => DrawTool::Ungroup,
                };
                self.circ_source = None;
                self.tool_form = None;
                self.mode = ViewMode::TwoD;
            }
            Icon::Union => self.join_selection(),
            Icon::Join => {
                self.tool_form = if self.tool_form == Some(ToolForm::Join) { None } else { Some(ToolForm::Join) };
                self.tool = DrawTool::Select;
                self.mode = ViewMode::TwoD;
            }
            Icon::Subtract => self.subtract_selection(),
            Icon::Intersect => self.intersect_selection(),
            Icon::Group => self.group_selection(),
            Icon::AlignLeft => self.align_selection(crate::app::arrange::Side::Left),
            Icon::AlignRight => self.align_selection(crate::app::arrange::Side::Right),
            Icon::AlignTop => self.align_selection(crate::app::arrange::Side::Top),
            Icon::AlignBottom => self.align_selection(crate::app::arrange::Side::Bottom),
            Icon::Job => self.job_dialog = Some((self.doc.job.clone(), false)),
            Icon::ImportDxf => self.import_dialog("DXF"),
            Icon::ImportSvg => self.import_dialog("SVG"),
            Icon::ScanOutline => {
                if let Some(ctx) = self.egui_ctx.clone() {
                    self.open_scan(&ctx);
                }
            }
            Icon::Variables => self.vars_open = !self.vars_open,
            Icon::InsertImage => self.insert_image_dialog(),
            Icon::Calibrate => self.start_calibrate(),
            _ => {}
        }
    }

    /// The open tool's form, beside the tool column.
    pub(in crate::app) fn tool_form_panel(&mut self, ctx: &egui::Context) {
        let Some(form) = self.tool_form.filter(|f| *f != ToolForm::Corner) else { return };
        egui::SidePanel::left("tool_form").exact_width(250.0).resizable(false).frame(egui::Frame::none().fill(crate::theme::panel()).inner_margin(10.0).stroke(Stroke::new(1.0_f32, crate::theme::separator()))).show(ctx, |ui| {
            // WHY: an open dialog is modal: nothing behind it may change the drawing
            if crate::app::dialogs::any_open(ui.ctx()) {
                ui.disable();
            }
            ui.horizontal(|ui| {
                let title = match form {
                    ToolForm::Transform => t!("Eigenschaften"),
                    ToolForm::Join => t!("Zusammenfügen"),
                    ToolForm::Corner => t!("Abrunden"),
                };
                ui.label(egui::RichText::new(title).size(15.0).color(ink()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::app::dialogs::close_button(ui).tip(&Tip::new(t!("Schließen"), "")).clicked() {
                        self.tool_form = None;
                    }
                });
            });
            ui.separator();
            match form {
                ToolForm::Corner => self.corner_form(ui),
                ToolForm::Transform => self.properties(ui),
                ToolForm::Join => {
                    ui.horizontal(|ui| {
                        ui.label(t!("Abstand"));
                        ui.add(egui::DragValue::new(&mut self.join_dist).range(0.001..=100.0).speed(0.05).suffix(" mm"));
                    });
                    ui.label(egui::RichText::new(t!("Enden, die näher als dieser Abstand beieinander liegen, verschmelzen zu einem Punkt in ihrer Mitte.")).small().color(muted()));
                    ui.add_space(6.0);
                    let enough = !self.edit.selection.is_empty();
                    if !enough {
                        ui.label(egui::RichText::new(t!("Erst eine Form auswählen.")).color(muted()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(enough, egui::Button::new(t!("Anwenden")).min_size(Vec2::new(120.0, 24.0))).clicked() {
                            self.join_weld_selection();
                            // the operation is done — close the panel
                            self.tool_form = None;
                        }
                    });
                }
            }
        });
    }
}
