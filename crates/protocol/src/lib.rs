//! The BidCad engine worker protocol.
//!
//! The browser's main thread talks to the engine worker with request envelopes
//! `{ id, method, params }` ([`Envelope`], [`Request`]) and receives [`WorkerMessage`]s: a
//! [`Response`] per request (`{ id, ok | err, delta }`) and unsolicited events. Every response
//! carries a [`StateDelta`] with what changed, so the UI never polls the engine.
//!
//! The types are data only: serde (camelCase JSON, the same shape `serde-wasm-bindgen` produces)
//! plus `ts-rs`, which exports them to `packages/protocol` (`cargo xtask types`; generated files
//! are never edited by hand). [`map`] converts between these types and the engine's own.
//!
//! Wire rules: entity handles are upper-case hexadecimal strings; integers that reach
//! TypeScript are `u32` (never `u64`, which would become `bigint`); file bytes never travel in
//! these structs but next to the message as a transferred `ArrayBuffer` (`bytes`).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
#![warn(clippy::indexing_slicing)]

pub mod colors;
mod delta;
mod dto;
mod envelope;
mod export;
mod ext;
mod handle3d;
mod input;
pub mod map;
mod move3d;
mod record;
mod tour3d;
mod view3d;

/// PDF plans: the results of the commands `pdf.*` and what the browser's reader says.
pub use bidcad_pdf::{
    PdfConverted, PdfDoubt, PdfDoubtCode, PdfImportOptions, PdfImported, PdfLayers, PdfPart, PdfPicture, PdfProblemCode, PdfProgress, PdfRefusalCode,
    PdfSheet, PdfSheetKind, PdfSheets, PdfStage, PdfSure, PdfView,
};
pub use delta::*;
pub use dto::*;
pub use envelope::*;
pub use export::{export_typescript, ext_methods_ts, methods_ts};
pub use ext::*;
pub use handle3d::*;
pub use input::*;
pub use move3d::*;
pub use record::*;
pub use tour3d::*;
pub use view3d::*;

/// Bumped on every change that is not backward compatible. The client checks it against the
/// worker's `ready` message and refuses a mismatch (a cached app shell with a newer wasm).
pub const PROTOCOL_VERSION: u32 = 2;

/// Size limits the worker enforces on what the client sends (the boundary is untrusted).
pub mod limits {
    /// Largest drawing file opened in the browser (bytes). The server accepts more; a bigger
    /// drawing is opened there or split.
    pub const MAX_FILE_BYTES: usize = 256 << 20;
    /// Longest command line or command name.
    pub const MAX_TEXT_BYTES: usize = 1 << 20;
    /// Longest script.
    pub const MAX_SCRIPT_BYTES: usize = 16 << 20;
    /// Most handles in one selection or query.
    pub const MAX_HANDLES: usize = 1_000_000;
    /// Most entities described in one `query.entities` answer.
    pub const MAX_ENTITY_DETAILS: usize = 10_000;
    /// Most inputs in one replayed interactive record.
    pub const MAX_RECORD_INPUTS: usize = 100_000;
}

/// Serde helper: a field that is absent (`None`), `null` (`Some(None)`) or a value.
pub(crate) fn double_option<'de, T, D>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    T: serde::Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    serde::Deserialize::deserialize(d).map(Some)
}

#[cfg(test)]
mod tests;
