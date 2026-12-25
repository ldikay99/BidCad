//! Moving, turning, sizing and repeating 3D objects in space.

use bidcad_doc::{EntityKind, Handle, Model3d};
use bidcad_geom::{Mat4, Vec3};
use serde_json::{Value, json};

use super::along::{self, Along};
use super::follow::carry;
use super::guide::{self, Def, Guide, Q, dist, guide, num, object, objects, point, point_from};
use super::{angle_opt, count_opt, flag, model_param, models, num_opt, plan, pt3, pt3_opt, replace, xf};
use crate::cmd::{CommandSpec, bad, refused};
use crate::{Result, Session};

type Objects = Vec<(Handle, Model3d)>;

/// Move every object by one transform; `copy` leaves the originals.
fn transform(s: &mut Session, cmd: &str, p: &Value, list: Objects, t: Mat4) -> Result<Value> {
    let [[_, _, _, x], [_, _, _, y], [_, _, _, z], _] = t.m;
    s.recorder.hint_shift([x, y, z]);
    if flag(cmd, p, "copy", false)? {
        let hs = list.into_iter().map(|(h, m)| copy_with(s, cmd, h, &m, &t)).collect::<Result<Vec<_>>>()?;
        return Ok(json!({ "handles": hs }));
    }
    let named: Vec<Handle> = list.iter().map(|q| q.0).collect();
    let mut all = list;
    let mut ends = Along::default();
    if flag(cmd, p, "along", false)? {
        ends = along::along(s.doc()?, &named);
        let more: Vec<(Handle, Model3d)> =
            ends.whole.iter().filter_map(|h| Some((*h, super::follow::model_of(s.doc().ok()?, *h)?.1.clone()))).collect();
        all.extend(more);
    }
    let riders = ends.whole.clone();
    // Only what is moved, not turned, has corners to keep.
    let by = t.apply(Vec3::ZERO);
    let ends = if t == xf::translate(by) { ends } else { Along::default() };
    let joined = ends.joined(s.doc()?, by).map_err(|why| refused(cmd, why))?;
    let (walls, bands) = (ends.moves(s.doc()?, by), ends.bands(s.doc()?, &named));
    let (mut whole, mut wide): (Vec<Handle>, Vec<Handle>) =
        all.iter().map(|q| q.0).partition(|h| !named.contains(h) || bands.is_empty() || !ends.has_corners(s, *h));
    let r = super::change(s, cmd, all, |m| {
        m.placement = t.mul(&m.placement);
        Ok(())
    })?;
    for (h, m) in joined {
        replace(s, cmd, h, m)?;
    }
    if walls.is_empty() {
        whole.append(&mut wide);
    } else {
        carry::walls_along(s, &wide, by.xy(), &walls, &bands)?;
    }
    carry::plan_along(s, &whole, &t)?;
    // What was asked for; the rest came along.
    Ok(match r {
        Value::Object(mut o) => {
            o.insert("handles".into(), json!(named.iter().map(|h| h.hex()).collect::<Vec<_>>()));
            let more: Vec<String> = riders.iter().chain(walls.iter().map(|w| &w.0)).map(|h| h.hex()).collect();
            if !more.is_empty() {
                o.insert("along".into(), json!(more));
            }
            Value::Object(o)
        }
        r => r,
    })
}

/// Another object like `h`, with its definition moved by `t`.
fn copy_with(s: &mut Session, cmd: &str, h: Handle, m: &Model3d, t: &Mat4) -> Result<String> {
    let mut n = m.clone();
    n.placement = t.mul(&n.placement);
    super::refuse_invalid(cmd, &n)?;
    let d = s.doc_mut()?;
    let common = d.entity(h).map(|e| e.common.clone()).unwrap_or_default();
    let space = d.space_of(h).unwrap_or_default();
    let new = d.add(&space, common, EntityKind::Model3d(Box::new(n)))?;
    s.recorder.hint_copy(new, h);
    Ok(new.hex())
}

/// The objects as a transform would leave them, for previews.
fn shown(cmd: &str, s: &Session, p: &Value, t: Mat4) -> Result<Vec<Model3d>> {
    let list = models(cmd, s, p)?;
    Ok(list
        .into_iter()
        .take(200)
        .map(|(_, mut m)| {
            m.placement = t.mul(&m.placement);
            m
        })
        .collect())
}

fn moving(_: &Session, p: &Value) -> Result<Mat4> {
    let cmd = "3dmove";
    let up = num_opt(cmd, p, "z")?.unwrap_or(0.0);
    if let Some(by) = pt3_opt(cmd, p, "by", 0.0)? {
        return Ok(xf::translate(by + Vec3::new(0.0, 0.0, up)));
    }
    let from = pt3(cmd, p, "from", 0.0)?;
    let to = pt3(cmd, p, "to", from.z)?;
    Ok(xf::translate(to - from + Vec3::new(0.0, 0.0, up)))
}

/// `x`, `y`, `z` or a direction.
fn axis_param(cmd: &str, p: &Value, default: Vec3) -> Result<Vec3> {
    if let Some(t) = p.get("axis").and_then(Value::as_str) {
        match t.trim().to_ascii_lowercase().as_str() {
            "x" => return Ok(Vec3::new(1.0, 0.0, 0.0)),
            "y" => return Ok(Vec3::new(0.0, 1.0, 0.0)),
            "z" => return Ok(Vec3::Z),
            _ => {}
        }
    }
    match p.get("axis") {
        None | Some(Value::Null) => Ok(default),
        Some(v) => super::pt3_value(v, 0.0).filter(|v| v.len() > 1e-9).ok_or_else(|| bad(cmd, "`axis` must be x, y, z or a direction [x, y, z]")),
    }
}

/// The middle of some objects, at their base.
fn middle(list: &Objects) -> Vec3 {
    let boxes: Vec<_> = list.iter().map(|(_, m)| plan::box_of(m)).collect();
    let all = boxes.iter().copied().reduce(|a, b| {
        (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
    });
    all.map_or(Vec3::ZERO, |(a, b)| Vec3::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0, a.z))
}

/// `3dscale` with `side`: one side of one object goes, the other stays.
fn pull_side(s: &mut Session, p: &Value, side: &str) -> Result<Value> {
    let cmd = "3dscale";
    let list = models(cmd, s, p)?;
    let [(h, m)] = list.as_slice() else { return Err(bad(cmd, "`side` is of one object: give one handle.")) };
    let (h, m) = (*h, m.clone());
    let (far, axis) = match side {
        "+x" | "x" => (true, 0),
        "-x" => (false, 0),
        "+y" | "y" => (true, 1),
        "-y" => (false, 1),
        "+z" | "z" => (true, 2),
        "-z" => (false, 2),
        _ => return Err(bad(cmd, "`side` is one of \"+x\", \"-x\", \"+y\", \"-y\", \"+z\", \"-z\", along the axes of the object itself.")),
    };
    let long = num_opt(cmd, p, "length")?.ok_or_else(|| bad(cmd, "`length` (how long it is that way afterwards) is required with `side`"))?;
    let new = super::size::resized(s.doc()?, &m, axis, far, long).map_err(|why| refused(cmd, &why))?;
    // What stands on it goes up with its top.
    let riders = if axis == 2 && far && flag(cmd, p, "along", false)? { along::along(s.doc()?, &[h]).whole } else { Vec::new() };
    let top = |m: &Model3d, s: &Session| s.doc().ok().and_then(|d| super::size::sides(d, m)).map(|q| q.at[2][1]);
    let by = top(&new, s).zip(top(&m, s)).map_or(Vec3::ZERO, |(a, b)| a - b);
    replace(s, cmd, h, new)?;
    let more: Vec<(Handle, Model3d)> = riders.iter().filter_map(|h| Some((*h, super::follow::model_of(s.doc().ok()?, *h)?.1.clone()))).collect();
    super::change(s, cmd, more, |m| {
        m.placement = xf::translate(by).mul(&m.placement);
        Ok(())
    })?;
    Ok(if riders.is_empty() {
        json!({ "handles": [h.hex()] })
    } else {
        json!({ "handles": [h.hex()], "along": riders.iter().map(|h| h.hex()).collect::<Vec<_>>() })
    })
}

fn turning(s: &Session, p: &Value) -> Result<Mat4> {
    let cmd = "3drotate";
    let list = models(cmd, s, p)?;
    let base = middle(&list);
    let at = pt3_opt(cmd, p, "at", base.z)?.unwrap_or(base);
    let angle = angle_opt(cmd, p, "angle")?.ok_or_else(|| bad(cmd, "`angle` (degrees) is required"))?;
    Ok(xf::rotate_about(at, axis_param(cmd, p, Vec3::Z)?, angle))
}

fn sizing(s: &Session, p: &Value) -> Result<Mat4> {
    let cmd = "3dscale";
    let list = models(cmd, s, p)?;
    let base = middle(&list);
    let at = pt3_opt(cmd, p, "at", base.z)?.unwrap_or(base);
    let k = match pt3_opt(cmd, p, "factors", 1.0)? {
        Some(k) => k,
        None => {
            let k = num_opt(cmd, p, "factor")?.ok_or_else(|| bad(cmd, "`factor` (a number) or `factors` ([x, y, z]) is required"))?;
            Vec3::new(k, k, k)
        }
    };
    if ![k.x, k.y, k.z].iter().all(|k| *k > 1e-9 && *k <= 1e9) {
        return Err(bad(cmd, "Scale factors must be greater than zero."));
    }
    Ok(xf::scale_about(at, k))
}

/// The frame of up to three points: the first is the origin, the second gives the direction and
/// the third the plane.
fn frame_of(pts: &[Vec3]) -> Option<Mat4> {
    let (o, x) = (pts.first()?, *pts.get(1)? - *pts.first()?);
    if x.len() <= 1e-9 {
        return None;
    }
    let x = x.normalized();
    let up = match pts.get(2) {
        Some(q) => x.cross(*q - *o),
        // Two points: stay as level as the direction allows.
        None => {
            let side = Vec3::Z.cross(x);
            if side.len() > 1e-9 { x.cross(side) } else { Vec3::new(0.0, -1.0, 0.0) }
        }
    };
    if up.len() <= 1e-9 {
        return None;
    }
    let z = up.normalized();
    Some(xf::frame(x, z.cross(x), z, *o))
}

fn aligning(_: &Session, p: &Value) -> Result<Mat4> {
    let cmd = "3dalign";
    let points = |list: &str, keys: [&str; 3]| -> Result<Vec<Vec3>> {
        if p.get(list).is_some_and(|v| !v.is_null()) {
            return super::pts3(cmd, p, list, 0.0);
        }
        let mut v = Vec::new();
        for k in keys {
            v.extend(pt3_opt(cmd, p, k, 0.0)?);
        }
        Ok(v)
    };
    let from = points("source", ["from1", "from2", "from3"])?;
    let to = points("target", ["to1", "to2", "to3"])?;
    let n = from.len().min(to.len());
    let (Some(a), Some(b)) = (from.first(), to.first()) else {
        return Err(bad(cmd, "Give one to three `source` points and as many `target` points."));
    };
    if from.len() != to.len() || n > 3 {
        return Err(bad(cmd, "Give one to three `source` points and as many `target` points."));
    }
    if n == 1 {
        return Ok(xf::translate(*b - *a));
    }
    let in_line = || bad(cmd, "The points must be apart, and three points must not be in one line.");
    let (f, t) = (frame_of(&from).ok_or_else(in_line)?, frame_of(&to).ok_or_else(in_line)?);
    let mut m = t.mul(&xf::inverse(&f).ok_or_else(in_line)?);
    if flag(cmd, p, "scale", false)?
        && let (Some(a2), Some(b2)) = (from.get(1), to.get(1))
    {
        let k = (*b2 - *b).len() / (*a2 - *a).len();
        m = m.mul(&xf::scale_about(*a, Vec3::new(k, k, k)));
    }
    Ok(m)
}

fn mirroring(_: &Session, p: &Value) -> Result<Mat4> {
    let cmd = "mirror3d";
    if let (Some(a), Some(b)) = (pt3_opt(cmd, p, "from", 0.0)?, pt3_opt(cmd, p, "to", 0.0)?) {
        let along = b - a;
        let n = Vec3::new(-along.y, along.x, 0.0);
        if n.len() <= 1e-9 {
            return Err(bad(cmd, "The two points of the mirror line must be apart."));
        }
        return Ok(xf::mirror(a, n));
    }
    let at = pt3_opt(cmd, p, "at", 0.0)?.unwrap_or(Vec3::ZERO);
    if let Some(z) = num_opt(cmd, p, "z")? {
        return Ok(xf::mirror(Vec3::new(0.0, 0.0, z), Vec3::Z));
    }
    let n = match p.get("plane").and_then(Value::as_str).map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("xy") => Vec3::Z,
        Some("xz" | "zx") => Vec3::new(0.0, 1.0, 0.0),
        Some("yz" | "zy") => Vec3::new(1.0, 0.0, 0.0),
        Some(_) => return Err(bad(cmd, "`plane` must be one of: xy, xz, yz")),
        None => pt3_opt(cmd, p, "normal", 0.0)?
            .filter(|n| n.len() > 1e-9)
            .ok_or_else(|| bad(cmd, "Give the mirror line (`from`, `to`), or a `plane` (xy, xz, yz) through `at`."))?,
    };
    Ok(xf::mirror(at, n))
}

fn run_mirror(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "mirror3d";
    let list = models(cmd, s, p)?;
    let t = mirroring(s, p)?;
    // The original stays unless asked otherwise, like the plan's Mirror.
    let keep = flag(cmd, p, "keep", true)?;
    transform(s, cmd, &super::with(p, "copy", json!(keep)), list, t)
}

// ---------- array ----------

/// Most objects one array makes.
const MAX_COPIES: u64 = 20_000;

fn places(s: &Session, p: &Value) -> Result<Vec<Mat4>> {
    let cmd = "3darray";
    let polar = match p.get("kind").and_then(Value::as_str).map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None => p.get("count").is_some_and(|v| !v.is_null()),
        Some("rectangular" | "r") => false,
        Some("polar" | "circular" | "p") => true,
        Some(_) => return Err(bad(cmd, "`kind` must be rectangular or polar")),
    };
    if polar {
        let n = count_opt(cmd, p, "count", MAX_COPIES)?.ok_or_else(|| bad(cmd, "`count` (how many in all) is required"))?;
        let list = models(cmd, s, p)?;
        let at = pt3_opt(cmd, p, "at", 0.0)?.ok_or_else(|| bad(cmd, "`at` (the centre) is required"))?;
        let axis = axis_param(cmd, p, Vec3::Z)?;
        let fill = angle_opt(cmd, p, "angle")?.unwrap_or(bidcad_geom::TAU);
        let whole = fill.abs() >= bidcad_geom::TAU - 1e-9;
        let step = if n > 1 { fill / if whole { n as f64 } else { (n - 1) as f64 } } else { 0.0 };
        let rise = num_opt(cmd, p, "rise")?.unwrap_or(0.0);
        let turn = flag(cmd, p, "rotate", true)?;
        let own = middle(&list);
        return Ok((1..n)
            .map(|i| {
                let i = i as f64;
                let r = xf::rotate_about(at, axis, step * i);
                let up = xf::translate(axis.normalized() * (rise * i));
                if turn { up.mul(&r) } else { up.mul(&xf::translate(r.apply(own) - own)) }
            })
            .collect());
    }
    let n = |key: &str| Ok::<u64, crate::EngineError>(count_opt(cmd, p, key, MAX_COPIES)?.unwrap_or(1));
    let (cols, rows, levels) = (n("columns")?, n("rows")?, n("levels")?);
    let total = cols.saturating_mul(rows).saturating_mul(levels);
    if total > MAX_COPIES {
        return Err(refused(cmd, format!("That makes {total} copies: use at most {MAX_COPIES}.")));
    }
    if total < 2 {
        return Err(refused(cmd, "Give more than one column, row or level."));
    }
    let gap = |n: u64, keys: [&str; 2]| -> Result<f64> {
        let mut v = None;
        for k in keys {
            v = v.or(num_opt(cmd, p, k)?);
        }
        match v {
            Some(v) if v.abs() > 1e-9 || n == 1 => Ok(v),
            None if n == 1 => Ok(0.0),
            _ => Err(bad(cmd, format!("`{}` (the distance between them) is required", keys.first().copied().unwrap_or("spacing")))),
        }
    };
    let (dx, dy, dz) = (gap(cols, ["columnSpacing", "dx"])?, gap(rows, ["rowSpacing", "dy"])?, gap(levels, ["levelSpacing", "dz"])?);
    let mut out = Vec::new();
    for l in 0..levels {
        for r in 0..rows {
            for c in 0..cols {
                if l + r + c > 0 {
                    out.push(xf::translate(Vec3::new(dx * c as f64, dy * r as f64, dz * l as f64)));
                }
            }
        }
    }
    Ok(out)
}

fn run_array(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "3darray";
    let list = models(cmd, s, p)?;
    let at = places(s, p)?;
    let total = (at.len() as u64).saturating_mul(list.len() as u64);
    if total > MAX_COPIES {
        return Err(refused(cmd, format!("That makes {total} copies: use at most {MAX_COPIES}.")));
    }
    let mut out: Vec<String> = list.iter().map(|(h, _)| h.hex()).collect();
    for t in &at {
        for (h, m) in &list {
            out.push(copy_with(s, cmd, *h, m, t)?);
        }
    }
    Ok(json!({ "handles": out, "count": out.len() }))
}

fn preview_array(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let list = models("3darray", s, p)?;
    let mut out = Vec::new();
    for t in places(s, p)?.iter().take(200) {
        for (_, m) in list.iter().take(200) {
            let mut n = m.clone();
            n.placement = t.mul(&n.placement);
            out.push(n);
        }
    }
    Ok(out)
}

// ---------- height ----------

/// `raise` and `lower`: straight up or down by a distance.
fn run_lift(s: &mut Session, p: &Value, cmd: &str, sign: f64) -> Result<Value> {
    let by = num_opt(cmd, p, "by")?.ok_or_else(|| bad(cmd, "`by` (a distance) is required"))?;
    let list = models(cmd, s, p)?;
    transform(s, cmd, p, list, xf::translate(Vec3::new(0.0, 0.0, sign * by)))
}

/// Put the base of every object at a height.
fn run_elevate(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "elevate";
    let to = num_opt(cmd, p, "to")?.unwrap_or_else(|| super::base_level(s));
    let list = models(cmd, s, p)?;
    let hs = list.iter().map(|(h, _)| h.hex()).collect::<Vec<_>>();
    // Together they keep their heights relative to each other.
    let together = flag(cmd, p, "together", false)?;
    let lowest = list.iter().map(|(_, m)| plan::box_of(m).0.z).fold(f64::INFINITY, f64::min);
    for (h, mut m) in list {
        let from = if together { lowest } else { plan::box_of(&m).0.z };
        m.placement = xf::translate(Vec3::new(0.0, 0.0, to - from)).mul(&m.placement);
        replace(s, cmd, h, m)?;
    }
    Ok(json!({ "handles": hs }))
}

/// Stand objects on top of another one.
fn run_place_on(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "placeon";
    let (on, support) = model_param(cmd, s, p, "on")?.ok_or_else(|| bad(cmd, "`on` (the handle of the object to stand on) is required"))?;
    let list: Objects = models(cmd, s, p)?.into_iter().filter(|(h, _)| *h != on).collect();
    if list.is_empty() {
        return Err(refused(cmd, "Select the objects to place, and then another one to stand them on."));
    }
    let top = super::query::exact_box(s, &support).1.z;
    let hs = list.iter().map(|(h, _)| h.hex()).collect::<Vec<_>>();
    let to = pt3_opt(cmd, p, "at", 0.0)?;
    let from = middle(&list);
    for (h, mut m) in list {
        let up = top - super::query::exact_box(s, &m).0.z;
        let slide = to.map_or(Vec3::ZERO, |t| Vec3::new(t.x - from.x, t.y - from.y, 0.0));
        m.placement = xf::translate(slide + Vec3::new(0.0, 0.0, up)).mul(&m.placement);
        replace(s, cmd, h, m)?;
    }
    Ok(json!({ "handles": hs, "elevation": top }))
}

const SELECT: Q = objects("Select 3D objects");
const COPY: (&str, Q) = ("Copy", Q::YesNo { key: "copy", msg: "Keep the original and move a copy?", default: true });
const AXIS: Q = Q::Choice { key: "axis", msg: "Turn about which axis?", options: &[("Z", "z"), ("X", "x"), ("Y", "y")] };
const MOVE: Guide = guide(
    "3dmove",
    &[
        SELECT,
        point("from", "Specify base point"),
        point_from("to", "Specify second point", "from"),
        num("z", "Specify how far up (negative goes down)", 0.0),
    ],
)
.options(&[COPY])
.preview(|s, p| shown("3dmove", s, p, moving(s, p)?));
const ROTATE: Guide = guide(
    "3drotate",
    &[SELECT, AXIS, point("at", "Specify base point"), Q::Num { key: "angle", msg: "Specify angle in degrees", def: Def::Num(90.0) }],
)
.options(&[COPY])
.preview(|s, p| shown("3drotate", s, p, turning(s, p)?));
const SCALE: Guide = guide("3dscale", &[SELECT, point("at", "Specify base point"), num("factor", "Specify scale factor", 1.0)])
    .options(&[COPY])
    .preview(|s, p| shown("3dscale", s, p, sizing(s, p)?));
fn second(a: &serde_json::Map<String, Value>) -> bool {
    a.contains_key("from2")
}
const ALIGN: Guide = guide(
    "3dalign",
    &[
        SELECT,
        point("from1", "Specify first point on the objects"),
        point_from("to1", "Specify where it goes", "from1"),
        Q::Point { key: "from2", msg: "Specify second point on the objects, or press Enter to only move", from: Some("from1"), optional: true },
        Q::If { when: second, ask: &point_from("to2", "Specify where the second point goes", "to1") },
        Q::If { when: second, ask: &Q::YesNo { key: "scale", msg: "Scale the objects to fit?", default: false } },
    ],
)
.preview(|s, p| shown("3dalign", s, p, aligning(s, p)?));
const MIRROR: Guide = guide(
    "mirror3d",
    &[
        SELECT,
        point("from", "Specify first point of the mirror line"),
        point_from("to", "Specify second point of the mirror line", "from"),
        Q::YesNo { key: "keep", msg: "Keep the original objects?", default: true },
    ],
)
.preview(|s, p| shown("mirror3d", s, p, mirroring(s, p)?));
fn is_polar(a: &serde_json::Map<String, Value>) -> bool {
    a.get("kind").and_then(Value::as_str) == Some("polar")
}
fn is_grid(a: &serde_json::Map<String, Value>) -> bool {
    !is_polar(a)
}
fn many(a: &serde_json::Map<String, Value>, key: &str) -> bool {
    is_grid(a) && a.get(key).and_then(Value::as_f64).is_some_and(|n| n > 1.0)
}
const ARRAY: Guide = guide(
    "3darray",
    &[
        SELECT,
        Q::Choice { key: "kind", msg: "Enter the type of array", options: &[("Rectangular", "rectangular"), ("Polar", "polar")] },
        Q::If { when: is_grid, ask: &num("columns", "Enter number of columns", 3.0) },
        Q::If {
            when: |a| many(a, "columns"),
            ask: &Q::Num { key: "columnSpacing", msg: "Specify distance between columns", def: Def::Len(1000.0, 36.0) },
        },
        Q::If { when: is_grid, ask: &num("rows", "Enter number of rows", 1.0) },
        Q::If { when: |a| many(a, "rows"), ask: &Q::Num { key: "rowSpacing", msg: "Specify distance between rows", def: Def::Len(1000.0, 36.0) } },
        Q::If { when: is_grid, ask: &num("levels", "Enter number of levels", 1.0) },
        Q::If {
            when: |a| many(a, "levels"),
            ask: &Q::Num { key: "levelSpacing", msg: "Specify distance between levels", def: Def::Len(3000.0, 120.0) },
        },
        Q::If { when: is_polar, ask: &num("count", "Enter number of items, including the original", 6.0) },
        Q::If { when: is_polar, ask: &point("at", "Specify centre of the array") },
        Q::If { when: is_polar, ask: &num("angle", "Specify angle to fill in degrees", 360.0) },
        Q::If { when: is_polar, ask: &Q::YesNo { key: "rotate", msg: "Turn the copies as they go round?", default: true } },
    ],
)
.preview(preview_array);
const RAISE: Guide = guide("raise", &[SELECT, dist("by", "Specify how far to raise them", 100.0, 4.0)]);
const LOWER: Guide = guide("lower", &[SELECT, dist("by", "Specify how far to lower them", 100.0, 4.0)]);
const ELEVATE: Guide =
    guide("elevate", &[SELECT, Q::Num { key: "to", msg: "Specify the elevation of their base", def: Def::From(|s, _| Some(super::base_level(s))) }]);
const PLACE_ON: Guide = guide("placeon", &[objects("Select 3D objects to place"), object("on", "Select the object to stand them on")]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("3dmove", "3D Move", |s, p| {
            let list = models("3dmove", s, p)?;
            let t = moving(s, p)?;
            transform(s, "3dmove", p, list, t)
        })
        .menu(&["3D", "Edit", "3D Move"])
        .alias(&["3m"])
        .params("{handles?, from: [x, y, z?], to: [x, y, z?] | by: [x, y, z], z? (extra height), copy?, along? (true: what stands or hangs on them goes along, and walls joined to a wall keep their corner)} \u{2192} {handles, along?: [what went with them]}. A symbol of the plan an object was made from goes with it")
        .interactive(|_| guide::run(&MOVE)),
        CommandSpec::new("3drotate", "3D Rotate", |s, p| {
            let list = models("3drotate", s, p)?;
            let t = turning(s, p)?;
            transform(s, "3drotate", p, list, t)
        })
        .menu(&["3D", "Edit", "3D Rotate"])
        .alias(&["3r"])
        .params("{handles?, angle (degrees), axis? (x|y|z|[x, y, z]; z), at?: [x, y, z] (their middle), copy?, along? (what stands on them goes along)}")
        .interactive(|_| guide::run(&ROTATE)),
        CommandSpec::new("3dscale", "3D Scale", |s, p| {
            if let Some(side) = p.get("side").and_then(Value::as_str) {
                return pull_side(s, p, side);
            }
            let list = models("3dscale", s, p)?;
            let t = sizing(s, p)?;
            transform(s, "3dscale", p, list, t)
        })
        .menu(&["3D", "Edit", "3D Scale"])
        .alias(&["3s"])
        .params("{handles?, factor | factors: [x, y, z], at?: [x, y, z] (their middle), copy?} or, for one object, {handles?, side: \"+x\"|\"-x\"|\"+y\"|\"-y\"|\"+z\"|\"-z\" (along its own axes), length: how long it is that way afterwards; the other side stays, along?: true takes what stands on it up with its top}")
        .interactive(|_| guide::run(&SCALE)),
        CommandSpec::new("3dalign", "3D Align", |s, p| {
            let list = models("3dalign", s, p)?;
            let t = aligning(s, p)?;
            transform(s, "3dalign", p, list, t)
        })
        .menu(&["3D", "Edit", "3D Align"])
        .alias(&["3al"])
        .params("{handles?, source: [[x, y, z]] (1 to 3 points), target: [[x, y, z]], scale?, copy?}")
        .interactive(|_| guide::run(&ALIGN)),
        CommandSpec::new("mirror3d", "3D Mirror", run_mirror)
            .menu(&["3D", "Edit", "3D Mirror"])
            .alias(&["3dmirror"])
            .params("{handles?, from: [x, y], to: [x, y] | plane: xy|xz|yz, at?: [x, y, z] | z | normal: [x, y, z], keep? (true)}")
            .interactive(|_| guide::run(&MIRROR)),
        CommandSpec::new("3darray", "3D Array", run_array)
            .menu(&["3D", "Edit", "3D Array"])
            .alias(&["3a"])
            .params(
                "{handles?, columns?, rows?, levels?, columnSpacing?, rowSpacing?, levelSpacing? | kind: \"polar\", count, at: [x, y, z?], angle? (360), axis? (z), rise?, rotate?}",
            )
            .interactive(|_| guide::run(&ARRAY)),
        CommandSpec::new("raise", "Raise", |s, p| run_lift(s, p, "raise", 1.0))
            .menu(&["3D", "Edit", "Raise"])
            .params("{handles?, by (distance), copy?}")
            .interactive(|_| guide::run(&RAISE)),
        CommandSpec::new("lower", "Lower", |s, p| run_lift(s, p, "lower", -1.0))
            .menu(&["3D", "Edit", "Lower"])
            .params("{handles?, by (distance), copy?}")
            .interactive(|_| guide::run(&LOWER)),
        CommandSpec::new("elevate", "Set Elevation", run_elevate)
            .menu(&["3D", "Edit", "Set Elevation"])
            .params("{handles?, to? (elevation of the base; the current level), together? (keep their heights relative to each other)}")
            .interactive(|_| guide::run(&ELEVATE)),
        CommandSpec::new("placeon", "Place on Top", run_place_on)
            .menu(&["3D", "Edit", "Place on Top"])
            .params("{handles?, on: handle, at?: [x, y] (where their middle goes)}")
            .interactive(|_| guide::run(&PLACE_ON)),
    ]
}
