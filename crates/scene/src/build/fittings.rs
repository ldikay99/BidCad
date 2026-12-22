//! Where separate pipes or ducts meet: couplings, elbows, tees and collars. The largest run of a
//! junction carries the fitting, so nothing is made twice.

use bidcad_doc::Category3d;
use bidcad_geom::{BoxTree, Vec2, Vec3};

use super::body::{Body, Finish, Part, make};
use super::mat;
use super::run::{CABLE, Leg, frames, legs};

/// A run in metres, in the coordinates of its container.
pub(crate) struct RunLine {
    pub path: Vec<Vec3>,
    pub size: Vec2,
    /// Runs of different systems do not join.
    pub system: Category3d,
}

/// The end of a run at a junction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Arm {
    pub p: Vec3,
    /// Into the run.
    pub d: Vec3,
    /// Axes of the profile.
    pub x: Vec3,
    pub y: Vec3,
    pub size: Vec2,
    /// Length of the straight piece behind it.
    pub room: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fitting {
    /// The first one belongs to the run that carries the fitting.
    pub arms: Vec<Arm>,
    /// A run that passes by: a point of its axis, and its direction.
    pub host: Option<Arm>,
}

/// Ends drawn this far (metres) from where they should be still meet.
const GAP: f64 = 0.012;
/// Two directions closer than this (cosine) are in line.
const STRAIGHT: f64 = 0.998;
/// Fittings of ducts are this much larger than the duct.
const LIP: f64 = 0.003;

impl Arm {
    fn is_round(&self) -> bool {
        self.size.y <= 0.0
    }

    /// Largest distance of the surface from the axis, along the profile's axes.
    fn half(&self) -> f64 {
        self.size.x.max(self.size.y) / 2.0
    }

    fn slack(&self, o: &Arm) -> f64 {
        GAP + 0.3 * self.half().min(o.half())
    }

    /// Half the width of the profile in a direction.
    fn extent(&self, dir: Vec3) -> f64 {
        if self.is_round() {
            let along = self.d.dot(dir);
            self.size.x / 2.0 * (1.0 - along * along).max(0.0).sqrt()
        } else {
            self.x.dot(dir).abs() * self.size.x / 2.0 + self.y.dot(dir).abs() * self.size.y / 2.0
        }
    }

    /// The end stops at the surface of `o` and points to its axis at `q`.
    fn points_to(&self, q: Vec3, o: &Arm) -> bool {
        let v = q - self.p;
        v.cross(self.d).len() <= self.slack(o) && v.dot(self.d) < self.slack(o) && v.len() <= o.extent(self.d).max(o.half() * 0.5) + GAP * 2.0
    }

    fn meets(&self, o: &Arm) -> bool {
        (self.p - o.p).len() <= self.slack(o) || self.points_to(o.p, o) || o.points_to(self.p, self)
    }

    pub fn moved(&self, m: &bidcad_geom::Mat4) -> Arm {
        Arm { p: m.apply(self.p), d: mat::turn(m, self.d), x: mat::turn(m, self.x), y: mat::turn(m, self.y), ..*self }
    }
}

fn arm(l: &Leg, (x, y): (Vec3, Vec3), at_end: bool, size: Vec2) -> Arm {
    let (p, d) = if at_end { (l.b, -l.d) } else { (l.a, l.d) };
    Arm { p, d, x, y, size, room: l.len }
}

/// The fittings that each run carries.
pub(crate) fn resolve(runs: &[RunLine]) -> Vec<Vec<Fitting>> {
    let mut out = vec![Vec::new(); runs.len()];
    // Straight pieces, and which ends of runs they are.
    let mut ends: Vec<(usize, Arm)> = Vec::new();
    let mut pieces: Vec<(usize, Arm)> = Vec::new();
    for (i, r) in runs.iter().enumerate() {
        if r.size.x.max(r.size.y) < CABLE {
            continue;
        }
        let legs = legs(&r.path);
        let frames = frames(&legs);
        let last = legs.len().saturating_sub(1);
        for (j, (l, f)) in legs.iter().zip(&frames).enumerate() {
            if j == 0 {
                ends.push((i, arm(l, *f, false, r.size)));
            }
            if j == last {
                ends.push((i, arm(l, *f, true, r.size)));
            }
            pieces.push((i, arm(l, *f, false, r.size)));
        }
    }
    let system = |i: usize| runs.get(i).map(|r| r.system);
    let reach = |a: &Arm| a.half() * 1.5 + GAP * 3.0;
    let boxed = |a: Vec3, b: Vec3, r: f64, i: usize| {
        let (lo, hi) = (a.xy().min(b.xy()), a.xy().max(b.xy()));
        ([lo.x - r, lo.y - r], [hi.x + r, hi.y + r], i as u32)
    };
    let mut found: Vec<u32> = Vec::new();

    let mut group: Vec<usize> = (0..ends.len()).collect();
    let root = |group: &[usize], mut i: usize| {
        while let Some(p) = group.get(i).copied().filter(|p| *p != i) {
            i = p;
        }
        i
    };
    let near: Vec<_> = ends.iter().enumerate().map(|(i, (_, a))| boxed(a.p, a.p, reach(a), i)).collect();
    let tree = BoxTree::bulk_load(near.clone());
    for ((lo, hi, i), (r, a)) in near.iter().zip(&ends) {
        found.clear();
        tree.query_into(*lo, *hi, 0, &mut found);
        found.sort_unstable();
        for j in found.iter().filter(|j| *j > i) {
            let Some((s, b)) = ends.get(*j as usize) else { continue };
            if system(*r) == system(*s) && a.meets(b) {
                let (x, y) = (root(&group, *i as usize), root(&group, *j as usize));
                if let Some(g) = group.get_mut(x.max(y)) {
                    *g = x.min(y);
                }
            }
        }
    }

    let axes: Vec<_> = pieces.iter().enumerate().map(|(i, (_, a))| boxed(a.p, a.p + a.d * a.room, reach(a), i)).collect();
    let tree = BoxTree::bulk_load(axes);
    let mut order: Vec<(usize, usize)> = (0..ends.len()).map(|i| (root(&group, i), i)).collect();
    order.sort_unstable();
    for g in order.chunk_by(|a, b| a.0 == b.0) {
        let mut arms: Vec<(usize, Arm)> = g.iter().filter_map(|(_, i)| ends.get(*i).copied()).collect();
        // The largest first; runs drawn earlier before later ones.
        arms.sort_by(|a, b| b.1.half().total_cmp(&a.1.half()).then(a.0.cmp(&b.0)));
        let Some((owner, first)) = arms.first().copied() else { continue };
        let (lo, hi, _) = boxed(first.p, first.p, reach(&first), 0);
        found.clear();
        tree.query_into(lo, hi, 0, &mut found);
        found.sort_unstable();
        let host = found
            .iter()
            .filter_map(|i| pieces.get(*i as usize))
            .filter(|(i, _)| arms.iter().all(|a| a.0 != *i) && system(*i) == system(owner))
            .find_map(|(_, o)| {
                let s = (first.p - o.p).dot(o.d).clamp(0.0, o.room);
                let q = o.p + o.d * s;
                let on = (first.p - q).len() <= first.slack(o) || first.points_to(q, o);
                (on && first.d.dot(o.d).abs() < STRAIGHT).then_some(Arm { p: q, ..*o })
            });
        if (arms.len() > 1 || host.is_some())
            && let Some(list) = out.get_mut(owner)
        {
            list.push(Fitting { arms: arms.into_iter().map(|a| a.1).collect(), host });
        }
    }
    out
}

/// Radius of a fitting on a pipe, and half the length of its rim.
pub(crate) fn rim(r: f64) -> (f64, f64) {
    (r * 1.14 + 0.0015, (r * 0.55).clamp(0.004, 0.06))
}

/// Adds the fittings to the run that carries them.
pub(crate) fn add(b: &mut Body, list: &[Fitting], tol: f64) {
    if list.is_empty() {
        return;
    }
    let fitting = b.part(Part { crease: 0.9, ..Part::new("fitting", Finish::Object) });
    let flange = b.part(Part::new("flange", Finish::Object));
    for f in list {
        let Some(first) = f.arms.first() else { continue };
        let c = f.host.map_or(first.p, |h| h.p);
        let straight = f.host.is_none() && matches!(f.arms.as_slice(), [a, b] if a.d.dot(b.d) < -STRAIGHT);
        // How far an arm is inside the others.
        let depth = |i: usize, a: &Arm| {
            let others = f.arms.iter().enumerate().filter(|(j, o)| *j != i && o.d.dot(a.d).abs() < STRAIGHT).map(|(_, o)| o);
            others.chain(&f.host).map(|o| o.extent(a.d)).fold(0.0, f64::max)
        };
        let mut hub: f64 = 0.0;
        for (i, a) in f.arms.iter().enumerate() {
            let inside = depth(i, a);
            if a.is_round() {
                let (wide, half) = rim(a.size.x / 2.0);
                let sides = bidcad_mesh::circle_segments(wide, tol).clamp(12, 48);
                let length = (inside + half * if straight { 1.5 } else { 3.0 }).min(a.room * 0.48);
                b.add(make::rod(c, a.p + a.d * length, wide, sides), fitting);
                hub = hub.max(wide);
                continue;
            }
            let half = a.size * 0.5;
            let ring = |g: f64| {
                [
                    Vec2::new(-half.x - g, -half.y - g),
                    Vec2::new(half.x + g, -half.y - g),
                    Vec2::new(half.x + g, half.y + g),
                    Vec2::new(-half.x - g, half.y + g),
                ]
            };
            let bar = |from: Vec3, to: Vec3, g: f64| make::bar(from, to, a.x, a.y, &ring(g));
            if inside > 0.0 && f.host.is_none() && i == 0 {
                // The corner piece: a box around both ends.
                b.add(bar(c - a.d * (inside + LIP), c + a.d * (inside + LIP), LIP), fitting);
            } else if (a.p - c).len() > 1e-4 {
                b.add(bar(c, a.p + a.d * 0.01, LIP), fitting);
            }
            let at = c + a.d * (inside + LIP + 0.01);
            if inside < a.room * 0.48 || inside == 0.0 {
                b.add(bar(at - a.d * 0.01, at + a.d * 0.01, 0.025f64.min(a.size.x * 0.1)), flange);
            }
        }
        if hub > 0.0 && !straight {
            let ball = bidcad_mesh::sphere(hub, tol.max(hub * 0.01));
            if let Ok(mut ball) = ball {
                ball.points.iter_mut().for_each(|p| *p = *p + c);
                b.add(ball, fitting);
            }
        }
        if let Some(h) = f.host.filter(Arm::is_round) {
            let (wide, half) = rim(h.size.x / 2.0);
            let side = f.arms.iter().map(|a| a.half()).fold(0.0, f64::max) + half * 2.0;
            b.add(make::rod(h.p - h.d * side, h.p + h.d * side, wide, bidcad_mesh::circle_segments(wide, tol).clamp(12, 48)), fitting);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(p: &[(f64, f64, f64)], size: (f64, f64)) -> RunLine {
        RunLine { path: p.iter().map(|(x, y, z)| Vec3::new(*x, *y, *z)).collect(), size: Vec2::new(size.0, size.1), system: Category3d::Drainage }
    }

    #[test]
    fn ends_find_each_other() {
        let pipe = (0.1, 0.0);
        let r = resolve(&[
            run(&[(0., 0., 0.), (2., 0., 0.)], pipe),
            run(&[(2., 0., 0.), (4., 0., 0.)], pipe),
            // A branch where the main is split, drawn to its surface.
            run(&[(2., 0.05, 0.), (2., 1., 0.)], (0.05, 0.0)),
            // A corner, and a branch on the middle of a run.
            run(&[(4., 0., 0.), (4., 0., 2.)], pipe),
            run(&[(4., 0., 1.), (5., 0., 1.)], pipe),
            // Far away.
            run(&[(4., 0.5, 0.), (6., 0.5, 0.)], pipe),
        ]);
        let count: Vec<usize> = r.iter().map(Vec::len).collect();
        assert_eq!(count, [1, 1, 0, 0, 1, 0]);
        assert_eq!((r[0][0].arms.len(), r[1][0].arms.len()), (3, 2));
        assert!(r[4][0].host.is_some_and(|h| (h.p - Vec3::new(4., 0., 1.)).len() < 1e-9));
    }

    #[test]
    fn parallel_pipes_and_other_systems_stay_apart() {
        let mut runs = vec![run(&[(0., 0., 0.), (2., 0., 0.)], (0.1, 0.0)), run(&[(0., 0.12, 0.), (2., 0.12, 0.)], (0.1, 0.0))];
        assert!(resolve(&runs).iter().all(Vec::is_empty));
        runs.push(RunLine { system: Category3d::ColdWater, ..run(&[(2., 0., 0.), (2., -1., 0.)], (0.1, 0.0)) });
        assert!(resolve(&runs).iter().all(Vec::is_empty));
    }
}
