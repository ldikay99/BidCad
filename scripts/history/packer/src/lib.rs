//! Packing with a reference in the browser, for the measurements only (docs/architecture/storage-figures.md).
//! Not part of BidCad and of no workspace. To build it (needs clang):
//!
//! ```text
//! cargo build --release --target wasm32-unknown-unknown --manifest-path scripts/history/packer/Cargo.toml
//! wasm-bindgen --target web --out-dir DIR TARGET/wasm32-unknown-unknown/release/packer.wasm
//! wasm-opt -Os --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext DIR/packer_bg.wasm -o DIR/packer_bg.wasm
//! ```

use wasm_bindgen::prelude::*;
use zstd_safe::{CCtx, CParameter, DCtx, DParameter};

fn error(code: usize) -> JsError {
    JsError::new(zstd_safe::get_error_name(code))
}

/// The window covers the reference and the new version, up to 128 MB.
fn window(bytes: usize) -> u32 {
    (usize::BITS - bytes.leading_zeros()).clamp(17, 27)
}

/// `next` as a difference to `base`, or whole when `base` is empty.
#[wasm_bindgen]
pub fn pack(base: &[u8], next: &[u8], level: i32) -> Result<Vec<u8>, JsError> {
    let mut c = CCtx::create();
    c.set_parameter(CParameter::CompressionLevel(level)).map_err(error)?;
    c.set_parameter(CParameter::WindowLog(window(base.len() + next.len()))).map_err(error)?;
    c.set_parameter(CParameter::ContentSizeFlag(true)).map_err(error)?;
    if !base.is_empty() {
        c.set_parameter(CParameter::EnableLongDistanceMatching(true)).map_err(error)?;
        c.ref_prefix(base).map_err(error)?;
    }
    let mut out = Vec::with_capacity(zstd_safe::compress_bound(next.len()));
    c.compress2(&mut out, next).map_err(error)?;
    out.shrink_to_fit();
    Ok(out)
}

/// `size` is what the version has unpacked; more than that is refused.
#[wasm_bindgen]
pub fn unpack(base: &[u8], packed: &[u8], size: usize) -> Result<Vec<u8>, JsError> {
    let mut d = DCtx::create();
    d.set_parameter(DParameter::WindowLogMax(27)).map_err(error)?;
    if !base.is_empty() {
        d.ref_prefix(base).map_err(error)?;
    }
    let mut out = Vec::with_capacity(size);
    d.decompress(&mut out, packed).map_err(error)?;
    Ok(out)
}
