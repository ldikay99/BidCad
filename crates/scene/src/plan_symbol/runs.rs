//! Pipes, cables and ducts in the plan: thin ones as a single line, others as two lines that
//! run into those of their neighbours.

use bidcad_doc::{Category3d, Model3d, Shape3d};
use bidcad_geom::{BoxTree, Vec2, Vec3};

use super::draw::{self, arc, beside, rounded};
use super::{PlanLine, PlanPen, PlanSymbol};
use crate::build::{even_scale, run};
use crate::hidden_line::lines;

/// Runs thinner than this (metres) are single lines.
const DOUBLE: f64 = 0.06;
/// Most points of a run in the plan.
const MAX_POINTS: usize = 100_000;
/// Sides closer than this (metres) are one.
const SAME: f64 = 0.001;
/// Ends this far (metres) from each other still meet.
const NEAR: f64 = 0.012;

/// A stretch of a wide run, or a wide leg that goes up or down.
struct Band {
    owner: usize,
    system: Category3d,
    /// Centre line, already rounded. Empty for a leg that goes up.
    way: Vec<Vec2>,
    /// Outline of a leg that goes up.
    riser: Vec<Vec2>,
    half: f64,
    /// Heights that it takes.
    z: (f64, f64),
    /// Whether its two ends are open ends of the run, with their height.
    open: [Option<f64>; 2],
}

/// Symbols of runs that belong together, in metres. `k`: metres per unit.
pub(super) fn symbols(models: &[&Model3d], k: f64) -> Vec<PlanSymbol> {
    let mut out: Vec<PlanSymbol> = Vec::with_capacity(models.len());
    let mut bands: Vec<Band> = Vec::new();
    for (i, m) in models.iter().enumerate() {
        out.push(lay(m, i, k, &mut bands).unwrap_or_default());
    }
    meet(&mut bands);
    outlines(&bands, &mut out);
    out
}

/// Draws what is thin and collects what is wide.
fn lay(m: &Model3d, owner: usize, unit: f64, bands: &mut Vec<Band>) -> Option<PlanSymbol> {
    let Shape3d::Run { path, size, corner } = &m.shape else { return None };
    let k = even_scale(&m.placement)? * unit;
    let size = *size * k;
    let p: Vec<Vec3> = path.iter().map(|p| m.placement.apply(*p) * unit).collect();
    if p.len() > MAX_POINTS || !(size.is_finite() && size.x > 0.0) || !p.iter().all(|p| p.is_finite()) {
        return None;
    }
    let mut s = PlanSymbol::default();
    let legs = run::legs(&p);
    let frames = run::frames(&legs);
    let round = size.y <= 0.0;
    let bend = if corner.is_finite() && *corner > 0.0 {
        corner * k
    } else if round {
        size.x * 1.5
    } else {
        0.0
    };
    let tall = if round { size.x } else { size.y } / 2.0;
    let upright = |l: &run::Leg| (l.b.xy() - l.a.xy()).len() < l.len * 0.02;
    // How far a leg that goes up or down reaches from its middle.
    let reach = |i: Option<usize>, d: Vec2| -> f64 {
        let Some((_, (x, y))) = i.and_then(|i| legs.get(i).zip(frames.get(i))).filter(|(l, _)| upright(l)) else { return 0.0 };
        if round { size.x / 2.0 } else { (x.xy().dot(d).abs() * size.x).max(y.xy().dot(d).abs() * size.y) / 2.0 }
    };
    // Level stretches of one width.
    let mut row: Vec<Vec2> = Vec::new();
    let mut now = Band { owner, system: m.category, way: Vec::new(), riser: Vec::new(), half: 0.0, z: (0.0, 0.0), open: [None; 2] };
    let mut flush = |s: &mut PlanSymbol, row: &mut Vec<Vec2>, b: &Band| {
        let way = rounded(row, bend);
        row.clear();
        if way.len() < 2 {
            return;
        }
        if b.half * 2.0 < DOUBLE {
            s.line(PlanPen::Main, way);
        } else {
            bands.push(Band { way, riser: Vec::new(), ..*b });
        }
    };
    let mut risers = Vec::new();
    for (i, (l, (x, y))) in legs.iter().zip(&frames).enumerate() {
        let z = (l.a.z.min(l.b.z) - tall, l.a.z.max(l.b.z) + tall);
        if upright(l) {
            flush(&mut s, &mut row, &now);
            now.open = [None; 2];
            risers.push((l.a.xy(), x.xy(), y.xy(), z));
            continue;
        }
        let flat = l.b.xy() - l.a.xy();
        let d = flat.normalized();
        let n = d.perp();
        let half = if round { size.x / 2.0 } else { (x.xy().dot(n).abs() * size.x + y.xy().dot(n).abs() * size.y) / 2.0 };
        if !row.is_empty() && (half - now.half).abs() > 1e-6 {
            flush(&mut s, &mut row, &now);
            now.open = [None; 2];
        }
        let (from, to) = (reach(i.checked_sub(1), d), reach(Some(i + 1), d));
        let (from, to) = if from + to < flat.len() { (from, to) } else { (0.0, 0.0) };
        if row.is_empty() {
            row.push(l.a.xy() + d * from);
            now.z = z;
            now.open = [(i == 0).then_some(l.a.z), None];
        }
        now.half = half;
        now.z = (now.z.0.min(z.0), now.z.1.max(z.1));
        now.open[1] = (i + 1 == legs.len()).then_some(l.b.z);
        row.push(l.b.xy() - d * to);
    }
    flush(&mut s, &mut row, &now);
    for (c, x, y, z) in risers {
        let ring = if round {
            // Thin ones stay visible.
            let mut p = arc(c, (size.x / 2.0).max(0.02), 0.0, std::f64::consts::TAU);
            p.pop();
            p
        } else {
            let (x, y) = (x * (size.x / 2.0), y * (size.y / 2.0));
            let mut p = vec![c - x - y, c + x - y, c + x + y, c - x + y];
            if x.cross(y) < 0.0 {
                p.reverse();
            }
            s.line(PlanPen::Fine, [c - x - y, c + x + y]);
            // Air that comes in is crossed out, air that leaves has one diagonal.
            if !matches!(m.category, Category3d::ReturnAir | Category3d::ExhaustAir) {
                s.line(PlanPen::Fine, [c + x - y, c - x + y]);
            }
            p
        };
        s.ring(PlanPen::Main, &ring);
        bands.push(Band { owner, system: m.category, way: Vec::new(), riser: ring, half: 0.0, z, open: [None; 2] });
    }
    Some(s)
}

/// Lengthens the ends of two runs that meet in a corner, so that the corner is whole.
fn meet(bands: &mut [Band]) {
    struct End {
        band: usize,
        last: bool,
        p: Vec3,
        /// Out of the run.
        d: Vec2,
    }
    let mut ends: Vec<End> = Vec::new();
    for (i, b) in bands.iter().enumerate() {
        let (Some(a), Some(z)) = (b.way.first(), b.way.last()) else { continue };
        let (Some(a2), Some(z2)) = (b.way.get(1), b.way.len().checked_sub(2).and_then(|i| b.way.get(i))) else { continue };
        ends.extend(b.open[0].map(|h| End { band: i, last: false, p: a.to3(h), d: (*a - *a2).normalized() }));
        ends.extend(b.open[1].map(|h| End { band: i, last: true, p: z.to3(h), d: (*z - *z2).normalized() }));
    }
    let tree = BoxTree::bulk_load(ends.iter().enumerate().map(|(i, e)| lines::boxed(e.p.xy(), e.p.xy(), NEAR, i)).collect());
    let mut longer: Vec<(usize, bool, Vec2)> = Vec::new();
    let mut found = Vec::new();
    for (i, e) in ends.iter().enumerate() {
        found.clear();
        let p = e.p.xy();
        tree.query_into([p.x - NEAR, p.y - NEAR], [p.x + NEAR, p.y + NEAR], 0, &mut found);
        let of = |i: usize| bands.get(i);
        let near: Vec<(&End, &Band)> = found
            .iter()
            .filter(|j| **j as usize != i)
            .filter_map(|j| ends.get(*j as usize))
            .filter_map(|o| Some((o, of(o.band)?)))
            .filter(|(o, b)| (o.p.z - e.p.z).abs() < b.half + NEAR && of(e.band).is_some_and(|a| a.system == b.system))
            .collect();
        // Where one goes straight on there is no corner to fill.
        if near.iter().any(|(o, _)| o.d.dot(e.d) < -0.98) {
            continue;
        }
        let more = near.iter().map(|(o, b)| {
            let turn = (-o.d).dot(e.d).clamp(-1.0, 1.0).acos();
            if turn < 2.4 { b.half * (turn / 2.0).tan() } else { 0.0 }
        });
        let more = more.fold(0.0, f64::max);
        if more > SAME {
            longer.push((e.band, e.last, e.d * more));
        }
    }
    for (i, last, by) in longer {
        let p = bands.get_mut(i).and_then(|b| if last { b.way.last_mut() } else { b.way.first_mut() });
        if let Some(p) = p {
            *p += by;
        }
    }
}

/// A convex piece of a band.
struct Piece {
    ring: Vec<Vec2>,
    band: usize,
}

/// Outlines of the bands without what lies inside another band of the same system.
fn outlines(bands: &[Band], out: &mut [PlanSymbol]) {
    let mut pieces: Vec<Piece> = Vec::new();
    // Sides with the band on their left.
    let mut sides: Vec<(Vec2, Vec2, usize)> = Vec::new();
    for (i, b) in bands.iter().enumerate() {
        if !b.riser.is_empty() {
            pieces.push(Piece { ring: b.riser.clone(), band: i });
            continue;
        }
        let (l, r) = (beside(&b.way, b.half, false), beside(&b.way, -b.half, false));
        for (l, r) in l.windows(2).zip(r.windows(2)) {
            if let ([a, b], [c, d]) = (l, r) {
                pieces.push(Piece { ring: vec![*c, *d, *b, *a], band: i });
            }
        }
        let ring: Vec<Vec2> = r.iter().chain(l.iter().rev()).copied().collect();
        sides.extend(ring.iter().zip(ring.iter().cycle().skip(1)).filter(|(a, b)| a.dist(**b) > SAME).map(|(a, b)| (*a, *b, i)));
    }
    let of = |r: &[Vec2]| {
        let first = r.first().copied().unwrap_or_default();
        r.iter().fold((first, first), |(a, b), p| (a.min(*p), b.max(*p)))
    };
    let areas = BoxTree::bulk_load(
        pieces
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (a, b) = of(&p.ring);
                lines::boxed(a, b, SAME, i)
            })
            .collect(),
    );
    let borders = BoxTree::bulk_load(sides.iter().enumerate().map(|(i, s)| lines::boxed(s.0, s.1, SAME, i)).collect());
    let one = |a: usize, b: usize| {
        bands.get(a).zip(bands.get(b)).is_some_and(|(x, y)| a != b && x.system == y.system && x.z.0 < y.z.1 + SAME && y.z.0 < x.z.1 + SAME)
    };
    let mut rest: Vec<Vec<(Vec2, Vec2)>> = vec![Vec::new(); out.len()];
    let mut found = Vec::new();
    for (i, (a, b, band)) in sides.iter().enumerate() {
        let (lo, hi, _) = lines::boxed(*a, *b, 0.0, 0);
        let mut gone: Vec<(f64, f64)> = Vec::new();
        found.clear();
        areas.query_into(lo, hi, 0, &mut found);
        for p in found.iter().filter_map(|j| pieces.get(*j as usize)).filter(|p| one(p.band, *band)) {
            gone.extend(within(*a, *b, &p.ring));
        }
        found.clear();
        borders.query_into(lo, hi, 0, &mut found);
        for (j, (c, d, _)) in found.iter().filter_map(|j| Some((*j as usize, sides.get(*j as usize)?))).filter(|(_, s)| one(s.2, *band)) {
            // Ends that touch vanish; of sides on top of each other one stays.
            if (*b - *a).dot(*d - *c) < 0.0 || j < i {
                gone.extend(lines::beside(*a, *b, *c, *d, SAME));
            }
        }
        let list = bands.get(*band).and_then(|b| rest.get_mut(b.owner));
        if let Some(list) = list {
            list.extend(lines::rest(&mut gone, 2.0 * SAME / a.dist(*b)).into_iter().map(|(s, t)| (a.lerp(*b, s), a.lerp(*b, t))));
        }
    }
    for (s, r) in out.iter_mut().zip(&rest) {
        s.lines.extend(draw::chain(r).into_iter().map(|points| PlanLine { points, pen: PlanPen::Main }));
    }
}

/// The stretch of a line inside a convex outline, as fractions. Its border does not count.
fn within(a: Vec2, b: Vec2, ring: &[Vec2]) -> Option<(f64, f64)> {
    let (mut s, mut t) = (0.0f64, 1.0f64);
    for (p, q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let n = (*q - *p).normalized().perp();
        let (d, e) = ((a - *p).dot(n) - SAME, (b - *p).dot(n) - SAME);
        if d <= 0.0 && e <= 0.0 {
            return None;
        }
        if d < 0.0 {
            s = s.max(d / (d - e));
        } else if e < 0.0 {
            t = t.min(d / (d - e));
        }
    }
    (s < t).then_some((s, t))
}
