//! The BidCad triangle mesh kernel (ADR-0007): closed triangle meshes from outlines and
//! primitives, exact-as-possible booleans, sections, feature edges and shading data.
//!
//! Lengths are drawing units in `f64`; triangles wind counter-clockwise seen from outside.
//!
//! # Tour
//!
//! 1. Make an [`Outline`] from polyline vertices (bulges become arcs within a tolerance), or use a
//!    primitive: [`cuboid`], [`wedge`], [`cylinder`], [`pyramid`], [`sphere`], [`torus`].
//! 2. Turn outlines into solids: [`extrude`] (with taper), [`extrude_to_ridge`] (hip roofs),
//!    [`revolve`], [`sweep`], [`tube`], [`duct`], [`loft`].
//! 3. Combine closed solids: [`union`], [`subtract`], [`intersect`]; several tools at once are one
//!    operation. Flush and touching faces are ordinary input.
//! 4. Cut with a [`Plane`]: [`cut_by_plane`], [`clip_to_box`], [`section`].
//! 5. Measure and edit with the methods of [`TriMesh`]; cast rays with a [`Bvh`].
//! 6. [`shade`] makes the arrays a renderer or exporter needs.
//!
//! # Tolerances
//!
//! *Curve tolerance* (`tol` arguments): the largest distance between a curve and its straight
//! pieces, in drawing units. Between 16 and 1024 pieces are used for a full circle.
//!
//! *Coincidence tolerance* (internal): points closer than a billionth of the model's size are one
//! point, and faces that close to a common plane are coplanar. See [`coincidence`].
//!
//! # Errors
//!
//! Every function takes any input: numbers that are not finite, sizes of zero, outlines that
//! cross themselves and results that would be too large give a [`MeshError`] whose text can be
//! shown to the user as it is. Nothing panics.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![deny(clippy::indexing_slicing)]
#![forbid(unsafe_code)]

use bidcad_geom::Vec3;

mod boolean;
mod bvh;
mod cdt;
mod cut;
mod loft;
mod mesh;
mod outline;
mod planar;
mod predicates;
mod region;
mod relief;
mod shade;
mod skeleton;
mod solids;
mod sweep;
mod tree;
mod util;

pub use boolean::{Op, boolean, boolean_with, coincidence, intersect, subtract, union};
pub use bvh::{Bvh, Hit};
pub use cut::{Plane, SectionOutline, clip_to_box, cut_by_plane, section};
pub use loft::{LoftSection, loft};
pub use mesh::Check;
pub use outline::{MAX_OUTLINE_POINTS, Outline};
pub use relief::{Cell, relief};
pub use shade::{PartRange, Shaded, shade};
pub use solids::{circle_segments, cuboid, cylinder, extrude, extrude_to_ridge, pyramid, revolve, sphere, torus, wedge};
pub use sweep::{SweepPath, duct, sweep, tube};

/// Most triangles any operation may produce.
pub const MAX_TRIANGLES: usize = 5_000_000;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MeshError {
    /// Plain-English reason, shown to the user as written.
    #[error("{0}")]
    Invalid(String),
    #[error("the result would have more than {MAX_TRIANGLES} triangles")]
    TooLarge,
}

pub type Result<T> = std::result::Result<T, MeshError>;

/// An indexed triangle mesh. `part` numbers let one mesh carry several materials (a window's
/// frame and glass) and survive booleans.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TriMesh {
    pub points: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    /// One per triangle.
    pub part: Vec<u16>,
}
