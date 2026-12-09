//! "Kontur scannen": an object's outline from the camera (a tool for a shadow board, say). It lies on the
//! printed calibration sheet ([`cnc_vision::sheet`]) under a camera looking down on it. Live, the
//! window shows the sheet seen straight from above with the outline found on it, its width and
//! height, and the sliders take effect at once; "Erfassen" holds a still picture (the mean of a few,
//! against the camera's noise), on which holes are taken out (or back) with a click.
//!
//! This module is the window and what it needs ([`ScanWindow`]): it knows nothing of the drawing
//! and only says what the person asked for ([`Asked`]); the app puts the outline into the drawing.
//!
//! - [`worker`]: finds the sheet in the camera's pictures and draws it straight, on a thread of its own.
//! - [`window`]: the window, its settings and the outline traced.
//! - [`illustration`]: the drawing of how the camera is placed over the sheet.
//! - [`cameras`]: the camera chosen last for each set of cameras.
//! - [`preview`]: the picture with the outline, its holes and its size drawn over it.

mod cameras;
mod illustration;
mod preview;
mod window;
mod worker;

pub use cameras::CameraChoices;
pub use window::{Asked, ScanWindow, Taken};
