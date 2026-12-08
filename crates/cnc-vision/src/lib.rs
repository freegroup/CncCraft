//! Tool outlines from a camera, for shadow boards. A tool lies on a printed sheet
//! ([`sheet`]): a frame of AprilTags round its edge, white inside. The picture of it is turned
//! into millimetres on the sheet — perspective and lens distortion come from the tags — and the
//! dark shape on the white is traced as an outline with its holes. Plain image work, no UI.

pub mod sheet;

/// A point in millimetres on the sheet: from its top left corner, x to the right, y down (as the
/// paper is read).
pub type Mm = [f64; 2];
