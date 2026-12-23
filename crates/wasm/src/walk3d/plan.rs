//! The storeys of a model, and one of them as a small plan.

use bidcad_engine::doc::{Drawing, Shape3d, StairKind};
use bidcad_engine::geom::{Vec2, Vec3};
use bidcad_protocol as p;

use super::{models, outline, rooms};
use crate::view3d::Host3d;

/// Floors closer than this are of one storey, metres.
const STOREY: f64 = 1.8;
/// A plan of a large model shows this much around the camera, metres.
const AROUND: f64 = 40.0;
/// Around the rooms this much shows of what is outside, like the wall of a garden, metres.
const OUTSIDE: f64 = 3.0;
/// Walls are cut at this height over the floor, metres.
const CUT: f64 = 1.1;

/// A storey: its name, and the height of its floor in metres.
pub(crate) type Storey = (String, f64);

/// The storeys that have rooms, the lowest first.
pub(super) fn storeys(d: &Drawing, metres: f64) -> Vec<Storey> {
    let mut floors: Vec<f64> = rooms(d, metres).iter().map(|r| r.z).collect();
    floors.sort_by(f64::total_cmp);
    let mut named: Vec<Storey> = d
        .scene3d
        .levels
        .iter()
        .map(|l| (l.name.chars().take(80).collect::<String>(), l.elevation * metres))
        .filter(|l| l.1.is_finite() && floors.iter().any(|z| (z - l.1).abs() < 0.6))
        .collect();
    named.sort_by(|a, b| a.1.total_cmp(&b.1));
    named.dedup_by(|a, b| (a.1 - b.1).abs() < 0.6);
    // Storeys nobody named.
    for z in floors {
        if named.iter().all(|l| (z - l.1).abs() > STOREY) {
            named.push((String::new(), z));
        }
    }
    named.sort_by(|a, b| a.1.total_cmp(&b.1));
    named
}

/// The storey of somebody whose feet are at height `z`.
pub(super) fn storey_at(list: &[Storey], z: f64) -> usize {
    list.iter().rposition(|l| l.1 <= z + 0.7).unwrap_or(0)
}

impl Host3d {
    /// `view3d.plan`.
    pub fn plan(&self, d: &Drawing) -> p::Plan3d {
        let k = self.metres;
        let list = storeys(d, k);
        let eye = self.eye_soon();
        let feet = eye.z - self.walk.eyes;
        let z = list.get(storey_at(&list, feet)).map_or(if self.walking { feet } else { 0.0 }, |l| l.1);
        let large = self.view.bounds().is_some_and(|(lo, hi)| (hi - lo).xy().x.max((hi - lo).xy().y) > AROUND * 2.0);
        let near = |q: Vec2| !large || (q - eye.xy()).len() < AROUND;
        let area = |name: String, o: &[Vec2]| p::Plan3dArea { name, outline: o.iter().flat_map(|q| [q.x / k, q.y / k]).collect() };
        let mut out = p::Plan3d { z: z / k, ..p::Plan3d::default() };
        let mut corners: Vec<Vec2> = Vec::new();
        let mut inside = 0;
        for r in rooms(d, k) {
            if (r.z - z).abs() < 0.6 && r.outline.iter().any(|q| near(*q)) {
                corners.extend(&r.outline);
                inside = corners.len();
                out.rooms.push(area(r.name, &r.outline));
            }
        }
        for (handle, m) in models(d) {
            let (foot, scale) = (m.placement.apply(Vec3::ZERO).z * k, k);
            match &m.shape {
                Shape3d::Wall { path, closed, thickness, height, openings, .. } => {
                    if !(foot..=foot + height * k).contains(&(z + CUT)) {
                        continue;
                    }
                    let line = outline(path, m, k);
                    let ends = line.iter().skip(1).chain(if *closed { line.first() } else { None });
                    let mut run = 0.0;
                    for (a, b) in line.iter().zip(ends) {
                        let l = a.dist(*b);
                        let (from, to) = (run, run + l);
                        run = to;
                        if l < 1e-6 || !(near(*a) || near(*b)) {
                            continue;
                        }
                        let mut gaps: Vec<(f64, f64)> = openings
                            .iter()
                            .filter(|o| !o.kind.is_window() && o.sill * k <= super::STEP_OVER)
                            .map(|o| ((o.offset * k).max(from), ((o.offset + o.width) * k).min(to)))
                            .filter(|g| g.1 > g.0)
                            .collect();
                        gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
                        gaps.push((to, to));
                        let mut at = from;
                        for g in gaps {
                            if g.0 - at > 0.02 && out.walls.len() < p::MAX_PLAN_3D {
                                let (s, t) = (*a + (*b - *a) * ((at - from) / l), *a + (*b - *a) * ((g.0 - from) / l));
                                corners.extend([s, t]);
                                out.walls.push([s.x / k, s.y / k, t.x / k, t.y / k, *thickness]);
                            }
                            at = at.max(g.1);
                        }
                    }
                }
                Shape3d::Stair { kind, width, run, height, .. } => {
                    let ends = [foot, foot + height * scale];
                    if !ends.iter().any(|e| (e - z).abs() < 0.6) {
                        continue;
                    }
                    let corner = |x: f64, y: f64| (m.placement.apply(Vec3::new(x, y, 0.0)) * k).xy();
                    let o = match (kind, self.view.bounds_of(&[handle])) {
                        (StairKind::Straight, _) => vec![corner(0.0, 0.0), corner(*width, 0.0), corner(*width, *run), corner(0.0, *run)],
                        (_, Some((lo, hi))) => vec![lo.xy(), Vec2::new(hi.x, lo.y), hi.xy(), Vec2::new(lo.x, hi.y)],
                        _ => continue,
                    };
                    if o.iter().all(|q| q.is_finite()) && o.iter().any(|q| near(*q)) {
                        out.stairs.push(area(String::new(), &o));
                    }
                }
                _ => {}
            }
        }
        out.rooms.truncate(p::MAX_PLAN_3D);
        out.stairs.truncate(p::MAX_PLAN_3D);
        if large || corners.is_empty() {
            let r = Vec2::new(1.0, 1.0) * if large { AROUND } else { 10.0 };
            corners = vec![eye.xy() - r, eye.xy() + r];
            inside = 0;
        }
        let lower = |a: Vec2, b: &Vec2| Vec2::new(a.x.min(b.x), a.y.min(b.y));
        let upper = |a: Vec2, b: &Vec2| Vec2::new(a.x.max(b.x), a.y.max(b.y));
        let bounds = |q: &[Vec2]| {
            let far = Vec2::new(f64::INFINITY, f64::INFINITY);
            (q.iter().fold(far, lower), q.iter().fold(-far, upper))
        };
        let (mut low, mut high) = bounds(&corners);
        if let Some(rooms) = corners.get(..inside).filter(|r| !r.is_empty()) {
            // The rooms large enough to click in, and whoever walks outside of them.
            let ((a, b), r) = (bounds(rooms), Vec2::new(OUTSIDE, OUTSIDE));
            let (a, b) = (lower(a, &eye.xy()) - r, upper(b, &eye.xy()) + r);
            (low, high) = (upper(low, &a), lower(high, &b));
        }
        (out.min, out.max) = ([low.x / k, low.y / k], [high.x / k, high.y / k]);
        out
    }
}
