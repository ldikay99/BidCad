//! Stairs: straight, L, U and spiral.
//!
//! `run` is the length of all treads together, measured along the walking line; landings come on
//! top of it. `steps` counts the risers, so there is one tread less; 0 chooses comfortable
//! steps. L and U stairs climb half of the height, turn to the right on a landing as deep as the
//! stair is wide, and go on. A spiral stair starts along +Y as well and turns to the left around
//! a pole next to its inner side.

use std::f64::consts::{FRAC_PI_2, TAU};

use bidcad_doc::{Shape3d, StairKind};
use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::{Outline, SweepPath};

use super::body::{Body, Finish, Part, Uv, make, text};
use super::path::length;
use super::shape::Eval;
use super::{Res, mat, railing};

const TREAD: Finish = Finish::Or("wood.oak");
const WHITE: Finish = Finish::Named("paint.white");
const METAL: Finish = Finish::Named("metal.black");
const MAX_STEPS: u32 = 500;
/// Space between the two flights of a U.
const WELL: f64 = 0.1;
/// Radius of the pole of a spiral stair.
pub(crate) const POLE: f64 = 0.08;
/// Height of a railing above the nosings.
const RAIL: f64 = 0.95;
/// Thickness of treads and landings.
const BOARD: f64 = 0.04;
const RISER: f64 = 0.018;
const NOSING: f64 = 0.025;
const STRINGER: f64 = 0.04;

/// Sizes of a stair in metres.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes {
    pub kind: StairKind,
    pub width: f64,
    pub height: f64,
    /// Length of one tread.
    pub going: f64,
    pub rise: f64,
    /// Risers.
    pub steps: u32,
}

/// A row of steps. The first riser stands at `o`; `across` points to the right.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Flight {
    pub o: Vec3,
    pub dir: Vec2,
    pub risers: u32,
}

pub(crate) fn sizes(shape: &Shape3d, k: f64) -> Res<Sizes> {
    let Shape3d::Stair { kind, width, height, run, steps, .. } = shape else { return Err("This is not a stair.".into()) };
    let (width, height, run) =
        (length(*width, k, "width of the stair")?, length(*height, k, "height of the stair")?, length(*run, k, "run of the stair")?);
    let least = if matches!(kind, StairKind::Straight) { 2 } else { 4 };
    let n = if *steps == 0 { (height / 0.175).round().clamp(f64::from(least), 1e6) as u32 } else { (*steps).max(least) };
    if n > MAX_STEPS {
        return Err(format!("The stair would have {n} steps; the most is {MAX_STEPS}."));
    }
    let treads = match kind {
        // The landing is the last tread of the first flight.
        StairKind::LShaped | StairKind::UShaped => n - 2,
        _ => n - 1,
    };
    Ok(Sizes { kind: *kind, width, height, going: run / f64::from(treads), rise: height / f64::from(n), steps: n })
}

impl Sizes {
    /// The flights and the landing (lowest corner, size) of a stair with straight steps.
    pub fn flights(&self) -> (Vec<Flight>, Option<(Vec3, Vec2)>) {
        let first = self.steps.div_ceil(2);
        let level = f64::from(first) * self.rise;
        let far = f64::from(first - 1) * self.going;
        let w = self.width;
        let one = |risers| Flight { o: Vec3::ZERO, dir: Vec2::Y, risers };
        match self.kind {
            StairKind::Straight | StairKind::Spiral => (vec![one(self.steps)], None),
            StairKind::LShaped => {
                let next = Flight { o: Vec3::new(w, far + w, level), dir: Vec2::X, risers: self.steps - first };
                (vec![one(first), next], Some((Vec3::new(0.0, far, level), Vec2::new(w, w))))
            }
            StairKind::UShaped => {
                let next = Flight { o: Vec3::new(2.0 * w + WELL, far, level), dir: -Vec2::Y, risers: self.steps - first };
                (vec![one(first), next], Some((Vec3::new(0.0, far, level), Vec2::new(2.0 * w + WELL, w))))
            }
        }
    }

    /// Radius of the walking line, two thirds out, and the angle of one tread of a spiral.
    pub fn spiral(&self) -> (f64, f64) {
        let r = POLE + self.width * 2.0 / 3.0;
        (r, (self.going / r).min(FRAC_PI_2))
    }

    pub fn centre(&self) -> Vec2 {
        Vec2::new(-POLE, 0.0)
    }
    pub fn outer(&self) -> f64 {
        POLE + self.width
    }
}

struct Parts {
    tread: u16,
    riser: u16,
    stringer: u16,
}

pub(crate) fn evaluate(shape: &Shape3d, e: &Eval) -> Res<Body> {
    let s = sizes(shape, e.k)?;
    let Shape3d::Stair { railing, .. } = shape else { return Err("This is not a stair.".into()) };
    let mut b = Body::default();
    if s.kind == StairKind::Spiral {
        spiral(&mut b, &s, *railing, e.tol)?;
        return Ok(b);
    }
    let (flights, landing) = s.flights();
    for (i, f) in (1..).zip(&flights) {
        flight(&mut b, &s, f, i == flights.len())?;
    }
    if let Some((o, size)) = landing {
        let along = if size.x > size.y { mat::X } else { mat::Y };
        let top = b.part(Part::new("tread", TREAD).uv(Uv::Along(along)));
        let slab = b.part(Part::new("landing", WHITE));
        // The nosing of the landing covers the last riser below it.
        let lo = Vec3::new(0.0, o.y - NOSING, o.z - BOARD);
        b.add(make::cube(lo, Vec3::new(s.width, o.y, o.z)), top);
        b.add(make::cube(Vec3::new(0.0, o.y, o.z - BOARD), Vec3::new(size.x, o.y + size.y, o.z)), top);
        let deep = 0.16f64.min(o.z * 0.8);
        b.add(make::cube(Vec3::new(0.0, o.y + RISER, o.z - deep), Vec3::new(size.x, o.y + size.y, o.z - BOARD)), slab);
    }
    if *railing {
        for p in rails(&s, &flights, landing) {
            railing::add(&mut b, &p, RAIL, false, e.tol)?;
        }
    }
    Ok(b)
}

/// Above the line through the nosings, where the stringers end and the railings stand.
const EDGE: f64 = 0.04;
/// Between the last riser and the floor it arrives at: their faces are not in one plane.
const JOINT: f64 = 0.002;

/// `arrives`: at a floor that ends where the stair does, and not at a landing of its own.
fn flight(b: &mut Body, s: &Sizes, f: &Flight, arrives: bool) -> Res<()> {
    let across = -f.dir.perp();
    // From the coordinates of the flight: x to the right, y forward.
    let place = mat::basis(across.to3(0.0), f.dir.to3(0.0), Vec3::Z, f.o);
    let mut own = Body::default();
    let p = Parts {
        tread: own.part(Part::new("tread", TREAD).uv(Uv::Along(mat::X))),
        riser: own.part(Part::new("riser", WHITE).uv(Uv::Along(mat::X))),
        stringer: own.part(Part::new("stringer", WHITE)),
    };
    let side = STRINGER.min(s.width * 0.15);
    let (x0, x1) = (side, s.width - side);
    let nose = NOSING.min(s.going * 0.3);
    let board = BOARD.min(s.rise * 0.5);
    let thin = RISER.min(s.going * 0.2);
    let before = if arrives { thin + JOINT } else { 0.0 };
    for i in 0..f.risers {
        let (y, z) = (f64::from(i) * s.going, f64::from(i) * s.rise);
        let last = i + 1 == f.risers;
        let y = if last { y - before } else { y };
        own.add(make::cube(Vec3::new(x0, y, z), Vec3::new(x1, y + thin, z + s.rise - if last { 0.0 } else { board })), p.riser);
        if !last {
            let back = y + s.going + if i + 2 == f.risers { 0.0 } else { thin };
            own.add(make::cube(Vec3::new(x0, y - nose, z + s.rise - board), Vec3::new(x1, back, z + s.rise)), p.tread);
        }
    }
    // The stringers follow the nosings, from the floor to the level where the flight ends.
    let slope = s.rise / s.going;
    let (y0, y1) = (-nose - 0.01, f64::from(f.risers - 1) * s.going + thin - before);
    let top = f64::from(f.risers) * s.rise;
    let line = |y: f64| (y / s.going + 1.0) * s.rise + EDGE;
    let deep = (0.3 / (slope.atan().cos())).max(s.rise + EDGE + 0.05);
    let mut ring = vec![Vec2::new(y0, 0.0)];
    let foot = (deep - EDGE - s.rise) / slope;
    if foot > y0 && foot < y1 {
        ring.push(Vec2::new(foot, 0.0));
    }
    ring.push(Vec2::new(y1, (line(y1) - deep).clamp(0.0, top)));
    ring.push(Vec2::new(y1, line(y1).min(top)));
    let end = ((top - EDGE) / s.rise - 1.0) * s.going;
    if end > y0 && end < y1 {
        ring.push(Vec2::new(end, top));
    }
    ring.push(Vec2::new(y0, line(y0).min(top)));
    ring.dedup_by(|a, b| a.dist(*b) < 1e-9);
    for x in [0.0, s.width - side] {
        own.add(make::bar(Vec3::new(x, 0.0, 0.0), Vec3::new(x + side, 0.0, 0.0), mat::Y, Vec3::Z, &ring), p.stringer);
    }
    own.transform(&place)?;
    b.append(own)
}

/// Lines for the railings on both sides, on top of the stringers.
pub(crate) fn rails(s: &Sizes, flights: &[Flight], landing: Option<(Vec3, Vec2)>) -> Vec<Vec<Vec3>> {
    let inset = STRINGER.min(s.width * 0.15) / 2.0;
    let line = |f: &Flight, right: bool, from: f64| {
        let across = -f.dir.perp() * if right { s.width - inset } else { inset };
        let at = |y: f64, z: f64| f.o + (across + f.dir * y).to3(z + EDGE * 0.5);
        let n = f64::from(f.risers - 1);
        vec![at(from, (from / s.going + 1.0) * s.rise), at(n * s.going, (n + 1.0) * s.rise)]
    };
    let (Some(a), Some((o, size))) = (flights.first(), landing) else {
        return flights.first().map(|f| vec![line(f, false, 0.0), line(f, true, 0.0)]).unwrap_or_default();
    };
    let Some(c) = flights.get(1) else { return Vec::new() };
    // Around the outside in one line, level over the landing; each inner side on its own.
    let mut outside = line(a, false, 0.0);
    let z = o.z + EDGE * 0.5;
    let (x1, y1) = (o.x + size.x - inset, o.y + size.y - inset);
    outside.push(Vec3::new(o.x + inset, y1, z));
    if s.kind == StairKind::UShaped {
        outside.push(Vec3::new(x1, y1, z));
    }
    // The line of the second flight starts one tread before its first riser, at the landing.
    let lead = s.going.min(s.width * 0.8);
    outside.extend(line(c, false, 0.0));
    if let Some(p) = outside.len().checked_sub(2) {
        outside.insert(p, c.o + (-c.dir.perp() * inset - c.dir * lead).to3(EDGE * 0.5));
    }
    vec![outside, line(a, true, 0.0), line(c, true, 0.0)]
}

fn spiral(b: &mut Body, s: &Sizes, railing: bool, tol: f64) -> Res<()> {
    let (_, step) = s.spiral();
    let (c, outer) = (s.centre(), s.outer());
    let turns = step * f64::from(s.steps - 1) / TAU;
    if turns > 1.0 && s.rise * TAU / step < 2.0 {
        b.notes.push("The turns of the spiral stair are less than 2 m above each other: use a longer run or fewer steps.".into());
    }
    let tread = b.part(Part::new("tread", TREAD));
    let pole = b.part(Part::new("pole", METAL));
    let board = BOARD.min(s.rise * 0.5);
    // Treads overlap the next one a little, as nosings do.
    let over = (NOSING / outer).min(step * 0.2);
    let arcs = ((step + over) / TAU * f64::from(bidcad_mesh::circle_segments(outer, tol))).ceil().clamp(1.0, 64.0) as u32;
    for i in 0..s.steps - 1 {
        let (from, to) = (step * f64::from(i) - over, step * f64::from(i + 1));
        let mut ring = vec![Vec2::polar(c, POLE * 0.6, to), Vec2::polar(c, POLE * 0.6, from)];
        ring.extend((0..=arcs).map(|k| Vec2::polar(c, outer, from + (to - from) * f64::from(k) / f64::from(arcs))));
        let mut m = bidcad_mesh::extrude(&Outline::polygon(&ring).map_err(text)?, board, 0.0).map_err(text)?;
        let z = s.rise * f64::from(i + 1) - board;
        m.points.iter_mut().for_each(|p| p.z += z);
        let mid = Vec2::from_angle(from.midpoint(to));
        // The grain of every tread runs along its length.
        let n = b.part(Part::new("tread", TREAD).uv(Uv::Along(mid.to3(0.0))));
        b.add(m, n);
        // A bracket carries it from the pole.
        let d = mid.to3(0.0);
        let o = c.to3(z);
        let (u, v) = make::across(d);
        let h = 0.045f64.min(s.rise * 0.4);
        let bar = [Vec2::new(-0.012, -h), Vec2::new(0.012, -h), Vec2::new(0.012, 0.0), Vec2::new(-0.012, 0.0)];
        b.add(make::bar(o + d * (POLE * 0.8), o + d * (outer * 0.9), u, v, &bar), pole);
    }
    let _ = tread;
    let high = s.height + if railing { RAIL } else { 0.0 };
    let sides = bidcad_mesh::circle_segments(POLE, tol).max(24);
    b.add(make::rod(c.to3(0.0), c.to3(high), POLE, sides), pole);
    if !railing {
        return Ok(());
    }
    let hand = b.part(Part::new("rail", TREAD));
    let bar = b.part(Part::new("baluster", METAL));
    let edge = outer - 0.03;
    // On the line of the nosings: at the front of a tread it is as high as the tread.
    let at = |t: f64, h: f64| Vec2::polar(c, edge, step * t).to3(s.rise * (t + 1.0) + h);
    let last = f64::from(s.steps - 1);
    let fine = (last * step / 0.1).ceil().clamp(2.0, 4000.0) as u32;
    let line: Vec<Vec3> = (0..=fine).map(|i| at(last * f64::from(i) / f64::from(fine), RAIL - 0.02)).collect();
    b.add(bidcad_mesh::tube(&SweepPath::new(line), 0.02, tol.min(0.001)).map_err(text)?, hand);
    let each = ((step * edge) / 0.12).ceil().clamp(1.0, 20.0) as u32;
    for i in 0..s.steps - 1 {
        for k in 0..each {
            let t = f64::from(i) + (f64::from(k) + 0.5) / f64::from(each);
            let foot = Vec2::polar(c, edge, step * t).to3(s.rise * f64::from(i + 1) - board * 0.5);
            b.add(make::rod(foot, at(t, RAIL - 0.02), 0.007, 8), bar);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stair(kind: StairKind, steps: u32, railing: bool) -> Body {
        let shape = Shape3d::Stair { kind, width: 0.9, height: 2.8, run: 4.2, steps, railing };
        evaluate(&shape, &Eval { k: 1.0, tol: 0.002, joints: None, gables: None, pattern: None, fittings: &[], pieces: None }).unwrap()
    }

    #[test]
    fn every_kind_reaches_the_next_floor_with_closed_solids() {
        for kind in [StairKind::Straight, StairKind::LShaped, StairKind::UShaped, StairKind::Spiral] {
            for steps in [0, 1, 5, 16, 17] {
                let b = stair(kind, steps, false);
                for s in &b.solids {
                    assert!(s.check().is_manifold() && s.volume() > 0.0, "{kind:?} {steps} {:?}", s.check());
                }
                let (lo, hi) = b.bounds().unwrap();
                assert!(lo.z.abs() < 1e-9 && (hi.z - 2.8).abs() < 1e-9, "{kind:?} {steps} {lo:?} {hi:?}");
            }
            let (_, hi) = stair(kind, 16, true).bounds().unwrap();
            assert!((hi.z - 2.8 - RAIL).abs() < 0.05, "{kind:?} {hi:?}");
        }
    }

    #[test]
    fn a_straight_stair_fills_its_rectangle() {
        let (lo, hi) = stair(StairKind::Straight, 16, false).bounds().unwrap();
        assert!(lo.x.abs() < 1e-9 && (hi.x - 0.9).abs() < 1e-9 && lo.y > -0.05 && (hi.y - 4.2).abs() < 0.03, "{lo:?} {hi:?}");
    }
}
