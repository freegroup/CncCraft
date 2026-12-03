//! Grabbing the screen for `recording_start area=screen`: the whole display's visible area (without
//! the menu bar and the Dock) as one RGBA picture, so a recording shows everything on screen — other
//! windows, the plugins dialog, a web browser — not only CncCraft's own window.
//!
//! This is a second frame source beside egui's window screenshot. The picture comes from CoreGraphics
//! (`CGDisplayCreateImageForRect`); the rest of the recording — the encoder, the sound, the avatar
//! laid over the top — is the same as for the window. Only macOS has this; elsewhere it is an error.
//!
//! The capture needs the system's "Screen Recording" permission (its own question, apart from the
//! camera). Without it macOS hands back black pictures; the recording then shows black.

/// One grab of the screen: the picture in pixels, and where it sits so the avatar can be laid over
/// the right spot.
pub struct Capture {
    /// The screen's visible area as an RGBA picture (opaque).
    pub image: egui::ColorImage,
    /// The top-left of the captured area on screen, in points (the same space as a window's position).
    pub origin: (f32, f32),
    /// How many pixels to a point (2 on a Retina screen): the picture is this much larger than the
    /// area measured in points.
    pub scale: f32,
}

/// Turn one `CGDisplayCreateImageForRect` picture — 32-bit BGRA, the alpha already multiplied in, the
/// rows padded to `bytes_per_row` — into an opaque egui RGBA picture `w` × `h`. The screen is opaque,
/// so the alpha is dropped (set to 255) and only the colour swapped from BGRA to RGBA.
#[cfg(any(target_os = "macos", test))]
fn bgra_to_image(src: &[u8], w: usize, h: usize, bytes_per_row: usize) -> egui::ColorImage {
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = y * bytes_per_row;
        for x in 0..w {
            let i = row + x * 4;
            match src.get(i..i + 4) {
                // memory order of the 32-bit pixel is B, G, R, A; the picture wants R, G, B
                Some(p) => pixels.push(egui::Color32::from_rgb(p[2], p[1], p[0])),
                None => pixels.push(egui::Color32::BLACK),
            }
        }
    }
    egui::ColorImage { size: [w, h], pixels }
}

/// A screen's visible area (the part left after the menu bar and the Dock) as a top-left-origin
/// rectangle in points, from the screen's full height and the two Cocoa rectangles (bottom-left
/// origin). Cocoa measures y up from the bottom; the screen and the window position measure it down
/// from the top, so the top is `full_height − (visible.y + visible.height)`.
#[cfg(any(target_os = "macos", test))]
fn visible_top_left(full_height: f64, visible: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    let (vx, vy, vw, vh) = visible;
    (vx, full_height - (vy + vh), vw, vh)
}

/// Shrink the capture area horizontally so it no longer overlaps the teleprompter, which docks to one
/// side of the window at full height. `strip` is the teleprompter's left and right edge in points.
/// The area keeps the wider part beside the teleprompter (the main window's side). If the teleprompter
/// does not overlap the area, or covers it entirely, the area is left as it is.
pub fn without_teleprompter(area: (f64, f64, f64, f64), strip: (f64, f64)) -> (f64, f64, f64, f64) {
    let (ax, ay, aw, ah) = area;
    let (al, ar) = (ax, ax + aw);
    let (sl, sr) = strip;
    if sr <= al || sl >= ar {
        return area; // no overlap: nothing to cut
    }
    let left = (sl - al).max(0.0); // width of the area left of the teleprompter
    let right = (ar - sr).max(0.0); // width of the area right of it
    if left <= 0.0 && right <= 0.0 {
        return area; // the teleprompter covers the whole width: nothing sensible to keep
    }
    if left >= right {
        (ax, ay, left, ah)
    } else {
        (sr, ay, right, ah)
    }
}

/// The main screen's visible area (without the menu bar and the Dock) as a top-left-origin rectangle
/// in points: (x, y, width, height).
#[cfg(target_os = "macos")]
pub fn visible_frame() -> Result<(f64, f64, f64, f64), String> {
    use objc2_foundation::MainThreadMarker;
    let mtm = MainThreadMarker::new().ok_or("the screen can only be read on the main thread")?;
    let screen = objc2_app_kit::NSScreen::mainScreen(mtm).ok_or("no main screen to record")?;
    let full = screen.frame();
    let vis = screen.visibleFrame();
    let (x, y, w, h) = visible_top_left(full.size.height, (vis.origin.x, vis.origin.y, vis.size.width, vis.size.height));
    if w < 1.0 || h < 1.0 {
        return Err("the screen's visible area is empty".into());
    }
    Ok((x, y, w, h))
}

/// Grab the rectangle (`x`, `y`, `w`, `h`) of the main display, in top-left points, as an RGBA picture.
#[cfg(target_os = "macos")]
pub fn capture_region(x: f64, y: f64, w: f64, h: f64) -> Result<Capture, String> {
    use core_graphics::display::CGDisplay;
    use core_graphics::geometry::{CGPoint, CGRect, CGSize};
    if w < 1.0 || h < 1.0 {
        return Err("the area to record is empty".into());
    }
    let rect = CGRect::new(&CGPoint::new(x, y), &CGSize::new(w, h));
    let image = CGDisplay::main().image_for_rect(rect).ok_or("the screen could not be grabbed (is CncCraft allowed to record the screen? System Settings › Privacy & Security › Screen Recording)")?;
    let (wpx, hpx, bpr) = (image.width(), image.height(), image.bytes_per_row());
    let data = image.data();
    let picture = bgra_to_image(data.bytes(), wpx, hpx, bpr);
    // pixels per point: the picture's height over the area's height in points
    let scale = (hpx as f32 / h as f32).max(0.01);
    Ok(Capture { image: picture, origin: (x as f32, y as f32), scale })
}

#[cfg(not(target_os = "macos"))]
pub fn visible_frame() -> Result<(f64, f64, f64, f64), String> {
    Err("recording the whole screen (area=screen) is only on macOS; use area=window".into())
}

#[cfg(not(target_os = "macos"))]
pub fn capture_region(_x: f64, _y: f64, _w: f64, _h: f64) -> Result<Capture, String> {
    Err("recording the whole screen (area=screen) is only on macOS; use area=window".into())
}

/// Hides the desktop icons while a screen recording runs and brings them back when dropped, so a
/// recording of the whole screen is not cluttered by whatever is on the desktop. On macOS this is
/// Finder's `CreateDesktop` setting, applied by relaunching Finder (`killall Finder`) — an external
/// command and a system-wide effect, the one place the recording reaches outside the program. The
/// icon positions are kept by Finder, so they come back exactly where they were. Elsewhere it does
/// nothing. Restoring in `Drop` means the icons return even if the recording or the app stops
/// unexpectedly (as long as the process unwinds).
pub struct DesktopIcons {
    /// Whether the icons were actually hidden and so must be shown again on drop.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    hidden: bool,
}

impl DesktopIcons {
    /// Hide the desktop icons for the duration of the returned guard.
    pub fn hide() -> DesktopIcons {
        #[cfg(target_os = "macos")]
        {
            DesktopIcons { hidden: set_desktop_icons(false) }
        }
        #[cfg(not(target_os = "macos"))]
        {
            DesktopIcons { hidden: false }
        }
    }
}

impl Drop for DesktopIcons {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        if self.hidden {
            let _ = set_desktop_icons(true);
        }
    }
}

/// Turn the desktop icons on or off through Finder's `CreateDesktop` default, relaunching Finder so
/// the change takes effect. Returns whether the setting was written (restore hangs on this, not on
/// the Finder relaunch, which "fails" harmlessly when Finder is not running).
#[cfg(target_os = "macos")]
fn set_desktop_icons(show: bool) -> bool {
    use std::process::Command;
    let value = if show { "true" } else { "false" };
    let wrote = Command::new("defaults")
        .args(["write", "com.apple.finder", "CreateDesktop", "-bool", value])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if wrote {
        let _ = Command::new("killall").arg("Finder").status();
    }
    wrote
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_rows_become_opaque_rgb_and_padding_is_skipped() {
        // 2 × 2, each row padded to 12 bytes (8 used + 4 padding). Pixels B,G,R,A.
        let blue = [255, 0, 0, 255];
        let red = [0, 0, 255, 255];
        let green = [0, 255, 0, 255];
        let white = [255, 255, 255, 255];
        let mut src = Vec::new();
        src.extend_from_slice(&blue);
        src.extend_from_slice(&red);
        src.extend_from_slice(&[0, 0, 0, 0]); // row padding
        src.extend_from_slice(&green);
        src.extend_from_slice(&white);
        src.extend_from_slice(&[0, 0, 0, 0]);
        let img = bgra_to_image(&src, 2, 2, 12);
        assert_eq!(img.size, [2, 2]);
        assert_eq!(img.pixels[0], egui::Color32::from_rgb(0, 0, 255), "BGRA blue → RGB blue");
        assert_eq!(img.pixels[1], egui::Color32::from_rgb(255, 0, 0), "BGRA red → RGB red");
        assert_eq!(img.pixels[2], egui::Color32::from_rgb(0, 255, 0), "second row starts after padding");
        assert_eq!(img.pixels[3], egui::Color32::WHITE);
        assert!(img.pixels.iter().all(|p| p.a() == 255), "the screen is opaque");
    }

    #[test]
    fn a_short_buffer_gives_black_not_a_panic() {
        let img = bgra_to_image(&[255, 0, 0, 255], 2, 1, 8);
        assert_eq!(img.pixels[0], egui::Color32::from_rgb(0, 0, 255));
        assert_eq!(img.pixels[1], egui::Color32::BLACK, "missing bytes read as black");
    }

    #[test]
    fn the_visible_area_is_flipped_to_a_top_left_rectangle() {
        // a 1000-high screen; the menu bar takes 25 at the top, the Dock 50 at the bottom.
        // Cocoa (bottom-left): visible y = 50, height = 925.
        let (x, y, w, h) = visible_top_left(1000.0, (0.0, 50.0, 1440.0, 925.0));
        assert_eq!((x, w, h), (0.0, 1440.0, 925.0));
        assert_eq!(y, 25.0, "the top is the menu bar's height: 1000 − (50 + 925)");
    }

    #[test]
    fn the_teleprompter_strip_is_cut_from_the_capture_area() {
        let area = (0.0, 0.0, 2000.0, 1000.0);
        // teleprompter docked on the right, from x=1500 to x=2000: keep the left 1500
        assert_eq!(without_teleprompter(area, (1500.0, 2000.0)), (0.0, 0.0, 1500.0, 1000.0));
        // docked on the left, from x=0 to x=500: keep the right 1500
        assert_eq!(without_teleprompter(area, (0.0, 500.0)), (500.0, 0.0, 1500.0, 1000.0));
        // no overlap (entirely to the right of the area): area unchanged
        assert_eq!(without_teleprompter(area, (2100.0, 2600.0)), area);
        // covers the whole width: left as it is rather than cut to nothing
        assert_eq!(without_teleprompter(area, (-10.0, 2010.0)), area);
    }
}
