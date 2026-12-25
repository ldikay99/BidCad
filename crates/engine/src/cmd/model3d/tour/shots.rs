//! Ready-made shots and a short film of the building, as keys of a tour.

use bidcad_doc::{Handle, MAX_TOUR_STOPS, TourStop3d};
use bidcad_geom::work;
use bidcad_scene::tour::{self as motion, About, Director, Motion, Shot, ShotKind, Solids};
use serde_json::{Map, Value, json};

use super::super::guide::{self, Guide, guide};
use super::super::{flag, in_model_space, num_opt, per_metre, with};
use super::{NAME, Tour, add, chosen_rooms, find, free_name, in_units, keep, keys, num, pose_of, range, tours, view_stop, which};
use crate::cmd::{CommandSpec, bad, go_on, refused, str_param};
use crate::{Result, Session};

/// The model as the pictures of a shot see it: with the leaves of its doors as they are.
fn model(cmd: &str, s: &Session) -> Result<(bidcad_scene::Scene, Solids)> {
    let scene = work::part(0.0, 0.3, || super::built_for(cmd, s))?;
    let solids = work::part(0.3, 0.4, || s.doc().map(|d| Solids::as_drawn(d, &scene)))?;
    go_on(cmd)?;
    Ok((scene, solids))
}

/// What a shot is of, and what it is called when the person named only a part of a room.
fn about(cmd: &str, s: &Session, p: &Value) -> Result<(About, Option<(Handle, String)>)> {
    let given = |k: &str| p.get(k).filter(|v| !v.is_null());
    if let Some(v) = given("object").or(given("objects")).or(given("handles")) {
        let l = if v.is_array() { v.clone() } else { json!([v]) };
        let list = super::super::models(cmd, s, &with(&json!({}), "handles", l))?;
        return Ok((About::Things(list.into_iter().map(|(h, _)| h).collect()), None));
    }
    if let Some(v) = given("room") {
        let q = with(p, "rooms", json!([v]));
        let (rooms, order) = chosen_rooms(cmd, s, &q)?;
        let room = order.first().and_then(|h| rooms.iter().find(|r| r.handle == *h));
        let room = room.ok_or_else(|| bad(cmd, "`room` must be the name or handle of a room"))?;
        // The kitchen of an open living room is where one cooks, not its sofa.
        let word = v.as_str().map(str::trim).unwrap_or_default();
        let part = motion::part_of_room(s.doc()?, room, word);
        if !part.is_empty() {
            let mut name = word.chars();
            let name = name.next().map(|c| c.to_uppercase().chain(name).take(120).collect()).unwrap_or_default();
            return Ok((About::Things(part), Some((room.handle, name))));
        }
        return Ok((About::Room(room.handle), None));
    }
    match str_param(p, "of").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("building") => return Ok((About::Building, None)),
        None | Some("" | "view") => {}
        Some(_) => return Err(bad(cmd, "`of` must be building or view")),
    }
    let v = motion::placed(&[view_stop(s)?], &bidcad_geom::Mat4::IDENTITY, 1.0 / per_metre(s));
    v.first()
        .and_then(pose_of)
        .map(|q| (About::Seen(q), None))
        .ok_or_else(|| refused(cmd, "The 3D view shows nothing: say what the shot is of (`object`, `room` or `of`: building)."))
}

/// What the person calls the building as a whole: the words of their language in the names of the shots.
fn call_outside(p: &Value, shots: &mut [Shot]) {
    if let Some(n) = str_param(p, "outside").map(str::trim).filter(|n| !n.is_empty()) {
        for s in shots.iter_mut().filter(|s| s.handle.is_none() && s.name == motion::OUTSIDE) {
            s.name = n.chars().take(200).collect();
        }
    }
}

/// Put the stops of a shot into a tour, after the shot that shows at `at` (the last one without it).
/// The numbers they have.
fn insert(cmd: &str, t: &mut Tour, stops: Vec<TourStop3d>, at: Option<f64>, metres: f64) -> Result<Vec<usize>> {
    t.settle();
    let spans = t.motion(metres).as_ref().map(Motion::shots).unwrap_or_default();
    let closed = t.closed();
    let mut list = t.stops().to_vec();
    if list.len() + stops.len() > MAX_TOUR_STOPS {
        return Err(refused(cmd, format!("A tour can have at most {MAX_TOUR_STOPS} stops.")));
    }
    let place = at.and_then(|at| spans.iter().find(|s| at < s.to).or(spans.last())).map_or(list.len(), |s| (s.last + 1).min(list.len()));
    let count = stops.len();
    let mut new = stops;
    if let Some(f) = new.first_mut() {
        f.cut = place > 0;
    }
    if closed && let Some(f) = list.first_mut() {
        // It would fly back from the new shot.
        f.cut = true;
    }
    // What came after begins with a cut: it did, or it was the way back of a closed tour.
    if let Some(n) = list.get_mut(place) {
        n.cut = true;
    }
    list.splice(place..place, new);
    t.set(list, closed);
    Ok((place + 1..=place + count).collect())
}

fn number(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn shot_json(s: &Shot) -> Value {
    json!({ "kind": s.kind.name(), "of": s.name, "handle": s.handle.map(Handle::hex), "score": number(s.score) })
}

fn run_shot(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.shot";
    in_model_space(cmd, s)?;
    let names: Vec<&str> = ShotKind::ALL.iter().map(|k| k.1).collect();
    let kind = str_param(p, "kind").and_then(ShotKind::named).ok_or_else(|| bad(cmd, format!("`kind` must be one of {}", names.join(", "))))?;
    let seconds = range(cmd, p, "seconds", 0.5, 600.0)?.unwrap_or(kind.seconds());
    let at = num_opt(cmd, p, "at")?.filter(|v| *v >= 0.0);
    let (what, part) = about(cmd, s, p)?;
    let per = per_metre(s);
    // Before the work, so that a wrong name says so at once.
    let fresh = str_param(p, "new").map(str::trim).filter(|n| !n.is_empty());
    if fresh.is_some() && p.get("tour").is_some_and(|v| !v.is_null()) {
        return Err(bad(cmd, "give `tour` (put the shot in it) or `new` (begin one with it), not both"));
    }
    let named = p.get("tour").is_some_and(|v| !v.is_null()) || (fresh.is_none() && !tours(s).is_empty());
    let old = if named { Some(which(cmd, s, p)?) } else { None };
    let mut shot = {
        let rooms = motion::rooms(s.doc()?);
        let (scene, solids) = model(cmd, s)?;
        let director = Director::new(&scene, &solids, &rooms);
        let shot = work::part(0.4, 1.0, || director.shot(kind, &what, seconds));
        go_on(cmd)?;
        match part {
            None => shot,
            // Where there is no place for it, the whole room.
            Some((room, name)) => shot.map(|s| Shot { name, handle: Some(room), ..s }).or_else(|_| director.shot(kind, &About::Room(room), seconds)),
        }
        .map_err(|e| refused(cmd, e))?
    };
    call_outside(p, std::slice::from_mut(&mut shot));
    let mut stops = in_units(shot.stops.clone(), per);
    if let Some(f) = stops.first_mut() {
        f.name = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()).unwrap_or(&shot.name).chars().take(200).collect();
    }
    let (t, touched) = match old {
        Some(mut t) => {
            let touched = insert(cmd, &mut t, stops, at, 1.0 / per)?;
            super::super::replace(s, cmd, t.handle, t.model.clone())?;
            (find(cmd, s, t.handle)?, touched)
        }
        None => {
            let touched = (1..=stops.len()).collect();
            let name = free_name(s, fresh, "Film");
            (add(cmd, s, name, stops, false, Vec::new())?, touched)
        }
    };
    let mut o = keys::keys_json(s, &t, per);
    o.insert("selected".into(), json!(touched));
    o.insert("made".into(), shot_json(&shot));
    o.insert(
        "message".into(),
        json!(format!("Shot added to \"{}\": {} of {}.", t.model.name, kind.name(), if shot.name.is_empty() { "the view" } else { &shot.name })),
    );
    Ok(Value::Object(o))
}

fn run_film(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.film";
    in_model_space(cmd, s)?;
    let per = per_metre(s);
    let dusk = flag(cmd, p, "dusk", false)?;
    let mut shots = {
        let rooms = motion::rooms(s.doc()?);
        let (scene, solids) = model(cmd, s)?;
        let found = work::part(0.4, 1.0, || Director::new(&scene, &solids, &rooms).film());
        go_on(cmd)?;
        found.map_err(|e| refused(cmd, e))?
    };
    call_outside(p, &mut shots);
    let stops = in_units(motion::cut_together(&shots), per);
    let q = if dusk { with(p, "tracks", evening(s, &shots)) } else { p.clone() };
    let t = keep(cmd, s, &q, "Film", stops, false)?;
    let mut o: Map<String, Value> = keys::keys_json(s, &t, per);
    o.insert("made".into(), json!(shots.iter().map(shot_json).collect::<Vec<_>>()));
    let long = o.get("seconds").and_then(Value::as_f64).unwrap_or(0.0);
    o.insert("message".into(), json!(format!("Film \"{}\": {} shots, {} s.", t.model.name, shots.len(), guide::number_text(number(long)))));
    Ok(Value::Object(o))
}

/// The sun goes down in the last shot.
fn evening(s: &Session, shots: &[Shot]) -> Value {
    let long: f64 = shots.iter().map(|s| s.kind.seconds()).sum();
    let last = shots.last().map_or(0.0, |s| s.kind.seconds());
    let now = s.doc().map_or(45.0, |d| d.scene3d.sun_altitude.to_degrees()).max(8.0);
    json!([{ "channel": "sunAltitude", "keys": [{ "time": long - last, "value": now.min(14.0), "ease": "inOut" }, { "time": long, "value": 3.0 }] }])
}

const SHOT: Guide = guide(
    "model3d.tour.shot",
    &[guide::Q::Choice {
        key: "kind",
        msg: "Which kind of shot?",
        options: &[
            ("Slide", "slide"),
            ("push In", "pushIn"),
            ("pull Out", "pullOut"),
            ("Reveal", "reveal"),
            ("Half orbit", "halfOrbit"),
            ("risE", "rise"),
            ("Crane", "crane"),
            ("Follow", "follow"),
            ("sTill", "still"),
        ],
    }],
)
.options(&[("seCOnds", num("seconds", "Specify how long it takes in seconds", 4.0))]);
const FILM: Guide = guide("model3d.tour.film", &[NAME]);

pub(super) fn specs() -> Vec<CommandSpec> {
    const MENU: &str = "Camera Tours";
    vec![
        CommandSpec::new("model3d.tour.shot", "Add Shot", run_shot)
            .menu(&["3D", MENU, "Add Shot"])
            .params("{kind: slide|pushIn|pullOut|reveal|halfOrbit|rise|crane|follow|still, tour? (else a new one when there is none), new? (begin a tour of this name with the shot), object?: handle | objects?: [handles] | room?: name or handle (also a part of an open room: kitchen, dining, living) | of?: building|view (view: what the 3D view shows, the default), seconds? (3 to 5), name? (of the shot), outside? (what a shot of the whole building is called), at? (seconds: after the shot that shows then; else at the end)} \u{2192} the answer of model3d.tour.keys, selected: [numbers of its keys], made: {kind, of, handle, score}. The place is chosen by looking at the picture: the subject on a third, nothing in the way, little bare wall")
            .interactive(|_| guide::run(&SHOT))
            .long(),
        CommandSpec::new("model3d.tour.film", "Film of the Model", run_film)
            .menu(&["3D", MENU, "Film of the Model"])
            .params("{name?, tour? (put it in this one), seconds? (whole film), dusk? (the sun goes down in the last shot), outside? (what the shots of the whole building are called)} (6 to 10 shots with cuts: outside, the rooms with the best pictures, outside again) \u{2192} the answer of model3d.tour.keys, made: [{kind, of, handle, score}]")
            .interactive(|_| guide::run(&FILM))
            .long(),
    ]
}
