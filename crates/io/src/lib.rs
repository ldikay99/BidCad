//! BidCad file formats: DXF/DWG read, SVG and SVGZ import, SVG/PNG/PDF export (plotting), 3D models in and
//! out.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod base64;
/// What a DXF file holds that BidCad doesn't model, kept and written back.
mod dxf_raw;

mod dxf_ext;
mod dxf_image;
mod dxf_mleader;
/// 3D objects in DXF: MESH and polyface records with the definition beside them.
mod dxf_model3d;
/// Named page setups (PLOTSETTINGS) and the plot settings of layouts.
mod dxf_pagesetup;
mod dxf_read;
mod dxf_table;
mod dxf_write;
mod dxf_xref;
/// 3D interchange: GLB, glTF, OBJ, STL and Blender.
pub mod model3d;
mod parallel;
pub mod pdf;
pub mod plotter;
pub mod svg;
mod svg_read;

/// Multilines and their styles (MLINE, MLINESTYLE).
mod dxf_mline;

use bidcad_doc::{Drawing, Space};
use bidcad_geom::Bounds2;

/// Plot style table files (`.ctb` / `.stb`, compressed or as text, and BidCad's own JSON).
pub use bidcad_doc::plotstyle_file;
pub use bidcad_dxf::Version;
pub use dxf_model3d::{MeshDetail, MeshOf, is_sound_model};
pub use dxf_read::entity_from_groups;
pub use dxf_write::entity_groups;
pub use pdf::{PdfOptions, pdf, plot};

/// How a drawing is saved as DXF or DWG.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaveOptions {
    /// The file version; `None` saves in the drawing's own version ([`save_version`]).
    pub version: Option<Version>,
    /// Binary instead of ASCII DXF (DXF only; DWG is always binary).
    pub binary: bool,
}

/// The version a drawing is saved in when none is asked for: the version of the file it was
/// read from (`$ACADVER`, the nearest one BidCad writes), and 2018 for a new drawing.
pub fn save_version(d: &Drawing) -> Version {
    d.header.get("ACADVER").and_then(bidcad_doc::HVal::as_str).and_then(Version::for_acadver).unwrap_or_default()
}

#[derive(Debug, thiserror::Error)]
pub enum IoError {
    #[error("{0}")]
    Format(String),
    #[error("unsupported file type `{0}`")]
    Unsupported(String),
    /// A file that could not be opened ([`read`], [`read_dxf`]): a stable `code` for hosts to map
    /// to their own words, and a plain English sentence that never quotes the file's bytes.
    #[error("{message}")]
    Read { code: ReadError, message: String },
}

impl IoError {
    /// The stable code of a file that could not be opened; `None` for writing and export errors.
    pub fn read_code(&self) -> Option<ReadError> {
        match self {
            IoError::Read { code, .. } => Some(*code),
            _ => None,
        }
    }
    fn read(code: ReadError, message: impl Into<String>) -> Self {
        IoError::Read { code, message: message.into() }
    }
}

/// Why a file could not be opened, as a stable code ([`ReadError::code`]). The codes are part of
/// the engine's contract with its hosts (web UI, MCP, CLI): a host shows its own text for a code
/// and may fall back to the error's message, which is already a plain sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReadError {
    /// `file.empty`: no bytes, or only blank lines.
    Empty,
    /// `file.not-drawing`: the content is not a drawing of the format its name says (plain text,
    /// an image, a DXF without sections).
    NotDrawing,
    /// `file.damaged`: a DXF whose structure breaks partway through.
    Damaged,
    /// `file.truncated`: the data stops in the middle of a group (an incomplete copy or download).
    Truncated,
    /// `file.too-large`: more data than BidCad reads in one drawing.
    TooLarge,
    /// `file.unsupported-type`: an extension BidCad does not open.
    UnsupportedType,
    /// `file.dwg-unreadable`: the DWG converter could not read the file, or DWG is not available in
    /// this build.
    DwgUnreadable,
    /// `file.svg-invalid`: an SVG or SVGZ file that cannot be read.
    SvgInvalid,
}

impl ReadError {
    /// Every code, for hosts that build a table of messages.
    pub const ALL: [ReadError; 8] = [
        ReadError::Empty,
        ReadError::NotDrawing,
        ReadError::Damaged,
        ReadError::Truncated,
        ReadError::TooLarge,
        ReadError::UnsupportedType,
        ReadError::DwgUnreadable,
        ReadError::SvgInvalid,
    ];
    /// The stable code text, such as `file.damaged`.
    pub fn code(self) -> &'static str {
        match self {
            ReadError::Empty => "file.empty",
            ReadError::NotDrawing => "file.not-drawing",
            ReadError::Damaged => "file.damaged",
            ReadError::Truncated => "file.truncated",
            ReadError::TooLarge => "file.too-large",
            ReadError::UnsupportedType => "file.unsupported-type",
            ReadError::DwgUnreadable => "file.dwg-unreadable",
            ReadError::SvgInvalid => "file.svg-invalid",
        }
    }
}

/// A DXF parse failure as a read error with its code. `bytes` tells an empty file from one that
/// is not DXF at all.
fn dxf_parse_error(e: &bidcad_dxf::DxfError, bytes: &[u8]) -> IoError {
    use bidcad_dxf::DxfError;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return IoError::read(ReadError::Empty, "The file is empty.");
    }
    match e {
        // Nothing on the first line looks like DXF: some other kind of file.
        DxfError::NotDxf | DxfError::BadCode { line: 0 | 1, .. } => IoError::read(ReadError::NotDrawing, "The file is not a DXF drawing."),
        DxfError::BadCode { .. } => IoError::read(ReadError::Damaged, e.to_string()),
        DxfError::Eof => IoError::read(ReadError::Truncated, e.to_string()),
        DxfError::TooLarge { .. } => IoError::read(ReadError::TooLarge, e.to_string()),
    }
}

/// Plain text of a detail BidCad's own readers produced, safe to show: control characters (a
/// byte quoted from the file) become spaces and the text is cut at 160 characters.
fn plain_detail(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(160).collect();
    t.trim().trim_end_matches('.').to_string()
}

pub type Result<T> = std::result::Result<T, IoError>;

fn ext(name: &str) -> String {
    std::path::Path::new(name).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Read a drawing; the format comes from the content (DXF ASCII/binary, DWG) or the name
/// (SVG and gzip-compressed SVGZ). Errors are [`IoError::Read`] with a [`ReadError`] code.
/// What reading left out (objects with invalid numbers or beyond the safe coordinate range,
/// records BidCad does not model, DWG records the converter skipped) is listed in
/// [`Drawing::read_notes`], shown to the person after the drawing opens.
pub fn read(bytes: &[u8], name: &str) -> Result<Drawing> {
    if bidcad_dwg::is_dwg(bytes) {
        let (dxf, notes) = bidcad_dwg::dwg_to_dxf_noted(bytes, bidcad_dwg::Limits::DEFAULT).map_err(|e| dwg_error(&e))?;
        let mut d = dxf_read::read(&dxf).map_err(|e| {
            IoError::read(ReadError::DwgUnreadable, format!("The DWG file could not be converted: {}.", plain_detail(&e.to_string())))
        })?;
        // The converter's notes first, then what the DXF reader left out.
        d.read_notes = notes.into_iter().chain(std::mem::take(&mut d.read_notes)).collect();
        return Ok(d);
    }
    match ext(name).as_str() {
        "svg" | "svgz" => svg_read::read(bytes).map_err(|e| match e {
            IoError::Format(m) => {
                IoError::read(ReadError::SvgInvalid, format!("The SVG file cannot be read: {}.", plain_detail(m.strip_prefix("SVG: ").unwrap_or(&m))))
            }
            other => other,
        }),
        "dxf" | "" => dxf_read::read(bytes),
        e if bytes.len() > 4 => dxf_read::read(bytes).map_err(|_| unsupported_type(e)),
        e => Err(unsupported_type(e)),
    }
}

fn unsupported_type(ext: &str) -> IoError {
    let ext = plain_detail(ext);
    IoError::read(ReadError::UnsupportedType, format!("Files of type .{ext} cannot be opened: open a DXF, DWG or SVG file."))
}

/// A DWG conversion failure: the size limit and the web build's message are kept, anything the
/// third-party converter said is replaced by a plain sentence.
fn dwg_error(e: &str) -> IoError {
    if e.contains("larger than the") {
        return IoError::read(
            ReadError::TooLarge,
            format!("{}.", plain_detail(e.strip_prefix("DWG: ").unwrap_or(e))).replacen("the file", "The DWG file", 1),
        );
    }
    if e.contains("web build") {
        return IoError::read(ReadError::DwgUnreadable, format!("{}.", plain_detail(e)));
    }
    IoError::read(ReadError::DwgUnreadable, "The DWG file could not be read: it may be damaged, or saved in a version BidCad does not read.")
}

/// Write a drawing in the format chosen by the name's extension. Images (PNG, SVG, PDF) show
/// model space fitted to its extents. DXF and DWG are written in the drawing's version
/// ([`save_version`]), DXF as ASCII.
pub fn write(d: &Drawing, name: &str) -> Result<Vec<u8>> {
    write_framed(d, name, None)
}

/// Like [`write`], with the DXF/DWG version and binary DXF chosen by `opts`. Binary applies to
/// DXF only; asking for it with another format is an error.
pub fn write_with(d: &Drawing, name: &str, opts: &SaveOptions) -> Result<Vec<u8>> {
    write_with_meshes(d, name, opts, None)
}

/// Like [`write_with`], with the evaluated triangles of 3D objects for the programs that show a
/// DXF or DWG (BidCad reads their definitions). Without `mesh_of` other programs see imported
/// meshes as they are and a box in place of everything else. Shown in [`MeshDetail::Light`].
pub fn write_with_meshes(d: &Drawing, name: &str, opts: &SaveOptions, mesh_of: Option<MeshOf>) -> Result<Vec<u8>> {
    write_with_detail(d, name, opts, MeshDetail::default(), mesh_of)
}

/// Like [`write_with_meshes`], choosing how much of the 3D objects other programs see. The
/// file means the same to BidCad in every detail; [`MeshDetail::Boxes`] never calls `mesh_of`.
pub fn write_with_detail(d: &Drawing, name: &str, opts: &SaveOptions, detail: MeshDetail, mesh_of: Option<MeshOf>) -> Result<Vec<u8>> {
    let version = opts.version.unwrap_or_else(|| save_version(d));
    match ext(name).as_str() {
        "dxf" | "" => {
            let tags = dxf_write::tags(d, version, detail, mesh_of);
            Ok(if opts.binary {
                bidcad_dxf::write_binary(&tags, version.utf8())
            } else {
                bidcad_dxf::write_ascii_as(&tags, version.utf8()).into_bytes()
            })
        }
        // The DWG bridge reads our R2000 DXF and writes the DWG at the version asked for. Without
        // one, at least 2004: R2000 DWG has no true colours, transparency, table styles or
        // gradients, so a drawing from an R2000 DXF doesn't lose them by default.
        "dwg" if !opts.binary => {
            let version = opts.version.unwrap_or_else(|| version.max(Version::R2004));
            bidcad_dwg::dxf_to_dwg_as(dxf_write::dwg_bridge(d, version, detail, mesh_of).as_bytes(), version.code()).map_err(IoError::Format)
        }
        e if opts.binary => Err(IoError::Format(format!("binary output is for DXF files, not `{e}`"))),
        _ => write_framed(d, name, None),
    }
}

/// Like [`write`], but image formats (PNG, SVG, PDF) show `window` (a model-space rectangle in
/// drawing units, centred and scaled to fit the image without distortion) instead of the
/// extents. Formats that are not images (DXF, DWG) ignore the window. The window is checked with
/// [`check_window`].
pub fn write_framed(d: &Drawing, name: &str, window: Option<Bounds2>) -> Result<Vec<u8>> {
    // A drawing template (.dwt) is DWG content.
    if ext(name) == "dwt" {
        return write_framed(d, &format!("{name}.dwg"), None);
    }
    if let Some(w) = &window
        && is_image(name)
    {
        check_window(w)?;
    }
    match ext(name).as_str() {
        "dxf" | "" | "dwg" => write_with(d, name, &SaveOptions::default()),
        "svg" => Ok(svg::export_window(d, &Space::Model, window).into_bytes()),
        "png" => png_framed(d, &Space::Model, 2400, 1600, window),
        "pdf" => pdf::pdf(d, &Space::Model, &PdfOptions { compress: true, window, ..PdfOptions::default() }),
        e => Err(IoError::Unsupported(e.to_string())),
    }
}

/// Whether `name` is written as an image (PNG, SVG, PDF), i.e. whether framing applies to it.
pub fn is_image(name: &str) -> bool {
    matches!(ext(name).as_str(), "png" | "svg" | "pdf")
}

/// Largest coordinate magnitude accepted in an export window.
pub const MAX_WINDOW_COORD: f64 = 1.0e12;

/// Validate an export window: finite corners within ±[`MAX_WINDOW_COORD`], and a width and height
/// that are positive and not vanishingly small next to the coordinates (at least 1e-9 of the
/// largest coordinate magnitude, and at least 1e-9 drawing units).
pub fn check_window(w: &Bounds2) -> Result<()> {
    let coords = [w.min.x, w.min.y, w.max.x, w.max.y];
    if coords.iter().any(|c| !c.is_finite()) {
        return Err(IoError::Format("export window: coordinates must be finite numbers".into()));
    }
    let mag = coords.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
    if mag > MAX_WINDOW_COORD {
        return Err(IoError::Format(format!("export window: coordinates must lie within ±{MAX_WINDOW_COORD:e}")));
    }
    let min_side = mag.max(1.0) * 1e-9;
    let (width, height) = (w.max.x - w.min.x, w.max.y - w.min.y);
    if !(width >= min_side && height >= min_side) {
        return Err(IoError::Format(format!("export window: width and height must be positive (got {width} x {height})")));
    }
    Ok(())
}

/// Render a space to PNG, fitted to its extents.
pub fn png(d: &Drawing, space: &Space, width: u32, height: u32) -> Result<Vec<u8>> {
    png_framed(d, space, width, height, None)
}

/// Render a space to PNG showing `window` (centred, fitted without margin), or fitted to its
/// extents (5% margin) when `window` is `None`. Objects are drawn with their transparency, as on
/// screen.
pub fn png_framed(d: &Drawing, space: &Space, width: u32, height: u32, window: Option<Bounds2>) -> Result<Vec<u8>> {
    let lineweights = export_lineweights(d, space);
    let list = bidcad_render::build(d, space, &bidcad_render::Options { transparency: true, lineweights, ..bidcad_render::Options::default() });
    let view = png_view(&list.bounds, width, height, window);
    // Lineweights are millimetres of paper: as many pixels as the plot of this view would give.
    let px_per_mm = if lineweights { view.scale / paper_mm_per_unit(d, space, &window.unwrap_or(list.bounds)) } else { 0.0 };
    let px_per_mm = if px_per_mm.is_finite() && px_per_mm > 0.0 { px_per_mm.min(MAX_PX_PER_MM) as f32 } else { 0.0 };
    let ro = bidcad_render::raster::RasterOptions { px_per_mm, ..bidcad_render::raster::RasterOptions::default() };
    bidcad_render::raster::render_png(&list, &view, &ro).ok_or_else(|| IoError::Format("render failed".into()))
}

/// Upper bound of the lineweight scale of image exports (pixels per millimetre of paper, about
/// 25 000 dpi): a degenerate view can't turn a lineweight into an image-sized stroke.
const MAX_PX_PER_MM: f64 = 1000.0;

/// Whether image and SVG exports of `space` draw object lineweights, as its plot does: the
/// layout's page setup for a layout, always for model space.
pub fn export_lineweights(d: &Drawing, space: &Space) -> bool {
    match space.layout() {
        Some(_) => pdf::page_for(d, space, &PdfOptions::default()).is_ok_and(|p| p.lineweights),
        None => true,
    }
}

/// Millimetres of paper per drawing unit in the default plot of `space` (the PDF path): a layout
/// at 1:1 in its paper units, model space fitted to its default sheet so that `shown` fills
/// the printable area. Image and SVG exports draw lineweights at this scale, so a 0.5 mm line
/// keeps its weight next to a 0.18 mm one exactly as on the plotted sheet. Always finite and
/// positive (1 when the space has no sheet).
pub fn paper_mm_per_unit(d: &Drawing, space: &Space, shown: &Bounds2) -> f64 {
    let Ok(page) = pdf::page_for(d, space, &PdfOptions::default()) else { return 1.0 };
    let sheet = bidcad_render::Sheet::from_page(&page, bidcad_render::paper::page_unit_mm(d, &page));
    let k = match space {
        Space::Model => pdf::plot_scale(shown, &sheet, true, None) * sheet.unit_mm,
        _ => sheet.unit_mm,
    };
    if k.is_finite() && k > 0.0 { k } else { 1.0 }
}

/// The raster view a PNG export uses.
pub fn png_view(extents: &Bounds2, width: u32, height: u32, window: Option<Bounds2>) -> bidcad_render::raster::View {
    match window {
        Some(w) => bidcad_render::raster::View::fit(&w, width, height, 0.0),
        None => bidcad_render::raster::View::fit(extents, width, height, 0.05),
    }
}

pub fn read_dxf(bytes: &[u8]) -> Result<Drawing> {
    dxf_read::read(bytes)
}
/// The drawing as R2000 ASCII DXF, whatever its own version ([`write_with`] chooses one).
pub fn write_dxf(d: &Drawing) -> String {
    dxf_write::write(d)
}

/// Regions, written as closed polylines.
mod dxf_region;

#[cfg(test)]
mod tests;
