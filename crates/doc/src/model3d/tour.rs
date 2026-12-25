//! Camera tours as they are kept: stops (the keyframes of an animation) and tracks (everything
//! else that changes with time). What a program of another version wrote is kept as it is.

use std::collections::BTreeMap;

use bidcad_geom::Vec3;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// Most stops one camera tour may have.
pub const MAX_TOUR_STOPS: usize = 2000;
/// Most tracks one camera tour may have, and most keys of one of them.
pub const MAX_TOUR_TRACKS: usize = 64;
pub const MAX_TRACK_KEYS: usize = 500;

/// How a stretch passes in time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease3d {
    /// A curve from (0, 0) to (1, 1) by its two handles: x1, y1, x2, y2.
    Curve([f64; 4]),
    /// Nothing changes until the end, where it jumps.
    Hold,
}

impl Ease3d {
    pub const LINEAR: Ease3d = Ease3d::Curve([0.0, 0.0, 1.0, 1.0]);
    pub const IN: Ease3d = Ease3d::Curve([0.42, 0.0, 1.0, 1.0]);
    pub const OUT: Ease3d = Ease3d::Curve([0.0, 0.0, 0.58, 1.0]);
    pub const IN_OUT: Ease3d = Ease3d::Curve([0.42, 0.0, 0.58, 1.0]);

    pub fn named(name: &str) -> Option<Ease3d> {
        let n = name.trim().to_ascii_lowercase().replace(['-', '_', ' '], "");
        Some(match n.as_str() {
            "linear" => Ease3d::LINEAR,
            "in" | "easein" => Ease3d::IN,
            "out" | "easeout" => Ease3d::OUT,
            "inout" | "easeinout" => Ease3d::IN_OUT,
            "hold" | "step" => Ease3d::Hold,
            _ => return None,
        })
    }

    /// A curve that can be used: x from 0 to 1, y from -1 to 2.
    pub fn usable(&self) -> bool {
        match self {
            Ease3d::Hold => true,
            Ease3d::Curve([x1, y1, x2, y2]) => {
                [x1, x2].iter().all(|x| (0.0..=1.0).contains(*x)) && [y1, y2].iter().all(|y| (-1.0..=2.0).contains(*y))
            }
        }
    }

    /// `None` for what is no curve.
    pub fn of(v: &Value) -> Option<Ease3d> {
        if let Some(t) = v.as_str() {
            return Ease3d::named(t);
        }
        let n: Vec<f64> = v.as_array()?.iter().map(Value::as_f64).collect::<Option<_>>()?;
        Some(Ease3d::Curve(<[f64; 4]>::try_from(n).ok()?)).filter(Ease3d::usable)
    }
}

impl Serialize for Ease3d {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Ease3d::Hold => s.serialize_str("hold"),
            Ease3d::Curve(c) => c.serialize(s),
        }
    }
}

/// An unknown way to pass is the automatic one: the tour itself is not lost for it.
fn ease<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Ease3d>, D::Error> {
    Ok(Ease3d::of(&Value::deserialize(d)?))
}

/// A place where the camera of a tour is at a certain moment: a keyframe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TourStop3d {
    /// The eye.
    pub position: Vec3,
    /// The point it looks at.
    pub target: Vec3,
    /// Millimetres, for a picture 36 mm wide.
    pub lens: f64,
    /// From this stop to the next one. On the last stop of an open tour, and before a cut, it
    /// means nothing.
    pub seconds: f64,
    /// How long the camera stands still here first, seconds.
    #[serde(skip_serializing_if = "is_zero")]
    pub pause: f64,
    /// 1: the camera goes through in a curve without slowing down. 0: it comes to rest here, so
    /// the stretches on both sides are straight.
    #[serde(skip_serializing_if = "is_one")]
    pub flow: f64,
    /// A new shot begins here: the camera jumps from the stop before to this one.
    #[serde(skip_serializing_if = "is_false")]
    pub cut: bool,
    /// The name of the shot that begins here.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// How far the camera leans to the right, degrees.
    #[serde(skip_serializing_if = "is_zero")]
    pub roll: f64,
    /// From the eye to what is sharp; 0: to the point it looks at.
    #[serde(skip_serializing_if = "is_zero")]
    pub focus: f64,
    /// The f-number: small ones blur more what is not in focus. 0: all is sharp.
    #[serde(skip_serializing_if = "is_zero")]
    pub blur: f64,
    /// How the stretch to the next stop passes; without it the camera moves as smoothly as it can.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "ease")]
    pub ease: Option<Ease3d>,
    /// Fields of a newer version.
    #[serde(flatten)]
    pub other: BTreeMap<String, Value>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
fn is_one(v: &f64) -> bool {
    *v == 1.0
}
fn is_false(v: &bool) -> bool {
    !*v
}

impl Default for TourStop3d {
    fn default() -> Self {
        TourStop3d {
            position: Vec3::ZERO,
            target: Vec3::ZERO,
            lens: 24.0,
            seconds: 3.0,
            pause: 0.0,
            flow: 1.0,
            cut: false,
            name: String::new(),
            roll: 0.0,
            focus: 0.0,
            blur: 0.0,
            ease: None,
            other: BTreeMap::new(),
        }
    }
}

/// A value at a moment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackKey3d {
    /// Seconds from the beginning of the tour.
    pub time: f64,
    pub value: f64,
    /// How it passes to the next key; without it as smoothly as it can.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "ease")]
    pub ease: Option<Ease3d>,
    #[serde(flatten)]
    pub other: BTreeMap<String, Value>,
}

/// Something other than the camera that changes during a tour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Track")]
pub struct Track3d {
    /// What changes ([`Track3d::EXPOSURE`]...), or `open:` and the handle of an object that opens, and
    /// `/` and the number of one of its parts. Names of a newer version are kept.
    pub channel: String,
    /// In the order of their time.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<TrackKey3d>,
    /// What else a newer version wrote, also keys that are no numbers.
    #[serde(flatten)]
    pub other: BTreeMap<String, Value>,
}

impl Track3d {
    /// The exposure of the scene, in stops.
    pub const EXPOSURE: &'static str = "exposure";
    /// Degrees over the horizon.
    pub const SUN_ALTITUDE: &'static str = "sunAltitude";
    /// Degrees clockwise from north.
    pub const SUN_AZIMUTH: &'static str = "sunAzimuth";
    /// How far the model is built: 0 nothing of it stands, 1 all of it.
    pub const BUILD: &'static str = "build";
    /// How far its plan is drawn with light: 0 nothing, 1 all its lines.
    pub const PLAN: &'static str = "plan";
}

/// Move the places of the plan of a flight by `at` and bring its lengths to `k` times what they are.
pub fn move_plan(plan: &mut Value, at: &dyn Fn(Vec3) -> Vec3, k: f64) {
    let point = |v: &mut Value| {
        let Some(list) = v.as_array_mut() else { return };
        let n: Vec<f64> = list.iter().filter_map(Value::as_f64).collect();
        if let [x, y, rest @ ..] = n.as_slice()
            && n.len() == list.len()
            && rest.len() < 2
        {
            let p = at(Vec3::new(*x, *y, rest.first().copied().unwrap_or(0.0)));
            *list = [p.x, p.y, p.z].into_iter().take(n.len()).map(Value::from).collect();
        }
    };
    for key in ["from", "to", "through"] {
        match plan.get_mut(key) {
            Some(Value::Array(a)) if !a.first().is_some_and(Value::is_number) => a.iter_mut().for_each(point),
            Some(v) => point(v),
            None => {}
        }
    }
    if let Some(v) = plan.get_mut("height")
        && let Some(h) = v.as_f64()
    {
        *v = Value::from(h * k);
    }
}

#[derive(Deserialize)]
struct Track {
    #[serde(default)]
    channel: String,
    #[serde(flatten)]
    other: BTreeMap<String, Value>,
}

impl From<Track> for Track3d {
    fn from(t: Track) -> Track3d {
        let mut out = Track3d { channel: t.channel, keys: Vec::new(), other: t.other };
        if let Some(k) = out.other.get("keys").and_then(|k| serde_json::from_value::<Vec<TrackKey3d>>(k.clone()).ok()) {
            out.other.remove("keys");
            out.keys = k;
            out.keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Shape3d;
    use serde_json::json;

    fn trip(text: &str) -> (Shape3d, Value) {
        let s: Shape3d = serde_json::from_str(text).unwrap();
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(serde_json::from_value::<Shape3d>(v.clone()).unwrap(), s);
        (s, v)
    }

    #[test]
    fn an_old_tour_is_written_as_it_was() {
        let old = r#"{"type":"tour","stops":[{"position":{"x":1.5,"y":2.0,"z":3.0},"target":{"x":0.0,"y":0.1,"z":0.0},"lens":24.0,"seconds":3.0},{"position":{"x":0.0,"y":0.0,"z":0.0},"target":{"x":1.0,"y":0.0,"z":0.0},"lens":35.0,"seconds":1.0,"pause":2.0,"flow":0.5}],"closed":false}"#;
        let (s, _) = trip(old);
        assert_eq!(serde_json::to_string(&s).unwrap(), old);
    }

    #[test]
    fn new_fields_and_those_of_a_newer_version_are_kept() {
        let text = r#"{"type":"tour","closed":true,"stops":[{"position":{"x":1.0,"y":2.0,"z":3.0},"target":{"x":0.0,"y":0.0,"z":0.0},
            "lens":24.0,"seconds":3.0,"cut":true,"name":"Door","roll":-5.0,"focus":2.0,"blur":2.8,"ease":[0.1,-0.5,0.9,1.5],"shake":{"by":3}},
            {"position":{"x":1.0,"y":2.0,"z":3.0},"target":{"x":0.0,"y":0.0,"z":0.0},"lens":24.0,"seconds":3.0,"ease":"hold"}],
            "tracks":[{"channel":"exposure","keys":[{"time":0.0,"value":1.0,"ease":[0.0,0.0,1.0,1.0],"why":"x"},{"time":2.0,"value":-1.0}],"muted":true},
            {"channel":"colour","keys":[{"time":0.0,"value":[1,2,3]}]},{"channel":"noKeys"}],"plan":{"to":"Kitchen","through":[[1.0,2.0],"Hall"]},"mood":"calm"}"#;
        let (s, v) = trip(text);
        assert_eq!(v, serde_json::from_str::<Value>(text).unwrap());
        let Shape3d::Tour { stops, tracks, .. } = s else { panic!() };
        assert_eq!((stops[0].cut, stops[0].ease, stops[1].ease), (true, Some(Ease3d::Curve([0.1, -0.5, 0.9, 1.5])), Some(Ease3d::Hold)));
        assert_eq!((tracks[0].keys.len(), tracks[1].keys.len()), (2, 0));
    }

    #[test]
    fn the_places_of_a_plan_move_and_all_else_stays() {
        let mut p =
            json!({ "from": [1.0, 2.0], "to": "Hall", "through": [[1.0, 2.0, 3.0], "Bath", ["a", 1], []], "height": 3.0, "lens": 22, "x": [1] });
        move_plan(&mut p, &|v| v * 2.0 + Vec3::new(1.0, 0.0, 0.0), 2.0);
        let want =
            json!({ "from": [3.0, 4.0], "to": "Hall", "through": [[3.0, 4.0, 6.0], "Bath", ["a", 1], []], "height": 6.0, "lens": 22, "x": [1] });
        assert_eq!(p, want);
        for mut odd in [Value::Null, json!(5), json!([1, 2]), json!({ "from": {}, "through": 3, "height": "high" })] {
            let was = odd.clone();
            move_plan(&mut odd, &|v| v * f64::NAN, 2.0);
            assert_eq!(odd, was);
        }
    }

    #[test]
    fn an_unusable_curve_is_the_automatic_one() {
        for e in ["\"bounce\"", "[2,0,1,1]", "[0,0,1]", "[0,-9,1,1]", "7", "null"] {
            let s: TourStop3d = serde_json::from_str(&format!("{{\"ease\":{e}}}")).unwrap();
            assert_eq!(s.ease, None, "{e}");
        }
        assert_eq!(serde_json::from_str::<TourStop3d>(r#"{"ease":"inOut"}"#).unwrap().ease, Some(Ease3d::IN_OUT));
    }
}
