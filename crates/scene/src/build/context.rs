//! What objects of one container (model space, or a block) mean to each other: which walls meet,
//! which walls stand under a roof, and which pipes and ducts join.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_doc::{Drawing, EntityKind, EntityStore, Handle, Layer, Model3d, Shape3d};
use bidcad_geom::{Mat3, Mat4, Vec2, Vec3};

use super::fittings::{self, Fitting, RunLine};
use super::joints::{Ends, WallLine, resolve};
use super::roof::{Form, Gable};
use super::shape::Eval;
use super::{Cache, mat, wall};

/// A roof over a wall that is too high for it.
#[derive(Clone)]
pub(crate) struct Over {
    pub form: Arc<Form>,
    /// Definition of the roof, to recognise it later.
    pub shape: Shape3d,
    /// Coordinates of the roof to those of the wall, metres.
    pub place: Mat4,
}

/// What the evaluation of one object needs from its neighbours.
#[derive(Clone, Default)]
pub(crate) struct Around {
    pub ends: Option<Ends>,
    pub over: Vec<Over>,
    pub gables: Option<Vec<Gable>>,
    /// Material of the walls under a roof, for its gables.
    pub gable_material: String,
    /// Fittings to other runs, in the coordinates of this one in metres.
    pub fittings: Vec<Fitting>,
}

pub(crate) type Context = BTreeMap<Handle, Around>;

/// An upright placement: plan part (metres, keeps lengths), level and scale.
pub(crate) struct Upright {
    pub plan: Mat3,
    pub z: f64,
    pub scale: f64,
}

/// `None` when the object is tilted or stretched unevenly. `k`: metres per unit of the container.
pub(crate) fn upright(m: &Mat4, k: f64) -> Option<Upright> {
    if !mat::is_usable(m) {
        return None;
    }
    let [x, y, z] = mat::columns(m);
    let s = z.z;
    let eps = 1e-6 * s.abs();
    let level = x.z.abs() < eps && y.z.abs() < eps && z.x.abs() < eps && z.y.abs() < eps;
    let even = (x.len() - s).abs() < eps && (y.len() - s).abs() < eps && x.dot(y).abs() < eps * s.abs();
    if !(s > 0.0 && level && even) {
        return None;
    }
    let o = mat::origin(m) * k;
    let i = 1.0 / s;
    let plan = Mat3 { a: x.x * i, b: x.y * i, c: y.x * i, d: y.y * i, e: o.x, f: o.y };
    Some(Upright { plan, z: o.z, scale: super::tidy(s) })
}

/// Material key of `info` that keeps a wall from being cut by roofs.
const KEEP: &str = "roofCut";

struct Wall<'a> {
    handle: Handle,
    model: &'a Model3d,
    at: Upright,
}

/// An upright wall and its line in the plan of the container, metres.
pub(crate) fn standing(m: &Model3d, k: f64) -> Option<(Upright, WallLine)> {
    let at = upright(&m.placement, k)?;
    let mut l = wall::line(&m.shape, k * at.scale).ok()?;
    l.curves.iter_mut().for_each(|c| *c = c.transformed(&at.plan));
    if at.plan.is_mirroring() {
        (l.left, l.right) = (-l.right, -l.left);
    }
    l.z = (at.z, at.z + l.z.1);
    Some((at, l))
}

/// How walls meet, each in its own coordinates. `None`: like a wall by itself.
pub(crate) fn ends_of<'a>(lines: &[WallLine], places: impl Iterator<Item = &'a Upright>) -> Vec<Option<Ends>> {
    let own = |((mut e, l), at): ((Ends, &WallLine), &Upright)| {
        let back = at.plan.inverse()?;
        // A wall that meets no other is the same wherever it stands.
        let alone = e.cuts.is_empty() && e.extra.is_empty() && resolve(std::slice::from_ref(l)).first() == Some(&e);
        e.transform(&back);
        (!alone).then_some(e)
    };
    resolve(lines).into_iter().zip(lines).zip(places).map(own).collect()
}

/// Studies the visible walls, roofs and runs of a container. `k`: metres per unit in it.
pub(crate) fn study(d: &Drawing, store: &EntityStore, k: f64, tol: f64, cache: &mut Cache) -> Context {
    let mut out = Context::new();
    let mut walls: Vec<Wall> = Vec::new();
    let mut lines: Vec<WallLine> = Vec::new();
    let mut roofs: Vec<(Handle, &Model3d, Upright)> = Vec::new();
    let mut runs: Vec<(Handle, Mat4, RunLine)> = Vec::new();
    for e in store.iter() {
        let EntityKind::Model3d(m) = &e.kind else { continue };
        if !matches!(m.shape, Shape3d::Wall { .. } | Shape3d::Roof { .. } | Shape3d::Run { .. })
            || !e.common.visible
            || d.is_hidden_object(e.handle)
            || !d.layer(&e.common.layer).is_none_or(Layer::visible)
        {
            continue;
        }
        if let Shape3d::Run { path, size, .. } = &m.shape {
            runs.extend(rigid(&m.placement, k).and_then(|(at, s)| {
                let path: Vec<Vec3> = path.iter().map(|p| at.apply(*p * (k * s))).collect();
                let ok = path.iter().all(|p| p.is_finite()) && size.is_finite();
                ok.then_some((e.handle, at, RunLine { path, size: *size * (k * s), system: m.category }))
            }));
            continue;
        }
        if let Shape3d::Roof { .. } = m.shape {
            roofs.extend(upright(&m.placement, k).map(|at| (e.handle, &**m, at)));
            continue;
        }
        let Some((at, l)) = standing(m, k) else { continue };
        lines.push(l);
        walls.push(Wall { handle: e.handle, model: m, at });
    }
    let (names, runs): (Vec<_>, Vec<_>) = runs.into_iter().map(|(h, at, r)| ((h, at), r)).unzip();
    for ((h, at), list) in names.iter().zip(fittings::resolve(&runs)) {
        let Some(back) = mat::inverse(at).filter(|_| !list.is_empty()) else { continue };
        let own = |f: Fitting| Fitting { arms: f.arms.iter().map(|a| a.moved(&back)).collect(), host: f.host.map(|a| a.moved(&back)) };
        out.insert(*h, Around { fittings: list.into_iter().map(own).collect(), ..Around::default() });
    }
    for (w, ends) in walls.iter().zip(ends_of(&lines, walls.iter().map(|w| &w.at))) {
        out.insert(w.handle, Around { ends, ..Around::default() });
    }
    for (h, m, at) in &roofs {
        let Ok(form) = cache.form(&m.shape, k * at.scale, tol) else { continue };
        if !form.is_sloping() {
            continue;
        }
        let Some(back) = at.plan.inverse() else { continue };
        let mut gables: Vec<Gable> = Vec::new();
        let mut material = String::new();
        let (lo, hi) = form.eaves.bounds();
        // Walls of other houses are far away.
        let away = |l: &WallLine| {
            let thick = l.left.abs() + l.right.abs() + 0.5;
            l.curves.iter().all(|c| {
                let (p, r) = (back.apply(c.at(c.len() / 2.0)), c.len() / 2.0 + thick);
                p.x + r < lo.x || p.y + r < lo.y || p.x - r > hi.x || p.y - r > hi.y
            })
        };
        for (w, l) in walls.iter().zip(&lines).filter(|(_, l)| !away(l)) {
            // The wall in the coordinates of the roof.
            let own: Vec<_> = l.curves.iter().map(|c| c.transformed(&back)).collect();
            let (top, foot) = (l.z.1 - at.z, l.z.0 - at.z);
            let thick = l.left - l.right;
            let (mut lowest, mut cut, mut under) = (f64::INFINITY, false, false);
            for c in &own {
                let n = ((c.len() / 0.4).ceil() as usize).clamp(1, 60);
                let flip = if back.is_mirroring() { -1.0 } else { 1.0 };
                for i in 0..=n {
                    let s = c.len() * i as f64 / n as f64;
                    for side in [l.left, l.right] {
                        if let Some(z) = form.underside(c.beside(s, side * flip)) {
                            under = true;
                            lowest = lowest.min(z);
                            cut |= top > z + 0.001;
                        }
                    }
                }
            }
            if !under || foot > lowest - 0.3 {
                continue;
            }
            if cut && top < form.top() + 1.5 && !matches!(w.model.info.get(KEEP).map(String::as_str), Some("no" | "false" | "0")) {
                // Roof to container to wall.
                let place = lift(&w.at).and_then(|m| mat::inverse(&m)).map(|b| lift(at).map(|r| b.mul(&r)));
                if let (Some(Some(place)), Some(a)) = (place, out.get_mut(&w.handle)) {
                    a.over.push(Over { form: form.clone(), shape: m.shape.clone(), place });
                }
            }
            let ring = form.walls.outer();
            for (side, (a, b)) in ring.iter().zip(ring.iter().cycle().skip(1)).enumerate() {
                let (mid, dir) = (a.mid(*b), (*b - *a).normalized());
                let along = own.iter().any(|c| {
                    let s = c.station(mid);
                    s > -0.1 && s < c.len() + 0.1 && c.dir(s).cross(dir).abs() < 0.05 && c.at(s).dist(mid) < thick + 0.2
                });
                if along {
                    let g = Gable { side, top, thickness: thick };
                    match gables.iter_mut().find(|g| g.side == side) {
                        Some(o) if o.top >= g.top => {}
                        Some(o) => *o = g,
                        None => gables.push(g),
                    }
                    if material.is_empty() {
                        material.clone_from(&w.model.material);
                    }
                }
            }
        }
        out.insert(*h, Around { gables: Some(gables), gable_material: material, ..Around::default() });
    }
    out
}

/// A placement that keeps the shape: turn and place in metres, and scale.
fn rigid(m: &Mat4, k: f64) -> Option<(Mat4, f64)> {
    let s = super::even_scale(m)?;
    let [x, y, z] = mat::columns(m);
    let eps = s * 1e-6;
    let even =
        [x, y, z].iter().all(|v| (v.len() - s).abs() < eps) && x.dot(y).abs() < eps * s && y.dot(z).abs() < eps * s && z.dot(x).abs() < eps * s;
    let i = 1.0 / s;
    (even && mat::det(m) > 0.0).then(|| (mat::basis(x * i, y * i, z * i, mat::origin(m) * k), s))
}

fn lift(at: &Upright) -> Option<Mat4> {
    let mut m = Mat4::from_mat3(&at.plan);
    m.m[2][3] = at.z;
    mat::is_usable(&m).then_some(m)
}

impl Around {
    pub fn eval(&self, k: f64, tol: f64, pattern: Option<f64>) -> Eval<'_> {
        Eval { k, tol, joints: self.ends.as_ref(), gables: self.gables.as_deref(), pattern, fittings: &self.fittings, pieces: None }
    }
}

impl Form {
    /// Height of the underside over a point of the plan, or `None` beside the roof.
    pub fn underside(&self, p: Vec2) -> Option<f64> {
        let mut best: Option<f64> = None;
        for [a, b, c] in self.faces() {
            let (u, v, q) = ((*b - *a).xy(), (*c - *a).xy(), p - a.xy());
            let area = u.cross(v);
            let (s, t) = (q.cross(v) / area, u.cross(q) / area);
            if s >= -1e-9 && t >= -1e-9 && s + t <= 1.0 + 1e-9 {
                let z = a.z + (b.z - a.z) * s + (c.z - a.z) * t - self.drop;
                best = Some(best.map_or(z, |b| b.max(z)));
            }
        }
        best
    }

    pub fn top(&self) -> f64 {
        self.faces().iter().flatten().map(|p: &Vec3| p.z).fold(f64::NEG_INFINITY, f64::max)
    }
}
