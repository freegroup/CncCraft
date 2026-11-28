//! Vector operations: cutting a vector where it crosses others ([`trim`]), joining points with
//! a line ([`connect`]), welding the loose ends of several vectors into one shape ([`join`]) and
//! turning corners into true arcs ([`fillet`]). Plain geometry, no UI.

pub mod connect;
pub mod fillet;
pub mod join;
pub mod trim;

pub use fillet::{Arc, Corner, CornerKind, Piece};
