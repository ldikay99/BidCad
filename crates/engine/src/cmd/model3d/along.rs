//! What goes along when things are moved by hand: walls joined to a wall keep their corner, what
//! stands on a table stays on it, and what hangs on a wall stays there.
//!
//! The view asks the same question while somebody pulls ([`along`]) and draws the answer by
//! matrices; the command then does it once.

use std::collections::BTreeSet;

use bidcad_doc::{Category3d, Drawing, EntityKind, Handle, Model3d, Shape3d};
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_pick::outline;
use bidcad_pick::wallpath::{WallPath, faces};

use super::{plan, xf};

/// How near two things touch, metres.
const TOUCH: f64 = 0.02;
/// How far apart the feet of two joined walls may be, metres.
const SAME_LEVEL: f64 = 0.3;
/// Most things looked at, and most that go along.
const MOST: usize = 20_000;
const MOST_ALONG: usize = 500;

/// An end of a wall that is joined to one that moves.
#[derive(Clone, Debug, PartialEq)]
struct End {
    wall: Handle,
    /// The first point of its path, or the last.
    first: bool,
    /// It meets the other wall between its corners, that goes this way: only what is across counts.
    beside: Option<Vec2>,
}

/// What goes along with things that are moved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Along {
    /// They go the whole way.
    pub whole: Vec<Handle>,
    ends: Vec<End>,
}

fn model(d: &Drawing, h: Handle) -> Option<&Model3d> {
    match &d.entity(h)?.kind {
        EntityKind::Model3d(m) => Some(m),
        _ => None,
    }
}

/// The corners of a straight wall's middle line in the drawing, half its thickness and its foot.
fn line_of(m: &Model3d) -> Option<(Vec<Vec2>, f64, f64)> {
    let Shape3d::Wall { path, closed: false, thickness, side, .. } = &m.shape else { return None };
    if !outline::upright(&m.placement) || path.len() < 2 {
        return None;
    }
    let (l, r) = faces(*side, *thickness);
    let w = WallPath::new(path, false);
    let mut out = Vec::new();
    for (i, v) in path.iter().enumerate() {
        // The middle between the faces, square to the stretch that begins or ends there.
        let s = w.segments.get(i.min(w.segments.len().saturating_sub(1)))?;
        let t = s.tangent(if i < w.segments.len() { 0.0 } else { 1.0 }).normalized();
        let q = v.p + Vec2::new(-t.y, t.x) * ((l + r) / 2.0);
        out.push(m.placement.apply(q.to3(0.0)).xy());
    }
    Some((out, thickness / 2.0, m.placement.apply(Vec3::ZERO).z))
}

/// How far a point is from a stretch, and where on it: 0 to 1.
fn off(p: Vec2, a: Vec2, b: Vec2) -> (f64, f64) {
    let d = b - a;
    let t = ((p - a).dot(d) / d.dot(d).max(1e-300)).clamp(0.0, 1.0);
    (p.dist(a + d * t), t)
}

/// The box of an object along its own directions, on the floor plan: middle, direction, half its size.
fn foot(m: &Model3d) -> (Vec2, Vec2, Vec2) {
    let (lo, hi) = outline::box_of(m);
    let whole = ((lo.xy() + hi.xy()) * 0.5, Vec2::new(1.0, 0.0), (hi.xy() - lo.xy()) * 0.5);
    let Some((a, b)) = outline::local_box(&m.shape, 0).filter(|_| outline::upright(&m.placement)) else { return whole };
    let [x, y, ..] = xf::axes(&m.placement);
    if x.xy().len() < 1e-12 {
        return whole;
    }
    let half = Vec2::new((b.x - a.x) * x.len(), (b.y - a.y) * y.len()) * 0.5;
    (m.placement.apply((a + b) * 0.5).xy(), x.xy() * (1.0 / x.xy().len()), half)
}

fn within(p: Vec2, (mid, u, half): (Vec2, Vec2, Vec2), more: f64) -> bool {
    let q = p - mid;
    q.dot(u).abs() <= half.x + more && q.dot(Vec2::new(-u.y, u.x)).abs() <= half.y + more
}

/// Something that can stand on or hang at something else.
fn loose(m: &Model3d) -> bool {
    !matches!(m.shape, Shape3d::Wall { .. } | Shape3d::Camera { .. } | Shape3d::Tour { .. })
        && !matches!(m.category, Category3d::Floor | Category3d::Ceiling | Category3d::Roof | Category3d::Site | Category3d::Wall)
}

/// Whether `m` stands on `under` or hangs on it, a wall. `metre`: drawing units in a metre.
fn rests(m: &Model3d, under: &Model3d, metre: f64) -> bool {
    let near = TOUCH * metre;
    let ((lo, hi), (ulo, uhi)) = (outline::box_of(m), outline::box_of(under));
    if let Some((line, half, _)) = line_of(under) {
        // What stands on the floor beside a wall is only near it.
        let hangs = lo.z > ulo.z + 0.05 * metre && lo.z < uhi.z;
        let (mid, u, size) = foot(m);
        return hangs
            && line.iter().zip(line.iter().skip(1)).any(|(a, b)| {
                let d = (*b - *a).normalized();
                let across = Vec2::new(-d.y, d.x);
                let deep = (size.x * u.dot(across)).abs() + (size.y * Vec2::new(-u.y, u.x).dot(across)).abs();
                let (far, t) = off(mid, *a, *b);
                (0.0..=1.0).contains(&t) && far <= half + deep + near
            });
    }
    loose(under) && (lo.z - uhi.z).abs() <= near && hi.z > uhi.z && within(((lo + hi) * 0.5).xy(), foot(under), near)
}

/// What goes along with `moved`.
pub fn along(d: &Drawing, moved: &[Handle]) -> Along {
    let metre = 1.0 / bidcad_scene::metres_per_unit(d);
    let mut out = Along::default();
    let mut gone: BTreeSet<Handle> = moved.iter().copied().collect();
    let all: Vec<(Handle, &Model3d)> = d
        .model
        .iter()
        .filter(|e| d.is_visible(e) && !d.layer(&e.common.layer).is_some_and(|l| l.locked))
        .filter_map(|e| if let EntityKind::Model3d(m) = &e.kind { Some((e.handle, &**m)) } else { None })
        .take(MOST)
        .collect();
    let mut last: Vec<Handle> = moved.iter().copied().take(MOST_ALONG).collect();
    // A vase on a tray on a table.
    for _ in 0..4 {
        let under: Vec<&Model3d> = last.iter().filter_map(|h| model(d, *h)).filter(|m| loose(m) || line_of(m).is_some()).collect();
        let next: Vec<Handle> = if under.is_empty() {
            Vec::new()
        } else {
            all.iter().filter(|(h, m)| !gone.contains(h) && loose(m) && under.iter().any(|u| rests(m, u, metre))).map(|q| q.0).collect()
        };
        gone.extend(next.iter().copied());
        out.whole.extend(next.iter().copied());
        if next.is_empty() || out.whole.len() > MOST_ALONG {
            break;
        }
        last = next;
    }
    for (line, half, z) in moved.iter().filter_map(|h| line_of(model(d, *h)?)) {
        for (h, m) in all.iter().filter(|q| !gone.contains(&q.0)) {
            let Some((other, thick, _)) = line_of(m).filter(|o| (o.2 - z).abs() <= SAME_LEVEL * metre) else { continue };
            for (first, p) in [(true, other.first()), (false, other.last())] {
                let Some(p) = p else { continue };
                let near = half.max(thick) * 1.5 + TOUCH * metre;
                let corner = [line.first(), line.last()].into_iter().flatten().any(|c| c.dist(*p) <= near);
                let beside = line
                    .iter()
                    .zip(line.iter().skip(1))
                    .find(|(a, b)| off(*p, **a, **b).0 <= half + TOUCH * metre)
                    .map(|(a, b)| (*b - *a).normalized());
                let known = out.ends.iter().any(|e| e.wall == *h && e.first == first);
                if (corner || beside.is_some()) && !known && out.ends.len() < MOST_ALONG {
                    out.ends.push(End { wall: *h, first, beside: beside.filter(|_| !corner) });
                }
            }
        }
    }
    out
}

/// The direction of the wall an object hangs on.
pub fn hangs_on(d: &Drawing, h: Handle) -> Option<Vec2> {
    let metre = 1.0 / bidcad_scene::metres_per_unit(d);
    let m = model(d, h).filter(|m| loose(m))?;
    let walls =
        d.model.iter().filter(|e| d.is_visible(e)).take(MOST).filter_map(|e| if let EntityKind::Model3d(w) = &e.kind { Some(&**w) } else { None });
    let mid = foot(m).0;
    let on = |w: &Model3d| {
        let (line, ..) = line_of(w)?;
        let (a, b) = line.iter().zip(line.iter().skip(1)).min_by(|p, q| off(mid, *p.0, *p.1).0.total_cmp(&off(mid, *q.0, *q.1).0))?;
        let v = (*b - *a).normalized();
        (v.len() > 0.5).then_some(v)
    };
    walls.filter(|w| matches!(w.shape, Shape3d::Wall { .. }) && rests(m, w, metre)).find_map(on)
}

impl Along {
    /// The walls whose ends may come along.
    pub fn walls(&self) -> Vec<Handle> {
        let mut out: Vec<Handle> = self.ends.iter().map(|e| e.wall).collect();
        out.dedup();
        out
    }

    /// How the ends of each joined wall move when the others move by `by` (drawing units).
    fn shifts(&self, by: Vec3) -> Vec<(Handle, [Vec2; 2])> {
        let mut out: Vec<(Handle, [Vec2; 2])> = Vec::new();
        for e in &self.ends {
            let v = by.xy();
            let v = e.beside.map_or(v, |u| v - u * v.dot(u));
            let i = match out.iter().position(|q| q.0 == e.wall) {
                Some(i) => i,
                None => {
                    out.push((e.wall, [Vec2::ZERO; 2]));
                    out.len() - 1
                }
            };
            if let Some((_, [a, b])) = out.get_mut(i) {
                *(if e.first { a } else { b }) = v;
            }
        }
        out.retain(|q| q.1.iter().any(|v| v.len() > 1e-12));
        out
    }

    /// The joined walls: how far their first and last end go, and where these are.
    pub(crate) fn moves(&self, d: &Drawing, by: Vec3) -> Vec<(Handle, [Vec2; 2], [Vec2; 2])> {
        let ends = |h: Handle| {
            let (l, ..) = line_of(model(d, h)?)?;
            Some([*l.first()?, *l.last()?])
        };
        self.shifts(by).into_iter().filter_map(|(h, v)| Some((h, v, ends(h)?))).collect()
    }

    /// Where moved walls are, as bands: from, to, half as wide, and how far beyond the ends.
    pub(crate) fn bands(&self, d: &Drawing, moved: &[Handle]) -> Vec<(Vec2, Vec2, f64, f64)> {
        let near = TOUCH / bidcad_scene::metres_per_unit(d);
        let wide = self.ends.iter().filter_map(|e| line_of(model(d, e.wall)?)).map(|l| l.1).fold(0.0, f64::max);
        let of = |h: &Handle| line_of(model(d, *h)?);
        let mut out = Vec::new();
        for (line, half, _) in moved.iter().filter_map(of) {
            out.extend(line.iter().zip(line.iter().skip(1)).map(|(a, b)| (*a, *b, half + near, 2.0 * wide + near)));
        }
        out
    }

    /// Something is joined to a wall that moves.
    pub(crate) fn has_corners(&self, s: &crate::Session, h: Handle) -> bool {
        !self.ends.is_empty() && s.doc().ok().and_then(|d| line_of(model(d, h)?)).is_some()
    }

    /// The joined walls as they are drawn meanwhile: stretched. Only those of one stretch.
    pub fn stretched(&self, d: &Drawing, by: Vec3) -> Vec<(Handle, Mat4)> {
        let one = |(h, [a, b]): (Handle, [Vec2; 2])| {
            let m = model(d, h)?;
            let Shape3d::Wall { path, .. } = &m.shape else { return None };
            let [p, q] = path.as_slice() else { return None };
            let at = |v: Vec2| m.placement.apply(v.to3(0.0)).xy();
            let (p, q) = (at(p.p), at(q.p));
            let l = q - p;
            if l.len() < 1e-9 {
                return None;
            }
            // Every point goes the part of the way that its place between the two ends asks for.
            let (u, k) = (l * (1.0 / l.dot(l)), b - a);
            let mut t = Mat4::IDENTITY;
            let from = a - k * u.dot(p);
            t.m[0] = [1.0 + k.x * u.x, k.x * u.y, 0.0, from.x];
            t.m[1] = [k.y * u.x, 1.0 + k.y * u.y, 0.0, from.y];
            Some((h, t))
        };
        self.shifts(by).into_iter().filter_map(one).collect()
    }

    /// The joined walls as they are afterwards. The error: why one cannot be.
    pub fn joined(&self, d: &Drawing, by: Vec3) -> Result<Vec<(Handle, Model3d)>, String> {
        let mut out = Vec::new();
        for (h, [a, b]) in self.shifts(by) {
            let Some(mut m) = model(d, h).cloned() else { continue };
            let last = if let Shape3d::Wall { path, .. } = &m.shape { path.len().saturating_sub(1) } else { continue };
            for (i, v) in [(0, a), (last, b)].into_iter().filter(|q| q.1.len() > 1e-12) {
                let grip = plan::grips(&m).into_iter().enumerate().find(|(_, (_, g))| *g == plan::Grip3d::Vertex(i));
                // Doors and windows stay where they are in the building.
                m = grip.and_then(|(g, (at, _))| plan::drag_grip(&m, g, at + v)).ok_or_else(|| {
                    let n = m.name.trim();
                    let who = if n.is_empty() { "A wall joined to it".to_string() } else { format!("The wall joined to it, {n},") };
                    format!("{who} would be too short for its doors and windows.")
                })?;
            }
            out.push((h, m));
        }
        Ok(out)
    }
}
