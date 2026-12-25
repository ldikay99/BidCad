//! The 3D scene of a drawing (ADR-0007): what the 3D view, the path tracer and the exporters
//! draw. The scene is in **metres, +Z up, right-handed**, whatever the drawing's units.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod alive;
mod build;
pub mod components;
pub mod coplanar;
pub mod edges;
pub mod ground;
pub mod hidden_line;
pub mod layer;
pub mod library;
pub mod looks;
pub mod moving;
pub mod pattern;
pub mod picture;
pub mod picture_looks;
pub mod plan;
mod plan_symbol;
pub mod tour;
mod types;
pub mod walk;

pub use build::{
    BuildOptions, Cache, OnScreen, Steps, alike, build, build_watched, build_with, building_plan, evaluate, letter_plan, metres_per_unit, solid,
};
pub use plan_symbol::{
    DASH, PlanLine, PlanPen, PlanSymbol, PlanSymbols, Shows, SymbolLater, joins, joins_changed, mesh_box, outlines_first, plan_symbol,
};
pub use types::*;
