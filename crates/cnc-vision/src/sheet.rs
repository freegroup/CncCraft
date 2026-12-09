//! The calibration sheet: an A4 page with a frame of AprilTags (family tag36h11) round its edge,
//! white inside, where the tool is laid. Every tag has a number and a known place, so each of its
//! four corners is a point whose millimetres are known — a tool covering some of them does no
//! harm. A light grey cross in the middle shows where the tool goes (the middle of the picture is
//! where the camera sees straightest down) and a light grey 100 mm bar checks that the page was
//! printed at its true size; both are lighter than any tool, so they are never taken for one.
//!
//! [`marks`] is everything printed: the PDF is written from it ([`pdf`]) and pictures of the sheet
//! for the tests are painted from it ([`ink_at`]), so the two can never disagree.

use crate::Mm;
use kornia_apriltag::family::TagFamily;

/// The page: A4, upright.
pub const WIDTH: f64 = 210.0;
pub const HEIGHT: f64 = 297.0;
/// The side of a tag, its white quiet border included (the black square is 8/10 of it).
pub const TAG: f64 = 24.0;
/// From the edge of the page to the tags: room for a printer that can't print to the edge.
pub const MARGIN: f64 = 10.0;
/// Tags along the top and bottom edge, and along the left and right edge (corners counted on both).
const ACROSS: usize = 5;
const DOWN: usize = 7;
/// The grey of the cross, the bar and the words: plainly seen, but far lighter than any tool.
pub const LIGHT_GREY: f64 = 0.78;

/// The whole page, edge to edge (top left and bottom right corner, mm).
pub fn page() -> (Mm, Mm) {
    ([0.0, 0.0], [WIDTH, HEIGHT])
}

/// Where the tool may lie: inside the frame of tags, with a little room to them.
pub fn inner() -> (Mm, Mm) {
    let inset = MARGIN + TAG + 2.0;
    ([inset, inset], [WIDTH - inset, HEIGHT - inset])
}

/// The middle of the page, where the cross is.
pub fn middle() -> Mm {
    [WIDTH / 2.0, HEIGHT / 2.0]
}

/// The tags round the edge: number and the top left corner of the tag (quiet border included),
/// clockwise from the top left corner of the page.
pub fn tags() -> Vec<(usize, Mm)> {
    let step_x = (WIDTH - 2.0 * MARGIN - TAG) / (ACROSS - 1) as f64;
    let step_y = (HEIGHT - 2.0 * MARGIN - TAG) / (DOWN - 1) as f64;
    let (right, bottom) = (WIDTH - MARGIN - TAG, HEIGHT - MARGIN - TAG);
    let mut at = Vec::new();
    at.extend((0..ACROSS).map(|i| [MARGIN + i as f64 * step_x, MARGIN]));
    at.extend((1..DOWN).map(|j| [right, MARGIN + j as f64 * step_y]));
    at.extend((0..ACROSS - 1).rev().map(|i| [MARGIN + i as f64 * step_x, bottom]));
    at.extend((1..DOWN - 1).rev().map(|j| [MARGIN, MARGIN + j as f64 * step_y]));
    at.into_iter().enumerate().collect()
}

/// The four corners of the black square of tag `id` on the page, in the order the detector gives
/// a tag's corners in a picture: top right, bottom right, bottom left, top left (as the tag is read).
pub fn tag_corners(id: usize) -> Option<[Mm; 4]> {
    let (_, o) = tags().into_iter().find(|(n, _)| *n == id)?;
    let module = TAG / 10.0;
    let (l, t) = (o[0] + module, o[1] + module);
    let (r, b) = (o[0] + TAG - module, o[1] + TAG - module);
    Some([[r, t], [r, b], [l, b], [l, t]])
}

/// One thing printed on the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// A filled rectangle, `grey` from 0 (black) to 1 (white): from its top left corner, `size` wide
    /// and high, without the rectangles in `holes` (each its top left corner and size).
    Rect { at: Mm, size: Mm, holes: Vec<(Mm, Mm)>, grey: f64 },
    /// A line, `width` thick.
    Line { from: Mm, to: Mm, width: f64, grey: f64 },
    /// A line of words, its baseline starting at `at`, `size` mm high.
    Words { at: Mm, size: f64, text: String, grey: f64 },
}

/// The words printed on the page, in the language of the interface.
#[derive(Clone, Debug, Default)]
pub struct Words {
    /// The title at the top inside the frame, e.g. "CncCraft – calibration sheet".
    pub title: String,
    /// How to print it, e.g. "Print at 100 % (not "fit to page")".
    pub print: String,
    /// Under the bar: what it is for, e.g. "100 mm – measure to check".
    pub bar: String,
    /// At the cross: "Lay the tool in the middle".
    pub middle: String,
}

/// Everything printed on the sheet.
pub fn marks(words: &Words) -> Vec<Mark> {
    let family = TagFamily::tag36_h11().expect("the tag family is built in");
    let mut out = Vec::new();
    for (id, o) in tags() {
        out.push(tag_mark(&family, id, o));
    }
    let grey = LIGHT_GREY;
    let [mx, my] = middle();
    // the cross: short arms, so it never stands far into where the tool lies
    for (from, to) in [([mx - 12.0, my], [mx + 12.0, my]), ([mx, my - 12.0], [mx, my + 12.0])] {
        out.push(Mark::Line { from, to, width: 0.3, grey });
    }
    let ([l, t], [r, b]) = inner();
    // the bar, 100 mm long with an end mark at each side, near the bottom of the free area
    let (bar_y, bar_x) = (b - 12.0, (l + r) / 2.0 - 50.0);
    out.push(Mark::Line { from: [bar_x, bar_y], to: [bar_x + 100.0, bar_y], width: 0.3, grey });
    for x in [bar_x, bar_x + 100.0] {
        out.push(Mark::Line { from: [x, bar_y - 3.0], to: [x, bar_y + 3.0], width: 0.3, grey });
    }
    out.push(Mark::Words { at: [bar_x, bar_y + 7.0], size: 3.5, text: words.bar.clone(), grey });
    out.push(Mark::Words { at: [l, t + 6.0], size: 5.0, text: words.title.clone(), grey });
    out.push(Mark::Words { at: [l, t + 12.0], size: 3.5, text: words.print.clone(), grey });
    out.push(Mark::Words { at: [mx + 3.0, my + 6.0], size: 3.0, text: words.middle.clone(), grey });
    out.retain(|m| !matches!(m, Mark::Words { text, .. } if text.is_empty()));
    out
}

/// Tag `id` with its top left corner (quiet border included) at `o`: its black square with the
/// white modules inside as holes, one for each run of them in a row.
// WHY one shape with holes: rectangles that only touch show a hair of white between them in a PDF
// viewer and in print
fn tag_mark(family: &TagFamily, id: usize, o: Mm) -> Mark {
    let n = family.total_width;
    let module = TAG / n as f64;
    let border = (n - family.width_at_border) / 2;
    let mut holes = Vec::new();
    for y in border..n - border {
        let mut x = border;
        while x < n - border {
            if tag_black(family, id, x, y) {
                x += 1;
                continue;
            }
            let start = x;
            while x < n - border && !tag_black(family, id, x, y) {
                x += 1;
            }
            holes.push(([o[0] + start as f64 * module, o[1] + y as f64 * module], [(x - start) as f64 * module, module]));
        }
    }
    let side = family.width_at_border as f64 * module;
    Mark::Rect { at: [o[0] + border as f64 * module, o[1] + border as f64 * module], size: [side, side], holes, grey: 0.0 }
}

/// Whether module (`x`, `y`) of tag `id` is black: the outer ring is the white quiet border, the
/// next one black, the bits inside as the family's code says (1 is white).
fn tag_black(family: &TagFamily, id: usize, x: usize, y: usize) -> bool {
    let n = family.total_width;
    let border = (n - family.width_at_border) / 2;
    if x < border || y < border || x >= n - border || y >= n - border {
        return false;
    }
    let code = family.code_data[id];
    for i in 0..family.nbits {
        if family.bit_x[i] as usize + border == x && family.bit_y[i] as usize + border == y {
            return (code >> (family.nbits - 1 - i)) & 1 == 0;
        }
    }
    true
}

/// How dark the sheet is at `p` (0 black, 1 white): what a picture of the printed page shows.
/// Words are left out (they are lighter than any tool anyway).
pub fn ink_at(marks: &[Mark], p: Mm) -> f64 {
    let mut grey = 1.0_f64;
    for m in marks {
        match m {
            Mark::Rect { at, size, holes, grey: g } if inside(p, *at, *size) && !holes.iter().any(|(a, s)| inside(p, *a, *s)) => grey = grey.min(*g),
            Mark::Line { from, to, width, grey: g } => {
                let (d, len2) = ([to[0] - from[0], to[1] - from[1]], (to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2));
                let t = (((p[0] - from[0]) * d[0] + (p[1] - from[1]) * d[1]) / len2).clamp(0.0, 1.0);
                let near = [from[0] + t * d[0] - p[0], from[1] + t * d[1] - p[1]];
                if near[0].hypot(near[1]) <= width / 2.0 {
                    grey = grey.min(*g);
                }
            }
            _ => {}
        }
    }
    grey
}

fn inside(p: Mm, at: Mm, size: Mm) -> bool {
    p[0] >= at[0] && p[1] >= at[1] && p[0] < at[0] + size[0] && p[1] < at[1] + size[1]
}

/// The sheet as a one-page PDF, true to size (the standard Helvetica for the words: nothing embedded).
pub fn pdf(words: &Words) -> Vec<u8> {
    let pt = 72.0 / 25.4;
    // PDF counts from the bottom left in points; the sheet from the top left in mm
    let (x, y) = (|v: f64| v * pt, |v: f64| (HEIGHT - v) * pt);
    let mut page = String::new();
    for m in marks(words) {
        match m {
            Mark::Rect { at, size, holes, grey } => {
                // one path, filled even-odd: the holes stay white
                page += &format!("{grey:.3} g");
                for (a, s) in std::iter::once((at, size)).chain(holes) {
                    page += &format!(" {:.3} {:.3} {:.3} {:.3} re", x(a[0]), y(a[1] + s[1]), s[0] * pt, s[1] * pt);
                }
                page += " f*\n";
            }
            Mark::Line { from, to, width, grey } => page += &format!("{grey:.3} G {:.3} w {:.3} {:.3} m {:.3} {:.3} l S\n", width * pt, x(from[0]), y(from[1]), x(to[0]), y(to[1])),
            Mark::Words { at, size, text, grey } => page += &format!("{grey:.3} g BT /F1 {:.2} Tf {:.3} {:.3} Td ({}) Tj ET\n", size * pt / 0.72, x(at[0]), y(at[1]), pdf_text(&text)),
        }
    }
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>", WIDTH * pt, HEIGHT * pt),
        format!("<< /Length {} >>\nstream\n{page}endstream", page.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
    ];
    let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).bytes());
    out
}

/// `text` as a PDF string in WinAnsi (the encoding of the standard fonts): umlauts, „ “ and – are
/// in it; anything else becomes "?".
fn pdf_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let code: u32 = match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                c as u32
            }
            '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{ff}' => c as u32,
            '–' => 0x96,
            '—' => 0x97,
            '„' => 0x84,
            '“' => 0x93,
            '”' => 0x94,
            '‚' => 0x82,
            '‘' => 0x91,
            '’' => 0x92,
            '…' => 0x85,
            _ => '?' as u32,
        };
        if code < 0x80 {
            out.push(char::from_u32(code).unwrap_or('?'));
        } else {
            out += &format!("\\{code:03o}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tags_sit_round_the_edge_and_leave_the_middle_free() {
        let tags = tags();
        assert_eq!(tags.len(), 2 * (ACROSS + DOWN) - 4, "every place round the edge once");
        let ([l, t], [r, b]) = inner();
        for (_, o) in &tags {
            assert!(o[0] >= MARGIN - 1e-9 && o[1] >= MARGIN - 1e-9 && o[0] + TAG <= WIDTH - MARGIN + 1e-9 && o[1] + TAG <= HEIGHT - MARGIN + 1e-9, "on the page: {o:?}");
            let outside = o[0] + TAG <= l || o[0] >= r || o[1] + TAG <= t || o[1] >= b;
            assert!(outside, "no tag where the tool lies: {o:?}");
        }
        for (i, (_, a)) in tags.iter().enumerate() {
            for (_, c) in &tags[i + 1..] {
                assert!((a[0] - c[0]).abs() >= TAG || (a[1] - c[1]).abs() >= TAG, "tags overlap: {a:?} {c:?}");
            }
        }
    }

    #[test]
    fn in_the_middle_only_light_grey_is_printed() {
        let marks = marks(&Words { title: "T".into(), print: "P".into(), bar: "B".into(), middle: "M".into() });
        let ([l, t], [r, b]) = inner();
        let mut y = t;
        while y < b {
            let mut x = l;
            while x < r {
                assert!(ink_at(&marks, [x, y]) >= LIGHT_GREY, "dark at {x} {y}");
                x += 0.25;
            }
            y += 0.25;
        }
        assert!(ink_at(&marks, middle()) == LIGHT_GREY, "the cross is there");
    }

    #[test]
    fn the_pdf_is_one_true_to_size_a4_page() {
        let pdf = pdf(&Words { title: "CncCraft – Kalibrierblatt (A4)".into(), ..Default::default() });
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4") && text.trim_end().ends_with("%%EOF"));
        assert!(text.contains("/MediaBox [0 0 595.276 841.890]"), "A4 in points");
        // the dash and the brackets are written the way the font reads them
        assert!(text.contains(r"(CncCraft \226 Kalibrierblatt \(A4\)) Tj"), "{text}");
        // the cross reference points at every object
        let xref = text.rfind("startxref\n").map(|i| text[i + 10..].lines().next().unwrap().parse::<usize>().unwrap()).unwrap();
        assert!(text[xref..].starts_with("xref"));
        for (i, line) in text[xref..].lines().skip(3).take(5).enumerate() {
            let at: usize = line[..10].parse().unwrap();
            assert!(text[at..].starts_with(&format!("{} 0 obj", i + 1)), "object {}", i + 1);
        }
    }

    #[test]
    fn the_printed_tags_are_read_back_with_their_numbers_and_corners() {
        use kornia_apriltag::{family::TagFamilyKind, AprilTagDecoder, DecodeTagsConfig};
        use kornia_image::{Image, ImageSize};
        // the page painted at 3 pixels a millimetre, straight from above
        let (k, marks) = (3.0, marks(&Words::default()));
        let size = ImageSize { width: (WIDTH * k) as usize, height: (HEIGHT * k) as usize };
        let pixels = (0..size.width * size.height).map(|i| (ink_at(&marks, [((i % size.width) as f64 + 0.5) / k, ((i / size.width) as f64 + 0.5) / k]) * 255.0) as u8).collect();
        let image = Image::<u8, 1>::new(size, pixels).unwrap();
        let mut decoder = AprilTagDecoder::new(DecodeTagsConfig::new(vec![TagFamilyKind::Tag36H11]).unwrap(), size).unwrap();
        let found = decoder.decode(&image).unwrap();
        assert_eq!(found.len(), tags().len(), "every tag is found");
        for d in &found {
            let want = tag_corners(d.id as usize).expect("a tag of the sheet");
            for (c, w) in d.quad.corners.iter().zip(want) {
                assert!((c.x as f64 / k - w[0]).abs() < 0.5 && (c.y as f64 / k - w[1]).abs() < 0.5, "tag {} corner {:?} where {:?}", d.id, (c.x as f64 / k, c.y as f64 / k), w);
            }
        }
    }
}
