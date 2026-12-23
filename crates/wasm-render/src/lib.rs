//! The path tracer for browser workers (ADR-0007): its own small module, loaded when the user
//! renders, so the engine's module stays as it is.
//!
//! The engine worker turns the scene into bytes with [`bidcad_raytrace::scene_to_bytes`]. One
//! worker makes them ready, once, and writes the result where all others can read it: memory they
//! share, or a copy each where the page may have none. Every worker keeps what it needs of it in
//! its own memory. Another worker says what to do and keeps the picture; the rest trace.
//!
//! ```js
//! const o = new RenderOptions();
//! o.width = 1280; o.height = 720; o.samples = 16;
//! const bytes = {                              // `new Uint8Array(new SharedArrayBuffer(n))`
//!   read: (at, into) => { into.set(all.subarray(at, at + into.length)); return true; },
//!   write: (at, b) => all.set(b, at),
//! };
//! new PreparedScene(sceneBytes, o, { progress: (k) => {} }).write(bytes);
//! const picture = new PictureMaker(bytes, o);
//! const tracer = new PathTracer(bytes, o);
//! for (let n = picture.nextRound(); n > 0; n = picture.nextRound()) {
//!   const light = picture.light();
//!   if (light) tracer.remember(light);
//!   for (let i = 0; i < n; i++) picture.merge(tracer.work(picture.task(i)));
//! }
//! const rgba = picture.image(true).take();     // Uint8ClampedArray for an ImageData
//! ```
//!
//! The parts of a round are independent, and may be merged in any order. To cancel, stop asking.
//! Failures throw an `Error` with a plain message.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
#![warn(clippy::indexing_slicing)]

mod materials;
mod measure;
mod session;

#[cfg(target_arch = "wasm32")]
mod bindings;
#[cfg(target_arch = "wasm32")]
mod finishing;
#[cfg(target_arch = "wasm32")]
pub use bindings::{Darkroom, PathTracer, PictureMaker, PreparedScene, RenderOptions, SpeedTest, material_picture};
#[cfg(target_arch = "wasm32")]
pub use finishing::{FinishPlan, finish_recipe, finish_source};

pub use materials::material_image;
pub use measure::Measure;
pub use session::{Picture, Prepared, Settings, Tracer, View};
