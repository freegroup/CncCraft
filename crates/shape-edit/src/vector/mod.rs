//! Vector operations: cutting a vector where it crosses others ([`trim`]), joining points with
//! a line ([`connect`]) or a soft curve ([`blend`]), welding the loose ends of several vectors into one shape ([`join`]),
//! pouring lettering into a closed outline ([`envelope`]) and turning corners into true arcs
//! ([`fillet`]). Plain geometry, no UI.

pub mod blend;
pub mod connect;
pub mod envelope;
pub mod fillet;
pub mod join;
pub mod trim;

pub use fillet::{Arc, Corner, CornerKind, Piece};
