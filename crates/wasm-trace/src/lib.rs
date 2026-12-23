//! The path tracer on the graphics card for the browser (ADR-0008): packs a scene for the card
//! and develops what comes back. The render worker (`packages/engine-client/src/card/`) drives
//! the card itself.
//!
//! Its own module, so that neither the engine nor who has no usable card pays for it.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
#![warn(clippy::indexing_slicing)]

#[cfg(target_arch = "wasm32")]
mod bindings;
// The same as in the module of the processor: the page finishes pictures with either.
#[cfg(target_arch = "wasm32")]
#[path = "../../wasm-render/src/finishing.rs"]
mod finishing;
#[cfg(target_arch = "wasm32")]
pub use bindings::{CardScene, CardView};
#[cfg(target_arch = "wasm32")]
pub use finishing::{FinishPlan, finish_recipe, finish_source};
