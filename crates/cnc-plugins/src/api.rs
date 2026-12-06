//! What a plugin finds, described once: the editor's suggestions and hints come from here. A test
//! keeps it and `prelude.js` the same.

pub struct Entry {
    pub name: &'static str,
    /// How it is written: the arguments of a function, or the kind of value.
    pub signature: &'static str,
    /// In German, which is also the key of its translation.
    pub help: &'static str,
}

const fn e(name: &'static str, signature: &'static str, help: &'static str) -> Entry {
    Entry { name, signature, help }
}

/// The commands of `cad`, which `draw` is given.
pub const CAD: &[Entry] = &[
    e("polygon", "(name, points)", "Ein geschlossener Umriss"),
    e("polyline", "(name, points)", "Ein offener Linienzug"),
    e("circle", "(name, x, y, r)", "Ein Kreis"),
    e("slot", "(name, x0, y0, x1, y1, r)", "Ein Langloch von Mitte zu Mitte der runden Enden"),
];

/// The commands of `pen`, which `icon` is given: a grid of 24 points around the middle.
pub const PEN: &[Entry] = &[
    e("solid", "(points)", "Gefüllte Fläche mit Rand"),
    e("hollow", "(points)", "Helle Fläche mit Rand"),
    e("outline", "(points)", "Nur der Rand"),
    e("line", "(points)", "Eine Linie"),
    e("dashed", "(points)", "Eine gestrichelte Linie"),
    e("node", "(x, y)", "Ein kleines Quadrat"),
    e("dot", "(x, y)", "Ein gefüllter Punkt"),
    e("disc", "(x, y, r)", "Die Punkte eines Kreises"),
    e("ellipse", "(x, y, rx, ry)", "Die Punkte einer Ellipse"),
    e("polygon", "(n, r, x, y)", "Die Punkte eines Vielecks"),
    e("rrect", "(x, y, w, h, r)", "Die Punkte eines Rechtecks mit runden Ecken"),
];

/// The keys of the plugin itself.
pub const PLUGIN: &[Entry] = &[
    e("name", "text", "Der Name in der Palette"),
    e("help", "text", "Ein Satz für den Tooltip"),
    e("params", "{ … }", "Die Eingabefelder"),
    e("icon", "(pen) { … }", "Zeichnet das Icon"),
    e("draw", "(values, cad) { … }", "Zeichnet die Form"),
];

/// The keys of a field in `params`.
pub const PARAM: &[Entry] = &[
    e("label", "text", "Die Beschriftung des Felds"),
    e("type", "text", "int, number, length, angle, bool, text oder choice"),
    e("default", "value", "Die Vorgabe, auch eine Formel"),
    e("min", "number", "Der kleinste erlaubte Wert"),
    e("max", "number", "Der größte erlaubte Wert"),
    e("options", "{ key: text }", "Die Möglichkeiten einer Auswahl"),
    e("help", "text", "Ein Satz für den Tooltip"),
];

/// What `type` may be.
pub const TYPES: &[Entry] = &[
    e("int", "", "Eine ganze Zahl"),
    e("number", "", "Eine Zahl"),
    e("length", "", "Eine Länge in mm"),
    e("angle", "", "Ein Winkel in Grad"),
    e("bool", "", "Ja oder nein"),
    e("text", "", "Ein Text"),
    e("choice", "", "Eine Auswahl aus „options“"),
];

/// The keys of a point that is not just `[x, y]`.
pub const POINT: &[Entry] = &[
    e("x", "number", "Nach rechts"),
    e("y", "number", "Nach oben"),
    e("tension", "0 … 1", "Wie stark die Ecke gerundet ist"),
    e("in", "[dx, dy]", "Der Bezier-Griff davor, von der Ecke aus"),
    e("out", "[dx, dy]", "Der Bezier-Griff danach, von der Ecke aus"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Plugin, Values};

    fn names(list: &[Entry]) -> Vec<&str> {
        let mut names: Vec<&str> = list.iter().map(|e| e.name).collect();
        names.sort();
        names
    }

    #[test]
    fn it_describes_exactly_what_a_plugin_finds() {
        let cad = Plugin::load("export default { name: 'x', draw(v, cad) { cad.polyline(Object.keys(cad).sort().join(), [[0, 0], [1, 1]]); } };").unwrap();
        assert_eq!(cad.draw(&Values::new()).unwrap()[0].name, names(CAD).join(","));
        let pen = Plugin::load("export default { name: 'x', draw() {}, icon(pen) { throw new Error(Object.keys(pen).sort().join()); } };").unwrap_err();
        assert_eq!(pen.message, names(PEN).join(","));
        for t in TYPES {
            assert!(serde_json::from_value::<Kind>(t.name.into()).is_ok(), "{}", t.name);
        }
    }
}
