//! The export worker's engine: files (DXF, SVG, PDF, PNG) made from a snapshot of the drawing,
//! away from the editing engine.
//!
//! The browser runs a second instance of the engine module in its own worker (the export
//! worker). The editing engine writes the active drawing as DXF (`doc.snapshot`); that snapshot is
//! moved to the export worker, which reads it into a session of its own ([`Exporter::open`]) and
//! makes the file there ([`Exporter::render`]) while the editing engine keeps answering the
//! person. A slow export never blocks editing, and cancelling it is terminating that worker.
//!
//! The file is made by the engine's own commands, with the same JSON parameters an AI or a script
//! passes to them anywhere (MCP, CLI, `cmd.execute`): `exportpdf` for PDF and `plot` with
//! `output: "png" | "svg"` for images, so a file exported in the browser is the file those commands
//! write. DXF is the drawing written at the version asked for (`version`, `binary`), as SAVEAS
//! writes it, without the export worker's copy counting as saved anywhere.
//!
//! Printing is the job `print`: `exportpdf` with `print: true` makes a print-ready PDF sized to
//! the page setup (paper, orientation, plot area, scale, offsets, centring and plot style table
//! as the parameters or the layout's page setup say), and the job answers with the paper it is
//! sized to ([`PrintPaper`]) so the browser's print dialog can be set up for it.
//!
//! Plain Rust (natively unit-tested); the wasm-bindgen class lives in `export_bindings`.

use bidcad_engine::Session;
use bidcad_engine::cmd::file::{self, SaveAs, Version};
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, limits, map};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The formats the export worker writes.
pub const FORMATS: [&str; 4] = ["dxf", "svg", "pdf", "png"];

/// Longest file name accepted with a snapshot.
const MAX_NAME: usize = 1024;

/// Most bytes of the parameters of one job (as JSON text): far above any real plot setup.
const MAX_PARAMS_JSON: usize = 64 << 10;

/// What to export: the format, and the parameters of the engine command that makes it
/// (`exportpdf` for `pdf` and `print`, `plot` for `png`/`svg`; for `dxf`, `{ version?, binary? }`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportJob {
    pub format: String,
    #[serde(default)]
    pub params: Value,
}

/// What [`Exporter::open`] found in the snapshot.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loaded {
    /// The layouts of the drawing, in tab order (model space is `Model`).
    pub layouts: Vec<String>,
    /// Objects in model space.
    pub model_entities: u32,
}

/// A file the export worker made.
#[derive(Clone, Debug, PartialEq)]
pub struct Rendered {
    pub bytes: Vec<u8>,
    /// MIME type of the file.
    pub mime: &'static str,
    /// The layout (or `Model`) it shows; empty for DXF.
    pub layout: String,
    /// The paper a print job's PDF is sized to (`None` for exports).
    pub paper: Option<PrintPaper>,
}

/// The paper of a print-ready PDF: its first page's size as it lies on the paper.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintPaper {
    /// Page width and height in millimetres (as printed: a landscape page is wider than tall).
    pub width_mm: f64,
    pub height_mm: f64,
    pub landscape: bool,
    /// Pages in the file.
    pub pages: u32,
}

impl PrintPaper {
    /// The paper of a PDF the plotter wrote (`None` when it has no page size).
    pub fn of_pdf(bytes: &[u8]) -> Option<PrintPaper> {
        let sizes = bidcad_io::pdf::media_sizes(bytes);
        let (w, h) = *sizes.first()?;
        // Points to millimetres, to a hundredth.
        let mm = |pt: f64| (pt * 25.4 / 72.0 * 100.0).round() / 100.0;
        Some(PrintPaper { width_mm: mm(w), height_mm: mm(h), landscape: w > h, pages: map::to_u32(sizes.len()) })
    }
}

/// The engine of the export worker: one session holding the snapshot being exported.
pub struct Exporter {
    session: Session,
    loaded: bool,
}

impl Default for Exporter {
    fn default() -> Self {
        Exporter::new()
    }
}

fn err(code: ErrorCode, message: impl Into<String>) -> ErrorInfo {
    ErrorInfo::new(code, message)
}

fn bad(message: impl Into<String>) -> ErrorInfo {
    err(ErrorCode::BadParams, message)
}

/// The MIME type of an exported format.
pub fn mime(format: &str) -> &'static str {
    match format {
        "dxf" => "application/dxf",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "png" => "image/png",
        _ => "application/octet-stream",
    }
}

/// The parameters as a JSON object (no parameters: an empty one); anything else is refused.
fn params_object(v: &Value) -> Result<Map<String, Value>, ErrorInfo> {
    let size = serde_json::to_string(v).map(|s| s.len()).unwrap_or(usize::MAX);
    if size > MAX_PARAMS_JSON {
        return Err(err(ErrorCode::TooLarge, format!("the export parameters are too large: {size} bytes (at most {MAX_PARAMS_JSON})")));
    }
    match v {
        Value::Null => Ok(Map::new()),
        Value::Object(o) => Ok(o.clone()),
        _ => Err(bad("the export parameters must be an object")),
    }
}

impl Exporter {
    /// An exporter with no drawing; installs the engine's host hooks.
    pub fn new() -> Self {
        crate::hooks::install();
        Exporter { session: Session::new(), loaded: false }
    }

    /// A drawing is loaded ([`Exporter::open`]).
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Register a TrueType/OpenType font for the text of the exports, as `fonts.register` does
    /// in the editing engine (the export worker has a font registry of its own).
    pub fn register_font(&mut self, name: &str, aliases: Vec<String>, bytes: &[u8]) -> Result<p::FontRegistered, ErrorInfo> {
        let prm = p::FontRegisterParams { name: name.to_string(), aliases };
        crate::fonts::register(&mut self.session, &prm, Some(bytes))
    }

    /// Read the snapshot (DXF bytes the editing engine wrote, `name` gives the format) as the
    /// drawing to export, replacing the one before.
    pub fn open(&mut self, bytes: &[u8], name: &str) -> Result<Loaded, ErrorInfo> {
        if bytes.len() > limits::MAX_FILE_BYTES {
            return Err(err(
                ErrorCode::TooLarge,
                format!("the drawing is too large to export here: {} MB (at most {} MB)", bytes.len() >> 20, limits::MAX_FILE_BYTES >> 20),
            ));
        }
        if name.len() > MAX_NAME {
            return Err(err(ErrorCode::TooLarge, format!("file name too long: {} bytes (at most {MAX_NAME})", name.len())));
        }
        // A fresh session for every snapshot: the drawing before is gone with the old one.
        self.session = Session::new();
        self.loaded = false;
        let f = file::read_data(bytes, name).map_err(|e| map::error(&e))?;
        self.session.finish_open(f).map_err(|e| map::error(&e))?;
        self.loaded = true;
        let d = self.session.doc().map_err(|e| map::error(&e))?;
        let mut layouts = vec!["Model".to_string()];
        layouts.extend(d.layouts.iter().map(|l| l.name.clone()));
        let model_entities = map::to_u32(d.model.len());
        Ok(Loaded { layouts, model_entities })
    }

    /// Make the file `job` asks for from the loaded drawing.
    pub fn render(&mut self, job: &ExportJob) -> Result<Rendered, ErrorInfo> {
        if !self.loaded {
            return Err(err(ErrorCode::NoDocument, "no drawing to export: the snapshot was not read"));
        }
        let format = job.format.trim().trim_start_matches('.').to_ascii_lowercase();
        let mut params = params_object(&job.params)?;
        // The export worker hands the file back; it never writes or delivers one itself.
        params.remove("path");
        match format.as_str() {
            "dxf" => self.dxf(&params),
            "pdf" => {
                params.remove("output");
                self.command("exportpdf", params, "pdf")
            }
            "png" | "svg" => {
                params.insert("output".into(), Value::String(format.clone()));
                self.command("plot", params, if format == "png" { "png" } else { "svg" })
            }
            "print" => {
                // A print-ready PDF: sized to the page setup (or the paper asked for), printed at
                // 100 %, without PDF layers unless asked; the paper comes back with it.
                params.remove("output");
                params.insert("print".into(), Value::Bool(true));
                params.entry("layers").or_insert(Value::Bool(false));
                let mut r = self.command("exportpdf", params, "pdf")?;
                r.paper = Some(PrintPaper::of_pdf(&r.bytes).ok_or_else(|| err(ErrorCode::Internal, "the print file has no page size"))?);
                Ok(r)
            }
            other => Err(bad(format!("cannot export `{other}`: the format must be one of {} (or `print`)", FORMATS.join(", ")))),
        }
    }

    /// The drawing as DXF at `version` (default: its own), ASCII or `binary`.
    fn dxf(&self, params: &Map<String, Value>) -> Result<Rendered, ErrorInfo> {
        let version = match params.get("version") {
            None | Some(Value::Null) => None,
            Some(Value::String(v)) => {
                Some(Version::parse(v).ok_or_else(|| bad(format!("unknown DXF version `{v}` (R2000, R2004, R2007, R2010, R2013 or R2018)")))?)
            }
            Some(_) => return Err(bad("`version` must be a DXF version such as \"R2018\"")),
        };
        let binary = match params.get("binary") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(bad("`binary` must be true or false")),
        };
        let bytes = file::drawing_bytes(&self.session, "export.dxf", &SaveAs { version, binary }).map_err(|e| map::error(&e))?;
        Ok(Rendered { bytes, mime: mime("dxf"), layout: String::new(), paper: None })
    }

    /// Run the engine command `id` (its JSON form) and take the file it answers with (base64
    /// `data`).
    fn command(&mut self, id: &str, params: Map<String, Value>, format: &str) -> Result<Rendered, ErrorInfo> {
        let result = self.session.execute(id, &Value::Object(params)).map_err(|e| map::error(&e))?;
        let data = result.get("data").and_then(Value::as_str).ok_or_else(|| err(ErrorCode::Internal, format!("`{id}` gave no file to export")))?;
        let bytes = file::base64_decode(data).ok_or_else(|| err(ErrorCode::Internal, format!("`{id}` gave a file that could not be decoded")))?;
        let layout = result.get("layout").and_then(Value::as_str).unwrap_or_default().to_string();
        Ok(Rendered { bytes, mime: mime(format), layout, paper: None })
    }

    /// Drop the loaded drawing (its memory is reused by the next one).
    pub fn clear(&mut self) {
        self.session = Session::new();
        self.loaded = false;
    }
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;
