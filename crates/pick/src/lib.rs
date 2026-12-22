//! What runs at every move of the cursor: the spatial index, picking and window selection, object
//! snaps, tracking, and the plan outlines of 3D objects.
//!
//! A crate of its own so the browser engine compiles it for speed while the commands above it are
//! compiled for size (docs/performance.md, "Engine wasm size"). Plain functions over a drawing: no
//! session, prompts or settings. The engine adds those and re-exports everything under its own
//! paths (`bidcad_engine::{select, snap, spatial}`).

mod boxes;
pub mod component;
pub mod offset;
pub mod outline;
pub mod select;
pub mod snap;
pub mod spatial;
pub mod wallpath;
pub mod xf;
