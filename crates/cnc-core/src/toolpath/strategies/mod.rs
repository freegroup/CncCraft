//! The cutting strategies, one file each. A strategy implements [`super::ToolpathKind`]; the
//! pocket's three ways of clearing (offset rings, raster, spiral) and the V-carve's two ways (filling,
//! on the line) each have their own file too.

pub mod drill;
mod pocket;
mod pocket_offset;
mod pocket_raster;
mod pocket_spiral;
mod profile;
mod slot;
mod vcarve;
mod vcarve_fill;
mod vcarve_on_line;

#[cfg(test)]
pub use drill::peck_depths;
pub use drill::DrillTool;
pub use pocket::{Clearing, PocketTool};
pub use profile::ProfileTool;
pub use slot::{Cap, SlotTool};
pub use vcarve::{VCarveTool, VMode as VCarveMode};
