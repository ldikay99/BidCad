//! The 3D view: what the UI shows about it, the methods that are not commands (`view3d.*`), and
//! the files of a 3D export. What the view is of, its style and its standard views are commands
//! (`view3d`, `view3d.style`, `view3d.standard`, `view3d.fit`, `view3d.camera`, …).
//!
//! Lengths and points are in drawing units, angles in radians, unless a field says otherwise.

use crate::{Shown3dTour, Tour3dMoment, Trail3d, Walk3dInfo};
use bidcad_engine::geom::Vec3;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Most objects listed in [`View3dInfo::problems`].
pub const MAX_PROBLEMS_3D: usize = 100;
/// Most categories, layers or handles `view3d.hide` takes in one list.
pub const MAX_HIDDEN_3D: usize = 100_000;
/// Most rooms `view3d.rooms` lists.
pub const MAX_ROOMS_3D: usize = 200;

/// A point or direction in space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Point3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl From<Vec3> for Point3 {
    fn from(v: Vec3) -> Self {
        Point3 { x: v.x, y: v.y, z: v.z }
    }
}

impl From<Point3> for Vec3 {
    fn from(p: Point3) -> Self {
        Vec3::new(p.x, p.y, p.z)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Box3 {
    pub min: Point3,
    pub max: Point3,
}

/// Cuts the model at a plane; the side `normal` points to is removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Plane3 {
    pub point: Point3,
    pub normal: Point3,
}

/// How the 3D view draws the model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum View3dStyle {
    #[default]
    Shaded,
    ShadedEdges,
    Flat,
    White,
    HiddenLine,
    /// Lines only, those behind something faint.
    Wireframe,
    /// Lines only, without those behind something.
    VisibleLines,
    XRay,
}

/// How much work the 3D view takes, from the lightest (`view3d.mode`). Every mode has its own styles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum View3dMode {
    /// Lines only: `wireframe`, `visibleLines`, `hiddenLine`.
    Wireframe,
    /// Plain volumes in a neutral light: `flat`, `xRay`.
    Solid,
    /// Materials under the sun and the sky of the drawing: `shaded`, `shadedEdges`, `white`.
    #[default]
    Materials,
    /// The host traces the picture while the view rests. The worker draws `shaded` meanwhile.
    Rendered,
}

/// What the 3D view shows besides the model.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct View3dOptions {
    /// CSS pixels.
    pub edge_width: f32,
    pub shadows: bool,
    /// Darkens corners and contacts.
    pub contact_shading: bool,
    /// The ground surface, when the drawing has one.
    pub ground: bool,
    /// Until it is chosen: only where there is no ground surface to stand on.
    pub grid: bool,
    /// Stops added to the drawing's exposure.
    pub exposure: f32,
    /// The bodies of cameras, over the model and over the plan; never in pictures, prints or exports.
    pub cameras: Cameras3d,
    /// The way of the camera of the animation in the view, and its keys: there and in the plan.
    pub path: bool,
}

/// Which cameras are drawn as objects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Cameras3d {
    None,
    /// Those of the animation in the view, and those that are selected.
    #[default]
    Active,
    /// The saved ones too.
    All,
}

impl Default for View3dOptions {
    fn default() -> Self {
        View3dOptions {
            edge_width: 1.2,
            shadows: true,
            contact_shading: true,
            ground: true,
            grid: true,
            exposure: 0.0,
            cameras: Cameras3d::Active,
            path: true,
        }
    }
}

/// What dragging with the primary button does in the 3D view. A click selects whatever the tool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Tool3d {
    /// Turns the model around the point grabbed.
    #[default]
    Turn,
    /// Slides the view with the hand.
    Slide,
    /// Up comes closer to the point grabbed, down goes away.
    Zoom,
    /// Draws a selection window.
    Select,
}

/// The level new objects stand on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Level3dInfo {
    /// Empty: no level is current, objects stand at `elevation`.
    pub name: String,
    pub elevation: f64,
    /// Floor to floor; `null` without a current level.
    pub height: Option<f64>,
}

/// An object the 3D view could not build.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Problem3d {
    pub handle: String,
    pub message: String,
}

/// Categories, layers and objects the 3D view leaves out (the drawing does not change).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Hidden3d {
    /// As objects store them: `wall`, `coldWater`, …
    pub categories: Vec<String>,
    pub layers: Vec<String>,
    pub handles: Vec<String>,
}

/// A half of the canvas while the plan and the 3D view show side by side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Half3d {
    #[default]
    Plan,
    Model,
}

/// Which way the halves lie. `auto`: side by side on a wide canvas, one above the other on a tall one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SplitDirection {
    #[default]
    Auto,
    Columns,
    Rows,
}

/// A part of the canvas, CSS pixels from its top left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct CanvasRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The plan and the 3D view side by side (`view3d.split`). Pointer events stay in pixels of the
/// whole canvas: the worker knows which half they are in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Split3dInfo {
    /// Both halves are on the canvas. Not while it is too small for two (then the half in use has
    /// all of it) and not in a layout.
    pub shown: bool,
    pub plan: CanvasRect,
    pub model: CanvasRect,
    /// One above the other.
    pub stacked: bool,
    /// The plan's share, as asked for (the halves may be kept larger).
    pub ratio: f64,
    /// The 3D view comes first.
    pub swap: bool,
    pub direction: SplitDirection,
    /// The half in use: the keyboard and the view tools go to it.
    pub active: Half3d,
}

/// The 3D view of the active drawing (`StateDelta.view3d` when any of it changed).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct View3dInfo {
    /// The canvas shows the drawing in 3D (never in a layout), on all of it or beside the plan.
    pub on: bool,
    /// The plan and the 3D view were asked for side by side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub split: Option<Split3dInfo>,
    pub mode: View3dMode,
    pub style: View3dStyle,
    /// The keyboard walks (WASD, arrows, Q and E; Shift is faster), clicks go to places and dragging
    /// looks around.
    pub walking: bool,
    /// The scene is not complete yet: objects are still being made (see `Loading`).
    pub building: bool,
    /// What the primary button does when it is dragged.
    pub tool: Tool3d,
    /// Drawn without a GPU: flat faces, no shadows, no textures.
    pub approximate: bool,
    pub level: Level3dInfo,
    /// The objects that could not be built, `MAX_PROBLEMS_3D` at most, and how many there are.
    pub problems: Vec<Problem3d>,
    pub problem_count: u32,
    /// Objects in the scene and the box around them (`null`: nothing to show).
    pub objects: u32,
    pub bounds: Option<Box3>,
    pub section_box: Option<Box3>,
    pub section_plane: Option<Plane3>,
    pub hidden: Hidden3d,
    pub options: View3dOptions,
    /// The scene and its lengths in metres.
    pub metres_per_unit: f64,
    /// The tour in the view.
    pub tour: Option<Shown3dTour>,
    /// How the view moves is being remembered (`view3d.tour`).
    pub recording: bool,
    /// How somebody walks, while `walking`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub walk: Option<Walk3dInfo>,
    /// The views to return to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub trail: Option<Trail3d>,
}

/// The camera (`camera3d` event, at most once per frame while it moves). `right`, `up` and
/// `forward` are its axes, for a view cube.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Camera3dInfo {
    pub eye: Point3,
    pub target: Point3,
    pub right: Point3,
    pub up: Point3,
    pub forward: Point3,
    pub distance: f64,
    /// The direction it looks in, clockwise from +Y.
    pub azimuth: f64,
    /// How far it looks down.
    pub elevation: f64,
    /// Angle of view across the larger side of the canvas.
    pub fov: f64,
    pub parallel: bool,
    /// A transition runs.
    pub moving: bool,
    /// Where the tour in the view is, seconds.
    pub tour_time: Option<f64>,
    /// Changes with all that a picture of the view shows (where it is seen from, how large, the model): a
    /// `picture` message answers one of these.
    pub turn: u32,
    /// Changes when the model, its light or what is hidden changes.
    pub scene: u32,
    /// Of the canvas or its half, device pixels.
    pub width: u32,
    pub height: u32,
    /// What is done with the light of pictures of the view (`render.grade`), as JSON; empty: nothing. It
    /// changes neither `turn` nor `scene`: the light of a picture stays right.
    pub grade: String,
}

/// Work of the 3D view in the last frame (`FrameStats.view3d`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Stats3dInfo {
    /// Evaluating the drawing's 3D objects, the last time.
    pub scene_ms: f64,
    /// CPU time of the last frame.
    pub draw_ms: f64,
    pub draws: u32,
    pub triangles: f64,
    /// Objects in view.
    pub nodes: u32,
    /// Meshes and material images still to come.
    pub waiting: u32,
    /// Meshes too large for this device.
    pub too_large: u32,
}

/// `view3d.info`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct View3dStatus {
    pub view: View3dInfo,
    pub camera: Camera3dInfo,
}

/// `view3d.orbit`: how far the camera travels around the middle of the selection (else of what
/// is in the middle of the canvas), radians. For dragging the view cube.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Orbit3dParams {
    pub right: f64,
    pub up: f64,
}

/// `view3d.turn`: look in a direction, at the same thing from the same distance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Turn3dParams {
    pub azimuth: f64,
    pub elevation: f64,
    /// Turn there in a moment instead of at once.
    #[serde(default)]
    pub smooth: bool,
}

/// `view3d.section`: replaces both sections; one left out or `null` is removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Section3dParams {
    #[ts(optional = nullable)]
    pub r#box: Option<Box3>,
    #[ts(optional = nullable)]
    pub plane: Option<Plane3>,
}

/// `view3d.tool`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Tool3dParams {
    pub tool: Tool3d,
}

/// A room to stand in: a floor of the model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Room3d {
    /// The floor's handle.
    pub handle: String,
    /// Empty: it has no name.
    pub name: String,
    /// Square metres.
    pub area: f64,
}

/// `view3d.rooms`: the rooms of the model, the largest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Rooms3d {
    pub rooms: Vec<Room3d>,
}

/// `view3d.scene`: the scene as the render workers take it (the answer's `bytes`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Scene3dParams {
    /// A camera of the drawing by name or handle. Without one: what the 3D view shows while it is
    /// on, else the current camera, else a view of the whole model.
    #[ts(optional = nullable)]
    pub camera: Option<String>,
    /// Leave out what the 3D view hides.
    pub hidden: bool,
    /// The picture's width over its height. One narrower than the view then holds the middle of the view,
    /// as tall as it; without this every picture is as wide as the view.
    #[ts(optional = nullable)]
    pub shape: Option<f64>,
    /// The camera of a tour at a moment, instead of `camera`.
    #[ts(optional = nullable)]
    pub moment: Option<Tour3dMoment>,
    /// With `moment`, for all images of the tour: what opens in it is as it is drawn and still knows how it
    /// moves, instead of as open as at that moment.
    #[ts(optional = nullable)]
    pub film: Option<bool>,
    /// The view of an earlier picture (`Scene3dFile::view`) instead of what the 3D view shows now.
    #[ts(optional = nullable)]
    pub view: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Scene3dFile {
    pub byte_length: u32,
    /// The camera used; empty: the 3D view or an automatic one.
    pub camera: String,
    /// The drawing's render settings.
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub triangles: f64,
    /// What is done with the light of the picture (`render.grade`), as JSON; empty: nothing.
    pub grade: String,
    /// With `film`: the tracks of all that moves in the scene from that moment on, the sun too, as JSON, for the one who
    /// makes the images. Empty: nothing does.
    pub tracks: String,
    /// The view that was used when it is not a camera of the drawing: give it back to see the same again.
    /// Its place and directions, how wide it sees and the shape of the canvas.
    #[ts(optional = nullable)]
    pub view: Option<Vec<f64>>,
}

/// `view3d.export`: the parameters of the `export3d` command (without `path`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Export3dParams {
    pub params: serde_json::Value,
}

/// One file of an export: `length` bytes at `offset` of the answer's `bytes`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ExportedFile {
    pub name: String,
    pub mime: String,
    pub offset: u32,
    pub length: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Exported3d {
    pub format: String,
    /// The model first, then what goes with it.
    pub files: Vec<ExportedFile>,
    pub problems: Vec<Problem3d>,
    pub message: String,
}
