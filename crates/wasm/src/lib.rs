//! The BidCad engine in the browser.
//!
//! [`Facade`] owns one engine [`Session`](bidcad_engine::Session) and answers protocol
//! requests ([`bidcad_protocol::Request`]) with a [`bidcad_protocol::Response`] carrying a
//! [`bidcad_protocol::StateDelta`]. It is plain Rust, so it is unit-tested natively; the
//! wasm-bindgen layer (`bindings`, wasm32 only) wraps it in the `Engine` class and the worker
//! entry (`start_worker`), which receives requests by `postMessage` and posts responses, deltas
//! and delivered files back, moving file bytes as transferred `ArrayBuffer`s.
//!
//! The engine is I/O-agnostic: [`hooks::install`] gives it file formats, plotting, the DXF
//! entity codec and file delivery before the first session exists.
//!
//! The same module also serves the export worker ([`export`], the `Exporter` class): a second
//! instance that makes DXF, SVG, PDF and PNG files from a snapshot of the drawing while the editing
//! engine keeps answering.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
#![warn(clippy::indexing_slicing)]

mod cameras3d;
pub mod export;
mod export3d;
mod ext;
mod facade;
pub mod film;
pub mod fonts;
mod handles3d;
mod hands3d;
pub mod hooks;
mod input3d;
mod loading;
mod reach3d;
pub mod render;
mod scene3d;
mod split;
mod tour3d;
mod trail3d;
mod view3d;
mod walk3d;

#[cfg(target_arch = "wasm32")]
mod bindings;
#[cfg(target_arch = "wasm32")]
mod export_bindings;
#[cfg(target_arch = "wasm32")]
pub use bindings::{Engine, start_worker};
#[cfg(target_arch = "wasm32")]
pub use export_bindings::Exporter;

pub use facade::{Facade, Outcome};
#[cfg(target_arch = "wasm32")]
pub use render::GpuRenderer;
pub use render::{NoopRenderer, Overlay, Renderer};

/// The engine's version (the crate's).
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// This build answers the `debug.*` protocol methods.
pub const TEST_HOOKS: bool = cfg!(feature = "test-hooks");

#[cfg(test)]
mod tests;
