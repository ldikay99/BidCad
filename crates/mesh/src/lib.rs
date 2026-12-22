//! The BidCad triangle mesh kernel (ADR-0007): closed triangle meshes from outlines and
//! primitives, exact-as-possible booleans, sections, feature edges and shading data.
//!
//! Lengths are drawing units in `f64`; triangles wind counter-clockwise seen from outside.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use bidcad_geom::Vec3;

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
