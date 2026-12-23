//! Using things: doors, windows, drawers and lamps open, close and are switched
//! ([`bidcad_scene::moving`]). How open each part is belongs to the drawing, so undo, files and
//! pictures know it.

use bidcad_doc::{Handle, Model3d, Shape3d};
use bidcad_geom::Vec3;
use bidcad_scene::moving::{self, Mover, MoverKind, SAME, Tie, allowed, ask};
use bidcad_scene::tour::{Room, rooms};
use serde_json::{Map, Value, json};

use super::guide::{self, Guide, Q, guide, point};
use super::wallpath::WallPath;
use super::{count_opt, flag, model_param, num_opt, openings, per_metre, replace};
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::{Result, Session};

const OPEN: &str = "model3d.open";
const PARTS: &str = "model3d.parts";

/// Closed, for people: less than this shows no gap.
const SHUT: f64 = 0.02;

/// An object with what opens in it.
struct Thing {
    handle: Handle,
    model: Model3d,
    movers: Vec<Mover>,
}

impl Thing {
    fn new(s: &Session, handle: Handle, model: Model3d) -> Thing {
        let movers = moving::movers(&model, 1.0 / per_metre(s));
        Thing { handle, model, movers }
    }

    fn opening(&self, of: u32) -> Option<&bidcad_doc::Opening3d> {
        let Shape3d::Wall { openings, .. } = &self.model.shape else { return None };
        openings.get(of as usize)
    }

    /// Where the thing a mover belongs to is: the middle of a door, or the object.
    fn place(&self, m: &Mover) -> Vec3 {
        let Shape3d::Wall { path, closed, .. } = &self.model.shape else { return self.model.origin() };
        self.opening(m.of)
            .and_then(|o| Some(WallPath::new(path, *closed).at(o.offset + o.width / 2.0)?.0.to3(o.sill)))
            .map_or(self.model.origin(), |q| self.model.placement.apply(q))
    }

    /// What people call the thing of a mover.
    fn called(&self, m: &Mover) -> String {
        match self.opening(m.of) {
            Some(o) if o.mark.is_empty() => super::check::opening_name(o).to_string(),
            Some(o) => format!("{} {}", super::check::opening_name(o), o.mark),
            None if self.model.name.is_empty() => "object".into(),
            None => format!("\"{}\"", self.model.name),
        }
    }

    fn windows(&self, m: &Mover) -> bool {
        self.opening(m.of).is_some_and(|o| o.kind.is_window())
    }
}

/// Which things of a room or a storey: `what`.
#[derive(Clone, Copy, PartialEq)]
enum What {
    /// All that opens; lamps stay as they are.
    Opens,
    Doors,
    Windows,
    Furniture,
    Lamps,
}

impl What {
    const NAMES: [(&'static str, What); 5] =
        [("opens", What::Opens), ("doors", What::Doors), ("windows", What::Windows), ("furniture", What::Furniture), ("lamps", What::Lamps)];

    fn read(cmd: &str, p: &Value) -> Result<What> {
        let Some(t) = str_param(p, "what").map(str::trim).filter(|t| !t.is_empty()) else { return Ok(What::Opens) };
        let found = What::NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(t)).map(|n| n.1);
        found.ok_or_else(|| bad(cmd, "`what` must be one of: opens, doors, windows, furniture, lamps"))
    }

    fn takes(self, t: &Thing, m: &Mover) -> bool {
        let switched = m.kind.is_switch();
        let wall = matches!(t.model.shape, Shape3d::Wall { .. });
        match self {
            What::Opens => !switched,
            What::Doors => wall && !t.windows(m),
            What::Windows => wall && t.windows(m),
            What::Furniture => !wall && !switched,
            What::Lamps => m.kind == MoverKind::Lamp,
        }
    }
}

/// Where the things to open are looked for, when no object is named.
enum Area {
    Room(Room),
    /// Between these heights.
    Storey(f64, f64),
    Everywhere,
}

impl Area {
    fn read(cmd: &str, s: &Session, p: &Value) -> Result<Option<Area>> {
        let text = |key: &str| str_param(p, key).map(str::trim).filter(|t| !t.is_empty());
        let d = s.doc()?;
        if let Some(name) = text("room") {
            let all = rooms(d);
            let found =
                all.iter().find(|r| r.handle.hex().eq_ignore_ascii_case(name)).or_else(|| all.iter().find(|r| r.name.eq_ignore_ascii_case(name)));
            let names = || all.iter().take(12).map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ");
            let r = found.ok_or_else(|| refused(cmd, format!("There is no room called \"{name}\". Rooms are: {}.", names())))?;
            return Ok(Some(Area::Room(r.clone())));
        }
        if let Some(name) = text("level") {
            let mut levels = d.scene3d.levels.clone();
            levels.sort_by(|a, b| a.elevation.total_cmp(&b.elevation));
            let i = levels.iter().position(|l| l.name.eq_ignore_ascii_case(name));
            let names = || levels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", ");
            let i = i.ok_or_else(|| refused(cmd, format!("There is no level called \"{name}\". Levels are: {}.", names())))?;
            // Things stand on the floor or a step below it.
            let floor = |i: usize| levels.get(i).map(|l| l.elevation - 0.3 * per_metre(s));
            return Ok(Some(Area::Storey(floor(i).unwrap_or(f64::NEG_INFINITY), floor(i + 1).unwrap_or(f64::INFINITY))));
        }
        Ok(flag(cmd, p, "everywhere", false)?.then_some(Area::Everywhere))
    }

    fn holds(&self, s: &Session, t: &Thing, m: &Mover) -> bool {
        let k = 1.0 / per_metre(s);
        let at = t.place(m) * k;
        match self {
            Area::Everywhere => true,
            Area::Storey(a, b) => (*a * k..*b * k).contains(&at.z),
            Area::Room(r) => {
                if !(-0.3..2.6).contains(&(at.z - r.z)) {
                    return false;
                }
                let Shape3d::Wall { path, closed, thickness, .. } = &t.model.shape else { return r.holds(at.xy()) };
                // A door of the room is in a wall around it.
                let across = t
                    .opening(m.of)
                    .and_then(|o| WallPath::new(path, *closed).at(o.offset + o.width / 2.0))
                    .map(|(_, dir)| t.model.placement.apply(dir.perp().to3(0.0)) - t.model.origin());
                let step = across.map_or(Vec3::ZERO, |a| a.normalized() * (thickness * k + 0.25));
                [1.0, -1.0].iter().any(|s| r.holds((at + step * *s).xy()))
            }
        }
    }
}

/// The objects named in the parameters, or those of the area, with the parts meant.
fn chosen(cmd: &str, s: &Session, p: &Value) -> Result<Vec<(Thing, Vec<usize>)>> {
    let what = What::read(cmd, p)?;
    if let Some(area) = Area::read(cmd, s, p)? {
        let all = super::visible(s).into_iter().map(|(h, m)| Thing::new(s, h, m));
        let own = |t: &Thing| (0..t.movers.len()).filter(|i| t.movers.get(*i).is_some_and(|m| what.takes(t, m) && area.holds(s, t, m))).collect();
        return Ok(all.map(|t| (own(&t), t)).filter(|(l, _): &(Vec<usize>, _)| !l.is_empty()).map(|(l, t)| (t, l)).collect());
    }
    let named = match p.get("object") {
        Some(Value::String(t)) if bidcad_doc::Handle::parse_hex(t.trim()).is_none_or(|h| s.doc().is_ok_and(|d| d.entity(h).is_none())) => {
            Some(by_name(cmd, s, t.trim())?)
        }
        _ => match (model_param(cmd, s, p, "object")?, super::pick(cmd, p, "at")?) {
            (Some((h, m)), _) => Some((Thing::new(s, h, m), None)),
            (None, Some(_)) => {
                let (h, m, index) = openings::at(cmd, s, p)?;
                Some((Thing::new(s, h, m), Some(index)))
            }
            (None, None) => None,
        },
    };
    let Some((t, of)) = named else {
        let one = |(h, m): (Handle, Model3d)| {
            let t = Thing::new(s, h, m);
            let l = opened(&t.movers, (0..t.movers.len()).collect());
            (t, l)
        };
        return Ok(super::models(cmd, s, p)?.into_iter().map(one).collect());
    };
    let of = match p.get("opening").filter(|v| !v.is_null()) {
        None => of,
        Some(v) => Some(opening_of(cmd, &t, v)?),
    };
    let mut list: Vec<usize> = (0..t.movers.len()).filter(|i| of.is_none_or(|of| t.movers.get(*i).is_some_and(|m| m.of == of))).collect();
    if let Some(v) = p.get("part").filter(|v| !v.is_null()) {
        let one = part_of(cmd, &t, &list, v)?;
        let of = t.movers.get(one).map(|m| m.of);
        // All of the door that leaf belongs to.
        let whole = flag(cmd, p, "all", false)?;
        list.retain(|i| *i == one || (whole && t.movers.get(*i).map(|m| m.of) == of));
    } else {
        list = opened(&t.movers, list);
    }
    Ok(vec![(t, list)])
}

/// Opening a nightstand is about its drawers and not about the lamp on it, unless a lamp is all
/// there is.
fn opened(movers: &[Mover], list: Vec<usize>) -> Vec<usize> {
    let opens: Vec<usize> = list.iter().copied().filter(|i| movers.get(*i).is_some_and(|m| !m.kind.is_switch())).collect();
    if opens.is_empty() { list } else { opens }
}

/// A door by its mark, or an object by its name.
fn by_name(cmd: &str, s: &Session, name: &str) -> Result<(Thing, Option<u32>)> {
    let all = super::visible(s);
    for (h, m) in &all {
        let Shape3d::Wall { openings, .. } = &m.shape else { continue };
        if let Some(i) = openings.iter().position(|o| !o.mark.is_empty() && o.mark.eq_ignore_ascii_case(name)) {
            return Ok((Thing::new(s, *h, m.clone()), Some(i as u32)));
        }
    }
    let id = |m: &Model3d| m.info.get("id").is_some_and(|v| v.eq_ignore_ascii_case(name));
    let found = all.iter().find(|(_, m)| id(m)).or_else(|| all.iter().find(|(_, m)| m.name.eq_ignore_ascii_case(name)));
    let (h, m) =
        found.ok_or_else(|| refused(cmd, format!("There is no object, door or window called \"{name}\": give its handle, its mark or its name.")))?;
    Ok((Thing::new(s, *h, m.clone()), None))
}

fn opening_of(cmd: &str, t: &Thing, v: &Value) -> Result<u32> {
    let Shape3d::Wall { openings, .. } = &t.model.shape else { return Err(refused(cmd, "That object is not a wall: it has no `opening`.")) };
    let i = match v {
        Value::String(mark) => openings.iter().position(|o| o.mark.eq_ignore_ascii_case(mark.trim())),
        v => v.as_u64().and_then(|i| usize::try_from(i).ok()).filter(|i| *i < openings.len()),
    };
    i.map(|i| i as u32)
        .ok_or_else(|| bad(cmd, format!("`opening` must be the mark of a door or window of that wall, or a number below {}", openings.len())))
}

/// A part by its number, or by its name among `list`.
fn part_of(cmd: &str, t: &Thing, list: &[usize], v: &Value) -> Result<usize> {
    let found = match v {
        Value::String(name) => list.iter().copied().find(|i| label(&t.movers, *i).eq_ignore_ascii_case(name.trim())),
        v => v.as_u64().and_then(|i| usize::try_from(i).ok()).filter(|i| list.contains(i)),
    };
    found.ok_or_else(|| {
        let names: Vec<String> = list.iter().take(20).map(|i| format!("{i} ({})", label(&t.movers, *i))).collect();
        let why = if names.is_empty() { "nothing in it opens".to_string() } else { format!("its parts are {}", names.join(", ")) };
        bad(cmd, format!("`part` must be the number or the name of a part: {why}"))
    })
}

/// The name of a part; those of the same thing with the same name are counted.
fn label(all: &[Mover], i: usize) -> String {
    let Some(m) = all.get(i) else { return String::new() };
    let same = |o: &&Mover| o.of == m.of && o.name == m.name;
    if all.iter().filter(same).count() < 2 {
        return m.name.into();
    }
    format!("{} {}", m.name, all.iter().take(i).filter(same).count() + 1)
}

/// What a click on it does next.
fn act(m: &Mover) -> &'static str {
    match (m.kind.is_switch(), m.share.abs() < SHUT) {
        (true, true) => "switchOn",
        (true, false) => "switchOff",
        (false, true) => "open",
        (false, false) => "close",
    }
}

/// Why nothing in the objects opens.
fn nothing(list: &[(Thing, Vec<usize>)]) -> String {
    let fixed = |t: &Thing| matches!(&t.model.shape, Shape3d::Wall { openings, .. } if !openings.is_empty());
    match list {
        [(t, _)] if fixed(t) => "The windows of that wall are fixed: they do not open.".into(),
        [(t, _)] if matches!(t.model.shape, Shape3d::Wall { .. }) => "That wall has no doors or windows.".into(),
        [(t, _)] => format!("Nothing in \"{}\" opens.", t.model.name),
        _ => "There is nothing that opens.".into(),
    }
}

/// What a track of a tour opens: an object and one of its parts, or all of it. A door is always
/// given by its leaves: its wall may have another door tomorrow.
pub(super) fn for_track(cmd: &str, s: &Session, p: &Value) -> Result<Vec<(Handle, Option<u32>)>> {
    let only: Map<String, Value> =
        ["object", "at", "opening", "part", "all"].iter().filter_map(|k| Some((k.to_string(), p.get(*k)?.clone()))).collect();
    if !["object", "at"].iter().any(|k| only.get(*k).is_some_and(|v| !v.is_null())) {
        return Err(bad(cmd, "The channel `open` needs an `object`: what opens (its handle, its name or the mark of a door)"));
    }
    let single = only.get("part").is_some_and(|v| !v.is_null());
    let mut out = Vec::new();
    for (t, list) in chosen(cmd, s, &Value::Object(only))? {
        let moves: Vec<usize> = list.into_iter().filter(|i| t.movers.get(*i).is_some_and(|m| !m.kind.is_switch())).collect();
        if moves.is_empty() {
            let why = if t.movers.is_empty() { nothing(&[(t, Vec::new())]) } else { "Lamps and screens have no keys: only what opens has.".into() };
            return Err(refused(cmd, why));
        }
        if single || matches!(t.model.shape, Shape3d::Wall { .. }) {
            out.extend(moves.into_iter().map(|i| (t.handle, Some(i as u32))));
        } else {
            out.push((t.handle, None));
        }
    }
    Ok(out)
}

/// What people call an object that opens, or a part of it.
pub(super) fn name_of(s: &Session, h: Handle, part: Option<u32>) -> Option<String> {
    let bidcad_doc::EntityKind::Model3d(m) = &s.doc().ok()?.entity(h)?.kind else { return None };
    let t = Thing::new(s, h, Model3d::clone(m));
    let Some(i) = part.map(|p| p as usize) else {
        return Some(if t.model.name.is_empty() { t.model.shape.type_name().to_string() } else { t.model.name.clone() });
    };
    let v = t.movers.get(i)?;
    let whole = t.called(v);
    let alone = t.movers.iter().filter(|m| m.of == v.of).count() < 2;
    let text = if alone { whole } else { format!("{whole}, {}", label(&t.movers, i)) };
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str())
}

fn run_open(s: &mut Session, p: &Value) -> Result<Value> {
    let share = num_opt(OPEN, p, "share")?;
    if share.is_some_and(|v| !(-1.0..=1.0).contains(&v)) {
        return Err(bad(OPEN, "`share` goes from 0 (closed) to 1 (all open); below 0 for what also opens the other way"));
    }
    let area = ["room", "level"].iter().any(|k| str_param(p, k).is_some()) || flag(OPEN, p, "everywhere", false)?;
    let list = chosen(OPEN, s, p)?;
    if list.iter().all(|(_, l)| l.is_empty()) {
        return Err(refused(OPEN, nothing(&list)));
    }
    // Without a share all of it closes when some of it is open, and opens when nothing is.
    let any = list.iter().any(|(t, l)| l.iter().any(|i| t.movers.get(*i).is_some_and(|m| m.share.abs() >= SHUT)));
    let share = share.unwrap_or(if any { 0.0 } else { 1.0 });
    let (mut changed, mut parts, mut names, mut locked) = (Vec::new(), Vec::new(), Vec::new(), 0);
    let switched = list.iter().all(|(t, l)| l.iter().all(|i| t.movers.get(*i).is_some_and(|m| m.kind.is_switch())));
    for (t, own) in list {
        let now: Vec<f64> = t.movers.iter().map(|m| m.share).collect();
        let to = match own.as_slice() {
            [one] => ask(&t.movers, &now, *one, share),
            // A door with all behind it: racks come in before it shuts.
            _ => {
                let set = |(i, v): (usize, &f64)| if own.contains(&i) { share } else { *v };
                allowed(&t.movers, &now.iter().enumerate().map(set).collect::<Vec<_>>())
            }
        };
        if to.iter().zip(&now).all(|(a, b)| (a - b).abs() < SAME) {
            continue;
        }
        if area && crate::cmd::curves::is_locked(s, t.handle) {
            locked += 1;
            continue;
        }
        let mut m = t.model.clone();
        moving::keep(&mut m, &t.movers, &to);
        replace(s, OPEN, t.handle, m)?;
        changed.push(t.handle.hex());
        for (i, (a, b)) in to.iter().zip(&now).enumerate().filter(|(_, (a, b))| (*a - *b).abs() >= SAME) {
            let Some(v) = t.movers.get(i) else { continue };
            let name = t.called(v);
            if !names.contains(&name) || names.len() > 3 {
                names.push(name);
            }
            parts.push(json!({ "object": t.handle.hex(), "part": i, "name": label(&t.movers, i), "share": a, "before": b }));
        }
    }
    let verb = match (switched, share == 0.0) {
        (false, true) => "Closed",
        (false, false) => "Opened",
        (true, true) => "Switched off",
        (true, false) => "Switched on",
    };
    let mut message = match names.as_slice() {
        [] if switched => format!("It is {} already.", if share == 0.0 { "off" } else { "on" }),
        [] if share == 0.0 => "It is closed already.".to_string(),
        [] => "It is that far open already.".to_string(),
        [one] => format!("{verb}: {one}."),
        l if l.len() <= 3 => format!("{verb}: {}.", l.join(", ")),
        l => format!("{verb} {} things.", l.len()),
    };
    if locked > 0 {
        message += &format!(" {locked} on locked layers stayed as they were.");
    }
    parts.truncate(200);
    Ok(json!({ "handles": changed, "parts": parts, "share": share, "message": message }))
}

fn run_parts(s: &mut Session, p: &Value) -> Result<Value> {
    let named = ["object", "handles", "handle", "at", "room", "level", "everywhere"].iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null()));
    let all = json!({ "everywhere": true, "what": p.get("what") });
    let list = chosen(PARTS, s, if named || !s.selection().is_empty() { p } else { &all })?;
    let limit = count_opt(PARTS, p, "limit", 100_000)?.unwrap_or(500) as usize;
    let k = 1.0 / per_metre(s);
    let mut out = Vec::new();
    let count = list.len();
    for (t, own) in list.into_iter().take(limit) {
        let how = moving::how(&t.model, k);
        let mut parts = Vec::new();
        for i in own {
            let Some(m) = t.movers.get(i) else { continue };
            let mut v = Map::new();
            v.insert("part".into(), json!(i));
            v.insert("name".into(), json!(label(&t.movers, i)));
            v.insert("kind".into(), json!(kind(m.kind)));
            if let Some(o) = t.opening(m.of) {
                v.insert("opening".into(), json!(m.of));
                v.insert("of".into(), serde_json::to_value(o.kind).unwrap_or_default());
                if !o.mark.is_empty() {
                    v.insert("mark".into(), json!(o.mark));
                }
            }
            v.insert("share".into(), json!(m.share));
            v.insert("least".into(), json!(m.low));
            v.insert("next".into(), json!(act(m)));
            let ways: Vec<Value> = how
                .iter()
                .filter(|h| h.mover == i)
                .map(|h| match (h.degrees, h.metres) {
                    (Some(a), _) => json!({ "way": h.way, "degrees": super::measure::round(a, 1) }),
                    (_, Some(l)) => json!({ "way": h.way, "distance": super::measure::round(l / k, 4) }),
                    _ => json!({ "way": h.way }),
                })
                .collect();
            v.insert("moves".into(), Value::Array(ways));
            match m.tie {
                Tie::After(n) => drop(v.insert("after".into(), json!(n))),
                Tie::Inside(n) => drop(v.insert("inside".into(), json!(n))),
                Tie::Turns => drop(v.insert("oneAtATime".into(), json!(true))),
                Tie::Free => {}
            }
            parts.push(Value::Object(v));
        }
        let fixed: Vec<Value> = match &t.model.shape {
            Shape3d::Wall { openings, .. } => {
                let still = |i: &usize| !t.movers.iter().any(|m| m.of as usize == *i);
                (0..openings.len()).filter(still).map(|i| json!(i)).collect()
            }
            _ => Vec::new(),
        };
        let mut v = json!({ "object": t.handle.hex(), "name": t.model.name, "parts": parts });
        if let Some(o) = v.as_object_mut().filter(|_| !fixed.is_empty()) {
            o.insert("fixed".into(), Value::Array(fixed));
        }
        out.push(v);
    }
    Ok(json!({ "objects": out, "count": count }))
}

fn kind(k: MoverKind) -> &'static str {
    match k {
        MoverKind::Leaf => "leaf",
        MoverKind::Sash => "sash",
        MoverKind::Drawer => "drawer",
        MoverKind::Lid => "lid",
        MoverKind::Curtain => "curtain",
        MoverKind::Lamp => "lamp",
        MoverKind::Screen => "screen",
    }
}

const GUIDE: Guide = guide(OPEN, &[point("at", "Pick the door or window to open or close")])
    .options(&[("Share", Q::Num { key: "share", msg: "How far open, from 0 (closed) to 1?", def: guide::Def::Num(1.0) })])
    .repeat();

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(OPEN, "Open or Close", run_open)
            .menu(&["3D", "Building", "Open or Close"])
            .params(
                "{object (handle, mark of a door or window, or name) | at: [x, y] (a door or window) | handles? | room: name | level: name | everywhere: true; opening? (index or mark, in a wall), part? (number or name from model3d.parts), all? (with part: the whole door or group), what?: opens|doors|windows|furniture|lamps (in a room or level), share? (0 closed to 1 open, -1 the other way where it can; left out: the opposite of now)} → {handles, parts: [{object, part, name, share, before}], share, message}",
            )
            .interactive(|_| guide::run(&GUIDE)),
        CommandSpec::new(PARTS, "What Opens", run_parts)
            .params(
                "{object? | at? | handles? | room? | level? (else the selection, else everything), what?, limit?} → {objects: [{object, name, parts: [{part, name, kind: leaf|sash|drawer|lid|curtain|lamp|screen, opening?, of?, mark?, share, least, next: open|close|switchOn|switchOff, moves: [{way: turns|tilts|slides|folds|rolls|gathers|switches, degrees?, distance?}], after? (that part opens first), inside? (it comes out when that part is all open), oneAtATime?}], fixed?: [openings that do not open]}], count}",
            )
            .noundo(),
    ]
}
