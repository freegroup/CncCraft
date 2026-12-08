//! A scanned tool kept as a plugin: a plugin without values that draws the outline and its holes
//! as they were scanned, so it can be put into any drawing again, always in its true size.

use crate::outline::Outline;
use crate::Mm;

/// The source of the plugin `name` (with the help text `help`) that draws `outline`, given as it
/// is to be in the drawing ([`Outline::for_drawing`]). Its icon is the outline itself, made small.
pub fn source(name: &str, help: &str, outline: &Outline) -> String {
    let ring = |r: &[Mm]| r.iter().map(|p| format!("[{:.2}, {:.2}]", p[0], p[1])).collect::<Vec<_>>().join(", ");
    let mut draw = format!("    cad.polygon(\"outline\", [{}]);\n", ring(&outline.outer));
    for (i, h) in outline.holes.iter().enumerate() {
        draw += &format!("    cad.polygon(\"hole {}\", [{}]);\n", i + 1, ring(h));
    }
    let [w, h] = outline.size();
    format!(
        "// Scanned with CncCraft: {w:.1} × {h:.1} mm. It has no values: the outline is the tool's, in its true size.\nexport default {{\n  name: {},\n  help: {},\n\n  params: {{}},\n\n  icon(pen) {{\n{}  }},\n\n  draw(_, cad) {{\n{draw}  }},\n}};\n",
        js_string(name),
        js_string(help),
        icon(outline)
    )
}

/// The icon: the outline fitted into the icon's 20 × 20 (y down there), with few points.
fn icon(outline: &Outline) -> String {
    let [w, h] = outline.size();
    let k = 20.0 / w.max(h).max(1e-9);
    let c = outline.middle();
    let small = |r: &[Mm]| -> String {
        let few = spare(r, 0.4 / k);
        few.iter().map(|p| format!("[{:.1}, {:.1}]", (p[0] - c[0]) * k, -(p[1] - c[1]) * k)).collect::<Vec<_>>().join(", ")
    };
    let mut out = format!("    pen.solid([{}]);\n", small(&outline.outer));
    for hole in &outline.holes {
        out += &format!("    pen.hollow([{}]);\n", small(hole));
    }
    out
}

/// `ring` with the points it can do without, none more than `tolerance` off it.
fn spare(ring: &[Mm], tolerance: f64) -> Vec<Mm> {
    use geo::Simplify;
    let mut line: Vec<geo::Coord> = ring.iter().map(|p| geo::coord! { x: p[0], y: p[1] }).collect();
    line.extend(line.first().copied());
    let mut few: Vec<Mm> = geo::LineString::new(line).simplify(tolerance).0.into_iter().map(|c| [c.x, c.y]).collect();
    few.pop();
    few
}

/// `text` as a JavaScript string.
fn js_string(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            c if (c as u32) < 0x20 => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plugin_draws_the_outline_true_to_size_and_has_no_values() {
        let outline = Outline {
            outer: vec![[10.0, 20.0], [70.0, 20.0], [70.0, 40.0], [10.0, 40.0]],
            holes: vec![vec![[20.0, 25.0], [20.0, 35.0], [30.0, 35.0], [30.0, 25.0]]],
        }
        .for_drawing();
        let text = source("Maulschlüssel \"13\"", "Gescannt", &outline);
        let plugin = cnc_plugins::Plugin::load(&text).expect("it loads");
        assert_eq!(plugin.name, "Maulschlüssel \"13\"");
        assert!(plugin.params.is_empty(), "nothing to set: the size is the tool's");
        assert!(!plugin.icon.is_empty());
        let drawn = plugin.draw(&Default::default()).unwrap();
        assert_eq!(drawn.len(), 2, "the outline and its hole");
        let xs: Vec<f64> = drawn[0].points.iter().map(|v| v.pos[0]).collect();
        let ys: Vec<f64> = drawn[0].points.iter().map(|v| v.pos[1]).collect();
        let span = |v: &[f64]| v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min);
        assert_eq!((span(&xs), span(&ys)), (60.0, 20.0), "true to size");
        // the hole lies at the left, and (y up in the drawing) where it lay on the sheet
        let hole_x = drawn[1].points.iter().map(|v| v.pos[0]).sum::<f64>() / 4.0;
        assert_eq!(hole_x, -15.0);
    }
}
