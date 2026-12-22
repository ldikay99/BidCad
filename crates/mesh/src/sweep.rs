//! Outlines carried along a path: mouldings, handrails, pipes, ducts, cables.

use bidcad_geom::{Vec2, Vec3};

use crate::mesh::finish;
use crate::outline::Outline;
use crate::solids::{arc_steps, band};
use crate::util::{Aabb, At, check_tol, dist3, in_range3, invalid, positive, unit};
use crate::{MAX_TRIANGLES, MeshError, Result, TriMesh};

/// The line a profile is carried along.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SweepPath {
    pub points: Vec<Vec3>,
    /// The end joins the start.
    pub closed: bool,
    /// Bend radius of the corners, measured at the path. 0 keeps them sharp, with mitred joints.
    /// A corner without room for it gets the largest radius that fits.
    pub corner: f64,
}

impl SweepPath {
    /// An open path with mitred corners.
    pub fn new(points: impl Into<Vec<Vec3>>) -> SweepPath {
        SweepPath { points: points.into(), closed: false, corner: 0.0 }
    }

    pub fn closed(mut self) -> SweepPath {
        self.closed = true;
        self
    }

    pub fn rounded(mut self, corner: f64) -> SweepPath {
        self.corner = corner;
        self
    }

    /// Path points with the corners rounded, without repeated points or straight joints. `reach`
    /// is how far the profile extends from the path.
    fn resolve(&self, reach: f64, tol: f64) -> Result<Vec<Vec3>> {
        if self.points.len() > MAX_TRIANGLES / 4 {
            return Err(MeshError::TooLarge);
        }
        if !self.points.iter().all(|p| in_range3(*p)) {
            return Err(invalid("the path has points that are not finite or too far away"));
        }
        if !(self.corner >= 0.0 && self.corner <= bidcad_geom::MAX_COORD) {
            return Err(invalid("the corner radius must be zero or a positive number"));
        }
        let eps = Aabb::of(self.points.iter().copied()).tolerance();
        let points = self.simplified(&self.points, eps)?;
        if self.corner <= eps {
            return Ok(points);
        }
        let n = points.len();
        let mut out = Vec::with_capacity(n);
        for (i, p) in points.iter().enumerate() {
            if !self.closed && (i == 0 || i + 1 == n) {
                out.push(*p);
                continue;
            }
            let (a, b) = (points.at((i + n - 1) % n), points.at((i + 1) % n));
            let (d0, d1) = (unit(*p - a), unit(b - *p));
            let turn = d0.cross(d1).len().atan2(d0.dot(d1));
            // Two neighbouring corners share the piece between them.
            let share = |free: bool, l: f64| if free { l } else { l * 0.5 };
            let free = |k: usize| !self.closed && (k == 0 || k + 1 == n);
            let room = share(free(i - usize::from(i > 0)), dist3(a, *p)).min(share(free(i + 1), dist3(*p, b)));
            let half = (turn * 0.5).tan();
            let radius = self.corner.min(room / half);
            let (tangent, side) = (radius * half, unit(d1 - d0 * d0.dot(d1)));
            let center = *p - d0 * tangent + side * radius;
            // Straight pieces that touch the arc from outside: every joint turns by the same
            // angle, and a bend as tight as the profile just closes on its inside.
            let steps = arc_steps(radius + reach, turn, tol);
            let step = turn / f64::from(steps);
            let far = radius / (step * 0.5).cos();
            for k in 0..steps {
                let (s, c) = (step * (f64::from(k) + 0.5)).sin_cos();
                out.push(center + (d0 * s - side * c) * far);
            }
        }
        self.simplified(&out, eps)
    }

    fn simplified(&self, points: &[Vec3], eps: f64) -> Result<Vec<Vec3>> {
        let mut out: Vec<Vec3> = Vec::with_capacity(points.len());
        for p in points {
            if out.last().is_none_or(|q| dist3(*q, *p) > eps) {
                out.push(*p);
            }
        }
        while self.closed && out.len() > 1 && dist3(out.at(0u32), out.at(out.len() - 1)) <= eps {
            out.pop();
        }
        // Points on a straight run have no joint.
        let n = out.len();
        let straight = |i: usize| {
            let (a, p, b) = (out.at((i + n - 1) % n), out.at(i), out.at((i + 1) % n));
            let (d0, d1) = (unit(p - a), unit(b - p));
            d0.dot(d1) > 0.0 && d0.cross(d1).len() < 1e-9
        };
        let kept: Vec<Vec3> = (0..n).filter(|i| !self.closed && (*i == 0 || i + 1 == n) || !straight(*i)).map(|i| out.at(i)).collect();
        if kept.len() < if self.closed { 3 } else { 2 } {
            return Err(invalid(if self.closed {
                "a closed path needs at least three different points"
            } else {
                "the path needs at least two different points"
            }));
        }
        Ok(kept)
    }
}

/// The two axes of a profile at the start of a path that sets off along `d`: `y` points up (for a
/// vertical path, along +Y or -Y), and `x`, `y`, `d` make a right-handed frame.
fn start_frame(d: Vec3) -> (Vec3, Vec3) {
    let up = if 1.0 - d.z.abs() < 1e-9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::Z };
    let y = unit(up - d * d.dot(up));
    (y.cross(d), y)
}

/// Turns `v` by the smallest rotation that takes unit vector `a` to unit vector `b`.
fn turn_with(v: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let axis = a.cross(b);
    let c = a.dot(b);
    v * c + axis.cross(v) + axis * (axis.dot(v) / (1.0 + c))
}

/// Carries an outline along a path. The path runs through the outline's origin; at its start the
/// outline's y axis points up and its x axis to the left as you walk along the path (so the
/// outline is seen the right way round looking back from the end), and from there it turns only
/// as much as the path does. `tol` is used for rounded corners.
///
/// A closed path that leaves its plane can come back turned; the difference is spread evenly
/// along it. A path that turns more tightly than the profile allows is an error.
pub fn sweep(profile: &Outline, path: &SweepPath, tol: f64) -> Result<TriMesh> {
    check_tol(tol)?;
    let (flat, edges) = profile.edges();
    let reach = flat.iter().fold(0.0, |m, p| f64::max(m, p.len()));
    let line = path.resolve(reach, tol)?;
    let n = line.len();
    if n.saturating_mul(edges.len()).saturating_mul(2) > MAX_TRIANGLES {
        return Err(MeshError::TooLarge);
    }
    let pieces = if path.closed { n } else { n - 1 };
    let dirs: Vec<Vec3> = (0..pieces).map(|i| unit(line.at((i + 1) % n) - line.at(i))).collect();
    // Profile axes along every piece.
    let mut frames = Vec::with_capacity(pieces);
    let mut frame = start_frame(dirs.at(0u32));
    for i in 0..pieces {
        if i > 0 {
            let (a, b) = (dirs.at(i - 1), dirs.at(i));
            if a.dot(b) < -0.9999 {
                return Err(invalid("the path doubles back on itself"));
            }
            frame = (turn_with(frame.0, a, b), turn_with(frame.1, a, b));
        }
        frames.push(frame);
    }
    // How far the profile has turned when a closed path arrives where it started.
    let mut twist = 0.0;
    if path.closed {
        let (a, b) = (dirs.at(pieces - 1), dirs.at(0u32));
        if a.dot(b) < -0.9999 {
            return Err(invalid("the path doubles back on itself"));
        }
        let x = turn_with(frame.0, a, b);
        let start = start_frame(b);
        twist = x.dot(start.1).atan2(x.dot(start.0));
    }
    let total: f64 = (0..pieces).map(|i| dist3(line.at(i), line.at((i + 1) % n))).sum();
    let mut m = TriMesh::default();
    let mut gone = 0.0;
    for i in 0..n {
        let (before, after) = match (path.closed, i) {
            (true, _) => (dirs.at((i + pieces - 1) % pieces), dirs.at(i)),
            (false, 0) => (dirs.at(0u32), dirs.at(0u32)),
            (false, _) => (dirs.at(i - 1), dirs.at(if i < pieces { i } else { i - 1 })),
        };
        // The joint lies in the plane that halves the corner.
        let plane = unit(before + after);
        let (x, y) = frames.at(i.min(pieces - 1));
        let along = if i < pieces { after } else { before };
        let (s, c) = (-twist * gone / total).sin_cos();
        for p in &flat {
            let q = Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c);
            let v = x * q.x + y * q.y;
            m.points.push(line.at(i) + v - along * (plane.dot(v) / plane.dot(along)));
        }
        gone += dist3(line.at(i), line.at((i + 1) % n));
    }
    let k = flat.len() as u32;
    let eps = Aabb::of(m.points.iter().copied()).tolerance();
    for i in 0..pieces as u32 {
        let (from, to) = (i * k, ((i + 1) % n as u32) * k);
        let d = dirs.at(i);
        if (0..k).any(|j| d.dot(m.points.at(to + j) - m.points.at(from + j)) < -eps) {
            return Err(invalid("the path turns too tightly for this profile: use a larger corner radius, longer pieces or a smaller profile"));
        }
        let mut at = 0;
        for l in profile.loops() {
            let end = at + l.len() as u32;
            let (low, high): (Vec<u32>, Vec<u32>) = ((from + at..from + end).collect(), (to + at..to + end).collect());
            band(&mut m, &low, &high);
            at = end;
        }
    }
    if !path.closed {
        let (_, tris) = profile.triangulate()?;
        let last = (n as u32 - 1) * k;
        for [a, b, c] in tris {
            m.push([a, c, b], 0);
            m.push([a + last, b + last, c + last], 0);
        }
    }
    // Where the inside of a bend is tighter than the coincidence tolerance its points are one.
    m.weld(eps)?;
    finish(m, "sweep")
}

/// Round pipe, conduit, cable or rail along a path.
pub fn tube(path: &SweepPath, radius: f64, tol: f64) -> Result<TriMesh> {
    sweep(&Outline::circle(Vec2::ZERO, radius, tol)?, path, tol)
}

/// Rectangular duct along a path. `height` is vertical where the path starts out horizontally.
pub fn duct(path: &SweepPath, width: f64, height: f64, tol: f64) -> Result<TriMesh> {
    let half = Vec2::new(positive(width, "the width")? * 0.5, positive(height, "the height")? * 0.5);
    sweep(&Outline::rectangle(-half, half)?, path, tol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smallest_turn_keeps_lengths_and_takes_a_to_b() {
        let (a, b) = (unit(Vec3::new(1.0, 2.0, -0.5)), unit(Vec3::new(-0.3, 1.0, 2.0)));
        assert!((turn_with(a, a, b) - b).len() < 1e-15);
        let v = Vec3::new(0.3, -4.0, 1.0);
        let w = turn_with(v, a, b);
        assert!((w.len() - v.len()).abs() < 1e-14);
        assert!((w.dot(b) - v.dot(a)).abs() < 1e-14);
    }
}
