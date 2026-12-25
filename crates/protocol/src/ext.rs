//! Protocol methods beside the core [`crate::Request`] set: the font registry
//! (`registry.fonts`, `fonts.register`, `fonts.needs`) and the engine's virtual filesystem
//! (`vfs.*`), where the host mounts the
//! project's files (xrefs, scripts, LISP files, templates, plot configurations, `.lin`/`.pat`
//! files) for the engine to find by path.
//!
//! The 3D view's `view3d.*` methods are here too: what the UI does with it that is not a command.
//!
//! They use the same envelope (`{ id, method, params }`, file bytes as the message's transferred
//! `bytes`) and are answered with the same [`crate::Response`]: the result is
//! `{ kind: "json", value }` with the value typed per method in [`EXT_METHODS`]
//! (`extMethods.ts` maps each method to its TypeScript result type). The worker decodes a
//! request as an [`ExtEnvelope`] when its method is one of these.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::move3d::{Go3dParams, Movement3d, Steer3dParams, Walk3dParams};
use crate::tour3d::{Film3dParams, Tour3dParams};
use crate::view3d::{Export3dParams, Hidden3d, Orbit3dParams, Scene3dParams, Section3dParams, Tool3dParams, Turn3dParams, View3dOptions};

/// Longest VFS path accepted.
pub const MAX_VFS_PATH: usize = 4096;

/// A path in the virtual filesystem (`/`- or `\`-separated; a leading `/` is optional).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsPathParams {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsListParams {
    /// The directory to list (default: the root).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub dir: Option<String>,
    /// Everything below it, not only its own entries.
    #[serde(default)]
    pub recursive: bool,
}

/// Longest font name or alias accepted by `fonts.register`.
pub const MAX_FONT_NAME: usize = 256;
/// Most aliases one `fonts.register` names.
pub const MAX_FONT_ALIASES: usize = 64;

/// Register a TrueType/OpenType font: its bytes are the message's `bytes` (transferred).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FontRegisterParams {
    /// The font's own name (a file name such as `LiberationSans-Regular.ttf` or a family name).
    pub name: String,
    /// Other names text styles may use for it (`arial.ttf`, `Helvetica`): the same bytes answer
    /// to each.
    #[serde(default)]
    pub aliases: Vec<String>,
}

/// A request of the methods added beside the core set: `{ method, params }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "method", content = "params")]
pub enum ExtRequest {
    /// The fonts text styles can use.
    #[serde(rename = "registry.fonts")]
    RegistryFonts,
    /// Register a font for every open and later drawing; the drawings are redrawn with it.
    #[serde(rename = "fonts.register")]
    FontsRegister(FontRegisterParams),
    /// What the open drawings' text needs and no registered font provides: font names their text
    /// styles and MTEXT formatting use, and scripts their text is written in.
    #[serde(rename = "fonts.needs")]
    FontsNeeds,
    /// Mount a file: its contents are the message's `bytes` (transferred).
    #[serde(rename = "vfs.put")]
    VfsPut(VfsPathParams),
    /// A mounted file: answered with its contents as the response's `bytes`.
    #[serde(rename = "vfs.get")]
    VfsGet(VfsPathParams),
    #[serde(rename = "vfs.list")]
    VfsList(VfsListParams),
    /// Remove a file, or a directory with everything in it.
    #[serde(rename = "vfs.remove")]
    VfsRemove(VfsPathParams),
    #[serde(rename = "vfs.mkdir")]
    VfsMkdir(VfsPathParams),
    /// The 3D view and its camera, up to date with the drawing.
    #[serde(rename = "view3d.info")]
    View3dInfo,
    #[serde(rename = "view3d.orbit")]
    View3dOrbit(Orbit3dParams),
    #[serde(rename = "view3d.turn")]
    View3dTurn(Turn3dParams),
    #[serde(rename = "view3d.section")]
    View3dSection(Section3dParams),
    /// Replaces what is hidden.
    #[serde(rename = "view3d.hide")]
    View3dHide(Hidden3d),
    #[serde(rename = "view3d.options")]
    View3dOptions(View3dOptions),
    #[serde(rename = "view3d.walk")]
    View3dWalk(Walk3dParams),
    #[serde(rename = "view3d.steer")]
    View3dSteer(Steer3dParams),
    /// How fast and which way the hand moves the view, in every drawing.
    #[serde(rename = "view3d.movement")]
    View3dMovement(Movement3d),
    /// What the handle on the selection is for, and numbers typed for it.
    #[serde(rename = "view3d.handle")]
    View3dHandle(crate::Handle3dParams),
    /// Return to an earlier view.
    #[serde(rename = "view3d.go")]
    View3dGo(Go3dParams),
    /// The storey the camera is in as a small plan.
    #[serde(rename = "view3d.plan")]
    View3dPlan,
    /// Choose what the primary button does.
    #[serde(rename = "view3d.tool")]
    View3dTool(Tool3dParams),
    #[serde(rename = "view3d.rooms")]
    View3dRooms,
    /// Play, scrub or record a tour.
    #[serde(rename = "view3d.tour")]
    View3dTour(Tour3dParams),
    /// The cameras of a tour's video, as the response's `bytes`.
    #[serde(rename = "view3d.film")]
    View3dFilm(Film3dParams),
    /// The scene for the render workers, as the response's `bytes`.
    #[serde(rename = "view3d.scene")]
    View3dScene(Scene3dParams),
    /// 3D files, one after the other in the response's `bytes`.
    #[serde(rename = "view3d.export")]
    View3dExport(Export3dParams),
    /// Test builds only: destroy the GPU device.
    #[serde(rename = "debug.dropGpu")]
    DebugDropGpu,
}

/// Each added method and the TypeScript type of its `json` result.
pub const EXT_METHODS: &[(&str, &str)] = &[
    ("registry.fonts", "FontList"),
    ("fonts.register", "FontRegistered"),
    ("fonts.needs", "FontNeeds"),
    ("vfs.put", "VfsFile"),
    ("vfs.get", "VfsFile"),
    ("vfs.list", "VfsListing"),
    ("vfs.remove", "VfsRemoved"),
    ("vfs.mkdir", "VfsFile"),
    ("view3d.info", "View3dStatus"),
    ("view3d.orbit", "View3dStatus"),
    ("view3d.turn", "View3dStatus"),
    ("view3d.section", "View3dStatus"),
    ("view3d.hide", "View3dStatus"),
    ("view3d.options", "View3dStatus"),
    ("view3d.walk", "View3dStatus"),
    ("view3d.steer", "View3dStatus"),
    ("view3d.movement", "View3dStatus"),
    ("view3d.handle", "View3dStatus"),
    ("view3d.go", "View3dStatus"),
    ("view3d.plan", "Plan3d"),
    ("view3d.tool", "View3dStatus"),
    ("view3d.rooms", "Rooms3d"),
    ("view3d.tour", "Tour3dStatus"),
    ("view3d.film", "Film3dFile"),
    ("view3d.scene", "Scene3dFile"),
    ("view3d.export", "Exported3d"),
    ("debug.dropGpu", "View3dStatus"),
];

impl ExtRequest {
    /// The method name on the wire.
    pub fn method(&self) -> &'static str {
        match self {
            ExtRequest::RegistryFonts => "registry.fonts",
            ExtRequest::FontsRegister(_) => "fonts.register",
            ExtRequest::FontsNeeds => "fonts.needs",
            ExtRequest::VfsPut(_) => "vfs.put",
            ExtRequest::VfsGet(_) => "vfs.get",
            ExtRequest::VfsList(_) => "vfs.list",
            ExtRequest::VfsRemove(_) => "vfs.remove",
            ExtRequest::VfsMkdir(_) => "vfs.mkdir",
            ExtRequest::View3dInfo => "view3d.info",
            ExtRequest::View3dOrbit(_) => "view3d.orbit",
            ExtRequest::View3dTurn(_) => "view3d.turn",
            ExtRequest::View3dSection(_) => "view3d.section",
            ExtRequest::View3dHide(_) => "view3d.hide",
            ExtRequest::View3dOptions(_) => "view3d.options",
            ExtRequest::View3dWalk(_) => "view3d.walk",
            ExtRequest::View3dSteer(_) => "view3d.steer",
            ExtRequest::View3dMovement(_) => "view3d.movement",
            ExtRequest::View3dHandle(_) => "view3d.handle",
            ExtRequest::View3dGo(_) => "view3d.go",
            ExtRequest::View3dPlan => "view3d.plan",
            ExtRequest::View3dTool(_) => "view3d.tool",
            ExtRequest::View3dRooms => "view3d.rooms",
            ExtRequest::View3dTour(_) => "view3d.tour",
            ExtRequest::View3dFilm(_) => "view3d.film",
            ExtRequest::View3dScene(_) => "view3d.scene",
            ExtRequest::View3dExport(_) => "view3d.export",
            ExtRequest::DebugDropGpu => "debug.dropGpu",
        }
    }

    /// Whether `method` is one of these methods.
    pub fn handles(method: &str) -> bool {
        EXT_METHODS.iter().any(|(m, _)| *m == method)
    }
}

/// An added-method request with its id, as posted to the worker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ExtEnvelope {
    pub id: u32,
    #[serde(flatten)]
    pub request: ExtRequest,
}

/// The fonts a text style can name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FontList {
    /// The built-in stroke font (always available).
    pub stroke: String,
    /// Fonts the host registered (`fonts.register`), by lookup name.
    pub registered: Vec<String>,
    /// Installed system fonts (native builds; the browser has none), as file names.
    pub system: Vec<String>,
}

/// The answer to `fonts.register`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FontRegistered {
    /// The lookup keys registered (lower case, without the extension), the font's name first.
    pub names: Vec<String>,
    /// The family the font file names itself (empty when it names none).
    pub family: String,
    /// Faces in the file (more than one for a collection).
    pub faces: u32,
}

/// A writing system the open drawings' text uses that no registered font covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TextScript {
    Greek,
    Cyrillic,
    Arabic,
    Hebrew,
    /// Chinese characters (also used in Japanese and Korean text).
    Han,
    /// Japanese hiragana and katakana.
    Kana,
    /// Korean.
    Hangul,
}

/// A font name the open drawings use that resolves to no registered font.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FontNeed {
    /// As the drawing writes it (`arial.ttf`, `Arial`, `romans.shx` is never listed).
    pub name: String,
    /// MTEXT asks for the bold face (`\fArial|b1;`).
    pub bold: bool,
    pub italic: bool,
}

/// The answer to `fonts.needs`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FontNeeds {
    /// Sorted, without duplicates (names compared without regard to case).
    pub families: Vec<FontNeed>,
    /// Sorted.
    pub scripts: Vec<TextScript>,
    /// The scan stopped at its bound: a very large drawing may need more.
    pub truncated: bool,
}

/// A file or directory of the virtual filesystem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsEntryInfo {
    /// `/`-separated, without a leading `/`, in the case it was put with.
    pub path: String,
    pub dir: bool,
    /// Bytes (0 for a directory).
    pub size: u32,
}

/// The answer to `vfs.put`, `vfs.get` and `vfs.mkdir`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsFile {
    pub path: String,
    pub byte_length: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsListing {
    pub entries: Vec<VfsEntryInfo>,
    /// Files in the whole filesystem and their total size in bytes.
    pub files: u32,
    pub bytes: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsRemoved {
    /// Files and directories removed (0: nothing was there).
    pub removed: u32,
}

impl From<bidcad_engine::vfs::VfsEntry> for VfsEntryInfo {
    fn from(e: bidcad_engine::vfs::VfsEntry) -> Self {
        VfsEntryInfo { path: e.path, dir: e.dir, size: u32::try_from(e.size).unwrap_or(u32::MAX) }
    }
}

#[cfg(test)]
#[path = "ext_tests.rs"]
mod tests;
