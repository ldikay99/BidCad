//! The path tracer for browser workers (ADR-0007): its own small module, loaded when the user
//! renders, so the engine's module stays as it is.
//!
//! The engine worker turns the scene into bytes with [`bidcad_raytrace::scene_to_bytes`]; every
//! render worker makes a `PathTracer` from a copy of them. One of them (or another worker) also
//! merges:
//!
//! ```js
//! const o = new RenderOptions();
//! o.width = 1280; o.height = 720; o.samples = 128;
//! const t = new PathTracer(sceneBytes, o);
//! const jobs = t.jobs();                       // Uint32Array: x, y, width, height, first, end
//! const part = t.renderTile(...jobs.subarray(0, 6)); // Uint8Array, may be transferred
//! t.merge(part);
//! const rgba = t.image(true);                  // Uint8ClampedArray for an ImageData
//! ```
//!
//! After each round of tiles every pixel has the same number of samples, so `image(false)` gives
//! a preview. To cancel, stop asking for tiles. Failures throw an `Error` with a plain message.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
#![warn(clippy::indexing_slicing)]

mod session;

#[cfg(target_arch = "wasm32")]
mod bindings;
#[cfg(target_arch = "wasm32")]
pub use bindings::{PathTracer, RenderOptions};

pub use session::{Session, Settings, View};
