//! Pipes, conduits, cables and ducts along a path, with their fittings.

use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::{SweepPath, TriMesh};

use super::body::{Body, Finish, Part, Uv, make, text};
use super::fittings::Fitting;
use super::{Res, mat};

/// Thinner than this (metres) it is a cable: it bends freely and has no fittings.
pub(crate) const CABLE: f64 = 0.0125;
/// Most fittings of one run.
const MAX_FITTINGS: usize = 5000;

/// `joints`: the fittings to other runs that this one carries.
pub(crate) fn evaluate(path: &[Vec3], size: Vec2, corner: f64, joints: &[Fitting], tol: f64) -> Res<Body> {
    if !(size.is_finite() && size.x > 1e-5 && size.x < 1e4 && size.y >= 0.0 && size.y < 1e4) {
        return Err("The size of the pipe or duct must be a positive number.".into());
    }
    if !(corner.is_finite() && corner >= 0.0) {
        return Err("The corner radius must be zero or a positive number.".into());
    }
    // Small pipes need finer pieces to look round.
    let tol = tol.min(size.x * 0.02).max(1e-6);
    let mut b = if size.y > 0.0 { duct(path, size, corner, tol) } else { pipe(path, size.x / 2.0, corner, tol) }?;
    super::fittings::add(&mut b, joints, tol);
    Ok(b)
}

fn pipe(path: &[Vec3], r: f64, corner: f64, tol: f64) -> Res<Body> {
    let cable = r * 2.0 < CABLE;
    // The bend radius of an ordinary elbow is one and a half times the diameter.
    let bend = if corner > 0.0 { corner.max(r * 1.05) } else { r * if cable { 6.0 } else { 3.0 } };
    let way = SweepPath::new(path).rounded(bend);
    // Pieces too short for a bend get sharp joints.
    let m = bidcad_mesh::tube(&way, r, tol).or_else(|_| bidcad_mesh::tube(&SweepPath::new(path), r, tol)).map_err(text)?;
    let mut b = Body::default();
    let body = b.part(Part { crease: 0.9, ..Part::body() });
    b.add(m, body);
    if cable {
        return Ok(b);
    }
    let fitting = b.part(Part { crease: 0.9, ..Part::new("fitting", Finish::Object) });
    let sides = bidcad_mesh::circle_segments(r, tol).clamp(12, 48);
    let (wide, half) = super::fittings::rim(r);
    let pieces = legs(path);
    for w in pieces.windows(2).take(MAX_FITTINGS) {
        let [a, c] = w else { continue };
        let Some(reach) = tangent(a, c, bend) else { continue };
        for (leg, from_end) in [(a, true), (c, false)] {
            // The elbow is wider than the pipe up to where it takes the straight pieces in.
            let at = |d: f64| if from_end { leg.b - leg.d * d } else { leg.a + leg.d * d };
            if leg.len > reach + half * 2.0 {
                let (p, q) = (at(reach - half * 0.4), at(reach + half * 1.6));
                b.add(make::rod(p, q, wide, sides), fitting);
            }
        }
    }
    Ok(b)
}

pub(crate) struct Leg {
    pub a: Vec3,
    pub b: Vec3,
    pub d: Vec3,
    pub len: f64,
}

/// Straight pieces of a path; pieces in line are one.
pub(crate) fn legs(path: &[Vec3]) -> Vec<Leg> {
    let mut out: Vec<Leg> = Vec::new();
    for w in path.windows(2) {
        let [a, b] = w else { continue };
        let len = (*b - *a).len();
        if len < 1e-6 {
            continue;
        }
        let d = (*b - *a) * (1.0 / len);
        match out.last_mut() {
            Some(l) if l.d.dot(d) > 1.0 - 1e-9 => *l = Leg { a: l.a, b: *b, d: mat::unit(*b - l.a), len: (*b - l.a).len() },
            _ => out.push(Leg { a: *a, b: *b, d, len }),
        }
    }
    out
}

/// Distance from the corner of two legs to where a bend of that radius starts.
fn tangent(a: &Leg, b: &Leg, radius: f64) -> Option<f64> {
    let turn = a.d.cross(b.d).len().atan2(a.d.dot(b.d));
    let t = radius * (turn / 2.0).tan();
    (turn > 0.02 && t.is_finite() && t < a.len.min(b.len)).then_some(t)
}

/// Axes of a profile across and up, turned along with the path as sweeping does.
pub(crate) fn frames(legs: &[Leg]) -> Vec<(Vec3, Vec3)> {
    let mut out: Vec<(Vec3, Vec3)> = Vec::with_capacity(legs.len());
    for (i, l) in legs.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|j| Some((legs.get(j)?.d, *out.get(j)?)));
        out.push(match before {
            None => {
                let up = if 1.0 - l.d.z.abs() < 1e-9 { mat::Y } else { Vec3::Z };
                let y = mat::unit(up - l.d * l.d.dot(up));
                (y.cross(l.d), y)
            }
            Some((d, (x, y))) => {
                let axis = d.cross(l.d);
                let c = d.dot(l.d);
                let turn = |v: Vec3| v * c + axis.cross(v) + axis * (axis.dot(v) / (1.0 + c).max(1e-6));
                (turn(x), turn(y))
            }
        });
    }
    out
}

fn duct(path: &[Vec3], size: Vec2, corner: f64, tol: f64) -> Res<Body> {
    let way = SweepPath::new(path).rounded(corner);
    let m = bidcad_mesh::duct(&way, size.x, size.y, tol).or_else(|_| bidcad_mesh::duct(&SweepPath::new(path), size.x, size.y, tol)).map_err(text)?;
    let mut b = Body::default();
    let body = b.part(Part::body());
    b.add(m, body);
    let flange = b.part(Part::new("flange", Finish::Object).uv(Uv::World));
    let legs = legs(path);
    let frames = frames(&legs);
    let (lip, thick) = (0.025f64.min(size.x * 0.1), 0.01);
    let ring = |o: Vec3, d: Vec3, (x, y): (Vec3, Vec3)| -> TriMesh {
        // A solid plate: the duct itself fills its middle.
        let h = Vec2::new(size.x / 2.0 + lip, size.y / 2.0 + lip);
        let p = [Vec2::new(-h.x, -h.y), Vec2::new(h.x, -h.y), h, Vec2::new(-h.x, h.y)];
        make::bar(o - d * thick, o + d * thick, x, y, &p)
    };
    let mut left = MAX_FITTINGS;
    for (i, (l, f)) in legs.iter().zip(&frames).enumerate() {
        // Elbows are pieces of their own: they reach a little beyond the bend.
        let elbow = |other: Option<&Leg>| {
            other.map_or(0.0, |o| {
                let turn = l.d.cross(o.d).len().atan2(l.d.dot(o.d));
                (corner.max(size.x.max(size.y) / 2.0) * (turn / 2.0).tan()).min(1e3) + 0.08
            })
        };
        let from = elbow(i.checked_sub(1).and_then(|j| legs.get(j)));
        let to = l.len - elbow(legs.get(i + 1));
        if to - from < 0.1 {
            continue;
        }
        let n = ((to - from) / 1.5).round().clamp(1.0, 1e6) as usize;
        for k in 0..=n {
            // The open ends have none.
            if (k == 0 && i == 0) || (k == n && i + 1 == legs.len()) || left == 0 {
                continue;
            }
            left -= 1;
            b.add(ring(l.a + l.d * (from + (to - from) * k as f64 / n as f64), l.d, *f), flange);
        }
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: [Vec3; 4] = [Vec3::ZERO, Vec3::new(3.0, 0.0, 0.0), Vec3::new(3.0, 2.0, 0.0), Vec3::new(3.0, 2.0, 2.5)];

    #[test]
    fn pipes_have_elbows_and_ducts_flanges() {
        for (size, name) in [(Vec2::new(0.05, 0.0), "fitting"), (Vec2::new(0.4, 0.2), "flange")] {
            let b = evaluate(&PATH, size, 0.0, &[], 0.002).unwrap();
            assert!(b.solids.iter().all(|s| s.check().is_manifold() && s.volume() > 0.0));
            assert_eq!(b.parts[1].name, name);
            assert!(b.solids.len() >= 5, "{}", b.solids.len());
        }
        let cable = evaluate(&PATH, Vec2::new(0.008, 0.0), 0.0, &[], 0.002).unwrap();
        assert_eq!(cable.solids.len(), 1);
    }

    #[test]
    fn flanges_stand_square_around_the_duct() {
        let b = evaluate(&PATH, Vec2::new(0.4, 0.2), 0.0, &[], 0.002).unwrap();
        // On the vertical leg the width of the duct still lies along x.
        let last = b.solids.last().unwrap().bounds().unwrap();
        let s = last.1 - last.0;
        assert!((s.x - 0.45).abs() < 1e-9 && (s.y - 0.25).abs() < 1e-9 && (s.z - 0.02).abs() < 1e-9, "{s:?}");
    }

    #[test]
    fn short_and_wrong_paths_are_handled() {
        let short = [Vec3::ZERO, Vec3::new(0.02, 0.0, 0.0), Vec3::new(0.02, 0.02, 0.0)];
        assert!(evaluate(&short, Vec2::new(0.03, 0.0), 0.0, &[], 0.002).is_ok());
        assert!(evaluate(&[Vec3::ZERO], Vec2::new(0.05, 0.0), 0.0, &[], 0.002).is_err());
        assert!(evaluate(&PATH, Vec2::new(-1.0, 0.0), 0.0, &[], 0.002).is_err());
        assert!(evaluate(&PATH, Vec2::new(f64::NAN, 0.0), 0.0, &[], 0.002).is_err());
    }
}
