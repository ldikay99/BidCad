//! Points, command inputs, raw UI input events and committed command records.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// A point or vector in drawing units (or CSS pixels where a field says so).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }
    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Keyboard modifiers held during an input event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PointerKind {
    Move,
    Down,
    Up,
    /// The pointer left the canvas.
    Leave,
}

/// What produced a pointer event (DOM `pointerType`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PointerType {
    #[default]
    Mouse,
    Pen,
    /// A finger: picks, grips and snaps reach further (a finger hides what it touches).
    Touch,
}

/// A pointer event on the drawing canvas. The main thread coalesces moves to one per animation
/// frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PointerEvent {
    pub kind: PointerKind,
    /// Position in CSS pixels from the canvas's top-left corner.
    pub x: f64,
    pub y: f64,
    /// The button that changed (DOM `button`: 0 primary, 1 middle, 2 secondary; -1 none).
    #[serde(default = "no_button")]
    pub button: i16,
    /// Buttons held (DOM `buttons` bit mask: 1 primary, 2 secondary, 4 middle).
    #[serde(default)]
    pub buttons: u16,
    #[serde(default)]
    pub modifiers: Modifiers,
    /// The point in drawing units, when the caller already knows it (automation, tests);
    /// otherwise the worker maps the pixel position through the current view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub world: Option<Point>,
    /// Event time in milliseconds on any steady clock (`performance.now()`), for tracking dwell.
    #[serde(default)]
    pub time: f64,
    /// What produced the event; absent means a mouse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pointer: Option<PointerType>,
    /// Which finger it is (DOM `pointerId`): two of them pan and pinch in the 3D view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pointer_id: Option<i32>,
}

fn no_button() -> i16 {
    -1
}

/// A wheel (or trackpad scroll) event over the canvas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WheelEvent {
    /// Cursor position in CSS pixels.
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub delta_x: f64,
    pub delta_y: f64,
    /// DOM `deltaMode`: 0 pixels, 1 lines, 2 pages.
    #[serde(default)]
    pub delta_mode: u8,
    #[serde(default)]
    pub modifiers: Modifiers,
    /// Two fingers scrolled on a trackpad (as far as the browser lets the page tell): the 3D view
    /// slides with them instead of zooming.
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub trackpad: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum KeyKind {
    Down,
    Up,
}

/// A key event the canvas did not route to the command line: Esc, Enter, Space, and the keys that
/// move the 3D view (arrows, `+`, `-`, Home, F, and W A S D while walking).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeyEvent {
    pub kind: KeyKind,
    /// DOM `key` ("Escape", "Enter", " ").
    pub key: String,
    /// DOM `code` ("KeyA").
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub modifiers: Modifiers,
    #[serde(default)]
    pub repeat: bool,
    /// The half it is for beside the 3D view; default: the one in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub half: Option<crate::Half3d>,
}

/// The canvas size changed (ResizeObserver on the main thread).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResizeEvent {
    /// CSS pixels.
    pub width: f64,
    pub height: f64,
    /// `devicePixelRatio`.
    pub dpr: f64,
}

/// The curve a deferred tangent/perpendicular snap refers to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SnapCurve {
    Circle { center: Point, radius: f64 },
    Line { a: Point, b: Point },
}

/// A deferred tangent or perpendicular snap (resolved by the command once the other end of the
/// line is known).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Deferred {
    pub mode: u32,
    pub curve: SnapCurve,
    pub at: Point,
}

/// An input to the running command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum Input {
    Point(Point),
    Deferred(Deferred),
    /// A keyword option of the prompt (its English name, e.g. "Close").
    Keyword(String),
    /// Free text, or a number/distance/angle the command parses.
    Text(String),
    /// Objects picked at a selection prompt (handles).
    Pick(Vec<String>),
    Enter,
    Cancel,
}

/// One hot grip: an object's handle and the grip's index on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GripRef {
    pub handle: String,
    pub index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum DynGripPart {
    Base,
    End,
    At,
}

/// How a recorded interactive command was started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Origin {
    /// Started by name.
    #[default]
    Command,
    /// A grip edit on these hot grips.
    Grip { hot: Vec<GripRef> },
    /// A dynamic block grip.
    DynGrip { handle: String, node: i32, part: DynGripPart },
}

/// A completed state-changing command, replayable on the same starting drawing
/// (`journal.replay`). The journal, collaboration and audit consume these.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Committed {
    /// A JSON-form command.
    #[serde(rename_all = "camelCase")]
    Execute {
        id: String,
        params: Value,
        /// The selection when it ran.
        #[serde(default)]
        pickfirst: Vec<String>,
        /// Replay depends on the undo history: snapshot right after this record.
        #[serde(default)]
        snapshot: bool,
    },
    /// An interactive command with its resolved inputs.
    #[serde(rename_all = "camelCase")]
    Interactive {
        name: String,
        #[serde(default)]
        pickfirst: Vec<String>,
        inputs: Vec<Input>,
        #[serde(default)]
        origin: Origin,
        #[serde(default)]
        snapshot: bool,
    },
}
