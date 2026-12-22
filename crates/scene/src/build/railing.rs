//! Railings and balustrades.

use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::SweepPath;

use super::body::{Body, Finish, Part, make};
use super::{Res, mat};

const METAL: Finish = Finish::Or("metal.black");
const HAND: Finish = Finish::Or("wood.oak");
const GLASS: Finish = Finish::Named("glass");

/// Clear distance between balusters: less than 100 mm, so that nobody gets through.
const BALUSTERS: f64 = 0.11;
/// Most posts and balusters.
const MAX_BARS: f64 = 20_000.0;

/// A railing along the points where its posts stand. All lengths in metres.
pub(crate) fn evaluate(path: &[Vec3], height: f64, glass: bool, tol: f64) -> Res<Body> {
    let mut b = Body::default();
    add(&mut b, path, height, glass, tol)?;
    Ok(b)
}

/// Points without repetitions; `true` when the path ends where it starts.
pub(crate) fn clean(path: &[Vec3]) -> (Vec<Vec3>, bool) {
    let mut p: Vec<Vec3> = Vec::with_capacity(path.len());
    for q in path {
        if p.last().is_none_or(|l| (*l - *q).len() > 1e-4) {
            p.push(*q);
        }
    }
    let closed = p.len() > 3 && p.first().zip(p.last()).is_some_and(|(a, b)| (*a - *b).len() < 1e-4);
    (p, closed)
}

pub(crate) fn add(b: &mut Body, path: &[Vec3], height: f64, glass: bool, tol: f64) -> Res<()> {
    let (p, closed) = clean(path);
    if p.len() < 2 {
        return Err("The railing needs at least two different points.".into());
    }
    let total: f64 = p.windows(2).map(|w| w.iter().copied().reduce(|a, b| b - a).unwrap_or_default().len()).sum();
    if total / BALUSTERS > MAX_BARS || p.len() as f64 > MAX_BARS {
        return Err("The railing is too long to build: split it.".into());
    }
    let up = |p: Vec3, h: f64| p + Vec3::Z * h;
    let hand = 0.021f64.min(height * 0.2);
    let top = height - hand;
    let mut line: Vec<Vec3> = p.iter().map(|p| up(*p, top)).collect();
    if closed {
        line.pop();
    }
    let rail = b.part(Part::new("rail", HAND));
    let mut way = SweepPath::new(line).rounded(0.03);
    way.closed = closed;
    // A path that doubles back has no continuous rail; its pieces get one each.
    match bidcad_mesh::tube(&way, hand, tol.min(0.001)) {
        Ok(m) => b.add(m, rail),
        Err(_) => {
            for w in p.windows(2) {
                let [a, c] = w else { continue };
                b.add(make::rod(up(*a, top), up(*c, top), hand, 16), rail);
            }
        }
    }
    let post = b.part(Part::new("post", METAL));
    let bar = b.part(Part::new("baluster", METAL));
    let pane = b.part(Part::new("glass", GLASS));
    let square = |r: f64| [Vec2::new(-r, -r), Vec2::new(r, -r), Vec2::new(r, r), Vec2::new(-r, r)];
    for (i, w) in p.windows(2).enumerate() {
        let [a, c] = w else { continue };
        let d = *c - *a;
        let flat = d.xy().len();
        let along = Vec3::new(d.x, d.y, 0.0) * (1.0 / flat.max(1e-9));
        // A riser in the path has room for posts only.
        let level = flat > 0.05;
        let across = Vec3::new(-along.y, along.x, 0.0);
        let bays = if level { (flat / 1.4).ceil().clamp(1.0, 1e6) as u32 } else { 1 };
        let r = 0.02f64.min(height * 0.1);
        let at = |t: f64| *a + d * t;
        let (u, v) = if level { (along, across) } else { (mat::X, mat::Y) };
        let first = if i == 0 { 0 } else { 1 };
        for k in first..=bays {
            if closed && i + 2 == p.len() && k == bays {
                continue;
            }
            let o = at(f64::from(k) / f64::from(bays));
            b.add(make::bar(o, up(o, top), u, v, &square(r)), post);
        }
        if !level {
            continue;
        }
        let slope = d.z / flat;
        let strip = |from: f64, to: f64, z0: f64, z1: f64, half: f64| {
            // Between two places along the piece, following its slope.
            let q = |s: f64, side: f64, z: f64| *a + along * s + across * side + Vec3::Z * (slope * s + z);
            let ring = |z: f64| [q(from, -half, z), q(to, -half, z), q(to, half, z), q(from, half, z)];
            make::block(ring(z0), ring(z1))
        };
        let bay = flat / f64::from(bays);
        for k in 0..bays {
            let (from, to) = (bay * f64::from(k) + r, bay * f64::from(k + 1) - r);
            if to - from < 0.03 {
                continue;
            }
            if glass {
                b.add(strip(from + 0.01, to - 0.01, 0.06f64.min(height * 0.1), top - hand - 0.05f64.min(height * 0.1), 0.006), pane);
                continue;
            }
            let low = 0.09f64.min(height * 0.15);
            b.add(strip(from, to, low, low + 0.02, 0.012), bar);
            let n = ((to - from) / BALUSTERS).ceil().max(1.0) as u32;
            for j in 1..n {
                let s = from + (to - from) * f64::from(j) / f64::from(n);
                let o = *a + along * s + Vec3::Z * (slope * s);
                b.add(make::bar(up(o, low + 0.01), up(o, top), along, across, &square(0.006)), bar);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_railing_is_made_of_closed_bars_and_as_high_as_asked() {
        let p = [Vec3::ZERO, Vec3::new(3.0, 0.0, 0.0), Vec3::new(3.0, 2.0, 1.0), Vec3::new(3.0, 2.0, 1.2), Vec3::new(5.0, 2.0, 1.2)];
        for glass in [false, true] {
            let b = evaluate(&p, 1.0, glass, 0.002).unwrap();
            for s in &b.solids {
                assert!(s.check().is_manifold() && s.volume() > 0.0, "{:?}", s.check());
            }
            let (lo, hi) = b.bounds().unwrap();
            assert!(lo.z.abs() < 1e-9 && (hi.z - 2.2).abs() < 1e-3, "{lo:?} {hi:?}");
        }
    }

    #[test]
    fn a_ring_has_no_double_post() {
        let p = [Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::ZERO];
        let b = evaluate(&p, 1.0, true, 0.002).unwrap();
        let posts = b.solids.iter().filter(|s| s.part.first() == Some(&1)).count();
        assert_eq!(posts, 4);
        assert!(evaluate(&[Vec3::ZERO, Vec3::ZERO], 1.0, true, 0.002).is_err());
    }
}
