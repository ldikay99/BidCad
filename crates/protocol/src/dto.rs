//! Data the UI asks for: the command registry, tables, entity properties, settings, the view and
//! file results.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::delta::TableRevisions;
use crate::input::Point;

/// The worker's answer to `engine.hello` (also sent unasked as `ready`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub protocol_version: u32,
    pub engine_version: String,
    /// The build answers `debug.*` test hooks.
    pub test_hooks: bool,
}

/// One registered command (menus, toolbars and the command palette are generated from these).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommandInfo {
    pub id: String,
    pub label: String,
    /// Menu placement (`["Draw", "Circle", "Center, Radius"]`); empty = not in menus.
    pub menu: Vec<String>,
    pub shortcut: Option<String>,
    pub aliases: Vec<String>,
    /// The JSON form's parameters, described for people.
    pub params: String,
    pub interactive: bool,
    pub enabled: bool,
    pub disabled_reason: Option<String>,
}

/// The view of the space being edited.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// Centre in drawing units.
    pub center: Point,
    /// Visible height in drawing units.
    pub height: f64,
    /// Size in CSS pixels of the canvas, or of the plan's half beside the 3D view.
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub dpr: f64,
    /// Drawing units per CSS pixel.
    pub pixel_size: f64,
    /// Where the plan's half begins on the canvas; none: at its top left corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub origin: Option<Point>,
    /// The canvas is too small to show the plan and the 3D view side by side.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub narrow: bool,
}

/// A colour as a drawing stores it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum ColorInfo {
    ByLayer,
    ByBlock,
    /// Colour index 1..=255.
    Index(u8),
    /// True colour, `#rrggbb`.
    Rgb(String),
}

/// A lineweight: hundredths of a millimetre, or -1 ByLayer, -2 ByBlock, -3 Default.
pub type Lineweight = i16;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LayerInfo {
    pub name: String,
    pub color: ColorInfo,
    /// The colour resolved to `#rrggbb` (index colours through the engine's palette). Always
    /// sent by the engine (optional for hosts that build these themselves).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rgb: Option<String>,
    pub linetype: String,
    pub lineweight: Lineweight,
    pub on: bool,
    pub frozen: bool,
    pub locked: bool,
    pub plot: bool,
    /// 0..=90 percent.
    pub transparency: u8,
    pub description: String,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LinetypeInfo {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BlockInfo {
    pub name: String,
    pub entities: u32,
    /// `*U…`, `*D…` and other names starting with `*`.
    pub anonymous: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LayoutInfo {
    pub name: String,
    pub tab_order: u32,
}

/// The current values new objects get.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CurrentTables {
    pub layer: String,
    pub linetype: String,
    pub text_style: String,
    pub dim_style: String,
}

/// The active document's tables (`query.tables`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TablesSummary {
    pub layers: Vec<LayerInfo>,
    pub linetypes: Vec<LinetypeInfo>,
    pub text_styles: Vec<String>,
    pub dim_styles: Vec<String>,
    pub mleader_styles: Vec<String>,
    pub table_styles: Vec<String>,
    pub mline_styles: Vec<String>,
    pub blocks: Vec<BlockInfo>,
    pub layouts: Vec<LayoutInfo>,
    pub current: CurrentTables,
    pub revisions: TableRevisions,
}

/// One entity for the Properties palette.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EntityInfo {
    pub handle: String,
    /// Its object type ("Line", "Circle", "MText", …).
    pub kind: String,
    pub layer: String,
    pub color: ColorInfo,
    pub linetype: String,
    pub lineweight: Lineweight,
    pub ltscale: f64,
    /// The colour it is drawn with, resolved (`#rrggbb`: ByLayer through its layer, index colours
    /// through the engine's palette). Always sent by the engine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rgb: Option<String>,
    /// `ByLayer`, `ByBlock` or a percentage (`"40"`). Always sent by the engine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub transparency: Option<String>,
    /// The per-kind fields (geometry, text, …) as the engine stores them.
    pub fields: Value,
}

/// How many of the described objects have a kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct KindCount {
    pub kind: String,
    pub count: u32,
}

/// The properties the described objects share; `null` where they differ (or none were found).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommonProps {
    pub layer: Option<String>,
    pub color: Option<ColorInfo>,
    pub linetype: Option<String>,
    pub lineweight: Option<Lineweight>,
    pub ltscale: Option<f64>,
    /// The resolved colour (`#rrggbb`) when every object is drawn in the same one (absent when
    /// they differ).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rgb: Option<String>,
    /// `ByLayer`, `ByBlock` or a percentage, when the objects share it (absent when they differ).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub transparency: Option<String>,
}

/// The answer to `query.entities` (the selection when no handles are given).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EntitiesSummary {
    /// Objects found.
    pub count: u32,
    /// Handles asked for that are not in the drawing.
    pub missing: Vec<String>,
    pub kinds: Vec<KindCount>,
    pub common: CommonProps,
    /// The first objects in detail (up to the request's `limit`).
    pub entities: Vec<EntityInfo>,
}

/// The drafting toggles the status bar shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DraftingSettings {
    pub osmode: u32,
    pub orthomode: bool,
    pub polarmode: bool,
    pub gridmode: bool,
    pub snapmode: bool,
    pub dynmode: bool,
    pub lwdisplay: bool,
    pub otrack: bool,
    pub isodraft: bool,
    pub qpmode: bool,
    pub selection_cycling: bool,
    pub transparency_display: bool,
    pub pickfirst: bool,
    pub pickadd: bool,
    /// DYNPIFORMAT 1: Dynamic Input shows next points as `x,y` instead of `distance<angle`.
    pub dynpi_cartesian: bool,
    /// DYNPICOORDS 1: next points typed into Dynamic Input are absolute, not relative.
    pub dynpi_absolute: bool,
    /// DYNPROMPT: Dynamic Input shows the prompt beside the cursor.
    pub dynprompt: bool,
    /// Pixels.
    pub pickbox: f64,
    pub aperture: f64,
    pub gripsize: f64,
    pub cursorsize: f64,
}

/// Colours the canvas draws its overlays with (CSS colours, from the UI's design tokens).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CanvasTheme {
    pub background: String,
    pub grid_minor: String,
    pub grid_major: String,
    pub axis_x: String,
    pub axis_y: String,
    pub selection: String,
    pub hover: String,
    pub grip: String,
    pub grip_hot: String,
    pub snap: String,
    pub crosshair: String,
    /// The sheet of a layout. The fields below are optional: absent (or not a colour), the
    /// renderer keeps its own colour for the background's lightness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub paper: Option<String>,
    /// Around the sheet of a layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub paper_surround: Option<String>,
    /// The outline of a window selection (dragged left to right).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub window_stroke: Option<String>,
    /// The outline of a crossing selection (dragged right to left).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub crossing_stroke: Option<String>,
    /// A grip under the cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub grip_hover: Option<String>,
}

/// `settings.get`: the toggles, every session setting as the engine names them, and the theme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettingsInfo {
    pub drafting: DraftingSettings,
    /// Every setting (the engine's `Settings`, camelCase keys); `settings.set` takes a subset.
    pub all: Value,
    pub theme: Option<CanvasTheme>,
}

/// DXF file versions a drawing can be saved in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum DxfVersion {
    R2000,
    R2004,
    R2007,
    R2010,
    R2013,
    R2018,
}

/// `doc.open`'s answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub index: u32,
    /// What reading the file left out.
    pub warnings: Vec<String>,
}

/// `doc.save`'s answer; the file itself is the message's `bytes`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub name: String,
    pub mime: String,
    pub byte_length: u32,
}

/// One document in a snapshot: its DXF is `bytes[offset .. offset + length]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotPart {
    pub index: u32,
    pub title: String,
    /// The name to open it under again (keeps the format).
    pub name: String,
    pub dirty: bool,
    pub offset: u32,
    pub length: u32,
    /// The drawing's path in the virtual filesystem, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
}

/// `doc.snapshot`'s answer: every open document as DXF, concatenated in the message's `bytes`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub active: Option<u32>,
    pub docs: Vec<SnapshotPart>,
}

/// The renderer's work so far (the `frame` event, posted at most a few times a second while it
/// draws). Times are milliseconds of the last such step; counts are totals since the worker
/// started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FrameStats {
    pub frames: f64,
    /// Display-list builds (tessellating the drawing) and the time of the last one.
    pub list_builds: f64,
    pub build_ms: f64,
    /// GPU mesh builds and the time of the last one.
    pub mesh_builds: f64,
    pub mesh_ms: f64,
    /// CPU time of the last frame (overlays included), of its upload and of its GPU encode.
    pub prepare_ms: f64,
    pub upload_ms: f64,
    pub encode_ms: f64,
    /// Bytes uploaded to the GPU in all.
    pub upload_bytes: f64,
    /// The drawing's display list: primitives and vertices.
    pub prims: f64,
    pub verts: f64,
    /// The engine's memory (wasm linear memory only grows: the high-water mark).
    pub heap_bytes: f64,
    /// The 3D view, while it is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub view3d: Option<crate::view3d::Stats3dInfo>,
}

/// Where the renderer's GPU connection stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum GpuState {
    /// Waiting for a canvas, a size or a retry.
    #[default]
    Waiting,
    Connecting,
    Ready,
    /// The device was lost; the renderer reconnects.
    Lost,
    /// Connecting failed; the renderer retries (and falls back to WebGL2).
    Failed,
}

/// The renderer's GPU connection (the `gpu` event, posted when it changes).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GpuStatus {
    pub state: GpuState,
    /// `webgpu` or `webgl2`, once connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub backend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub adapter: Option<String>,
    /// The surface's texture format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub format: Option<String>,
    /// Multisampling: 1 or 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub samples: Option<u32>,
    /// What happened (a lost device's reason, a connection error).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
}
