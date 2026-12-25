//! Camera tours: a camera that goes from stop to stop through the model.
//!
//! [`Motion`] is the only place that decides where the camera is at a moment, so the 3D view, a
//! video, a picture traced on the processor and the files for other programs show the same
//! journey. It depends on the stops alone: what stands in the way is found by [`crossings`], and
//! [`route`] and [`ready`] make stops that go round it.

mod assembly;
mod boxes;
mod built;
mod calm;
mod fit;
mod flight;
mod lines;
mod motion;
pub(crate) mod nav;
mod opens;
mod overture;
mod part;
mod ready;
mod review;
mod route;
mod seen;
mod shots;
pub(crate) mod solid;
mod takes;
mod tracks;

use bidcad_doc::{Handle, TourStop3d, Track3d};
use bidcad_geom::{Mat4, Vec3};

pub use assembly::{Assembly, Stage, Stand};
pub use built::{built, cut_material};
pub use fit::{Close, MAX_SAMPLES, Sample, simplify, stop_at, stretch_to};
pub use flight::{Flight, Flown, Place, Style as FlightStyle, flight};
pub use lines::draw_plan;
pub use motion::{Motion, Pose, ShotSpan};
pub use opens::Opens;
pub use overture::{Overture, goes_on, overture};
pub use part::{part_of_room, room_for};
pub use ready::{Made, Orbit, RoomTour, building, orbit, rooms_in_order, through};
pub use review::{Fault, FaultKind, review};
pub use route::{Leg, route};
pub use shots::{About, CLEAR, Director, OUTSIDE, Shot, ShotKind, cut_together};
pub use solid::{Crossing, Door, Room, Solids, crossings, doors_passed, rooms};
pub use takes::flight_in_takes;
pub use tracks::{CHANNELS, Light, Tracks, bounds, open_channel, opens};

/// Height of the eyes of somebody walking, metres.
pub const EYE_HEIGHT: f64 = 1.6;
/// The picture a lens length is measured against, millimetres.
const FILM: f64 = 36.0;
/// Lenses a stop may have, millimetres.
pub const LENS: (f64, f64) = (4.0, 1000.0);
/// Longest a stretch or a pause may take, seconds.
pub const LONGEST: f64 = 3600.0;
/// Shortest a stretch may take, seconds.
pub const SHORTEST: f64 = 0.05;

/// The horizontal angle of view of a lens, radians.
pub fn fov_of(lens: f64) -> f64 {
    2.0 * (FILM / 2.0 / lens.clamp(LENS.0, LENS.1)).atan()
}

/// The lens that sees a horizontal angle.
pub fn lens_of(fov: f64) -> f64 {
    (FILM / 2.0 / (fov / 2.0).tan().max(1e-9)).clamp(LENS.0, LENS.1)
}

/// The tours of a drawing in the scene: metres, in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneTour {
    pub name: String,
    pub handle: Handle,
    pub stops: Vec<TourStop3d>,
    pub closed: bool,
    /// What else changes with time.
    pub tracks: Vec<Track3d>,
}

impl SceneTour {
    /// `None` when there is nothing to show: fewer than one usable stop.
    pub fn motion(&self) -> Option<Motion> {
        Motion::new(&self.stops, self.closed)
    }
}

/// Stops moved by a placement and brought to metres.
pub fn placed(stops: &[TourStop3d], m: &Mat4, metres: f64) -> Vec<TourStop3d> {
    let at = |p: Vec3| m.apply(p) * metres;
    let far = |s: &TourStop3d| {
        let v = (s.target - s.position).normalized() * s.focus;
        (at(s.position + v) - at(s.position)).len()
    };
    stops.iter().map(|s| TourStop3d { position: at(s.position), target: at(s.target), focus: far(s), ..s.clone() }).collect()
}

/// A level direction by its azimuth: clockwise from +Y.
fn heading(azimuth: f64) -> Vec3 {
    Vec3::new(azimuth.sin(), azimuth.cos(), 0.0)
}

/// An angle as the shortest turn, -π to π.
fn wrap(a: f64) -> f64 {
    let r = a.rem_euclid(std::f64::consts::TAU);
    if r > std::f64::consts::PI { r - std::f64::consts::TAU } else { r }
}

/// Whether a stop (metres) can be used.
pub fn usable(s: &TourStop3d) -> bool {
    let good = |v: Vec3| v.is_finite() && bidcad_geom::in_range(v.len());
    good(s.position) && good(s.target) && [s.lens, s.seconds, s.pause, s.flow, s.roll, s.focus, s.blur].iter().all(|v| v.is_finite())
}
