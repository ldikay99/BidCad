//! [`StateDelta`]: what changed in the engine during one request (or between two events).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::dto::View;
use crate::input::{Committed, GripRef, Point};
use crate::view3d::{Point3, View3dInfo};

/// What a prompt accepts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Accept {
    pub point: bool,
    pub number: bool,
    pub text: bool,
    pub select: bool,
    /// Enter is meaningful (ends the command or takes the default).
    pub enter: bool,
}

/// A visual chooser the UI can show for a prompt; a choice is entered as text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum Picker {
    /// A hatch pattern by name (the current one).
    HatchPattern(String),
}

/// The running command's prompt.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub message: String,
    /// Keyword options with their shortcut letters capitalised ("Undo", "Close").
    pub keywords: Vec<String>,
    pub default: Option<String>,
    pub accept: Accept,
    /// Rubber-band origin.
    pub base: Option<Point>,
    /// Deferred tangent/perpendicular snaps are resolved at this prompt.
    pub deferred: bool,
    /// The base is a window's first corner.
    pub corner: bool,
    /// The grip this prompt stretches.
    pub grip: Option<GripRef>,
    pub picker: Option<Picker>,
    /// Show the message as written (a LISP prompt).
    pub raw: bool,
    /// The prompt asks for a distance from `base`.
    pub distance: bool,
    /// The cursor picks objects here (show the pick box).
    pub picks_objects: bool,
}

/// The command line's prompt line: its text and, while a command runs, the structured prompt.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PromptState {
    /// What the command line shows ("Command:", "LINE Specify next point or [Undo]:").
    pub text: String,
    pub active: Option<Prompt>,
}

/// Counters that bump when a table of a document changes (cache keys for `query.tables`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TableRevisions {
    pub layers: u32,
    pub styles: u32,
    pub blocks: u32,
    pub layouts: u32,
}

/// One open document (a file tab).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocSummary {
    pub index: u32,
    /// Stable for the life of the worker (not across a respawn).
    pub uid: String,
    pub title: String,
    pub path: Option<String>,
    pub dirty: bool,
    /// Bumps whenever the drawing changes (the renderer's and the journal's key).
    pub revision: u32,
    /// The layout shown (`null`: model space).
    pub layout: Option<String>,
    /// The block open in the Block Editor.
    pub block_editor: Option<String>,
    pub entities: u32,
    pub tables: TableRevisions,
}

/// Which tables of the active document changed (refetch `query.tables`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TablesChanged {
    pub layers: bool,
    /// Linetypes and text, dimension, multileader, table and multiline styles.
    pub styles: bool,
    pub blocks: bool,
    pub layouts: bool,
}

/// An object snap under the cursor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct SnapInfo {
    pub point: Point,
    /// OSMODE bit of the snap.
    pub mode: u32,
    /// "Endpoint", "Midpoint", …
    pub name: String,
}

/// The tracking path the cursor slides on, for the tooltip beside it ("Polar: 3.5000 < 45°").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TrackInfo {
    /// What the path is: "Polar", "Extension", "Parallel", "Apparent Intersection", or the
    /// acquired point's snap ("Endpoint" …). Where two paths cross: "Intersection".
    pub name: String,
    /// The point the path is measured from.
    pub from: Point,
    /// The distance from `from` to the cursor, formatted in the drawing's length units.
    pub distance: String,
    /// The path's direction, formatted in the drawing's angle units.
    pub angle: String,
}

/// One option of a grip's menu (multifunctional grips).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GripMenuItem {
    /// The keyword the hot-grip prompt takes ("Add vertex").
    pub keyword: String,
    /// The menu label in English ("Add Vertex"; the UI translates it).
    pub label: String,
}

/// The grip of a selected object under the cursor that has a menu of options.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct GripHover {
    pub handle: String,
    pub index: u32,
    /// Where the grip is, in drawing units.
    pub at: Point,
    pub menu: Vec<GripMenuItem>,
}

/// What a hand does with something that opens or is switched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum HandAct {
    Open,
    Close,
    SwitchOn,
    SwitchOff,
}

/// Something under the cursor that opens or is switched (the 3D view).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HandHint {
    pub act: HandAct,
    /// The part in English ("leaf", "drawer"; the UI translates it).
    pub part: String,
    /// On foot one click does it, or the key E; else a double click.
    pub near: bool,
}

/// The cursor after the last pointer event (for the status bar).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Cursor {
    /// The raw cursor position in drawing units.
    pub world: Point,
    /// Where a click would place a point (snapped, tracked, ortho).
    pub snapped: Point,
    pub snap: Option<SnapInfo>,
    /// The point lies on a tracking path.
    pub tracking: bool,
    /// A tracking acquisition is pending: send another move after a short rest.
    pub wait: bool,
    /// The tracking path under the cursor (tooltip).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub track: Option<TrackInfo>,
    /// A grip with options under the cursor (no command running).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub grip: Option<GripHover>,
    /// Selection cycling marks the cursor: overlapping objects a click would choose between.
    #[serde(default)]
    pub cycling: bool,
    /// The snapped point in space (the 3D view).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub point3d: Option<Point3>,
    /// The object under the cursor (the 3D view).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub hovered: Option<CycleCandidate>,
    /// What a click there opens, closes or switches (the 3D view).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub hand: Option<HandHint>,
    /// The part of the handle on the selection under it, or in the hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub handle: Option<crate::HandleHint>,
    /// Where on the 3D view the camera that is moved shows what it sees: x, y, width, height, CSS pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub picture: Option<[f64; 4]>,
}

/// One object a selection-cycling list offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CycleCandidate {
    pub handle: String,
    /// The object type in English ("Line", "Circle"; the UI translates it).
    pub kind: String,
    pub layer: String,
}

/// Overlapping objects to choose from: a click landed on several (SELECTIONCYCLING 2), or
/// Shift+Space asked for the list under the cursor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct CyclingList {
    /// Where to show the list, in CSS pixels of the canvas.
    pub x: f64,
    pub y: f64,
    /// The click held Shift: the choice is removed from the selection (PICKADD on).
    pub shift: bool,
    /// Nearest first.
    pub candidates: Vec<CycleCandidate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The request was malformed (unknown method, bad params shape, non-finite number).
    Protocol,
    UnknownCommand,
    Disabled,
    BadParams,
    NoDocument,
    /// A bug in the engine; the drawing was kept as it was.
    Internal,
    /// Not available in this build (DWG in the browser, test hooks in release builds).
    Unsupported,
    TooLarge,
    Io,
    /// The person stopped it on the way: it changed nothing (a script keeps what it did before).
    Cancelled,
    Other,
}

/// An error reported to the UI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ErrorInfo {
    pub code: ErrorCode,
    pub message: String,
    /// The command it concerns.
    pub command: Option<String>,
    /// A finer, stable reason the UI can map to its own words. For files that could not be read
    /// (`code` is `io`): `file.empty`, `file.not-drawing`, `file.damaged`, `file.truncated`,
    /// `file.too-large`, `file.unsupported-type`, `file.dwg-unreadable` or `file.svg-invalid`. For `pdf.import`
    /// and `pdf.scale`: a `PdfRefusalCode`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
}

impl ErrorInfo {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        ErrorInfo { code, message: message.into(), command: None, reason: None }
    }
    /// The same error with a stable [`ErrorInfo::reason`].
    pub fn with_reason(self, reason: impl Into<String>) -> Self {
        ErrorInfo { reason: Some(reason.into()), ..self }
    }
    pub fn protocol(message: impl Into<String>) -> Self {
        ErrorInfo::new(ErrorCode::Protocol, message)
    }
}

/// The in-place MTEXT editor the running command asks for: where the text box is and how the
/// text looks, so the UI can place an editor over the drawing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MTextEdit {
    /// The insertion point (the box corner given by `attachment`), in drawing units.
    pub at: Point,
    /// The box width in drawing units (`0`: no wrapping).
    pub width: f64,
    /// The character height in drawing units.
    pub text_height: f64,
    /// Rotation in degrees, counter-clockwise.
    pub rotation: f64,
    /// 1 top left … 9 bottom right (rows top, middle, bottom; columns left, center, right).
    pub attachment: u32,
    pub style: String,
    /// The text so far as MTEXT contents (the last `mtext.update`).
    pub contents: String,
}

/// What changed since the previous delta. Absent fields did not change; arrays are what is new
/// (history lines, errors, committed records).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StateDelta {
    /// Session-wide change counter: bumps when any drawing, the selection, the documents or the
    /// prompt changed. Deltas arrive in order; a respawned worker starts again from 1.
    pub revision: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prompt: Option<PromptState>,
    /// New command history lines.
    #[serde(default)]
    pub log_append: Vec<String>,
    /// The selection (handles) when it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selection: Option<Vec<String>>,
    /// The active document's index when it changed (`null`: none open).
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::double_option")]
    #[ts(optional)]
    pub active_doc: Option<Option<u32>>,
    /// Every document's summary when any changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub docs: Option<Vec<DocSummary>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tables_changed: Option<TablesChanged>,
    /// The session settings changed (refetch `settings.get`).
    #[serde(default)]
    pub settings_changed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cursor: Option<Cursor>,
    /// The running command when it changed (`null`: none).
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::double_option")]
    #[ts(optional)]
    pub running: Option<Option<String>>,
    /// Non-fatal errors that happened outside the request's own result.
    #[serde(default)]
    pub errors: Vec<ErrorInfo>,
    /// State-changing commands completed during this request, in order.
    #[serde(default)]
    pub committed: Vec<Committed>,
    /// The view (and canvas size) when it changed: maps drawing units to canvas pixels for the
    /// overlays the UI places beside drawing points (tooltips, dynamic input, grip menus).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub view: Option<View>,
    /// A click on overlapping objects asks which one (selection cycling).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cycling: Option<CyclingList>,
    /// The in-place MTEXT editor when it opens or changes (`null`: it closed).
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::double_option")]
    #[ts(optional)]
    pub mtext_edit: Option<Option<MTextEdit>>,
    /// The 3D view when anything about it changed (its camera has an event of its own).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub view3d: Option<View3dInfo>,
}
