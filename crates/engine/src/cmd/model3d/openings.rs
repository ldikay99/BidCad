//! Doors, windows and plain openings: they live inside a wall, are placed by picking near it, and
//! can be moved, changed and removed at any time; the wall closes again behind them.

use bidcad_doc::{Handle, Model3d, Opening3d, OpeningKind, Shape3d};
use bidcad_geom::Vec2;
use serde_json::{Map, Value, json};

use super::guide::{self, Guide, Q, dist, guide, point};
use super::wallpath::{WallPath, faces};
use super::{check, count_opt, flag, length, model_param, num_opt, one_of, pick, plan, replace, size_opt, xf};
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::{Result, Session};

const KINDS: &[&str] = &[
    "hole",
    "door",
    "doubleDoor",
    "slidingDoor",
    "glassSlider",
    "garageDoor",
    "swingDoor",
    "wallSlidingDoor",
    "bypassDoor",
    "foldingDoor",
    "accordionDoor",
    "pivotDoor",
    "rollerDoor",
    "gate",
    "window",
    "slidingWindow",
    "awningWindow",
    "fixedWindow",
    "tiltTurnWindow",
    "hopperWindow",
    "hungWindow",
    "louvreWindow",
];

/// Width, height and sill of a new opening in millimetres and in inches.
fn usual(kind: OpeningKind) -> [(f64, f64); 3] {
    use OpeningKind as K;
    match kind {
        K::Hole => [(1000.0, 40.0), (2100.0, 84.0), (0.0, 0.0)],
        K::Door | K::SlidingDoor | K::SwingDoor | K::WallSlidingDoor | K::AccordionDoor => [(900.0, 36.0), (2100.0, 80.0), (0.0, 0.0)],
        K::DoubleDoor => [(1600.0, 60.0), (2100.0, 80.0), (0.0, 0.0)],
        K::BypassDoor | K::FoldingDoor => [(1800.0, 72.0), (2100.0, 80.0), (0.0, 0.0)],
        K::PivotDoor => [(1200.0, 48.0), (2300.0, 90.0), (0.0, 0.0)],
        K::Gate => [(1000.0, 40.0), (1200.0, 48.0), (0.0, 0.0)],
        K::GlassSlider => [(2400.0, 96.0), (2100.0, 80.0), (0.0, 0.0)],
        K::GarageDoor | K::RollerDoor => [(2700.0, 108.0), (2200.0, 84.0), (0.0, 0.0)],
        K::Window | K::SlidingWindow | K::FixedWindow | K::LouvreWindow => [(1200.0, 48.0), (1200.0, 48.0), (900.0, 36.0)],
        K::TiltTurnWindow | K::HungWindow => [(900.0, 36.0), (1300.0, 54.0), (900.0, 36.0)],
        K::AwningWindow | K::HopperWindow => [(900.0, 36.0), (600.0, 24.0), (1500.0, 60.0)],
    }
}

/// A wall and what it looks like from its own coordinates.
struct Host {
    handle: Handle,
    model: Model3d,
}

impl Host {
    fn parts(&self) -> Option<(WallPath, &Vec<Opening3d>, f64, f64)> {
        let Shape3d::Wall { path, closed, thickness, side, openings, height } = &self.model.shape else { return None };
        let (l, r) = faces(*side, *thickness);
        Some((WallPath::new(path, *closed), openings, *height, (l + r) / 2.0))
    }
    fn local(&self, p: Vec2) -> Option<Vec2> {
        Some(xf::inverse(&self.model.placement)?.apply(p.to3(0.0)).xy())
    }
    fn openings(&mut self) -> Option<&mut Vec<Opening3d>> {
        match &mut self.model.shape {
            Shape3d::Wall { openings, .. } => Some(openings),
            _ => None,
        }
    }
}

/// How far a pick may be from a wall.
fn reach(s: &Session, m: &Model3d) -> f64 {
    let t = if let Shape3d::Wall { thickness, .. } = m.shape { thickness } else { 0.0 };
    t + length(s, 500.0, 20.0).max(s.pick_aperture() * 2.0)
}

/// The wall a parameter names, else the one nearest to a point.
fn host(cmd: &str, s: &Session, p: &Value, at: Option<Vec2>) -> Result<Host> {
    if let Some((handle, model)) = model_param(cmd, s, p, "wall")? {
        if !matches!(model.shape, Shape3d::Wall { .. }) {
            return Err(refused(cmd, "That object is not a wall: doors and windows go into walls."));
        }
        return Ok(Host { handle, model });
    }
    let at = at.ok_or_else(|| bad(cmd, "Give a point `at` on a wall, or `wall` and `offset`."))?;
    let near = |(handle, model): (Handle, Model3d)| {
        let h = Host { handle, model };
        if !plan::upright(&h.model.placement) || h.model.category == bidcad_doc::Category3d::Foundation {
            return None;
        }
        let (w, _, _, middle) = h.parts()?;
        let on = w.project(h.local(at)?)?;
        let (q, dir) = w.at(on.offset)?;
        let d = h.model.placement.apply((q + dir.perp() * middle).to3(0.0)).xy().dist(at);
        (d <= reach(s, &h.model)).then_some((h, d))
    };
    let best =
        super::visible(s).into_iter().filter(|(_, m)| matches!(m.shape, Shape3d::Wall { .. })).filter_map(near).min_by(|a, b| a.1.total_cmp(&b.1));
    best.map(|(h, _)| h).ok_or_else(|| refused(cmd, "There is no wall at that point: pick on a wall, or draw one first with the Wall command."))
}

/// The answers of a person or a program about one opening, over what it was.
fn read(cmd: &str, p: &Value, mut o: Opening3d) -> Result<Opening3d> {
    if let Some(v) = size_opt(cmd, p, "width")? {
        o.width = v;
    }
    if let Some(v) = size_opt(cmd, p, "height")? {
        o.height = v;
    }
    if let Some(v) = num_opt(cmd, p, "sill")? {
        o.sill = v;
    }
    match p.get("open") {
        // How open each leaf is, along the wall from its start.
        Some(Value::Array(l)) => {
            let each: Option<Vec<f64>> = l.iter().map(|v| v.as_f64().filter(|v| v.is_finite())).collect();
            o.each = each.filter(|l| l.len() <= 40).ok_or_else(|| bad(cmd, "`open` must be a number, or a list with a number for each leaf"))?;
            o.open = o.each.iter().copied().fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a });
        }
        _ => {
            if let Some(v) = num_opt(cmd, p, "open")? {
                (o.open, o.each) = (v, Vec::new());
            }
        }
    }
    if let Some(n) = p.get("panels").filter(|v| !v.is_null()) {
        let n = n.as_u64().filter(|n| *n <= 100).ok_or_else(|| bad(cmd, "`panels` must be a whole number from 0 to 100"))?;
        o.panels = u32::try_from(n).unwrap_or(0);
    }
    if let Some(m) = str_param(p, "mark") {
        o.mark = m.trim().to_string();
    }
    let word = |key: &str, yes: &str, no: &str| match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => match v.as_str().map(|t| t.trim().to_ascii_lowercase()) {
            Some(t) if t == yes => Ok(Some(true)),
            Some(t) if t == no => Ok(Some(false)),
            _ => Err(bad(cmd, format!("`{key}` must be {no} or {yes}"))),
        },
    };
    if let Some(v) = word("hinge", "end", "start")? {
        o.hinge_end = v;
    }
    if let Some(v) = word("swing", "right", "left")? {
        o.swing_right = v;
    }
    Ok(o)
}

/// Put an opening with its middle at `middle` on its stretch of the wall.
fn seat(cmd: &str, w: &WallPath, segment: usize, middle: f64, o: &mut Opening3d) -> Result<()> {
    let room = w.segments.get(segment).map_or(0.0, |s| s.len());
    let wide = || refused(cmd, format!("That stretch of wall is only {room:.4} long: make the {} narrower than that.", check::opening_name(o)));
    o.offset = w.fit(segment, middle, o.width).ok_or_else(wide)?;
    Ok(())
}

/// The side it opens to and its hinge, from a point.
fn opens_to(host: &Host, to: Vec2, o: &mut Opening3d) {
    let Some((w, _, _, middle)) = host.parts() else { return };
    let Some(on) = host.local(to).and_then(|q| w.project(q)) else { return };
    o.swing_right = on.left < middle;
    o.hinge_end = on.offset > o.offset + o.width / 2.0;
}

/// A new opening in its wall: the changed wall and the index of the opening.
fn placed(cmd: &str, s: &Session, p: &Value, kind: OpeningKind) -> Result<(Host, usize)> {
    let mut h = host(cmd, s, p, pick(cmd, p, "at")?)?;
    let index = add_to(cmd, s, &mut h, p, kind)?;
    Ok((h, index))
}

/// The opening `p` describes, at the place it says in the wall `m`; nothing is changed yet.
pub fn opening_for(cmd: &str, s: &Session, m: &Model3d, p: &Value, kind: OpeningKind) -> Result<Opening3d> {
    let mut h = Host { handle: Handle(0), model: m.clone() };
    let index = add_to(cmd, s, &mut h, p, kind)?;
    h.openings().and_then(|l| l.get(index).cloned()).ok_or_else(|| refused(cmd, "That object is not a wall."))
}

/// Put the opening `p` describes in a wall; its index.
fn add_to(cmd: &str, s: &Session, h: &mut Host, p: &Value, kind: OpeningKind) -> Result<usize> {
    let at = pick(cmd, p, "at")?;
    let kind = one_of(cmd, p, "kind", KINDS)?.unwrap_or(kind);
    let size = usual(kind).map(|(mm, inch)| if mm > 0.0 { length(s, mm, inch) } else { 0.0 });
    let [width, height, sill] = size;
    let mut o = read(cmd, p, Opening3d { kind, width, height, sill, ..Opening3d::default() })?;
    let (w, list, tall, middle) = h.parts().ok_or_else(|| refused(cmd, "That object is not a wall."))?;
    let (height, sill) = (num_opt(cmd, p, "height")?, num_opt(cmd, p, "sill")?);
    // In a low wall a usual size is cut to what fits.
    if height.is_none() && o.sill + o.height > tall {
        if sill.is_none() && o.sill > 0.0 {
            o.sill = (tall - o.height).max(0.0).min(o.sill);
        }
        o.height = (tall - o.sill).min(o.height);
    }
    match (num_opt(cmd, p, "offset")?, num_opt(cmd, p, "middle")?, at) {
        (Some(offset), ..) => o.offset = offset,
        (None, Some(middle), _) => o.offset = middle - o.width / 2.0,
        (None, None, Some(at)) => {
            let on = h.local(at).and_then(|q| w.project(q)).ok_or_else(|| refused(cmd, "That wall has no length."))?;
            seat(cmd, &w, on.segment, on.offset, &mut o)?;
            if str_param(p, "swing").is_none() {
                o.swing_right = on.left < middle;
            }
        }
        _ => return Err(bad(cmd, "Give a point `at` on the wall, or the `offset` of the opening from its start.")),
    }
    let index = list.len();
    if let Some(to) = pick(cmd, p, "toward")? {
        opens_to(h, to, &mut o);
    }
    if let Some(l) = h.openings() {
        l.push(o);
    }
    Ok(index)
}

fn answer(h: &Host, index: usize) -> Value {
    let o = match &h.model.shape {
        Shape3d::Wall { openings, .. } => openings.get(index).map(opening_json),
        _ => None,
    };
    json!({ "wall": h.handle.hex(), "index": index, "opening": o, "handles": [h.handle.hex()] })
}

pub fn opening_json(o: &Opening3d) -> Value {
    let mut v = serde_json::to_value(o).unwrap_or_default();
    if let Some(m) = v.as_object_mut() {
        m.insert("hinge".into(), json!(if o.hinge_end { "end" } else { "start" }));
        m.insert("swing".into(), json!(if o.swing_right { "right" } else { "left" }));
        m.remove("hingeEnd");
        m.remove("swingRight");
    }
    v
}

fn put(s: &mut Session, p: &Value, cmd: &str, kind: OpeningKind) -> Result<Value> {
    let (h, index) = placed(cmd, s, p, kind)?;
    let r = answer(&h, index);
    replace(s, cmd, h.handle, h.model)?;
    Ok(r)
}

/// Which opening: by `index`, else the one nearest to `at`.
fn which(cmd: &str, s: &Session, p: &Value) -> Result<(Host, usize)> {
    let at = pick(cmd, p, "at")?;
    let h = host(cmd, s, p, at)?;
    let Some((w, list, ..)) = h.parts() else { return Err(refused(cmd, "That object is not a wall.")) };
    if list.is_empty() {
        return Err(refused(cmd, "That wall has no doors, windows or openings."));
    }
    let index = match p.get("index").filter(|v| !v.is_null()) {
        Some(v) => v
            .as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .filter(|i| *i < list.len())
            .ok_or_else(|| bad(cmd, format!("`index` must be a whole number from 0 to {}: opening.list shows them", list.len() - 1)))?,
        None if at.is_none() && list.len() == 1 => 0,
        None => {
            let at = at.ok_or_else(|| bad(cmd, "Give the `index` of the opening (opening.list shows them), or a point `at` on it."))?;
            let on = h.local(at).and_then(|q| w.project(q)).map_or(0.0, |o| o.offset);
            let away = |o: &Opening3d| (o.offset - on).max(on - o.offset - o.width).max(0.0);
            let best = list.iter().enumerate().min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
            best.filter(|(_, o)| away(o) <= o.width.max(length(s, 300.0, 12.0)))
                .map(|(i, _)| i)
                .ok_or_else(|| refused(cmd, "There is no door, window or opening at that point."))?
        }
    };
    Ok((h, index))
}

/// The door or window at a point: its wall and its number there.
pub fn at(cmd: &str, s: &Session, p: &Value) -> Result<(Handle, Model3d, u32)> {
    let (h, index) = which(cmd, s, p)?;
    Ok((h.handle, h.model, index as u32))
}

fn edited(cmd: &str, s: &Session, p: &Value) -> Result<(Host, usize)> {
    let (mut h, index) = which(cmd, s, p)?;
    let Some((w, list, ..)) = h.parts() else { return Err(refused(cmd, "That object is not a wall.")) };
    let old = list.get(index).cloned().unwrap_or_default();
    let mut o = read(cmd, p, old.clone())?;
    if let Some(k) = one_of(cmd, p, "kind", KINDS)? {
        o.kind = k;
    }
    let to = pick(cmd, p, "to")?;
    if let Some(offset) = num_opt(cmd, p, "offset")? {
        o.offset = offset;
    } else if let Some(to) = to {
        let on = h.local(to).and_then(|q| w.project(q)).ok_or_else(|| refused(cmd, "That wall has no length."))?;
        seat(cmd, &w, on.segment, on.offset, &mut o)?;
    } else if o.width != old.width {
        // It widens to both sides.
        let segment = w.segment_of(&old).or_else(|| w.segment_at(old.offset)).unwrap_or(0);
        seat(cmd, &w, segment, old.offset + old.width / 2.0, &mut o)?;
    }
    // So much farther along the wall, and higher.
    o.offset += num_opt(cmd, p, "by")?.unwrap_or(0.0);
    o.sill += num_opt(cmd, p, "up")?.unwrap_or(0.0);
    if let Some(q) = pick(cmd, p, "toward")? {
        opens_to(&h, q, &mut o);
    }
    if flag(cmd, p, "flipHinge", false)? {
        o.hinge_end = !o.hinge_end;
    }
    if flag(cmd, p, "flipSwing", false)? {
        o.swing_right = !o.swing_right;
    }
    if let Some(slot) = h.openings().and_then(|l| l.get_mut(index)) {
        *slot = o;
    }
    Ok((h, index))
}

fn run_edit(s: &mut Session, p: &Value) -> Result<Value> {
    let (h, index) = edited("opening.edit", s, p)?;
    let r = answer(&h, index);
    replace(s, "opening.edit", h.handle, h.model)?;
    Ok(r)
}

fn run_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "opening.remove";
    let (mut h, index) = which(cmd, s, p)?;
    let gone = h.openings().filter(|l| index < l.len()).map(|l| l.remove(index));
    replace(s, cmd, h.handle, h.model)?;
    let what = gone.as_ref().map_or("opening", check::opening_name);
    Ok(
        json!({ "wall": h.handle.hex(), "removed": gone.as_ref().map(opening_json), "message": format!("The {what} was removed and the wall closed.") }),
    )
}

fn run_list(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "opening.list";
    let walls: Vec<(Handle, Model3d)> = match model_param(cmd, s, p, "wall")? {
        Some(w) => vec![w],
        None if p.get("handles").is_some() || !s.selection().is_empty() => super::models(cmd, s, p)?,
        None => super::visible(s),
    };
    let limit = count_opt(cmd, p, "limit", 100_000)?.unwrap_or(1000) as usize;
    let mut out = Vec::new();
    for (h, m) in walls {
        let Shape3d::Wall { path, closed, openings, .. } = &m.shape else { continue };
        let w = WallPath::new(path, *closed);
        for (i, o) in openings.iter().enumerate() {
            let mut v = opening_json(o);
            let at = w.at(o.offset + o.width / 2.0).map(|(q, _)| m.placement.apply(q.to3(o.sill)));
            if let Some(v) = v.as_object_mut() {
                v.insert("wall".into(), json!(h.hex()));
                v.insert("index".into(), json!(i));
                v.insert("at".into(), json!(at.map(|q| [q.x, q.y, q.z])));
            }
            out.push(v);
        }
    }
    let count = out.len();
    out.truncate(limit);
    Ok(json!({ "openings": out, "count": count }))
}

/// The wall with its new door, for the preview.
fn shown(cmd: &str, s: &Session, p: &Value, kind: OpeningKind) -> Result<Vec<Model3d>> {
    let (h, index) = placed(cmd, s, p, kind)?;
    Ok(leaf(&h, index).into_iter().collect())
}

/// The outline of one opening in its wall.
fn leaf(h: &Host, index: usize) -> Option<Model3d> {
    let Shape3d::Wall { path, closed, thickness, side, openings, .. } = &h.model.shape else { return None };
    let o = openings.get(index)?;
    let w = WallPath::new(path, *closed);
    let ((a, _), (b, _)) = (w.at(o.offset)?, w.at(o.offset + o.width)?);
    let path = [a, b].map(bidcad_geom::PolyVertex::new).to_vec();
    let shape = Shape3d::Wall { path, closed: false, thickness: *thickness, height: o.height.max(1e-6), side: *side, openings: Vec::new() };
    Some(Model3d { placement: h.model.placement, ..Model3d::new("Opening", Default::default(), shape) })
}

const TOWARD: Q = Q::Point { key: "toward", msg: "Pick the side it opens to, near its hinge, or press Enter", from: Some("at"), optional: true };
const SILL: (&str, Q) = ("Sill", Q::Num { key: "sill", msg: "Specify height of the sill above the floor", def: guide::Def::Len(900.0, 36.0) });
const MARK: (&str, Q) = ("Mark", Q::Text { key: "mark", msg: "Enter mark for the schedule (D1, W2)", optional: true });
const DOOR: Guide = guide("door", &[point("at", "Pick the middle of the door on a wall"), TOWARD])
    .options(&[
        ("Width", dist("width", "Specify width of the door", 900.0, 36.0)),
        ("Height", dist("height", "Specify height of the door", 2100.0, 80.0)),
        (
            "Kind",
            Q::Choice {
                key: "kind",
                msg: "Which kind of door?",
                options: &[
                    ("Single", "door"),
                    ("Double", "doubleDoor"),
                    ("sLiding", "slidingDoor"),
                    ("Glass", "glassSlider"),
                    ("gArage", "garageDoor"),
                    ("Both ways", "swingDoor"),
                    ("On the wall", "wallSlidingDoor"),
                    ("bYpass", "bypassDoor"),
                    ("Folding", "foldingDoor"),
                    ("aCcordion", "accordionDoor"),
                    ("Pivot", "pivotDoor"),
                    ("Roller", "rollerDoor"),
                    ("gaTe", "gate"),
                ],
            },
        ),
        MARK,
    ])
    .sticky()
    .repeat()
    .preview(|s, p| shown("door", s, p, OpeningKind::Door));
const WINDOW: Guide = guide("window", &[point("at", "Pick the middle of the window on a wall")])
    .options(&[
        ("Width", dist("width", "Specify width of the window", 1200.0, 48.0)),
        ("Height", dist("height", "Specify height of the window", 1200.0, 48.0)),
        SILL,
        (
            "Kind",
            Q::Choice {
                key: "kind",
                msg: "Which kind of window?",
                options: &[
                    ("Casement", "window"),
                    ("sLiding", "slidingWindow"),
                    ("Awning", "awningWindow"),
                    ("Fixed", "fixedWindow"),
                    ("Tilt and turn", "tiltTurnWindow"),
                    ("hOpper", "hopperWindow"),
                    ("Hung", "hungWindow"),
                    ("louVre", "louvreWindow"),
                ],
            },
        ),
        MARK,
    ])
    .sticky()
    .repeat()
    .preview(|s, p| shown("window", s, p, OpeningKind::Window));
const OPENING: Guide = guide("opening", &[point("at", "Pick the middle of the opening on a wall")])
    .options(&[
        ("Width", dist("width", "Specify width of the opening", 1000.0, 40.0)),
        ("Height", dist("height", "Specify height of the opening", 2100.0, 84.0)),
        ("Sill", Q::Num { key: "sill", msg: "Specify height of its lower edge above the floor", def: guide::Def::Num(0.0) }),
        MARK,
    ])
    .sticky()
    .repeat()
    .preview(|s, p| shown("opening", s, p, OpeningKind::Hole));

fn what(a: &Map<String, Value>, v: &str) -> bool {
    a.get("change").and_then(Value::as_str) == Some(v)
}
const EDIT: Guide = guide(
    "opening.edit",
    &[
        point("at", "Pick the door, window or opening to change"),
        Q::Choice {
            key: "change",
            msg: "What to change?",
            options: &[
                ("Move", "move"),
                ("Width", "width"),
                ("Height", "height"),
                ("Sill", "sill"),
                ("flip Hinge", "hinge"),
                ("flip Opening side", "swing"),
            ],
        },
        Q::If { when: |a| what(a, "move"), ask: &guide::point_from("to", "Specify its new middle", "at") },
        Q::If { when: |a| what(a, "width"), ask: &dist("width", "Specify new width", 900.0, 36.0) },
        Q::If { when: |a| what(a, "height"), ask: &dist("height", "Specify new height", 2100.0, 80.0) },
        Q::If { when: |a| what(a, "sill"), ask: &guide::num("sill", "Specify new height of the sill", 0.0) },
        Q::If { when: |a| what(a, "hinge"), ask: &Q::YesNo { key: "flipHinge", msg: "Move the hinge to the other side?", default: true } },
        Q::If { when: |a| what(a, "swing"), ask: &Q::YesNo { key: "flipSwing", msg: "Open to the other side?", default: true } },
    ],
)
.preview(|s, p| edited("opening.edit", s, p).map(|(h, i)| leaf(&h, i).into_iter().collect()));
const REMOVE: Guide = guide("opening.remove", &[point("at", "Pick the door, window or opening to remove")]).repeat();

macro_rules! opening_params {
    ($kinds:literal) => {
        concat!(
            "{at: [x, y] (its middle, on or near a wall) | wall: handle, offset (from the start of the wall to its first jamb), kind? (",
            $kinds,
            "), width?, height?, sill?, hinge? (start|end), swing? (left|right), toward?: [x, y] (the side it opens to), open? (0 to 1; below 0 the other way for swingDoor and tiltTurnWindow; a list: one number for each leaf), panels?, mark?} → {wall, index, opening}"
        )
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("door", "Door", |s, p| put(s, p, "door", OpeningKind::Door))
            .menu(&["3D", "Building", "Door"])
            .params(opening_params!("door|doubleDoor|slidingDoor|glassSlider|garageDoor|swingDoor|wallSlidingDoor|bypassDoor|foldingDoor|accordionDoor|pivotDoor|rollerDoor|gate"))
            .interactive(|_| guide::run(&DOOR)),
        CommandSpec::new("window", "Window", |s, p| put(s, p, "window", OpeningKind::Window))
            .menu(&["3D", "Building", "Window"])
            .params(opening_params!("window|slidingWindow|awningWindow|fixedWindow|tiltTurnWindow|hopperWindow|hungWindow|louvreWindow"))
            .interactive(|_| guide::run(&WINDOW)),
        CommandSpec::new("opening", "Opening", |s, p| put(s, p, "opening", OpeningKind::Hole))
            .menu(&["3D", "Building", "Opening"])
            .params(opening_params!("hole, or any door or window"))
            .interactive(|_| guide::run(&OPENING)),
        CommandSpec::new("opening.edit", "Change Door or Window", run_edit)
            .menu(&["3D", "Building", "Change Door or Window"])
            .params(
                "{at: [x, y] | wall: handle, index?; to?: [x, y] | offset? | by? (so much farther along the wall), up? (so much higher), kind?, width?, height?, sill?, hinge?, swing?, toward?, flipHinge?, flipSwing?, open?, panels?, mark?}",
            )
            .interactive(|_| guide::run(&EDIT)),
        CommandSpec::new("opening.remove", "Remove Door or Window", run_remove)
            .menu(&["3D", "Building", "Remove Door or Window"])
            .params("{at: [x, y] | wall: handle, index?}")
            .interactive(|_| guide::run(&REMOVE)),
        CommandSpec::new("opening.list", "List Doors and Windows", run_list)
            .params("{wall?: handle | handles? (else everything visible), limit?} → {openings: [{wall, index, at, kind, offset, width, height, sill, hinge, swing, open, panels, mark}], count}")
            .noundo(),
    ]
}
