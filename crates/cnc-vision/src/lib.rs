//! Tool outlines from a camera, for shadow boards. A tool lies on a printed sheet
//! ([`sheet`]): a frame of AprilTags round its edge, white inside. The picture of it is turned
//! into millimetres on the sheet — perspective and lens distortion come from the tags — and the
//! dark shape on the white is traced as an outline with its holes. Plain image work, no UI.

pub mod sheet;
pub mod outline;
pub mod plugin;
pub mod view;

#[cfg(test)]
mod testing;

/// A point in millimetres on the sheet: from its top left corner, x to the right, y down (as the
/// paper is read).
pub type Mm = [f64; 2];

/// A grey picture, row by row from the top left: 0 black, 255 white.
#[derive(Clone, Debug, PartialEq)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Gray {
    /// The grey at (`x`, `y`) in pixels (0 is the middle of the first pixel), blended from the four
    /// pixels around it; None outside the picture.
    pub fn sample(&self, x: f64, y: f64) -> Option<u8> {
        if x < 0.0 || y < 0.0 || x > (self.width - 1) as f64 || y > (self.height - 1) as f64 {
            return None;
        }
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let at = |x: usize, y: usize| self.pixels[y * self.width + x] as f64;
        let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
        let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
        Some((top * (1.0 - fy) + bottom * fy).round() as u8)
    }

    /// The part `w` × `h` pixels from (`x`, `y`) on; what lies outside the picture is white.
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Gray {
        let mut pixels = vec![255u8; w * h];
        for row in 0..h.min(self.height.saturating_sub(y)) {
            let n = w.min(self.width.saturating_sub(x));
            let from = (y + row) * self.width + x;
            pixels[row * w..row * w + n].copy_from_slice(&self.pixels[from..from + n]);
        }
        Gray { width: w, height: h, pixels }
    }
}
