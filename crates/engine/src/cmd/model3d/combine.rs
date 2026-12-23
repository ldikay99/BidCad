//! Solids made from other solids: join, cut, common part, slices and clashes. UNION, SUBTRACT
//! and INTERSECT keep one command each for regions and solids; `inquiry::regions` sends the 3D
//! objects here.

use crate::order::Arrange as _;
use bidcad_doc::{BoolOp, EntityKind, Handle, MAX_SHAPE_DEPTH, Model3d, Placed3d, Shape3d};
use bidcad_geom::{Mat4, Vec3};
use serde_json::{Map, Value, json};

use super::guide::{self, Def, Guide, Q, guide, objects, point, point_from};
use super::{check, flag, models, num_opt, pick, plan, query, refuse_invalid, replace, xf};
use crate::cmd::{CommandSpec, bad, refused};
use crate::{Result, Session};

/// The solids among some objects.
pub fn solids(s: &Session, hs: &[Handle]) -> Result<Vec<(Handle, Model3d)>> {
    let d = s.doc()?;
    let of = |h: &Handle| match &d.entity(*h)?.kind {
        EntityKind::Model3d(m) => Some((*h, (**m).clone())),
        _ => None,
    };
    Ok(hs.iter().filter_map(of).collect())
}

fn solid_only(cmd: &str, list: &[(Handle, Model3d)]) -> Result<()> {
    if list.iter().any(|(_, m)| matches!(m.shape, Shape3d::Light { .. } | Shape3d::Camera { .. } | Shape3d::Tour { .. })) {
        return Err(refused(cmd, "Lights and cameras cannot be combined with solids: leave them out of the selection."));
    }
    Ok(())
}

/// Combine: the first object of `from` keeps its handle, name, material, layer and place.
pub fn combine(s: &mut Session, cmd: &str, op: BoolOp, from: &[(Handle, Model3d)], others: &[(Handle, Model3d)]) -> Result<Value> {
    solid_only(cmd, from)?;
    solid_only(cmd, others)?;
    let Some((h, first)) = from.first() else { return Err(refused(cmd, "Select the solids to combine.")) };
    let tools: Vec<&(Handle, Model3d)> = from.iter().skip(1).chain(others).collect();
    if tools.is_empty() {
        return Err(refused(cmd, "Select at least two solids that overlap or touch."));
    }
    let inverse = xf::inverse(&first.placement).ok_or_else(|| refused(cmd, "The first solid is flattened and cannot be combined."))?;
    let mut m = first.clone();
    // Cutting from several solids joins them first.
    let joined = from.len() > 1 && op == BoolOp::Subtract;
    let groups = if joined {
        vec![(BoolOp::Union, from.iter().skip(1).collect::<Vec<_>>()), (op, others.iter().collect())]
    } else {
        vec![(op, tools.clone())]
    };
    for (op, list) in groups {
        let add: Vec<Placed3d> = list.iter().map(|(_, t)| Placed3d { shape: t.shape.clone(), placement: inverse.mul(&t.placement) }).collect();
        join_shape(&mut m.shape, op, add);
    }
    refuse_invalid(cmd, &m)?;
    // Known only when solids can be evaluated: with nothing left there is nothing to keep.
    let solid = |m: &Model3d| query::triangles(s, m).is_some();
    if op != BoolOp::Union && solid(first) && !solid(&m) {
        return Err(refused(cmd, "Nothing would be left: the solids do not overlap, or one covers the other completely."));
    }
    let gone: Vec<Handle> = tools.iter().map(|(h, _)| *h).filter(|t| t != h).collect();
    replace(s, cmd, *h, m)?;
    super::delete_sources(s, cmd, &gone)?;
    Ok(json!({ "handle": h.hex(), "handles": [h.hex()] }))
}

/// Add tools to a shape; the same operation again goes in one step instead of nesting deeper.
fn join_shape(shape: &mut Shape3d, op: BoolOp, add: Vec<Placed3d>) {
    if let Shape3d::Boolean { op: had, tools, .. } = shape
        && *had == op
    {
        tools.extend(add);
        return;
    }
    let base = Placed3d { shape: std::mem::take(shape), placement: Mat4::IDENTITY };
    *shape = Shape3d::Boolean { op, base: Box::new(base), tools: add };
}

/// The solids a combined one was made of, where they stood; `None` for a single solid. Cuts
/// made with a plane leave nothing behind.
pub fn parts(m: &Model3d) -> Option<Vec<Model3d>> {
    let Shape3d::Boolean { base, tools, .. } = &m.shape else { return None };
    let part = |p: &Placed3d| Model3d { shape: p.shape.clone(), placement: m.placement.mul(&p.placement), ..m.clone() };
    let whole = plan::box_of(m);
    let size = |b: (Vec3, Vec3)| (b.1 - b.0).len();
    // A cutting plane is a box far larger than what it cuts.
    let solid = |t: &&Placed3d| {
        !matches!(t.shape, Shape3d::Box { .. }) || size(plan::box_of(&part(t))) < size(plan::box_of(&part(base))).max(size(whole)) * 1.9
    };
    Some(std::iter::once(part(base)).chain(tools.iter().filter(solid).map(part)).collect())
}

/// Nesting left in a shape before the limit.
fn depth(s: &Shape3d) -> usize {
    match s {
        Shape3d::Boolean { base, tools, .. } => 1 + std::iter::once(&**base).chain(tools).map(|p| depth(&p.shape)).max().unwrap_or(0),
        _ => 0,
    }
}

// ---------- slice ----------

/// A cut: a point on the plane and the direction of the side kept as "front".
struct Plane {
    at: Vec3,
    normal: Vec3,
}

fn plane(cmd: &str, p: &Value) -> Result<Plane> {
    if let Some(z) = num_opt(cmd, p, "z")? {
        return Ok(Plane { at: Vec3::new(0.0, 0.0, z), normal: Vec3::Z });
    }
    if let (Some(a), Some(b)) = (pick(cmd, p, "from")?, pick(cmd, p, "to")?) {
        if a.dist(b) <= 1e-9 {
            return Err(bad(cmd, "The two points of the cut must be apart."));
        }
        // Left of the line is the front side.
        return Ok(Plane { at: a.to3(0.0), normal: (b - a).normalized().perp().to3(0.0) });
    }
    let named = p.get("plane").and_then(Value::as_str).map(|t| t.trim().to_ascii_lowercase());
    let at = super::pt3_opt(cmd, p, "at", 0.0)?.unwrap_or(Vec3::ZERO);
    let normal = match named.as_deref() {
        Some("xy") => Vec3::Z,
        Some("xz" | "zx") => Vec3::new(0.0, 1.0, 0.0),
        Some("yz" | "zy") => Vec3::new(1.0, 0.0, 0.0),
        Some(_) => return Err(bad(cmd, "`plane` must be one of: xy, xz, yz")),
        None => super::pt3_opt(cmd, p, "normal", 0.0)?.filter(|n| n.len() > 1e-9).ok_or_else(|| {
            bad(cmd, "Give the cut: `from` and `to` in the plan, a level `z`, or `plane` (xy, xz, yz) or `normal` with a point `at`.")
        })?,
    };
    Ok(Plane { at, normal: normal.normalized() })
}

/// A box that covers everything of `m` on the front side of the plane.
fn half_space(m: &Model3d, cut: &Plane) -> Option<Placed3d> {
    let (lo, hi) = plan::box_of(m);
    let reach = ((hi - lo).len() + (cut.at - lo).len().min((cut.at - hi).len()) + 1.0) * 2.0;
    let middle = (lo + hi) * 0.5;
    // The point of the plane nearest to the object, so the box is no larger than needed.
    let foot = middle - cut.normal * (middle - cut.at).dot(cut.normal);
    let frame = xf::facing(cut.normal, foot);
    let world = frame.mul(&xf::translate(Vec3::new(-reach, -reach, 0.0)));
    Some(Placed3d { shape: Shape3d::Box { size: Vec3::new(2.0 * reach, 2.0 * reach, reach) }, placement: xf::inverse(&m.placement)?.mul(&world) })
}

fn run_slice(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "slice";
    let list = models(cmd, s, p)?;
    solid_only(cmd, &list)?;
    let cut = plane(cmd, p)?;
    let keep = p.get("keep").and_then(Value::as_str).map(|t| t.trim().to_ascii_lowercase());
    let side = pick(cmd, p, "side")?;
    let (front, back) = match (keep.as_deref(), side) {
        (None | Some(""), Some(q)) => {
            let f = (q.to3(cut.at.z) - cut.at).dot(cut.normal) >= 0.0;
            (f, !f)
        }
        (None | Some("" | "both"), None) | (Some("both"), _) => (true, true),
        (Some("left" | "above" | "front"), _) => (true, false),
        (Some("right" | "below" | "back"), _) => (false, true),
        _ => return Err(bad(cmd, "`keep` must be one of: both, left, right, above, below")),
    };
    let mut out = Vec::new();
    let mut missed = 0;
    for (h, m) in list {
        if depth(&m.shape) + 1 > MAX_SHAPE_DEPTH {
            return Err(refused(cmd, "This solid has been combined too many times to be cut again."));
        }
        // Does the plane reach the object at all?
        let (lo, hi) = plan::box_of(&m);
        let far = |v: Vec3| (v - cut.at).dot(cut.normal);
        let ends =
            [lo.x, hi.x].into_iter().flat_map(|x| [lo.y, hi.y].map(|y| (x, y))).flat_map(|(x, y)| [lo.z, hi.z].map(|z| far(Vec3::new(x, y, z))));
        let (least, most) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        if least >= -1e-9 || most <= 1e-9 {
            missed += 1;
            continue;
        }
        let space = half_space(&m, &cut).ok_or_else(|| refused(cmd, "One of the solids is flattened and cannot be cut."))?;
        let half = |op: BoolOp| {
            let mut n = m.clone();
            join_shape(&mut n.shape, op, vec![space.clone()]);
            n
        };
        let (a, b) = (half(BoolOp::Intersect), half(BoolOp::Subtract));
        let common = s.doc()?.entity(h).map(|e| e.common.clone()).unwrap_or_default();
        replace(s, cmd, h, if front { a } else { b.clone() })?;
        out.push(h.hex());
        if front && back {
            refuse_invalid(cmd, &b)?;
            let space = s.space();
            out.push(s.doc_mut()?.add(&space, common, EntityKind::Model3d(Box::new(b)))?.hex());
        }
    }
    if out.is_empty() {
        return Err(refused(cmd, "The cut does not pass through any of the selected solids."));
    }
    let message = if missed > 0 { format!("{missed} of the solids were not on the cut and stay as they were.") } else { String::new() };
    Ok(json!({ "handles": out, "message": message }))
}

// ---------- interfere ----------

/// Most pairs of solids compared.
const MAX_PAIRS: usize = 20_000;

fn run_interfere(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "interfere";
    let list = match p.get("handles").or(p.get("handle")) {
        None if s.selection().is_empty() => super::visible(s),
        _ => models(cmd, s, p)?,
    };
    let list: Vec<_> =
        list.into_iter().filter(|(_, m)| !matches!(m.shape, Shape3d::Light { .. } | Shape3d::Camera { .. } | Shape3d::Tour { .. })).collect();
    if list.len() < 2 {
        return Err(refused(cmd, "Select at least two solids to compare."));
    }
    let create = flag(cmd, p, "create", false)?;
    let mut boxes: Vec<_> = list.iter().map(|(h, m)| (plan::box_of(m), h, m)).collect();
    boxes.arrange_by(|a, b| a.0.0.x.total_cmp(&b.0.0.x));
    let mut found = Vec::new();
    let mut made = Vec::new();
    let mut compared = 0;
    let mut exact = true;
    'pairs: for (i, (a, ha, ma)) in boxes.iter().enumerate() {
        for (b, hb, mb) in boxes.iter().skip(i + 1) {
            let gap = |lo: f64, hi: f64| hi - lo > 1e-9 * (1.0 + hi.abs());
            if !gap(b.0.x, a.1.x) {
                break;
            }
            let meets = gap(a.0.y.max(b.0.y), a.1.y.min(b.1.y)) && gap(a.0.z.max(b.0.z), a.1.z.min(b.1.z));
            if !meets {
                continue;
            }
            compared += 1;
            if compared > MAX_PAIRS {
                break 'pairs;
            }
            let Some(inverse) = xf::inverse(&ma.placement) else { continue };
            let mut common = (*ma).clone();
            common.name = "Clash".into();
            join_shape(&mut common.shape, BoolOp::Intersect, vec![Placed3d { shape: mb.shape.clone(), placement: inverse.mul(&mb.placement) }]);
            if check::model(&common).is_err() {
                continue;
            }
            let known = query::triangles(s, ma).is_some() && query::triangles(s, mb).is_some();
            let volume = query::solid_props(s, &common).map(|v| v.volume);
            if known && volume.is_none_or(|v| v <= 1e-12) {
                continue;
            }
            exact &= known;
            found.push(json!({ "a": ha.hex(), "b": hb.hex(), "names": [ma.name, mb.name], "volume": volume }));
            if create {
                made.push(common);
            }
        }
    }
    let message = match found.len() {
        0 => "No clashes: none of the solids overlap.".to_string(),
        n => {
            format!("{n} {} found{}.", if n == 1 { "clash" } else { "clashes" }, if exact { "" } else { ", judged by the outer boxes of the solids" })
        }
    };
    let mut handles = Vec::new();
    let space = s.space();
    for m in made {
        let common = s.current_common();
        handles.push(s.doc_mut()?.add(&space, common, EntityKind::Model3d(Box::new(m)))?.hex());
    }
    Ok(json!({ "clashes": found, "count": found.len(), "handles": handles, "compared": compared, "message": message }))
}

fn level_cut(a: &Map<String, Value>) -> bool {
    a.contains_key("z")
}
fn plan_cut(a: &Map<String, Value>) -> bool {
    !level_cut(a)
}
const SLICE: Guide = guide(
    "slice",
    &[
        objects("Select solids to slice"),
        Q::If { when: plan_cut, ask: &point("from", "Specify start point of the cutting line") },
        Q::If { when: plan_cut, ask: &point_from("to", "Specify second point of the cutting line", "from") },
        Q::If {
            when: plan_cut,
            ask: &Q::Point { key: "side", msg: "Pick the side to keep, or press Enter to keep both", from: None, optional: true },
        },
        Q::If {
            when: level_cut,
            ask: &Q::Choice { key: "keep", msg: "Which part to keep?", options: &[("Both", "both"), ("Above", "above"), ("bElow", "below")] },
        },
    ],
)
.options(&[("Level", Q::Num { key: "z", msg: "Specify the level of a horizontal cut", def: Def::None })]);
const INTERFERE: Guide =
    guide("interfere", &[objects("Select solids to compare"), Q::YesNo { key: "create", msg: "Create solids where they overlap?", default: false }]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("slice", "Slice", run_slice)
            .menu(&["3D", "Edit", "Slice"])
            .alias(&["sl"])
            .params(
                "{handles?, from: [x, y], to: [x, y] (vertical cut) | z (level cut) | plane: xy|xz|yz, at: [x, y, z] | normal: [x, y, z], at, keep? (both|left|right|above|below) | side?: [x, y]}",
            )
            .interactive(|_| guide::run(&SLICE)),
        CommandSpec::new("interfere", "Check Clashes", run_interfere)
            .menu(&["3D", "Edit", "Check Clashes"])
            .alias(&["inf"])
            .params("{handles? (else the selection, else everything visible), create? (make the overlapping solids)} → {clashes: [{a, b, names, volume}], count, handles}")
            .interactive(|_| guide::run(&INTERFERE)),
    ]
}
#[cfg(test)]
mod tests {
    use bidcad_geom::Vec2;

    use super::*;

    /// Which side of a vertical cut a point is on.
    fn left_of(a: Vec2, b: Vec2, p: Vec2) -> bool {
        (b - a).cross(p - a) > 0.0
    }

    #[test]
    fn the_front_of_a_cut_is_its_left() {
        let (a, b) = (Vec2::new(0.0, 0.0), Vec2::new(4.0, 1.0));
        let cut = plane("slice", &json!({ "from": [a.x, a.y], "to": [b.x, b.y] })).unwrap();
        for q in [Vec2::new(1.0, 3.0), Vec2::new(1.0, -3.0)] {
            assert_eq!((q.to3(0.0) - cut.at).dot(cut.normal) > 0.0, left_of(a, b, q));
        }
    }

    #[test]
    fn repeated_joins_do_not_nest() {
        let mut s = Shape3d::Sphere { radius: 1.0 };
        for _ in 0..50 {
            join_shape(&mut s, BoolOp::Union, vec![Placed3d::default()]);
        }
        assert_eq!(depth(&s), 1);
        join_shape(&mut s, BoolOp::Subtract, vec![Placed3d::default()]);
        assert_eq!(depth(&s), 2);
    }
}
