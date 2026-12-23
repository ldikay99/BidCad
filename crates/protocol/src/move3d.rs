//! Moving in the 3D view: walking through the model, how fast and which way the hand turns it,
//! and going back to earlier views. All of it is about the view: the drawing never changes.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::view3d::Point3;

/// Heights of eyes over the floor, and speeds, that `view3d.walk` takes: metres, metres a second.
pub const EYES_3D: (f64, f64) = (0.3, 2.5);
pub const PACE_3D: (f64, f64) = (0.2, 20.0);
/// Most walls and rooms of a `view3d.plan`.
pub const MAX_PLAN_3D: usize = 4000;

/// `view3d.walk`: go inside at eye height, or stop and return to the view before. Inside means the
/// room asked for, else the one the view looks at, else just behind the main door. Fields left out
/// change nothing; any of them also works for somebody who walks already.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Walk3dParams {
    pub on: bool,
    /// The `handle` of one of the rooms `view3d.rooms` lists.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub room: Option<String>,
    /// Go to this place, or as near to it as one can stand: on foot, round furniture and through
    /// doors. Drawing units; `z` is on the floor meant.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub to: Option<Point3>,
    /// Be at `to` at once.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub jump: Option<bool>,
    /// So many storeys up, or down when negative.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub storey: Option<i32>,
    /// Walls, floors and doors do not count, and forward is where one looks.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub fly: Option<bool>,
    /// Metres a second.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub pace: Option<f64>,
    /// Eyes over the floor, metres.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub eyes: Option<f64>,
}

/// `view3d.steer`: the sticks of a phone and the mouse without a button, while walking. A stick
/// left out stays as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Steer3dParams {
    /// Forward and to the right, each -1 to 1, until told otherwise.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub walk: Option<[f64; 2]>,
    /// The head to the right and up, each -1 to 1, until told otherwise.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub look: Option<[f64; 2]>,
    /// The mouse went so many pixels to the right and down: the head follows it.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub mouse: Option<[f64; 2]>,
}

/// What Q and E do while walking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SideKeys3d {
    /// Turn left and right.
    #[default]
    Turn,
    /// Go down and up, flying.
    Rise,
}

/// `view3d.movement`: how the hand moves the view. The usual speed is 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct Movement3d {
    /// Turning the model, sliding it, coming closer, and looking around on foot: 0.1 to 5.
    pub turn: f64,
    pub slide: f64,
    pub zoom: f64,
    pub look: f64,
    /// The wheel comes closer when it turns towards the person.
    pub wheel_back: bool,
    /// Dragging turns the head with the hand instead of pulling the picture.
    pub look_back: bool,
    pub side_keys: SideKeys3d,
}

impl Default for Movement3d {
    fn default() -> Self {
        Movement3d { turn: 1.0, slide: 1.0, zoom: 1.0, look: 1.0, wheel_back: false, look_back: false, side_keys: SideKeys3d::Turn }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Go3dTo {
    /// All of the model from its front corner, as it is shown at first.
    #[default]
    Home,
    /// The view before this one.
    Back,
    /// The one `back` came from.
    Forward,
}

/// `view3d.go`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Go3dParams {
    pub to: Go3dTo,
}

/// Which views `view3d.go` can return to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Trail3d {
    pub back: bool,
    pub forward: bool,
}

/// Somebody walks in the 3D view.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Walk3dInfo {
    pub fly: bool,
    pub pace: f64,
    pub eyes: f64,
    /// On the way to a place that was pointed at.
    pub going: bool,
    /// The name of the storey (empty: it has none), and whether there is one above and below.
    pub storey: String,
    pub above: bool,
    pub below: bool,
}

/// A closed outline of a [`Plan3d`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Plan3dArea {
    pub name: String,
    /// Corners x, y, x, y, ...
    pub outline: Vec<f64>,
}

/// `view3d.plan`: the storey the camera is in as a small plan. Drawing units.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Plan3d {
    /// Height of its floor.
    pub z: f64,
    /// x and y, lowest then highest.
    pub min: [f64; 2],
    pub max: [f64; 2],
    pub rooms: Vec<Plan3dArea>,
    /// Stairs that begin or end here.
    pub stairs: Vec<Plan3dArea>,
    /// Pieces of walls between their doors: x, y of both ends and the thickness.
    pub walls: Vec<[f64; 5]>,
}
