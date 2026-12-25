//! The handle on what is selected: arrows, squares, rings and size ends to move, turn and size it
//! without a command. What the UI chooses about it (`view3d.handle`) and what it shows beside the
//! pointer while it is pulled ([`HandleHint`], part of the cursor).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What the handle is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum HandleMode {
    /// There is none: clicks only select.
    Select,
    Move,
    Turn,
    Size,
    /// Everything that makes sense for what is selected.
    #[default]
    All,
}

/// `view3d.handle`: what is given changes, the rest stays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct Handle3dParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mode: Option<HandleMode>,
    /// Along the axes of the object instead of those of the world.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub own_axes: Option<bool>,
    /// The number typed for the part in the hand, all of it: drawing units (`1.5`, `1.5,2`, `5'6"`, `30 cm`) or degrees.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// Let it go where it is now (`done`), or put it back (`drop`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub act: Option<HandleAct>,
    /// How wide the controls at the left edge of the 3D view are, CSS pixels: the small picture of a camera that
    /// is moved stands beside them.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub left: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum HandleAct {
    Done,
    Drop,
}

/// A part of the handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum HandlePart {
    MoveX,
    MoveY,
    MoveZ,
    /// In the plane of the two other axes.
    PlaneX,
    PlaneY,
    PlaneZ,
    /// Anywhere on the floor.
    Free,
    TurnX,
    TurnY,
    TurnZ,
    /// A side of the object along one of its own axes.
    SizeX,
    SizeY,
    SizeZ,
}

/// The part of the handle under the pointer, or in the hand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HandleHint {
    pub part: HandlePart,
    /// How far it was pulled, drawing units along the axes of the part (one or two of them) or
    /// degrees; none while it is only under the pointer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub by: Option<Vec<f64>>,
    /// How long the object is that way now, drawing units: for the parts that size it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<f64>,
    /// The number typed so far, and whether it can be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    pub wrong: bool,
    /// It was clicked and waits for a number; where on the canvas, CSS pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub asks: Option<[f64; 2]>,
    /// The original stays, a copy goes.
    pub copy: bool,
    /// It came to something near: a wall, a neighbour, the floor.
    pub caught: bool,
}
