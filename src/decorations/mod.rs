//! Decorations: everything drawn around, under or over the design and the preview that isn't
//! the design itself. One file per decoration, in two families:
//!
//! - [`sheet`]: the 2D worksheet's (board, grid, rulers, axis cross, hints),
//! - [`view3d`]: the 3D view's (view cube, zero point, cutter).

pub mod sheet;
pub mod view3d;
