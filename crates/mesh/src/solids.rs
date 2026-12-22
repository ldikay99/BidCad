//! Primitive solids, extrusions and revolutions. All stand on or around the origin.

use std::f64::consts::{FRAC_PI_2, TAU};

use bidcad_geom::{Vec2, Vec3};

use crate::mesh::finish;
use crate::outline::{Outline, circle_point};
use crate::skeleton::{fill_faces, shrink};
use crate::util::{At, check_tol, invalid, positive};
use crate::{MAX_TRIANGLES, MeshError, Result, TriMesh};

/// Most pieces of a full circle, however small the tolerance.
const MAX_CIRCLE: f64 = 1024.0;
/// Fewest pieces of a full circle, however large the tolerance.
const MIN_CIRCLE: f64 = 16.0;

/// Number of straight pieces for a full circle: enough to stay within `tol` of the curve, a
/// multiple of 4 (so the circle reaches its full size along both axes), from 16 to 1024.
pub fn circle_segments(radius: f64, tol: f64) -> u32 {
    let e = (tol / radius.abs()).clamp(0.0, 1.0);
    // A chord over the angle 2a is r (1 - cos a) away from the arc.
    let half = (1.0 - e).acos();
    let n = std::f64::consts::PI / half;
    let n = if n.is_finite() { n.clamp(MIN_CIRCLE, MAX_CIRCLE) } else { MAX_CIRCLE };
    (n / 4.0 - 1e-9).ceil() as u32 * 4
}

/// Number of straight pieces for an arc, as fine as a full circle of the same radius.
pub(crate) fn arc_steps(radius: f64, sweep: f64, tol: f64) -> u32 {
    let n = f64::from(circle_segments(radius, tol)) * (sweep.abs() / TAU).min(1.0);
    (n - 1e-6).ceil().max(1.0) as u32
}

/// A convex ring as triangles without a middle point: every second corner is cut off, around and
/// around, which keeps the triangles as wide as they can be.
fn fill_ring(m: &mut TriMesh, ring: impl Iterator<Item = u32>, up: bool) {
    let mut ring: Vec<u32> = ring.collect();
    while ring.len() > 2 {
        let n = ring.len();
        for i in (0..n - 1).step_by(2) {
            let (a, b, c) = (ring.at(i), ring.at(i + 1), ring.at((i + 2) % n));
            m.push(if up { [a, b, c] } else { [a, c, b] }, 0);
        }
        ring = if n == 3 { Vec::new() } else { ring.into_iter().step_by(2).collect() };
    }
}

/// Side faces between two rings of points of the same length, wound outwards for rings that run
/// counter-clockwise and are given from bottom to top.
pub(crate) fn band(m: &mut TriMesh, low: &[u32], high: &[u32]) {
    let n = low.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b, c, d) = (low.at(i), low.at(j), high.at(j), high.at(i));
        quad(m, a, b, c, d);
    }
}

/// Two triangles for the four-cornered face a-b-c-d, split along the shorter diagonal. Faces with
/// equal corners give one triangle or none.
pub(crate) fn quad(m: &mut TriMesh, a: u32, b: u32, c: u32, d: u32) {
    let p = |i: u32| m.points.at(i);
    let (ac, bd) = ((p(a) - p(c)).len(), (p(b) - p(d)).len());
    let tris = if ac <= bd * (1.0 + 1e-9) { [[a, b, c], [a, c, d]] } else { [[a, b, d], [b, c, d]] };
    for t in tris {
        if crate::mesh::distinct(t) {
            m.push(t, 0);
        }
    }
}

/// Box from the origin to `size`.
pub fn cuboid(size: Vec3) -> Result<TriMesh> {
    let (x, y, z) = (positive(size.x, "the width")?, positive(size.y, "the depth")?, positive(size.z, "the height")?);
    prism(&[Vec2::ZERO, Vec2::new(x, 0.0), Vec2::new(x, y), Vec2::new(0.0, y)], z, "box")
}

fn prism(ring: &[Vec2], height: f64, what: &str) -> Result<TriMesh> {
    let mut m = TriMesh::default();
    let n = ring.len() as u32;
    m.points.extend(ring.iter().map(|p| Vec3::new(p.x, p.y, 0.0)));
    m.points.extend(ring.iter().map(|p| Vec3::new(p.x, p.y, height)));
    let (low, high): (Vec<u32>, Vec<u32>) = ((0..n).collect(), (n..2 * n).collect());
    fill_ring(&mut m, 0..n, false);
    fill_ring(&mut m, n..2 * n, true);
    band(&mut m, &low, &high);
    finish(m, what)
}

/// A box whose top slopes from full height at x = 0 to zero at x = `size.x`.
pub fn wedge(size: Vec3) -> Result<TriMesh> {
    let (x, y, z) = (positive(size.x, "the width")?, positive(size.y, "the depth")?, positive(size.z, "the height")?);
    let v = Vec3::new;
    let m = TriMesh {
        points: vec![v(0., 0., 0.), v(x, 0., 0.), v(0., 0., z), v(0., y, 0.), v(x, y, 0.), v(0., y, z)],
        tris: vec![[0, 1, 2], [3, 5, 4], [0, 3, 4], [0, 4, 1], [1, 4, 5], [1, 5, 2], [2, 5, 3], [2, 3, 0]],
        part: vec![0; 8],
    };
    finish(m, "wedge")
}

/// Round or angular ring of `n` points around the origin.
fn frustum(ring: impl Fn(u32) -> Vec2, n: u32, radius: f64, top_radius: f64, height: f64, what: &str) -> Result<TriMesh> {
    let size = |v: f64, what: &str| if v == 0.0 { Ok(0.0) } else { positive(v, what) };
    let (r0, r1) = (size(radius, "the radius")?, size(top_radius, "the top radius")?);
    positive(r0.max(r1), "the radius")?;
    positive(height, "the height")?;
    let mut m = TriMesh::default();
    let mut level = |r: f64, z: f64| -> Vec<u32> {
        let from = m.points.len() as u32;
        if r == 0.0 {
            m.points.push(Vec3::new(0.0, 0.0, z));
            return vec![from; n as usize];
        }
        m.points.extend((0..n).map(|i| ring(i) * r).map(|p| Vec3::new(p.x, p.y, z)));
        (from..from + n).collect()
    };
    let (low, high) = (level(r0, 0.0), level(r1, height));
    band(&mut m, &low, &high);
    if r0 > 0.0 {
        fill_ring(&mut m, low.into_iter(), false);
    }
    if r1 > 0.0 {
        fill_ring(&mut m, high.into_iter(), true);
    }
    finish(m, what)
}

/// Cylinder, cone (`top_radius` 0) or truncated cone standing on the origin. Either radius may be
/// zero, not both.
pub fn cylinder(radius: f64, top_radius: f64, height: f64, tol: f64) -> Result<TriMesh> {
    let n = circle_segments(radius.max(top_radius), check_tol(tol)?);
    frustum(|i| circle_point(i, n), n, radius, top_radius, height, "cylinder")
}

/// Regular pyramid (`top_radius` 0), truncated pyramid or prism (`top_radius` = `radius`) standing
/// on the origin. The radii go to the corners, and one side of the base faces -Y.
pub fn pyramid(sides: u32, radius: f64, top_radius: f64, height: f64) -> Result<TriMesh> {
    if !(3..=1024).contains(&sides) {
        return Err(invalid("the number of sides must be from 3 to 1024"));
    }
    let step = TAU / f64::from(sides);
    frustum(|i| Vec2::from_angle(-FRAC_PI_2 - step / 2.0 + step * f64::from(i)), sides, radius, top_radius, height, "pyramid")
}

/// Sphere centred on the origin, with its poles on Z.
pub fn sphere(radius: f64, tol: f64) -> Result<TriMesh> {
    positive(radius, "the radius")?;
    let n = circle_segments(radius, check_tol(tol)?);
    let rows = n / 2;
    room(u64::from(n) * u64::from(rows) * 2)?;
    let mut m = TriMesh::default();
    let mut below: Vec<u32> = vec![0; n as usize];
    m.points.push(Vec3::new(0.0, 0.0, -radius));
    for k in 1..=rows {
        // The profile is the right half of a circle, from the bottom pole up.
        let p = circle_point((3 * n / 4 + k) % n, n) * radius;
        let from = m.points.len() as u32;
        let ring: Vec<u32> = if k == rows {
            m.points.push(Vec3::new(0.0, 0.0, radius));
            vec![from; n as usize]
        } else {
            m.points.extend((0..n).map(|i| circle_point(i, n) * p.x).map(|q| Vec3::new(q.x, q.y, p.y)));
            (from..from + n).collect()
        };
        band(&mut m, &below, &ring);
        below = ring;
    }
    finish(m, "sphere")
}

/// Ring around Z centred on the origin: `radius` goes to the middle of the tube, `tube` is the
/// tube's own radius.
pub fn torus(radius: f64, tube: f64, tol: f64) -> Result<TriMesh> {
    positive(radius, "the radius")?;
    positive(tube, "the tube radius")?;
    check_tol(tol)?;
    if tube >= radius {
        return Err(invalid("the tube radius must be smaller than the ring radius"));
    }
    revolve(&Outline::circle(Vec2::new(radius, 0.0), tube, tol)?, TAU, tol)
}

fn room(tris: u64) -> Result<()> {
    if tris > MAX_TRIANGLES as u64 { Err(MeshError::TooLarge) } else { Ok(()) }
}

/// Raises an outline from z = 0 to `height` (downwards when negative). `taper` is the angle in
/// radians by which every side leans inwards (outwards when negative): the section at any height
/// is the outline offset by the same distance on every side. Parts that become narrower than that
/// close in a ridge; an outline that closes completely before `height` is an error, one that
/// closes exactly there ends in its ridge or apex.
pub fn extrude(outline: &Outline, height: f64, taper: f64) -> Result<TriMesh> {
    if !(height.is_finite() && height != 0.0 && height.abs() <= bidcad_geom::MAX_COORD) {
        return Err(invalid("the height must be a number other than zero"));
    }
    if !(taper.is_finite() && taper.abs() < FRAC_PI_2 - 1e-6) {
        return Err(invalid("the taper must be less than 90 degrees"));
    }
    let distance = height.abs() * taper.tan().abs();
    let mut m = if distance > outline.tolerance() { tapered(outline, height.abs(), taper, distance)? } else { straight(outline, height.abs())? };
    if height < 0.0 {
        for p in &mut m.points {
            p.z = -p.z;
        }
        m.flip();
    }
    Ok(m)
}

fn straight(outline: &Outline, height: f64) -> Result<TriMesh> {
    let (points, tris) = outline.triangulate()?;
    let n = points.len() as u32;
    room(u64::from(n) * 2 + tris.len() as u64 * 2)?;
    let mut m = TriMesh::default();
    m.points.extend(points.iter().map(|p| Vec3::new(p.x, p.y, 0.0)));
    m.points.extend(points.iter().map(|p| Vec3::new(p.x, p.y, height)));
    for [a, b, c] in tris {
        m.push([a, c, b], 0);
        m.push([a + n, b + n, c + n], 0);
    }
    let mut from = 0;
    for l in outline.loops() {
        let to = from + l.len() as u32;
        let (low, high): (Vec<u32>, Vec<u32>) = ((from..to).collect(), (from + n..to + n).collect());
        band(&mut m, &low, &high);
        from = to;
    }
    finish(m, "extrusion")
}

fn tapered(outline: &Outline, height: f64, taper: f64, distance: f64) -> Result<TriMesh> {
    let inwards = taper > 0.0;
    let tol = outline.tolerance();
    let front = shrink(&outline.directed(inwards), distance, tol)?;
    if let Some(at) = front.closed_at
        && at < distance - tol * 8.0
    {
        let reach = height * at / distance;
        return Err(invalid(format!("with this taper the outline closes at a height of {:.6}: use less taper or less height", reach)));
    }
    let mut m = TriMesh::default();
    m.points.extend(front.nodes.iter().map(|n| Vec3::new(n.p.x, n.p.y, if n.t >= distance - tol { height } else { height * n.t / distance })));
    // Leaning inwards the faces look up, leaning outwards (the front ran the other way) down.
    for [a, b, c] in fill_faces(&front, height.hypot(distance) / distance)? {
        m.push(if inwards { [a, b, c] } else { [a, c, b] }, 0);
    }
    caps(&mut m, outline, &front, inwards)?;
    finish(m, "extrusion")
}

/// Bottom at the outline, top at what is left of the front.
fn caps(m: &mut TriMesh, outline: &Outline, front: &crate::skeleton::Front, inwards: bool) -> Result<()> {
    let points: Vec<Vec2> = front.nodes.iter().map(|n| n.p).collect();
    let error = |_| invalid("the outline could not be filled");
    let mut from = 0;
    let mut bottom = Vec::new();
    for l in outline.loops() {
        let n = l.len() as u32;
        // The front stores reversed loops backwards.
        bottom.extend((0..n).map(|i| if inwards { (from + i, from + (i + 1) % n) } else { (from + (i + 1) % n, from + i) }));
        from += n;
    }
    let base = points.get(..from as usize).unwrap_or_default();
    for [a, b, c] in crate::cdt::fill(base, &bottom).map_err(error)? {
        m.push([a, c, b], 0);
    }
    if !front.top.is_empty() {
        let top: Vec<(u32, u32)> = if inwards { front.top.clone() } else { front.top.iter().map(|(a, b)| (*b, *a)).collect() };
        let mut ids: Vec<u32> = top.iter().map(|e| e.0).chain(top.iter().map(|e| e.1)).collect();
        ids.sort_unstable();
        ids.dedup();
        let local = |i: u32| ids.binary_search(&i).unwrap_or(0) as u32;
        let points: Vec<Vec2> = ids.iter().map(|i| points.at(*i)).collect();
        let edges: Vec<(u32, u32)> = top.iter().map(|(a, b)| (local(*a), local(*b))).collect();
        for t in crate::cdt::fill(&points, &edges).map_err(error)? {
            m.push(t.map(|i| ids.at(i)), 0);
        }
    }
    Ok(())
}

/// The solid under a hip roof: every side of the outline leans inwards at `slope` radians from
/// the horizontal until the sides meet in ridges. The eaves are at z = 0. Holes slope up as well.
pub fn extrude_to_ridge(outline: &Outline, slope: f64) -> Result<TriMesh> {
    if !(slope.is_finite() && slope > 1e-6 && slope < FRAC_PI_2 - 1e-6) {
        return Err(invalid("the slope must be between 0 and 90 degrees"));
    }
    let front = shrink(&outline.directed(true), f64::INFINITY, outline.tolerance())?;
    let mut m = TriMesh::default();
    let rise = slope.tan();
    m.points.extend(front.nodes.iter().map(|n| Vec3::new(n.p.x, n.p.y, n.t * rise)));
    for t in fill_faces(&front, 1.0f64.hypot(rise))? {
        m.push(t, 0);
    }
    caps(&mut m, outline, &front, true)?;
    finish(m, "roof")
}

/// Turns an outline (x = distance from the axis, y = height) around Z by `angle` radians, starting
/// in the XZ plane, counter-clockwise when positive. A full turn or more closes the solid. The
/// outline may touch the axis but not cross it.
pub fn revolve(outline: &Outline, angle: f64, tol: f64) -> Result<TriMesh> {
    check_tol(tol)?;
    if !angle.is_finite() || angle.abs() < 1e-9 {
        return Err(invalid("the angle must be a number other than zero"));
    }
    let eps = outline.tolerance();
    let (lo, hi) = outline.bounds();
    if lo.x < -eps {
        return Err(invalid("the outline must stay on the positive side of the axis it turns around"));
    }
    let full = angle.abs() >= TAU - 1e-9;
    let steps = if full { circle_segments(hi.x, tol) } else { arc_steps(hi.x, angle, tol).max(2) };
    let (flat, edges) = outline.edges();
    room(edges.len() as u64 * 2 * u64::from(steps))?;
    let mut m = TriMesh::default();
    let rings = if full { steps } else { steps + 1 };
    // Points on the axis are shared by all rings.
    let mut index: Vec<Vec<u32>> = Vec::with_capacity(rings as usize);
    for r in 0..rings {
        let dir = if full { circle_point(r, steps) } else { Vec2::from_angle(angle * f64::from(r) / f64::from(steps)) };
        let mut ring = Vec::with_capacity(flat.len());
        for (i, p) in flat.iter().enumerate() {
            if p.x <= eps
                && let Some(first) = index.first()
            {
                ring.push(first.at(i));
                continue;
            }
            ring.push(m.points.len() as u32);
            let x = if p.x <= eps { 0.0 } else { p.x };
            m.points.push(Vec3::new(dir.x * x, dir.y * x, p.y));
        }
        index.push(ring);
    }
    for r in 0..steps {
        let (Some(a), Some(b)) = (index.get(r as usize), index.get(((r + 1) % rings) as usize)) else { continue };
        for (p, q) in &edges {
            let on_axis = flat.at(*p).x <= eps && flat.at(*q).x <= eps;
            if !on_axis {
                quad(&mut m, a.at(*p), b.at(*p), b.at(*q), a.at(*q));
            }
        }
    }
    if !full {
        let (_, tris) = outline.triangulate()?;
        if let (Some(a), Some(b)) = (index.first(), index.last()) {
            for [i, j, k] in tris {
                m.push([a.at(i), a.at(j), a.at(k)], 0);
                m.push([b.at(i), b.at(k), b.at(j)], 0);
            }
        }
    }
    finish(m, "revolution")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_of_any_size_are_filled_completely() {
        for n in 3..40u32 {
            let points = (0..n).map(|i| circle_point(i, n)).map(|p| Vec3::new(p.x, p.y, 0.0)).collect();
            let mut m = TriMesh { points, ..TriMesh::default() };
            fill_ring(&mut m, 0..n, true);
            assert_eq!(m.tris.len() as u32, n - 2, "{n}");
            let want = f64::from(n) / 2.0 * (TAU / f64::from(n)).sin();
            assert!((m.area() - want).abs() < 1e-12, "{n}");
        }
    }
}
