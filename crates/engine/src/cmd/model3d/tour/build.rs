//! `model3d.tour.build`: a film in which the plan is drawn with light, the model builds itself, and the camera then
//! goes on through or around it.

use bidcad_doc::{TourStop3d, Track3d, TrackKey3d};
use bidcad_geom::work;
use bidcad_scene::tour::{self as motion, Assembly, Motion, Orbit, Overture};
use serde_json::{Value, json};

use super::super::guide::{self, Guide, guide};
use super::super::{in_model_space, per_metre};
use super::{Model, NAME, Tour, flight, in_units, keep_planned, keys, num, opens, range, report_on, round, which};
use crate::cmd::{CommandSpec, bad, go_on, refused};
use crate::{Result, Session};

const CMD: &str = "model3d.tour.build";
/// How long the whole film takes, seconds: usually, and what can be asked for.
const SECONDS: f64 = 30.0;
const RANGE: (f64, f64) = (8.0, 600.0);
/// The camera goes on with the next part when that has got under way, seconds.
const UNDER_WAY: f64 = 1.0;
/// It looks at what was built as long, where nothing comes after, seconds.
const RESTS: f64 = 1.5;
/// Lens over the plan, millimetres.
const LENS: f64 = 28.0;
/// Where it is seen from when no flight says so, radians from +X.
const FRONT: f64 = -std::f64::consts::FRAC_PI_4 * 1.3;
/// When the parts of it begin and end, shares of the time in which the model is built.
const PLAN: (f64, f64) = (0.0, 0.23);
const BUILD: (f64, f64) = (0.21, 0.82);
/// The light before it: how low the sun is, how far round (degrees), and how much darker the picture (stops).
const NIGHT: f64 = -6.0;
const ROUND: f64 = 70.0;
const DARK: f64 = 3.0;

/// What comes after the model is built.
#[derive(Clone, Copy, PartialEq, Eq)]
enum After {
    Flight,
    Orbit,
    None,
}

impl After {
    const ALL: [(&str, After); 3] = [("flight", After::Flight), ("orbit", After::Orbit), ("none", After::None)];

    /// `None`: what suits the model.
    fn of(p: &Value) -> Result<Option<After>> {
        let Some(v) = flight::given(p, "after") else { return Ok(None) };
        let t = v.as_str().map(|t| t.trim().to_ascii_lowercase());
        let found = After::ALL.iter().find(|a| t.as_deref() == Some(a.0));
        if t.as_deref() == Some("") {
            return Ok(None);
        }
        found.map(|a| Some(a.1)).ok_or_else(|| bad(CMD, "`after` must be flight, orbit or none"))
    }

    fn name(self) -> &'static str {
        After::ALL.iter().find(|a| a.1 == self).map_or("", |a| a.0)
    }
}

/// What it was asked for, to plan it again.
fn plan_of(p: &Value) -> Value {
    let kept = flight::KEPT.iter().chain(&["after"]).filter_map(|k| Some((k.to_string(), flight::given(p, k)?.clone())));
    let mut plan: serde_json::Map<String, Value> = kept.collect();
    plan.insert("kind".into(), json!("build"));
    Value::Object(plan)
}

/// The parameters with what is not given again from the film `was`.
fn again(s: &Session, was: &Tour, p: &Value) -> Value {
    let plan = was.plan();
    let (Some(plan), Some(mut all)) = (plan.as_object().filter(|m| m.get("kind").is_some_and(|k| k == "build")), p.as_object().cloned()) else {
        return p.clone();
    };
    for (k, v) in plan.iter().filter(|(k, v)| *k != "kind" && !v.is_null()) {
        if flight::given(p, k).is_none() {
            all.insert(k.clone(), v.clone());
        }
    }
    if flight::given(p, "seconds").is_none()
        && let Some(m) = was.motion(1.0 / per_metre(s))
    {
        all.insert("seconds".into(), json!(round(m.duration().clamp(RANGE.0, RANGE.1))));
    }
    Value::Object(all)
}

/// How much of the film the model is built in: a building of many storeys takes longer.
fn built_in(seconds: f64, storeys: usize, after: After) -> f64 {
    if after == After::None {
        return seconds - RESTS;
    }
    let more = storeys.saturating_sub(1).min(4) as f64;
    (seconds * (0.46 + 0.05 * more)).min(18.0 + 6.0 * more)
}

/// The light, the lines and the model by time. `own`: the exposure, and the altitude and the azimuth of the sun of the
/// drawing in degrees.
fn tracks(built: f64, own: (f64, Option<(f64, f64)>)) -> Vec<Track3d> {
    let track = |channel: &str, keys: &[(f64, f64)]| Track3d {
        channel: channel.into(),
        keys: keys.iter().map(|(t, v)| TrackKey3d { time: round(t * built), value: round(*v), ..TrackKey3d::default() }).collect(),
        ..Track3d::default()
    };
    let even = |mut t: Track3d| {
        t.keys.iter_mut().for_each(|k| k.ease = bidcad_doc::Ease3d::of(&json!("linear")));
        t
    };
    let (exposure, sun) = own;
    let mut out = vec![
        even(track(Track3d::PLAN, &[(PLAN.0, 0.0), (PLAN.1, 1.0)])),
        even(track(Track3d::BUILD, &[(BUILD.0, 0.0), (BUILD.1, 1.0)])),
        track(Track3d::EXPOSURE, &[(PLAN.1 * 0.6, (exposure - DARK).max(-20.0)), (0.38, exposure - 0.9), (0.55, exposure)]),
    ];
    if let Some((altitude, azimuth)) = sun {
        let night = NIGHT.min(altitude);
        out.push(track(Track3d::SUN_ALTITUDE, &[(0.0, night), (PLAN.1, night / 2.0), (0.42, altitude.min(9.0)), (0.86, altitude)]));
        out.push(track(Track3d::SUN_AZIMUTH, &[(0.0, azimuth - ROUND), (0.86, azimuth)]));
    }
    out
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    in_model_space(CMD, s)?;
    let per = per_metre(s);
    let p = &match flight::given(p, "tour") {
        Some(_) => again(s, &which(CMD, s, p)?, p),
        None => p.clone(),
    };
    let seconds = range(CMD, p, "seconds", RANGE.0, RANGE.1)?.unwrap_or(SECONDS);
    let asked = After::of(p)?;
    let rooms = motion::rooms(s.doc()?);
    let way = flight::asked(CMD, s, &super::super::with(p, "seconds", Value::Null), &rooms)?;
    let open = opens(CMD, p)?;
    let given = keys::read_tracks(CMD, s, p, &[])?;
    let mut model = work::part(0.0, 0.3, || Model::new(CMD, s, None))?;
    let nothing = || refused(CMD, "There is nothing to build: make 3D objects first.");
    let around = motion::building(&model.scene).ok_or_else(nothing)?;
    let storeys = Assembly::new(&model.scene).storeys();

    let mut flown = None;
    let mut after = asked.unwrap_or(After::Flight);
    if after == After::Flight {
        let built = built_in(seconds, storeys, after);
        let o = motion::Flight { seconds: seconds - built + UNDER_WAY, ..way.clone() };
        let found = work::part(0.3, 1.0, || flight::fly(CMD, s, &mut model, &rooms, &o, (open, true)));
        go_on(CMD)?;
        match found {
            Ok(f) => flown = Some(f),
            // Nobody asked for a flight: around it then.
            Err(_) if asked.is_none() => after = After::Orbit,
            Err(e) => return Err(e),
        }
    }
    let built = built_in(seconds, storeys, after);
    let orbit = |seconds: f64| {
        let o = Orbit { around, lens: way.lens.unwrap_or(LENS), seconds, radius: None, height: None, from: FRONT, clockwise: false };
        motion::orbit(&o, &model.solids).0
    };
    let (next, from) = match &flown {
        Some((f, _)) => (Motion::new(&f.stops, false), UNDER_WAY),
        None if after == After::None => {
            let end = orbit(SECONDS).into_iter().next().map(|e| TourStop3d { seconds: 1.0, ..e });
            (end.and_then(|e| Motion::new(&[e.clone(), TourStop3d { pause: RESTS, ..e }], false)), 1.0)
        }
        None => (Motion::new(&orbit(seconds - built + UNDER_WAY), true), UNDER_WAY),
    };
    let next = next.ok_or_else(nothing)?;
    let shots = next.shots().len();
    let o = Overture { around, lens: way.lens.unwrap_or(LENS), seconds: built };
    let mut stops = motion::overture(&o, &next, from, &model.solids);
    if after == After::None {
        stops.push(TourStop3d { pause: RESTS, ..motion::stop_at(&next.at(from)) });
    } else {
        stops.extend(motion::goes_on(&next, from));
    }

    let set = &s.doc()?.scene3d;
    let sun = set.sun.then(|| (set.sun_altitude.to_degrees(), set.sun_azimuth.to_degrees()));
    let mut all = tracks(built, (set.exposure, sun));
    // What the person says about the light counts.
    all.retain(|t| !given.iter().any(|g| g.channel == t.channel));
    all.extend(given);
    let q = super::super::with(p, "seconds", Value::Null);
    let mut t = keep_planned(CMD, s, &q, "Model Being Built", in_units(stops, per), false, plan_of(p))?;
    if let bidcad_doc::Shape3d::Tour { tracks, .. } = &mut t.model.shape {
        *tracks = all;
    }
    super::super::replace(s, CMD, t.handle, t.model.clone())?;

    let say = |v: f64| guide::number_text(round(v));
    let long = if shots > 1 {
        format!("{} s with {}", say(seconds), if shots == 2 { "a cut".into() } else { format!("{} cuts", shots - 1) })
    } else {
        format!("one take of {} s", say(seconds))
    };
    let mut text = format!("Film \"{}\": {long}. The model is built in {} s", t.model.name, say((built * 10.0).round() / 10.0));
    let mut out = Vec::new();
    match &flown {
        Some((f, opened)) => {
            let names: Vec<&str> = f.rooms.iter().take(8).map(|r| r.0.as_str()).filter(|n| !n.is_empty()).collect();
            text +=
                &if names.is_empty() { ", then a flight through it.".to_string() } else { format!(", then a flight through {}.", names.join(", ")) };
            if *opened > 0 {
                text += &format!(" {opened} doors on the way were opened.");
            }
            let left = seconds - built;
            let hurried = left < f.calm * 0.75;
            if hurried {
                text += &format!(" The flight is fast for this way: {} s in all are calm.", (built + f.calm).ceil());
            }
            out.push(("rooms", json!(f.rooms.iter().map(|(n, h)| json!({ "room": n, "handle": h.hex() })).collect::<Vec<_>>())));
            let later = |t: f64| round((t - UNDER_WAY + built).max(0.0));
            out.push(("indoors", json!(f.indoors.map(|(a, b)| [later(a), later(b)]))));
            out.push(("fast", json!(hurried)));
            out.push(("doorsOpened", json!(opened)));
        }
        None if after == After::Orbit => text += ", then the camera goes around it.",
        None => text += ".",
    }
    let mut r = report_on(CMD, s, p, &t, text, Some(&model))?;
    r.insert("after".into(), json!(after.name()));
    r.insert("built".into(), json!([round(BUILD.0 * built), round(BUILD.1 * built)]));
    r.insert("storeys".into(), json!(storeys));
    r.insert("shots".into(), json!(shots));
    r.extend(out.into_iter().map(|(k, v)| (k.to_string(), v)));
    Ok(Value::Object(r))
}

const ASKS: Guide = guide(CMD, &[num("seconds", "Specify how long it takes in seconds", SECONDS), NAME]).options(&[
    (
        "After",
        guide::Q::Choice {
            key: "after",
            msg: "What comes after the model is built?",
            options: &[("Automatic", ""), ("Flight", "flight"), ("Orbit", "orbit"), ("Nothing", "none")],
        },
    ),
    ("Lens", num("lens", "Specify lens in millimetres", 22.0)),
]);

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Film of the Model Being Built", run)
            .menu(&["3D", "Camera Tours", "Film of the Model Being Built"])
            .params("{seconds? (30, whole film), after?: flight|orbit|none (left out: a flight through it when it has rooms and a way in, else around it), from?, through?, to?, style?, height?, lens?, lean?, doors? (of the flight, as model3d.tour.flight), name?, tour? (plan this one again: what is not given stays as it was asked for before), tracks? (as model3d.tour.new, instead of its own of the same channel)}. The plan is drawn with light, walls rise, furniture comes down, plants grow, the roof closes, storey after storey, and the camera goes on without a cut. The flight that BidCad chooses shows a room upstairs and ends with the whole building in the picture, and is cut to them where one take cannot; with from, through or to it is one take that goes as told. It is a tour with the tracks `plan` and `build` (0 to 1) and tracks for the sun and the exposure, that can all be changed as any other \u{2192} the answer of model3d.tour.new and after, built: [from, to] (seconds), storeys, shots (1: one take), and for a flight rooms, indoors, fast, doorsOpened")
            .interactive(|_| guide::run(&ASKS))
            .long(),
    ]
}
