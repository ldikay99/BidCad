//! What the commands `pdf.*`, the browser's reader and the strip of sheets say to each other.
//!
//! The same types reach TypeScript through `bidcad-protocol` (feature `ts`). Lengths of paper are inches and
//! places on a sheet are points (1/72 inch) from its lower left corner, as the sheet is looked at.

use serde::{Deserialize, Serialize};
#[cfg(feature = "ts")]
use ts_rs::TS;

/// What a sheet mostly holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum PdfSheetKind {
    /// Drawn lines: it can be converted.
    Lines,
    /// A scanned or photographed sheet: there are no lines to convert, only a picture.
    Picture,
    /// Lines and large pictures.
    Mixed,
    /// Mostly words: specifications, tables, a cover.
    Text,
    #[default]
    Empty,
}

/// A sheet of a PDF file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PdfSheet {
    /// Its place in the file, 1 the first.
    pub sheet: u32,
    /// How the file numbers it: `A-101`, `iv`, else its place.
    pub label: String,
    /// The sheet number in its title block, as far as it was recognised: `A-101`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub number: Option<String>,
    /// Its title, as far as it was recognised: `FURNISHED FLOOR PLAN`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<String>,
    /// Inches, as it is looked at.
    pub width: f64,
    pub height: f64,
    /// The paper it is, when it is a usual one: `ARCH D`, `A1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub paper: Option<String>,
    pub kind: PdfSheetKind,
    /// Lines and filled shapes drawn, lines of text, and pictures.
    pub lines: u32,
    pub texts: u32,
    pub pictures: u32,
    /// All of them.
    pub objects: u32,
    /// The scales written on it, each once: `1/4" = 1'-0"`.
    pub scales: Vec<String>,
    /// Why it cannot be converted, or only in part.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub problem: Option<String>,
    /// The same, for programs that have their own words for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub problem_code: Option<PdfProblemCode>,
}

/// `pdf.sheets`: what is in a PDF file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PdfSheets {
    /// The title the file gives itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<String>,
    /// Sheets in the file; `sheets` can be fewer when only some were asked for.
    pub count: u32,
    pub sheets: Vec<PdfSheet>,
    /// The layers the file has, in its own order.
    pub layers: Vec<String>,
}

/// A small picture of a sheet. Its pixels come next to it: RGBA in the browser, a PNG file from the command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PdfPicture {
    pub sheet: u32,
    /// Pixels.
    pub width: u32,
    pub height: u32,
}

/// How the layers of the drawing are made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum PdfLayers {
    /// The file's own when it has them, else by color and weight.
    #[default]
    Auto,
    /// By color and weight, whatever the file has.
    Color,
    /// All of a sheet on one.
    One,
}

/// Parts of a sheet that are not the plan itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum PdfPart {
    /// Its frame and the title block.
    TitleBlock,
    Notes,
    Tables,
    Legends,
    Pictures,
    /// Filled areas.
    Fills,
    /// Letters that the file holds only as drawn shapes.
    DrawnLetters,
}

/// `pdf.import`: what is asked for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PdfImportOptions {
    /// Places in the file, 1 the first. Only these are converted.
    pub sheets: Vec<u32>,
    /// `1/4" = 1'-0"`, `1:50` or `1` (the size on paper) for all views; without it each view has the scale
    /// written under it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub scale: Option<String>,
    pub layers: PdfLayers,
    /// Parts that do not come in at all.
    pub leave_out: Vec<PdfPart>,
    /// Title block, notes, tables and legends get layers of their own (default true).
    pub separate: bool,
    /// Of a protected file.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub password: Option<String>,
}

impl Default for PdfImportOptions {
    fn default() -> Self {
        PdfImportOptions { sheets: Vec::new(), scale: None, layers: PdfLayers::Auto, leave_out: Vec::new(), separate: true, password: None }
    }
}

/// How sure the scale of a view is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum PdfSure {
    /// Written on the sheet and the dimensions agree with it, or given by the person.
    Sure,
    /// Written on the sheet, no dimension to check it with; or dimensions agree with each other and nothing is
    /// written.
    Likely,
    /// The dimensions say something else than what is written.
    Doubtful,
    /// Neither: it came in at the size it has on paper.
    #[default]
    Unknown,
}

/// A view of a sheet: a plan, an elevation, a detail.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PdfView {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<String>,
    /// As it is written: `1/4" = 1'-0"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub scale: Option<String>,
    /// Real length for one of paper: 48 for `1/4" = 1'-0"`.
    pub ratio: f64,
    pub sure: PdfSure,
    /// Dimensions that agree with the scale, and those that do not.
    pub agree: u32,
    pub disagree: u32,
    /// Where it is now, in the drawing: lower left and upper right corner.
    pub area: [[f64; 2]; 2],
}

/// What a doubt says, for programs that have their own words for it. In brackets the names of its `values`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "kebab-case")]
pub enum PdfDoubtCode {
    /// No scale is written and no dimensions tell one (`view`).
    ScaleMissing,
    /// The view says that it is not to scale (`view`).
    NotToScale,
    /// `count` of `of` dimensions say the scale `other`, not the `written` one (`view`).
    ScaleDiffers,
    /// Shapes that look like letters (`count`).
    LettersDrawn,
    /// Letters without a meaning in the file (`count`).
    LettersUnreadable,
    PictureUnreadable,
    /// Areas with a pattern or a shading that came in as solid gray (`count`).
    Pattern,
    /// There is more on the sheet than is converted.
    Cut,
}

/// Why a sheet cannot be converted, or only in part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "kebab-case")]
pub enum PdfProblemCode {
    /// There is more on it than is converted.
    Cut,
    Unreadable,
}

/// Why `pdf.import` or `pdf.scale` was refused: the `reason` of the error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
pub enum PdfRefusalCode {
    #[serde(rename = "pdf-no-sheet-to-import")]
    NoSheetToImport,
    #[serde(rename = "pdf-too-many-sheets")]
    TooManySheets,
    #[serde(rename = "pdf-picture-not-kept")]
    PictureNotKept,
    #[serde(rename = "pdf-too-many-pictures")]
    TooManyPictures,
    /// There is no sheet of a PDF file in the drawing.
    #[serde(rename = "pdf-scale-no-sheet")]
    ScaleNoSheet,
    /// The points are on none.
    #[serde(rename = "pdf-scale-off-sheet")]
    ScaleOffSheet,
    #[serde(rename = "pdf-scale-unknown-name")]
    ScaleUnknownName,
    /// The length and the distance of the points are too far apart to be a scale.
    #[serde(rename = "pdf-scale-too-far")]
    ScaleTooFar,
}

impl PdfRefusalCode {
    /// As it is sent.
    pub const fn code(self) -> &'static str {
        match self {
            PdfRefusalCode::NoSheetToImport => "pdf-no-sheet-to-import",
            PdfRefusalCode::TooManySheets => "pdf-too-many-sheets",
            PdfRefusalCode::PictureNotKept => "pdf-picture-not-kept",
            PdfRefusalCode::TooManyPictures => "pdf-too-many-pictures",
            PdfRefusalCode::ScaleNoSheet => "pdf-scale-no-sheet",
            PdfRefusalCode::ScaleOffSheet => "pdf-scale-off-sheet",
            PdfRefusalCode::ScaleUnknownName => "pdf-scale-unknown-name",
            PdfRefusalCode::ScaleTooFar => "pdf-scale-too-far",
        }
    }
}

/// Something the person should look at.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PdfDoubt {
    pub sheet: u32,
    /// What it is about: `scale`, `letters`, `unreadable`, `picture`, `pattern`, `cut`, …
    pub about: String,
    /// The same, exactly; `values` has the numbers and names that belong in its sentence. `view` is missing when the
    /// view has no title.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub code: Option<PdfDoubtCode>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<std::collections::BTreeMap<String, String>>", optional))]
    pub values: std::collections::BTreeMap<String, String>,
    /// In plain words.
    pub message: String,
    /// The objects it is about (at most 200).
    pub handles: Vec<String>,
}

/// What became of one sheet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PdfConverted {
    pub sheet: u32,
    /// Its name in the drawing (a group with this name holds its objects): `A-101 FURNISHED FLOOR PLAN`.
    pub name: String,
    pub views: Vec<PdfView>,
    /// Where it is in the drawing: lower left and upper right corner.
    pub area: [[f64; 2]; 2],
    /// Objects by kind: `Line`, `Polyline`, `Arc`, `Text`, …
    pub objects: std::collections::BTreeMap<String, u32>,
    pub layers: Vec<String>,
    /// Pieces that were joined into longer lines, lines drawn twice, and white covers: none of them is an object.
    pub joined: u32,
    pub repeated: u32,
    pub covers: u32,
}

/// `pdf.import`: what came in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PdfImported {
    pub sheets: Vec<PdfConverted>,
    pub doubts: Vec<PdfDoubt>,
    /// All of it in a few plain sentences.
    pub message: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum PdfStage {
    /// The file is opened.
    #[default]
    Opening,
    /// What is in the sheets is looked at (`pdf.sheets`).
    Looking,
    /// A sheet is converted.
    Converting,
    /// Its objects go into the drawing.
    Placing,
}

/// How far it is, for the person who waits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase", default)]
pub struct PdfProgress {
    pub stage: PdfStage,
    /// The sheet it is at (0: none yet).
    pub sheet: u32,
    /// Sheets that are done, of so many.
    pub done: u32,
    pub of: u32,
    /// Of the sheet it is at, 0 to 1.
    pub fraction: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_sent_as_its_code() {
        use PdfRefusalCode::*;
        for c in [NoSheetToImport, TooManySheets, PictureNotKept, TooManyPictures, ScaleNoSheet, ScaleOffSheet, ScaleUnknownName, ScaleTooFar] {
            assert_eq!(serde_json::to_value(c).unwrap(), c.code());
        }
    }
}
