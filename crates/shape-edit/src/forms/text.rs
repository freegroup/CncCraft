use super::{curves_mirrored, place, rotate, scale_point, Dim, DimLine, Flip, Form, Shape};
use crate::geometry::{bounds_of, dist, dist_to_segment, Contour};
use crate::Pt;
use serde::{Deserialize, Serialize};

/// How far a letter's curve may stray from the straight segments that stand in for it, in mm:
/// finer than a cutter shows, so even a large letter reads as a smooth curve, not facets.
const FLATNESS: f64 = 0.05;
/// A safety cap on how deep a glyph curve is split (2¹⁰ pieces).
const MAX_GLYPH_DEPTH: u32 = 10;

/// A line (or lines) of text drawn as letter outlines, centred on `center`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub center: Pt,
    pub text: String,
    /// Height of a capital letter.
    pub height: f64,
    /// Degrees, anticlockwise.
    pub rotation: f64,
    /// The font's full name (see [`crate::fonts`]); empty for the built-in font. A font that is not
    /// installed here is drawn in the built-in one, but the name is kept.
    #[serde(default)]
    pub font: String,
}

/// One letter of a text, upright: its outlines and the line it stands on — the baseline and the cap
/// line (`Text.height` above it).
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    pub contours: Vec<Contour>,
    pub baseline: f64,
    pub cap: f64,
}

impl Text {
    pub fn new(center: Pt, text: impl Into<String>, height: f64) -> Self {
        Text { center, text: text.into(), height, rotation: 0.0, font: String::new() }
    }

    /// The letters one by one, placed around `center` but upright (the rotation left out): what
    /// pouring the text into a shape works on, letter by letter. Blanks carry no outline and are
    /// left out.
    pub fn letters(&self) -> Vec<Letter> {
        crate::fonts::with_face(&self.font, |face| letters(face, &self.text, self.height))
            .into_iter()
            .map(|(baseline, cs)| Letter {
                contours: cs.into_iter().map(|c| Contour { pts: place(c.pts, self.center, 0.0), closed: c.closed }).collect(),
                baseline: self.center[1] + baseline,
                cap: self.center[1] + baseline + self.height,
            })
            .collect()
    }
}

impl Form for Text {
    fn label(&self) -> &'static str {
        "Text"
    }

    fn contours(&self) -> Vec<Contour> {
        self.outlines()
            .into_iter()
            .map(|c| Contour { pts: place(c.pts, self.center, self.rotation), closed: c.closed })
            .collect()
    }

    /// The capital height, measured up the left side of the writing.
    fn decoration(&self) -> Vec<DimLine> {
        let left = bounds_of(&self.outlines()).map_or(-self.height / 2.0, |(lo, _)| lo[0]);
        let at = |y: f64| rotate([self.center[0] + left, self.center[1] + y], self.center, self.rotation);
        let outward = rotate([-1.0, 0.0], [0.0, 0.0], self.rotation);
        vec![DimLine { dim: Dim::TextHeight, from: at(-self.height / 2.0), to: at(self.height / 2.0), outward }]
    }

    fn translated(&self, dx: f64, dy: f64) -> Self {
        Text { center: [self.center[0] + dx, self.center[1] + dy], ..self.clone() }
    }

    /// A text keeps its proportions and stays a text: pulled one way more than the other, it grows
    /// or shrinks as a whole, by the factor of the way it was pulled more.
    fn scaled(&self, anchor: Pt, sx: f64, sy: f64) -> Shape {
        let (sx, sy) = (sx.abs(), sy.abs());
        let s = if (sx - 1.0).abs() >= (sy - 1.0).abs() { sx } else { sy };
        Text { center: scale_point(self.center, anchor, s, s), height: self.height * s, ..self.clone() }.into()
    }

    fn mirrored(&self, axis: Pt, flip: Flip) -> Shape {
        // mirrored writing isn't text any more
        curves_mirrored(self.contours(), axis, flip)
    }
}

/// Collects glyph outlines from the font, flattening curves into short segments.
struct Outliner {
    contours: Vec<Contour>,
    cur: Vec<Pt>,
    scale: f64,
    dx: f64,
}

impl Outliner {
    fn p(&self, x: f32, y: f32) -> Pt {
        [self.dx + x as f64 * self.scale, y as f64 * self.scale]
    }

    /// Flatten a cubic into points no further than [`FLATNESS`] mm from the true curve, so a big
    /// letter gets as many points as it needs and its round strokes don't look faceted.
    fn flatten_cubic(&mut self, p0: Pt, p1: Pt, p2: Pt, p3: Pt, depth: u32) {
        // far enough from the chord p0..p3 (the control points' distance to it) → split in the middle
        let far = dist_to_segment(p1, p0, p3).max(dist_to_segment(p2, p0, p3));
        if depth >= MAX_GLYPH_DEPTH || far <= FLATNESS {
            self.cur.push(p3);
            return;
        }
        let mid = |a: Pt, b: Pt| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let (p01, p12, p23) = (mid(p0, p1), mid(p1, p2), mid(p2, p3));
        let (p012, p123) = (mid(p01, p12), mid(p12, p23));
        let m = mid(p012, p123);
        self.flatten_cubic(p0, p01, p012, m, depth + 1);
        self.flatten_cubic(m, p123, p23, p3, depth + 1);
    }
}

impl ttf_parser::OutlineBuilder for Outliner {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.cur.len() > 2 {
            let c = std::mem::take(&mut self.cur);
            self.contours.push(Contour::closed(c));
        }
        self.cur.clear();
        let p = self.p(x, y);
        self.cur.push(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.cur.push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let p0 = *self.cur.last().unwrap_or(&[0.0, 0.0]);
        let (p1, p2) = (self.p(x1, y1), self.p(x, y));
        // a quadratic is the cubic with its two inner points at 1/3 and 2/3 towards the control
        let c1 = [p0[0] + 2.0 / 3.0 * (p1[0] - p0[0]), p0[1] + 2.0 / 3.0 * (p1[1] - p0[1])];
        let c2 = [p2[0] + 2.0 / 3.0 * (p1[0] - p2[0]), p2[1] + 2.0 / 3.0 * (p1[1] - p2[1])];
        self.flatten_cubic(p0, c1, c2, p2, 0);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p0 = *self.cur.last().unwrap_or(&[0.0, 0.0]);
        let (p1, p2, p3) = (self.p(x1, y1), self.p(x2, y2), self.p(x, y));
        self.flatten_cubic(p0, p1, p2, p3, 0);
    }
    fn close(&mut self) {
        let mut c = std::mem::take(&mut self.cur);
        if c.len() > 1 && dist(c[0], *c.last().unwrap()) < 1e-6 {
            c.pop();
        }
        if c.len() > 2 {
            self.contours.push(Contour::closed(c));
        }
    }
}

impl Text {
    /// The outlines in the text's font, centred on (0, 0), upright.
    fn outlines(&self) -> Vec<Contour> {
        crate::fonts::with_face(&self.font, |face| flat(letters(face, &self.text, self.height)))
    }
}

/// `text` in the font `font` (see [`crate::fonts`]), capital height `height`, centred on (0, 0) —
/// for showing what a font looks like. A font not in use is read for this call only and not kept, so
/// many fonts can be looked through.
pub fn preview(font: &str, text: &str, height: f64) -> Vec<Contour> {
    crate::fonts::with_face_once(font, |face| flat(letters(face, text, height)))
}

fn flat(letters: Vec<(f64, Vec<Contour>)>) -> Vec<Contour> {
    letters.into_iter().flat_map(|(_, cs)| cs).collect()
}

/// The letters of `text` in the font `face`, capital height = `height`, the whole text centred on
/// (0, 0): each letter's outlines with the baseline (y) of its line. Blanks are left out.
fn letters(face: &ttf_parser::Face, text: &str, height: f64) -> Vec<(f64, Vec<Contour>)> {
    // the capital height from the font; a font that doesn't say (or says 0) gets the usual 70 % of the em
    let cap = face.capital_height().filter(|&c| c > 0).map_or(face.units_per_em() as f64 * 0.7, |c| c as f64);
    let scale = height / cap.max(1.0);
    let line_h = face.height() as f64 * scale;
    let mut o = Outliner { contours: vec![], cur: vec![], scale, dx: 0.0 };
    // per line: its width and its letters' outlines
    let mut lines: Vec<(f64, Vec<Vec<Contour>>)> = Vec::new();
    for line in text.split('\n') {
        o.dx = 0.0;
        let mut glyphs = Vec::new();
        for ch in line.chars() {
            match face.glyph_index(ch) {
                Some(g) => {
                    face.outline_glyph(g, &mut o);
                    glyphs.push(std::mem::take(&mut o.contours));
                    o.dx += face.glyph_hor_advance(g).unwrap_or(0) as f64 * scale;
                }
                None => o.dx += height * 0.5,
            }
        }
        lines.push((o.dx, glyphs));
    }
    let total_h = height + (lines.len() as f64 - 1.0) * line_h;
    lines
        .into_iter()
        .enumerate()
        .flat_map(|(i, (width, glyphs))| {
            let y0 = total_h / 2.0 - height - i as f64 * line_h;
            glyphs.into_iter().filter(|cs| !cs.is_empty()).map(move |cs| {
                let cs = cs.into_iter().map(|c| Contour { pts: c.pts.iter().map(|p| [p[0] - width / 2.0, p[1] + y0]).collect(), closed: c.closed }).collect();
                (y0, cs)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_pulled_one_way_stays_a_text_and_keeps_its_proportions() {
        let text = Text { font: "Some Font".into(), ..Text::new([0.0, 0.0], "Ab", 10.0) };
        let wider = text.scaled([0.0, 0.0], 2.0, 1.0);
        assert_eq!(wider, Text { height: 20.0, ..text.clone() }.into(), "wider: as a whole, text and font kept");
        let lower = text.scaled([10.0, 0.0], 1.0, 0.5);
        assert_eq!(lower, Text { center: [5.0, 0.0], height: 5.0, ..text.clone() }.into(), "about where it is held");
        let corner = text.scaled([0.0, 0.0], 1.2, 3.0);
        assert!(matches!(corner, Shape::Text(t) if (t.height - 30.0).abs() < 1e-9), "by the way it was pulled more");
    }
}
