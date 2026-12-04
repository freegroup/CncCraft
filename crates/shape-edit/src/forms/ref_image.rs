use super::polygon::mirrored_rotation;
use super::{box_lines, flip_point, own_scale, rotate, scale_point, DimLine, Flip, Form, Shape};
use crate::geometry::Contour;
use crate::Pt;
use serde::{Deserialize, Serialize};

/// A reference image placed on the canvas. It behaves like a rectangle that always keeps its
/// aspect ratio when resized. The actual pixel data lives in the layer's `ImageData`; this shape
/// only carries the geometry so it participates in selection, move and resize.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RefImage {
    pub center: Pt,
    pub width: f64,
    pub height: f64,
    /// The image layer this reference image belongs to (for texture lookup at render time).
    #[serde(default)]
    pub layer_id: u32,
    /// Turned about its centre, in degrees anticlockwise (0 upright; files without it are upright).
    #[serde(default, skip_serializing_if = "is_upright")]
    pub rotation: f64,
}

fn is_upright(deg: &f64) -> bool {
    *deg == 0.0
}

impl RefImage {
    /// The picture's corners as it lies: its top left, top right, bottom right and bottom left
    /// (as the picture is seen upright), turned by its rotation.
    pub fn corners(&self) -> [Pt; 4] {
        let (hw, hh) = (self.width / 2.0, self.height / 2.0);
        let c = self.center;
        [[-hw, hh], [hw, hh], [hw, -hh], [-hw, -hh]].map(|[x, y]| rotate([c[0] + x, c[1] + y], c, self.rotation))
    }

    pub fn new(center: Pt, width: f64, height: f64, layer_id: u32) -> Self {
        RefImage { center, width, height, layer_id, rotation: 0.0 }
    }
}

impl Form for RefImage {
    fn label(&self) -> &'static str {
        "Bild"
    }

    fn contours(&self) -> Vec<Contour> {
        // anticlockwise from the bottom left, as before it could turn
        let [tl, tr, br, bl] = self.corners();
        vec![Contour::closed(vec![bl, br, tr, tl])]
    }

    fn decoration(&self) -> Vec<DimLine> {
        box_lines(self.center, self.width, self.height, self.rotation)
    }

    fn translated(&self, dx: f64, dy: f64) -> Self {
        RefImage { center: [self.center[0] + dx, self.center[1] + dy], ..self.clone() }
    }

    fn scaled(&self, anchor: Pt, sx: f64, sy: f64) -> Shape {
        // a picture stays a picture: at a slant it grows evenly, by the factor that changed more
        let (sw, sh) = own_scale(self.rotation, sx, sy).unwrap_or_else(|| {
            let s = if (sx.abs() - 1.0).abs() >= (sy.abs() - 1.0).abs() { sx.abs() } else { sy.abs() };
            (s, s)
        });
        RefImage {
            center: scale_point(self.center, anchor, sx, sy),
            width: self.width * sw.abs(),
            height: self.height * sh.abs(),
            ..self.clone()
        }
        .into()
    }

    fn mirrored(&self, axis: Pt, flip: Flip) -> Shape {
        RefImage { center: flip_point(self.center, axis, flip), rotation: mirrored_rotation(self.rotation, flip), ..self.clone() }.into()
    }
}
