//! Video formats the platforms prefer: `window format=youtube` (a script line or the MCP `window`
//! tool) sets the window to that format's shape, and a recording started afterwards comes out at
//! that format's size. One table, so the script completion, the help and the sizing all read the
//! same names.
//!
//! The recorder captures the window's real pixels (two per point on a Retina screen). So the
//! window is sized in points such that its pixels reach the format's size — made a little larger
//! when that would be too cramped for the program's panels, and never larger than the screen. The
//! recording is then shrunk to exactly the format's size; only a screen too small for it gives a
//! smaller video (same shape), never a blurry upscaled one.

/// A video format of a platform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoFormat {
    /// The name in a script: `window format=<name>`.
    pub name: &'static str,
    /// What it is, for the help and the completion list.
    pub label: &'static str,
    /// The video size in pixels the platform recommends.
    pub width: u32,
    pub height: u32,
}

/// Every format, in the order the completion offers them.
pub const FORMATS: [VideoFormat; 5] = [
    VideoFormat { name: "youtube", label: "YouTube: 16:9, 1920 × 1080 (Full HD)", width: 1920, height: 1080 },
    VideoFormat { name: "4k", label: "4K: 16:9, 3840 × 2160 (YouTube's top size)", width: 3840, height: 2160 },
    VideoFormat { name: "tiktok", label: "TikTok, Reels, Shorts: 9:16 upright, 1080 × 1920", width: 1080, height: 1920 },
    VideoFormat { name: "insta", label: "Instagram feed: 4:5 upright, 1080 × 1350", width: 1080, height: 1350 },
    VideoFormat { name: "pinterest", label: "Pinterest: 2:3 upright, 1000 × 1500", width: 1000, height: 1500 },
];

/// The window's short side should not shrink below this many points: the tool column, the canvas
/// and the side panels need about that much room to be readable in a video.
const COMFORT_SHORT_SIDE: f32 = 720.0;
/// The part of the screen a window may take (the menu bar, the Dock and the window frame need the
/// rest).
const SCREEN_SHARE: [f32; 2] = [0.94, 0.88];

impl VideoFormat {
    /// The format called `name` (any case), if there is one.
    pub fn by_name(name: &str) -> Option<&'static VideoFormat> {
        FORMATS.iter().find(|f| f.name.eq_ignore_ascii_case(name))
    }

    /// The names, for the tool's list of allowed values.
    pub fn names() -> Vec<&'static str> {
        FORMATS.iter().map(|f| f.name).collect()
    }

    /// The largest side of the video in pixels — what [`crate::recording::Recorder::start`] needs
    /// to shrink a window of this shape to exactly this format.
    pub fn max_side(&self) -> u32 {
        self.width.max(self.height)
    }

    /// The window's inner size in points for this format on a screen with `ppp` pixels per point
    /// and a usable area of `screen` points (unknown: no limit). Keeps the format's shape exactly.
    pub fn window_points(&self, ppp: f32, screen: Option<[f32; 2]>) -> [f32; 2] {
        let ppp = ppp.max(0.5);
        let (w, h) = (self.width as f32 / ppp, self.height as f32 / ppp);
        // big enough to work in…
        let grow = (COMFORT_SHORT_SIDE / w.min(h)).max(1.0);
        let (mut w, mut h) = (w * grow, h * grow);
        // …but never bigger than the screen
        if let Some([sw, sh]) = screen {
            let fit = ((sw * SCREEN_SHARE[0]) / w).min((sh * SCREEN_SHARE[1]) / h).min(1.0);
            w *= fit;
            h *= fit;
        }
        [w.round(), h.round()]
    }

    /// The size the recording of a window of `points` will have on a screen with `ppp` pixels per
    /// point: the format's size, or smaller (same shape) when the window has fewer pixels.
    pub fn video_size(&self, points: [f32; 2], ppp: f32) -> (u32, u32) {
        let pixels = [(points[0] * ppp).round() as usize, (points[1] * ppp).round() as usize];
        super::encode::video_size(pixels, self.max_side())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 14-inch MacBook screen: 1512 × 982 points, two pixels per point.
    const LAPTOP: Option<[f32; 2]> = Some([1512.0, 982.0]);
    /// A 27-inch 5K screen: 2560 × 1440 points, two pixels per point.
    const BIG: Option<[f32; 2]> = Some([2560.0, 1440.0]);

    fn aspect(p: [f32; 2]) -> f32 {
        p[0] / p[1]
    }

    #[test]
    fn every_format_keeps_its_shape_and_fits_the_screen() {
        for f in &FORMATS {
            for screen in [LAPTOP, BIG] {
                let p = f.window_points(2.0, screen);
                let want = f.width as f32 / f.height as f32;
                assert!((aspect(p) - want).abs() < 0.01, "{}: shape {:?} vs {want}", f.name, p);
                let [sw, sh] = screen.unwrap();
                assert!(p[0] <= sw && p[1] <= sh, "{}: {:?} fits {:?}", f.name, p, screen);
            }
        }
    }

    #[test]
    fn youtube_on_a_laptop_gives_exactly_full_hd_in_a_comfortable_window() {
        let f = VideoFormat::by_name("youtube").unwrap();
        let p = f.window_points(2.0, LAPTOP);
        assert_eq!(p, [1280.0, 720.0], "not a cramped 960 × 540 window");
        assert_eq!(f.video_size(p, 2.0), (1920, 1080), "shrunk to exactly the platform's size");
    }

    #[test]
    fn four_k_needs_a_big_screen_and_says_so_on_a_small_one() {
        let f = VideoFormat::by_name("4K").unwrap(); // any case
        assert_eq!(f.video_size(f.window_points(2.0, BIG), 2.0), (3840, 2160), "a 5K screen records true 4K");
        let (w, h) = f.video_size(f.window_points(2.0, LAPTOP), 2.0);
        assert!(w < 3840 && (w as f32 / h as f32 - 16.0 / 9.0).abs() < 0.01, "smaller on a laptop, still 16:9: {w} × {h}");
    }

    #[test]
    fn upright_formats_record_at_the_platform_size_on_a_big_screen() {
        for (name, size) in [("tiktok", (1080, 1920)), ("insta", (1080, 1350)), ("pinterest", (1000, 1500))] {
            let f = VideoFormat::by_name(name).unwrap();
            assert_eq!(f.video_size(f.window_points(2.0, BIG), 2.0), size, "{name}");
        }
    }

    #[test]
    fn unknown_names_are_not_formats() {
        assert!(VideoFormat::by_name("vhs").is_none());
        assert_eq!(VideoFormat::names(), vec!["youtube", "4k", "tiktok", "insta", "pinterest"]);
    }
}
