//! The PDF reader for the browser: the page's worker (`packages/engine-client/src/pdf/`) opens a file with it,
//! lists its sheets and draws small pictures of them. The file never leaves the computer.
//!
//! Its own module, so that only who opens a PDF pays for it, and so that a file that brings it down takes
//! nothing else along.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
#![warn(clippy::indexing_slicing)]

#[cfg(target_arch = "wasm32")]
mod bindings;
#[cfg(target_arch = "wasm32")]
pub use bindings::{PdfFile, SheetPixels};
