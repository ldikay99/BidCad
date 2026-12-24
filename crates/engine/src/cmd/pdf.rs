//! PDF plans: PDF.SHEETS lists what is in a file and PDF.PICTURE shows a sheet.
//!
//! The reader is the host's ([`set_pdf_reader`]): programs install `bidcad-pdf`; in the browser a module of its own
//! reads the file outside the engine, so there these commands only say so.

mod import;
mod place;

use std::sync::OnceLock;

use bidcad_io::model3d::Image;
use bidcad_pdf::{PdfPicture, PdfSheets};
use serde_json::{Value, json};

use super::file::{base64_decode, base64_encode};
use super::*;
use crate::{Result, Session};

/// Reads PDF files. An error is a plain sentence for people.
pub struct PdfReader {
    /// The sheets with these places (all when empty), of a file with this password.
    pub sheets: fn(Vec<u8>, Option<&str>, &[u32]) -> std::result::Result<PdfSheets, String>,
    /// A sheet as a picture, its longer side so many pixels: RGBA.
    pub picture: fn(Vec<u8>, Option<&str>, u32, u32) -> std::result::Result<(PdfPicture, Vec<u8>), String>,
    /// Sheets as plans, ready to be placed.
    pub convert: fn(Vec<u8>, &bidcad_pdf::PdfImportOptions) -> std::result::Result<Vec<bidcad_pdf::plan::Plan>, String>,
}

static READER: OnceLock<PdfReader> = OnceLock::new();

/// Install the reader; the first one stays.
pub fn set_pdf_reader(r: PdfReader) {
    let _ = READER.set(r);
}

fn reader(cmd: &str) -> Result<&'static PdfReader> {
    READER.get().ok_or_else(|| refused(cmd, "PDF files are not read here. In the browser, open the PDF from the File menu."))
}

/// Largest file read.
const MAX_BYTES: usize = 512 << 20;
/// Longer side of a picture, pixels.
const PICTURE_SIDE: u64 = 1600;
const MAX_PICTURE_SIDE: u64 = 4096;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("pdf.sheets", "List PDF Sheets", run_sheets)
            .interactive(|_| crate::ask::factory("pdf.sheets"))
            .params("{path (or source) | data: base64, sheets?: [n] (default: all; 1 is the first), password?} \u{2192} {title?, count, layers, sheets: [{sheet, label, number?: \"A-101\", title?, width, height (inches), paper?, kind: lines|picture|mixed|text|empty, lines, texts, pictures, objects, scales: [\"1/4\\\" = 1'-0\\\"\"], problem?}]}: what is in a PDF file. Nothing is added to the drawing")
            .noundo(),
        CommandSpec::new("pdf.picture", "Picture of a PDF Sheet", run_picture)
            .interactive(|_| crate::ask::factory("pdf.picture"))
            .params("{path (or source) | data: base64, sheet: n (1 is the first), side?: pixels of the longer side (default 1600, at most 4096), out?: \"FILE.png\", password?} \u{2192} {sheet, width, height, data: base64 PNG | path}: look at a sheet before importing it")
            .noundo(),
        CommandSpec::new("pdf.import", "Import PDF Sheets", import::run_import)
            .interactive(|_| crate::ask::factory("pdf.import"))
            .params("{path (or source) | data: base64 | plan: a plan that the browser's reader converted, sheets: [n] (1 is the first; PDF.SHEETS lists them), scale?: \"1/4\\\" = 1'-0\\\"\"|\"1:50\"|50 for all views (default: the scale written under each view, checked with its dimensions), layers?: auto|color|one, leaveOut?: [titleBlock|notes|tables|legends|pictures|fills|drawnLetters], separate?: true (those parts on layers of their own), place?: [x, y] (default: beside what is there), name?: file name when `data` is given (pictures are kept beside the drawing, or beside this file), password?} \u{2192} {sheets: [{sheet, name, views: [{title?, scale?, ratio, sure: sure|likely|doubtful|unknown, agree, disagree, area}], area, objects, layers, joined, repeated, covers}], doubts: [{sheet, about, message, handles}], message}: sheets become lines, arcs, texts and fills at their true size, side by side, each in a group with its name. One undo"),
        CommandSpec::new("pdf.scale", "Correct the Scale of a PDF Sheet", import::run_scale)
            .interactive(|_| crate::ask::factory("pdf.scale"))
            .params("{points: [[x1, y1], [x2, y2]], length: number (drawing units)|\"12'-6\\\"\"|\"3.5 m\", name?: a sheet or view as PDF.IMPORT named it (default: the one with both points)} \u{2192} {name, factor, objects, message}: makes the imported sheet as large as a length you know says; the first point stays"),
    ]
}

/// The bytes of the file that `p` names.
fn source(s: &Session, cmd: &str, p: &Value) -> Result<Vec<u8>> {
    if let Some(data) = str_param(p, "data") {
        if data.len() / 4 * 3 > MAX_BYTES {
            return Err(refused(cmd, "The file is too large: at most 512 MB."));
        }
        return base64_decode(data).ok_or_else(|| bad(cmd, "`data` is not base64"));
    }
    let path = str_param(p, "path").or_else(|| str_param(p, "source")).map(str::trim).filter(|t| !t.is_empty());
    let path = path.ok_or_else(|| bad(cmd, "`path` (a PDF file) or `data` (base64) is required"))?;
    s.vfs.read(path, MAX_BYTES).map(|b| b.as_ref().clone()).map_err(|e| bad(cmd, e.to_string()))
}

/// Places of sheets: whole numbers from 1 on.
fn places(cmd: &str, p: &Value) -> Result<Vec<u32>> {
    let wrong = || bad(cmd, "`sheets` must be a list of sheet places: whole numbers, 1 is the first");
    let place = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0).ok_or_else(wrong);
    match p.get("sheets") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => a.iter().map(place).collect(),
        Some(v) => Ok(vec![place(v)?]),
    }
}

fn run_sheets(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "pdf.sheets";
    let which = places(cmd, p)?;
    let r = reader(cmd)?;
    let list = (r.sheets)(source(s, cmd, p)?, str_param(p, "password"), &which).map_err(|e| refused(cmd, e))?;
    serde_json::to_value(list).map_err(|e| refused(cmd, e.to_string()))
}

fn run_picture(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "pdf.picture";
    let sheet = p.get("sheet").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
    let sheet = sheet.ok_or_else(|| bad(cmd, "`sheet` (its place in the file, 1 is the first) is required"))?;
    let side = match p.get("side") {
        None | Some(Value::Null) => PICTURE_SIDE,
        Some(v) => v.as_u64().filter(|n| (16..=MAX_PICTURE_SIDE).contains(n)).ok_or_else(|| bad(cmd, "`side` must be 16 to 4096 pixels"))?,
    };
    let out = str_param(p, "out").map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let r = reader(cmd)?;
    let side = u32::try_from(side).unwrap_or(1600);
    let (of, rgba) = (r.picture)(source(s, cmd, p)?, str_param(p, "password"), sheet, side).map_err(|e| refused(cmd, e))?;
    let png = Image { width: of.width, height: of.height, rgba }.to_png().ok_or_else(|| refused(cmd, "The picture could not be made."))?;
    let mut a = json!({ "sheet": of.sheet, "width": of.width, "height": of.height });
    if let Some(o) = a.as_object_mut() {
        match out {
            Some(path) => {
                s.vfs.write(&path, png).map_err(|e| bad(cmd, e.to_string()))?;
                o.insert("path".into(), json!(path));
            }
            None => {
                o.insert("data".into(), json!(base64_encode(&png)));
            }
        }
    }
    Ok(a)
}
