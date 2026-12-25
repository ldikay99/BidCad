//! Camera tours in the 3D view: playing, scrubbing and recording them, and the cameras of their
//! videos. Making and changing tours are commands (`model3d.tour.*`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Most images of one video.
pub const MAX_FILM_FRAMES: u32 = 1_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Tour3dAction {
    /// Draw its way in the 3D view; what plays goes on.
    #[default]
    Show,
    /// From `time`, else from where it is (from the beginning when it is at its end).
    Play,
    Pause,
    /// Put the camera where it is at `time`.
    Seek,
    /// Take the tour out of the view.
    Close,
    /// Remember how the view moves from now on.
    Record,
    /// End the recording and answer it.
    Keep,
}

/// `view3d.tour`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Tour3dParams {
    pub action: Tour3dAction,
    /// The handle of a tour; without it: the one in the view.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub tour: Option<String>,
    /// Seconds from its beginning.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub time: Option<f64>,
    /// How fast it plays: 1 as fast as it is.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub speed: Option<f64>,
    /// Begin again at the end.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub repeat: Option<bool>,
    /// The part that plays, seconds. `play` without them plays all of it.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub from: Option<f64>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub to: Option<f64>,
    /// Show it as it would be after these changes of `model3d.tour.change`, until `null` comes or the
    /// tour changes. Nothing is changed in the drawing.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::double_option")]
    #[ts(optional, type = "{ changes: Array<unknown> } | null")]
    pub preview: Option<Option<TourPreview>>,
    /// From where it is seen.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub look: Option<TourLook>,
    /// Who steps out of the camera (`show` with another `look`) and does not see its way from there flies
    /// back until it is in sight: `true` is there at once.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub still: Option<bool>,
    /// The keys that are chosen, by number.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub keys: Option<Vec<u32>>,
}

/// Changes to look at before they are made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TourPreview {
    #[serde(default)]
    pub changes: Value,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TourLook {
    /// Through the camera.
    #[default]
    Camera,
    /// From where the person puts the view: the camera is seen on its way.
    Free,
}

/// The tour in the 3D view (`View3dInfo.tour`). Its time comes with the camera.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Shown3dTour {
    pub handle: String,
    pub playing: bool,
    /// Seconds.
    pub duration: f64,
    pub look: TourLook,
    /// The keys that are chosen, by number: in the view or by `view3d.tour`.
    pub keys: Vec<u32>,
}

/// The answer to `view3d.tour`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Tour3dStatus {
    pub tour: Option<Shown3dTour>,
    pub time: f64,
    pub recording: bool,
    /// What was recorded (`keep`): seconds, eye x, y, z in metres, azimuth, elevation and angle of view in
    /// degrees, as `model3d.tour.record` takes them.
    pub samples: Vec<[f64; 7]>,
}

/// `view3d.film`: the camera of every image of a video of a tour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Film3dParams {
    /// Its handle.
    pub tour: String,
    /// Images a second.
    pub fps: f64,
    /// The picture's width over its height.
    pub shape: f64,
}

/// Numbers `view3d.film` answers for each image. The last one says what moves: 0 nothing, 1 doors or anything else that
/// is not where it was in the image before, 2 the same, and from here on all of the model stands (a scene made for
/// the images before has more in it than is needed now).
pub const FILM_NUMBERS: usize = 15;

/// The answer to `view3d.film`. Its `bytes` are `numbers` little-endian doubles for each image: the eye (x, y,
/// z, metres), the azimuth and elevation it looks in, the distance of what it looks at, the angle of view
/// across the picture's width, how far it leans, how far away it is sharp (metres), the f-number (0: all of
/// it is sharp), the exposure in stops, altitude and azimuth of the sun, 1 for the first image of a
/// shot, and 1 where something stands open otherwise than in the image before, or more of the model is built.
/// Angles are radians.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Film3dFile {
    pub name: String,
    pub seconds: f64,
    pub frames: u32,
    pub numbers: u32,
    /// The sun is not at the same place in all of them.
    pub sun_moves: bool,
    /// Doors, drawers or anything else open or close in it, or the model is built in it.
    pub opens: bool,
    /// The tracks of that, for the one who draws the images ("" when nothing moves).
    pub tracks: String,
    pub byte_length: u32,
    /// Name and colour of the drawing's layers, for the styles that show them.
    pub layers: Vec<(String, [u8; 3])>,
}

/// A moment of a tour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Tour3dMoment {
    /// Its handle.
    pub tour: String,
    /// Seconds.
    pub time: f64,
}
