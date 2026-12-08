//! Pictures for the tests: the printed sheet as a camera of known make sees it, so what is worked
//! out from a picture can be checked against the truth.

use crate::{sheet, Gray, Mm};

/// A camera of known make: how many pixels a millimetre of the sheet takes, how it is turned and
/// tilted, and how its lens bends.
pub struct Camera {
    pub size: (usize, usize),
    pub per_mm: f64,
    /// How much it looks at the sheet at a slant (perspective): the change in scale per mm, in x and y.
    pub tilt: [f64; 2],
    /// The lens's bending (k₁ in half the picture's larger side).
    pub bend: f64,
}

impl Camera {
    /// A 720p webcam over the sheet turned a quarter, a little at a slant, with a cheap lens.
    pub fn tilted() -> Camera {
        Camera { size: (1280, 720), per_mm: 2.2, tilt: [0.0006, 0.0004], bend: -0.05 }
    }

    /// Where point `p` of the sheet is in the picture.
    pub fn to_image(&self, p: Mm) -> [f64; 2] {
        let (cx, cy) = (self.size.0 as f64 / 2.0, self.size.1 as f64 / 2.0);
        let [mx, my] = sheet::middle();
        // the sheet turned a quarter (long side across the picture), then the slant
        let (u, v) = (p[1] - my, -(p[0] - mx));
        let w = 1.0 + self.tilt[0] * u + self.tilt[1] * v;
        let ideal = [cx + self.per_mm * u / w, cy + self.per_mm * v / w];
        let scale = self.size.0.max(self.size.1) as f64 / 2.0;
        let (dx, dy) = ((ideal[0] - cx) / scale, (ideal[1] - cy) / scale);
        let bend = 1.0 + self.bend * (dx * dx + dy * dy);
        [cx + dx * bend * scale, cy + dy * bend * scale]
    }
}

/// A dark shape laid on the sheet: an ellipse, with holes (ellipses too).
pub struct Blob {
    pub centre: Mm,
    pub radii: Mm,
    pub grey: f64,
    pub holes: Vec<(Mm, Mm)>,
}

impl Blob {
    pub fn ellipse(centre: Mm, radii: Mm, grey: f64) -> Blob {
        Blob { centre, radii, grey, holes: Vec::new() }
    }

    fn covers(&self, p: Mm) -> bool {
        let inside = |c: Mm, r: Mm| ((p[0] - c[0]) / r[0]).powi(2) + ((p[1] - c[1]) / r[1]).powi(2) < 1.0;
        inside(self.centre, self.radii) && !self.holes.iter().any(|(c, r)| inside(*c, *r))
    }
}

/// The picture `cam` takes of the printed sheet with `blobs` on it, on a grey table, with a
/// little noise. Each pixel is the mean of the sheet over it (the sheet is sampled finely and
/// every sample put where the camera sees it).
pub fn camera_picture(cam: &Camera, blobs: &[Blob]) -> Gray {
    let (w, h) = cam.size;
    let marks = sheet::marks(&sheet::Words::default());
    let mut sum = vec![(0.0_f64, 0u32); w * h];
    let step = 0.4 / cam.per_mm;
    let mut y = 0.0;
    while y < sheet::HEIGHT {
        let mut x = 0.0;
        while x < sheet::WIDTH {
            let p = cam.to_image([x, y]);
            if p[0] >= 0.0 && p[1] >= 0.0 && (p[0] as usize) < w && (p[1] as usize) < h {
                let grey = blobs.iter().find(|b| b.covers([x, y])).map_or_else(|| sheet::ink_at(&marks, [x, y]), |b| b.grey);
                let s = &mut sum[p[1] as usize * w + p[0] as usize];
                (s.0, s.1) = (s.0 + grey, s.1 + 1);
            }
            x += step;
        }
        y += step;
    }
    let mut seed = 7u32;
    let pixels = sum
        .iter()
        .map(|&(g, n)| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((seed >> 24) as f64 - 128.0) / 16.0;
            let grey = if n == 0 { 0.5 } else { g / n as f64 };
            (grey * 255.0 + noise).clamp(0.0, 255.0) as u8
        })
        .collect();
    Gray { width: w, height: h, pixels }
}
