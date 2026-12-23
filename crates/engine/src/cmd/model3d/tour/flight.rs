//! `model3d.tour.flight`: one flight in one take, from outside through the house and out again.

use bidcad_scene::tour::{self as motion, Flight, FlightStyle, Flown, Motion, Place, Room};
use serde_json::{Value, json};

use super::super::guide::{self, Guide, guide};
use super::super::{in_model_space, per_metre, size_opt};
use super::{Model, NAME, in_units, keep, lens, num, open_doors, opens, range, report, round};
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::{Result, Session};

const CMD: &str = "model3d.tour.flight";

/// `outside`, a room by its name or handle, or a point `[x, y]` or `[x, y, z]`.
fn place(key: &str, v: &Value, rooms: &[Room], per: f64, eye: f64) -> Result<Place> {
    let wrong = || bad(CMD, format!("`{key}` must be outside, the name or handle of a room, or a point [x, y, z]"));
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
    // The whole name first, then a part of it: "living" is the living room.
    let low = t.to_lowercase();
    let found = rooms
        .iter()
        .find(|r| r.name.to_lowercase() == low)
        .or_else(|| rooms.iter().find(|r| r.handle.hex().eq_ignore_ascii_case(t.trim_start_matches('#'))))
        .or_else(|| rooms.iter().find(|r| low.chars().count() > 2 && r.name.to_lowercase().contains(&low)));
    found.map(|r| Place::Room(r.handle)).ok_or_else(|| {
        let names: Vec<&str> = rooms.iter().take(30).map(|r| r.name.as_str()).collect();
        refused(CMD, format!("There is no room \"{t}\". Rooms: {}. Or say `outside`, or a point [x, y, z].", names.join(", ")))
    })
}

fn asked(s: &Session, p: &Value, rooms: &[Room]) -> Result<Flight> {
    let per = per_metre(s);
    let style = match str_param(p, "style").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "drone") => FlightStyle::Drone,
        Some("walk") => FlightStyle::Walk,
        Some(_) => return Err(bad(CMD, "`style` must be drone or walk")),
    };
    let one = |key: &str| p.get(key).filter(|v| !v.is_null()).map(|v| place(key, v, rooms, per, 1.5)).transpose();
    let through = match p.get("through").filter(|v| !v.is_null()) {
        None => Vec::new(),
        // One point, or a list of places.
        Some(Value::Array(a)) if !a.first().is_some_and(Value::is_number) => {
            if a.len() > 50 {
                return Err(bad(CMD, "`through` can name at most 50 places"));
            }
            a.iter().map(|v| place("through", v, rooms, per, 1.5)).collect::<Result<Vec<_>>>()?
        }
        Some(v) => vec![place("through", v, rooms, per, 1.5)?],
    };
    Ok(Flight {
        from: one("from")?,
        through,
        to: one("to")?,
        seconds: range(CMD, p, "seconds", 2.0, 600.0)?.unwrap_or(15.0),
        height: size_opt(CMD, p, "height")?.map(|v| v / per),
        lens: lens(CMD, p)?,
        lean: range(CMD, p, "lean", 0.0, 20.0)?.unwrap_or(0.0),
        style,
    })
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    in_model_space(CMD, s)?;
    let per = per_metre(s);
    let rooms = motion::rooms(s.doc()?);
    let o = asked(s, p, &rooms)?;
    let open = opens(CMD, p)?;
    let mut made = Flown::default();
    let mut opened = 0;
    // Once more when doors were opened: their leaves stand in the rooms now.
    for _ in 0..3 {
        let model = Model::new(s, None)?;
        made = motion::flight(&model.scene, &model.solids, &rooms, &o).map_err(|e| refused(CMD, e))?;
        let Some(m) = Motion::new(&made.stops, false).filter(|_| open) else { break };
        let n = open_doors(CMD, s, &m, &model.solids, &[])?;
        opened += n;
        if n == 0 {
            break;
        }
    }
    let t = keep(CMD, s, p, "Flight", in_units(made.stops, per), false)?;
    let names: Vec<&str> = made.rooms.iter().take(8).map(|r| r.0.as_str()).filter(|n| !n.is_empty()).collect();
    let mut text = format!("Flight \"{}\": one take of {} s", t.model.name, guide::number_text(round(o.seconds)));
    if !names.is_empty() {
        text += &format!(" through {}", names.join(", "));
    }
    text += if made.out { " and out again." } else { "." };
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
    let mut r = report(CMD, s, p, &t, text)?;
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
        CommandSpec::new(CMD, "Flight Through the Building", run)
            .menu(&["3D", "Camera Tours", "Flight Through the Building"])
            .params("{seconds? (15), style?: drone (from above, down to the way in, through the house, out and up again with a look back) | walk (at the height of the eyes), from?, through?: [places], to?: a place is outside | name or handle of a room | [x, y, z] (left out: in by the main door from outside, through the largest rooms and out by the large glass door), height? (outside for drone, 4.6 m; of the eyes for walk), lens? (mm, 22), lean? (how far it may lean into its turns, degrees; 0: the horizon stays level), name?, tour? (change this one), tracks? (as model3d.tour.new: let the sun move while the camera is indoors), doors?: open|keep (doors on the way are opened)}. One take without cuts at an even speed, for a film that flows \u{2192} the answer of model3d.tour.new and rooms: [{room, handle}], indoors: [from, to] (seconds), calm (seconds that do not hurry), fast, bare: [[from, to]] (seconds outside with little to see), doorsOpened")
            .interactive(|_| guide::run(&FLIGHT)),
    ]
}
