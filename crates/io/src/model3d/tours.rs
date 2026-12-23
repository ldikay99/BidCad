//! Tours as cameras that move: a node with an animation in GLB files, which every program that
//! plays glTF shows, and the stops beside it, which only BidCad reads back.

use bidcad_doc::{MAX_TOUR_STOPS, Model3d, Shape3d, TourStop3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::SceneTour;
use bidcad_scene::tour::{Motion, usable};
use serde_json::{Value, json};

/// Positions of the camera in a second. Between two of them programs go straight.
const RATE: f64 = 30.0;
/// Most positions of one tour: a longer one has fewer in a second.
const MAX_KEYS: f64 = 60_000.0;

/// A tour ready for a file.
pub(super) struct Path {
    /// Seconds, from 0.
    pub times: Vec<f32>,
    /// The eye, metres.
    pub places: Vec<[f32; 3]>,
    /// The turn, as x, y, z, w. It looks along -Z.
    pub turns: Vec<[f32; 4]>,
    /// The angle across the picture, radians: of each position, or one for all.
    pub angles: Vec<f32>,
}

impl Path {
    /// `None` for a tour that never moves.
    pub fn new(t: &SceneTour) -> Option<Path> {
        let m: Motion = t.motion()?;
        let long = m.duration();
        if !(long.is_finite() && long > 0.0) {
            return None;
        }
        let count = (long * RATE).ceil().clamp(1.0, MAX_KEYS) as usize;
        let mut p = Path {
            times: Vec::with_capacity(count + 1),
            places: Vec::with_capacity(count + 1),
            turns: Vec::with_capacity(count + 1),
            angles: Vec::new(),
        };
        let mut last = [0.0; 4];
        for i in 0..=count {
            let time = (i as f64 / RATE.min(count as f64 / long)).min(long);
            // Two positions at one time are not allowed.
            if p.times.last().is_some_and(|l| time as f32 <= *l) {
                continue;
            }
            let at = m.at(time);
            let mut q = turn(&at.transform());
            // A turn and its opposite are the same: programs go the short way between equal signs.
            if q.iter().zip(&last).map(|(a, b)| a * b).sum::<f64>() < 0.0 {
                q = q.map(|v| -v);
            }
            last = q;
            p.times.push(time as f32);
            p.places.push([at.eye.x as f32, at.eye.y as f32, at.eye.z as f32]);
            p.turns.push(q.map(|v| v as f32));
            p.angles.push(at.fov as f32);
        }
        if let Some(first) = p.angles.first().copied()
            && p.angles.iter().all(|a| (a - first).abs() < 1e-5)
        {
            p.angles.truncate(1);
        }
        let finite = p.places.iter().flatten().chain(p.turns.iter().flatten()).chain(&p.angles).all(|v| v.is_finite());
        (finite && p.times.len() > 1).then_some(p)
    }
}

/// The turn of a transform that only turns and moves, as x, y, z, w.
fn turn(m: &Mat4) -> [f64; 4] {
    let [[a, b, c, _], [d, e, f, _], [g, h, i, _], _] = m.m;
    let trace = a + e + i;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(h - f) / s, (c - g) / s, (d - b) / s, s / 4.0]
    } else if a > e && a > i {
        let s = (1.0 + a - e - i).max(0.0).sqrt() * 2.0;
        [s / 4.0, (b + d) / s, (c + g) / s, (h - f) / s]
    } else if e > i {
        let s = (1.0 + e - a - i).max(0.0).sqrt() * 2.0;
        [(b + d) / s, s / 4.0, (f + h) / s, (c - g) / s]
    } else {
        let s = (1.0 + i - a - e).max(0.0).sqrt() * 2.0;
        [(c + g) / s, (f + h) / s, s / 4.0, (d - b) / s]
    };
    let len = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    if len.is_finite() && len > 0.0 { q.map(|v| v / len) } else { [0.0, 0.0, 0.0, 1.0] }
}

/// What BidCad needs to have the tour back.
pub(super) fn stops_json(t: &SceneTour) -> Value {
    json!({"closed": t.closed, "stops": t.stops})
}

/// The tour that [`stops_json`] wrote; `world` places the node, `unit` is a metre in drawing units.
pub(super) fn tour_of(v: &Value, name: &str, world: &Mat4, unit: f64) -> Option<Model3d> {
    let list = v.get("stops")?.as_array()?;
    let to = |p: Vec3| p * unit;
    let stops: Vec<TourStop3d> = list
        .iter()
        .take(MAX_TOUR_STOPS)
        .filter_map(|s| serde_json::from_value::<TourStop3d>(s.clone()).ok())
        .map(|s| TourStop3d { position: to(s.position), target: to(s.target), ..s })
        .filter(usable)
        .collect();
    if stops.is_empty() {
        return None;
    }
    let closed = v.get("closed").and_then(Value::as_bool).unwrap_or(false);
    let name = if name.is_empty() { "Tour" } else { name };
    Some(Model3d { placement: *world, ..Model3d::new(name, bidcad_doc::Category3d::Generic, Shape3d::Tour { stops, closed }) })
}
