//! The 3D scene of a drawing (ADR-0007): what the 3D view, the path tracer and the exporters
//! draw. The scene is in **metres, +Z up, right-handed**, whatever the drawing's units.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod build;
pub mod components;
pub mod library;
pub mod pattern;
pub mod plan;
mod types;

pub use build::{BuildOptions, Cache, build, build_with, evaluate, metres_per_unit, solid};
pub use types::*;
