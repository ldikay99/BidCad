//! `model3d.tour.flight`: one flight in one take, from outside through the house and out again.

use bidcad_geom::work;
use bidcad_scene::tour::{self as motion, Flight, FlightStyle, Flown, Motion, Place, Room};
use serde_json::{Value, json};

use super::super::guide::{self, Guide, guide};
use super::super::{in_model_space, per_metre, size_opt};
use super::{Model, NAME, Tour, in_units, keep_planned, lens, num, opens, range, report_on, room_named, round, which};
use crate::cmd::{CommandSpec, bad, go_on, refused, str_param};
use crate::{Result, Session};

const CMD: &str = "model3d.tour.flight";

/// `outside`, a room by its name or handle, or a point `[x, y]` or `[x, y, z]`.
fn place(cmd: &str, key: &str, v: &Value, rooms: &[Room], per: f64, eye: f64) -> Result<Place> {
    let wrong = || bad(cmd, format!("`{key}` must be outside, the name or handle of a room, or a point [x, y, z]"));
    if let Some(a) = v.as_array() {
        let n: Vec<f64> = a.iter().filter_map(Value::as_f64).filter(|v| bidcad_geom::in_range(*v)).map(|v| v / per).collect();
        let [x, y, rest @ ..] = n.as_slice() else { return Err(wrong()) };
        if n.len() != a.len() || rest.len() > 1 {
            return Err(wrong());
        }
        let p = bidcad_geom::Vec2::new(*x, *y);
        // Without a height: that of the flight over the floor there.
        let floor = || rooms.iter().filter(|r| r.holds(p)).map(|r| r.z).reduce(f64::min).unwrap_or(0.0);
        return Ok(Place::At(p.to3(rest.first().copied().unwrap_or_else(|| floor() + eye))));
    }
    let t = v.as_str().map(str::trim).filter(|t| !t.is_empty()).ok_or_else(wrong)?;
    if t.eq_ignore_ascii_case("outside") {
        return Ok(Place::Outside);
    }
    room_named(rooms, t, &[]).map(|r| Place::Room(r.handle)).ok_or_else(|| {
        let names: Vec<&str> = rooms.iter().take(30).map(|r| r.name.as_str()).collect();
        refused(cmd, format!("There is no room \"{t}\". Rooms: {}. Or say `outside`, or a point [x, y, z].", names.join(", ")))
    })
}

/// What a flight keeps when it is planned again, unless it is given again.
pub(super) const KEPT: [&str; 8] = ["from", "through", "to", "style", "height", "lens", "lean", "doors"];

pub(super) fn given<'a>(p: &'a Value, key: &str) -> Option<&'a Value> {
    p.get(key).filter(|v| !v.is_null())
}

/// What was asked for, to plan it again; what is so anyway is left out.
fn plan_of(p: &Value) -> Value {
    let usual = |key: &str, v: &Value| match key {
        "through" => v.as_array().is_some_and(Vec::is_empty),
        "style" | "doors" => v.as_str().is_some_and(|t| ["", "drone", "open"].contains(&t.trim().to_ascii_lowercase().as_str())),
        _ => false,
    };
    let list = KEPT.iter().filter_map(|k| given(p, k).filter(|v| !usual(k, v)).map(|v| (k.to_string(), v.clone())));
    Value::Object(list.collect())
}

/// The parameters with what is not given again from the flight `was`, and what that is.
fn again(s: &Session, was: &Tour, p: &Value, rooms: &[Room]) -> Result<(Value, Vec<&'static str>)> {
    let plan = was.plan();
    let (Some(plan), Some(mut all)) = (plan.as_object(), p.as_object().cloned()) else { return Ok((p.clone(), Vec::new())) };
    let mut kept = Vec::new();
    // A height over the garden is none of the eyes of somebody who walks.
    let style = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or("drone").trim().to_ascii_lowercase();
    let other = given(p, "style").is_some() && style(p.get("style")) != style(plan.get("style"));
    for key in KEPT.into_iter().filter(|k| given(p, k).is_none() && !(other && *k == "height")) {
        let Some(v) = plan.get(key).filter(|v| !v.is_null()) else { continue };
        let one = super::super::with(&json!({}), key, v.clone());
        if let Err(e) = asked(CMD, s, &one, rooms).and_then(|_| opens(CMD, &one)) {
            return Err(refused(CMD, format!("{e} The flight was planned so before: give `{key}` again.")));
        }
        all.insert(key.into(), v.clone());
        kept.push(key);
    }
    if given(p, "seconds").is_none()
        && let Some(m) = was.motion(1.0 / per_metre(s))
    {
        all.insert("seconds".into(), json!(round(m.duration().clamp(2.0, 600.0))));
    }
    Ok((Value::Object(all), kept))
}

/// "through hall and kitchen, to living, walk"
fn told(p: &Value, kept: &[&str]) -> String {
    let word = |v: &Value| v.as_str().map_or_else(|| v.to_string(), |t| t.trim().to_string());
    let of = |key: &&str| {
        let v = p.get(*key)?;
        Some(match (*key, v) {
            ("style", v) => word(v),
            ("through", Value::Array(a)) if !a.first().is_some_and(Value::is_number) => {
                format!("through {}", a.iter().take(8).map(word).collect::<Vec<_>>().join(" and "))
            }
            (key, v) => format!("{key} {}", word(v)),
        })
    };
    kept.iter().filter_map(of).collect::<Vec<_>>().join(", ")
}

pub(super) fn asked(cmd: &str, s: &Session, p: &Value, rooms: &[Room]) -> Result<Flight> {
    let per = per_metre(s);
    let style = match str_param(p, "style").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "drone") => FlightStyle::Drone,
        Some("walk") => FlightStyle::Walk,
        Some(_) => return Err(bad(cmd, "`style` must be drone or walk")),
    };
    let one = |key: &str| p.get(key).filter(|v| !v.is_null()).map(|v| place(cmd, key, v, rooms, per, 1.5)).transpose();
    let through = match p.get("through").filter(|v| !v.is_null()) {
        None => Vec::new(),
        // One point, or a list of places.
        Some(Value::Array(a)) if !a.first().is_some_and(Value::is_number) => {
            if a.len() > 50 {
                return Err(bad(cmd, "`through` can name at most 50 places"));
            }
            a.iter().map(|v| place(cmd, "through", v, rooms, per, 1.5)).collect::<Result<Vec<_>>>()?
        }
        Some(v) => vec![place(cmd, "through", v, rooms, per, 1.5)?],
    };
    Ok(Flight {
        from: one("from")?,
        through,
        to: one("to")?,
        seconds: range(cmd, p, "seconds", 2.0, 600.0)?.unwrap_or(15.0),
        height: size_opt(cmd, p, "height")?.map(|v| v / per),
        lens: lens(cmd, p)?,
        lean: range(cmd, p, "lean", 0.0, 20.0)?.unwrap_or(0.0),
        style,
    })
}

/// Plans a flight and opens the doors on its way; how many they were. `takes`: it may be cut where that shows more.
pub(super) fn fly(cmd: &str, s: &mut Session, model: &mut Model, rooms: &[Room], o: &Flight, (open, takes): (bool, bool)) -> Result<(Flown, usize)> {
    let plan = if takes { motion::flight_in_takes } else { motion::flight };
    let mut made = Flown::default();
    let mut opened = 0;
    // Once more when doors were opened: their leaves stand in the rooms now.
    for part in [(0.0, 0.6), (0.6, 0.9), (0.9, 1.0)] {
        let found = work::part(part.0, part.1, || plan(&model.scene, &model.solids, rooms, o));
        go_on(cmd)?;
        made = found.map_err(|e| refused(cmd, e))?;
        let Some(m) = Motion::new(&made.stops, false).filter(|_| open) else { break };
        let n = model.open_doors(cmd, s, &m, &[])?;
        opened += n;
        if n == 0 {
            break;
        }
    }
    Ok((made, opened))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    in_model_space(CMD, s)?;
    let per = per_metre(s);
    let rooms = motion::rooms(s.doc()?);
    let (p, kept) = match given(p, "tour") {
        Some(_) => again(s, &which(CMD, s, p)?, p, &rooms)?,
        None => (p.clone(), Vec::new()),
    };
    let p = &p;
    let o = asked(CMD, s, p, &rooms)?;
    let open = opens(CMD, p)?;
    let mut model = work::part(0.0, 0.4, || Model::new(CMD, s, None))?;
    let (made, opened) = work::part(0.4, 1.0, || fly(CMD, s, &mut model, &rooms, &o, (open, false)))?;
    let t = keep_planned(CMD, s, p, "Flight", in_units(made.stops, per), false, plan_of(p))?;
    let names: Vec<&str> = made.rooms.iter().take(8).map(|r| r.0.as_str()).filter(|n| !n.is_empty()).collect();
    let mut text = format!("Flight \"{}\": one take of {} s", t.model.name, guide::number_text(round(o.seconds)));
    if !names.is_empty() {
        text += &format!(" through {}", names.join(", "));
    }
    text += if made.out { " and out again." } else { "." };
    if !kept.is_empty() {
        text += &format!(" As before: {}.", told(p, &kept));
    }
    if opened > 0 {
        text += &format!(" {opened} doors on the way were opened.");
    }
    let calm = made.calm.ceil();
    let hurried = o.seconds < made.calm * 0.75;
    if hurried {
        text += &format!(" It is fast for this way: {calm} s are calm.");
    }
    let empty = made.bare.iter().filter(|b| b.1 - b.0 > 1.2).max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
    if let Some((a, b)) = empty {
        text += &format!(" There is little to see from {} s to {} s.", guide::number_text(round(*a)), guide::number_text(round(*b)));
    }
    let mut r = report_on(CMD, s, p, &t, text, Some(&model))?;
    r.insert("kept".into(), json!(kept));
    r.insert("rooms".into(), json!(made.rooms.iter().map(|(n, h)| json!({ "room": n, "handle": h.hex() })).collect::<Vec<_>>()));
    r.insert("indoors".into(), json!(made.indoors.map(|(a, b)| [round(a), round(b)])));
    r.insert("calm".into(), json!(calm));
    r.insert("fast".into(), json!(hurried));
    r.insert("bare".into(), json!(made.bare.iter().map(|(a, b)| [round(*a), round(*b)]).collect::<Vec<_>>()));
    r.insert("doorsOpened".into(), json!(opened));
    Ok(Value::Object(r))
}

const FLIGHT: Guide = guide(CMD, &[num("seconds", "Specify how long it takes in seconds", 15.0), NAME]).options(&[
    ("Style", guide::Q::Choice { key: "style", msg: "How does the camera move?", options: &[("Drone", "drone"), ("Walk", "walk")] }),
    ("Lens", num("lens", "Specify lens in millimetres", 22.0)),
]);

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Flight Through the Model", run)
            .menu(&["3D", "Camera Tours", "Flight Through the Model"])
            .params("{seconds? (15), style?: drone (from above, down to the way in, through the house, out and up again with a look back) | walk (at the height of the eyes), from?, through?: [places], to?: a place is outside | name or handle of a room | [x, y, z] (left out: in by the main door from outside, through the largest rooms and out by the large glass door), height? (outside for drone, 4.6 m; of the eyes for walk), lens? (mm, 22), lean? (how far it may lean into its turns, degrees; 0: the horizon stays level), name?, tour? (plan this one again: what is not given stays as it was asked for before, so `seconds` alone makes it slower; `through`: [] forgets its places), tracks? (as model3d.tour.new: let the sun move while the camera is indoors), doors?: open|keep (doors on the way are opened)}. One take without cuts at an even speed, for a film that flows \u{2192} the answer of model3d.tour.new and rooms: [{room, handle}], indoors: [from, to] (seconds), calm (seconds that do not hurry), fast, bare: [[from, to]] (seconds outside with little to see), kept: [names of the parameters that stayed as before], doorsOpened")
            .interactive(|_| guide::run(&FLIGHT))
            .long(),
    ]
}
