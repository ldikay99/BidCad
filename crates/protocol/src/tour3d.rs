//! Camera tours in the 3D view: playing, scrubbing and recording them, and the cameras of their
//! videos. Making and changing tours are commands (`model3d.tour.*`).

use serde::{Deserialize, Serialize};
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
}

/// The tour in the 3D view (`View3dInfo.tour`). Its time comes with the camera.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Shown3dTour {
    pub handle: String,
    pub playing: bool,
    /// Seconds.
    pub duration: f64,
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

/// The answer to `view3d.film`. Its `bytes` are seven little-endian doubles for each image: the eye (x, y, z,
/// metres), the azimuth and elevation it looks in, the distance of what it looks at, and the angle of view
/// across the picture's width; angles are radians.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Film3dFile {
    pub name: String,
    pub seconds: f64,
    pub frames: u32,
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
