//! Symbols of the parts of a building other than walls, in metres.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, TAU};

use bidcad_doc::{Category3d, LightKind, Model3d, Shape3d, StairKind};
use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::Outline;

use super::draw::{arc, beside};
use super::{CUT, PlanPen, PlanSymbol, TOL, metres};
use crate::build::path::length;
use crate::build::stair::{POLE, Sizes, rails, sizes};
use crate::build::{Res, mat, railing, roof, shape, walk};

/// Most points of a railing or an outline in the plan.
const MAX_POINTS: usize = 100_000;

/// The symbol of an upright object and the height of its lowest point, in its own coordinates.
/// `Err`: it has none, and is drawn as it looks from above.
pub(super) fn symbol(m: &Model3d, k: f64) -> Res<(PlanSymbol, f64)> {
    if m.category == Category3d::Vegetation {
        return Err("Plants have a crown.".into());
    }
    let mut s = PlanSymbol::default();
    let size = |v: f64| length(v, k, "size");
    let v = Vec2::new;
    // Outline, height and lowest point of simple solids.
    let (o, height, low) = match &m.shape {
        Shape3d::Box { size: b } => (Outline::rectangle(Vec2::ZERO, v(size(b.x)?, size(b.y)?)), size(b.z)?, 0.0),
        Shape3d::Wedge { size: b } => (Outline::rectangle(Vec2::ZERO, v(size(b.x)?, size(b.y)?)), size(b.z)?, 0.0),
        Shape3d::Cylinder { radius, top_radius, height } => {
            let r = size(radius.max(*top_radius))?;
            let small = radius.min(*top_radius) * k;
            if small > TOL * 2.0 && r - small > TOL * 2.0 {
                s.circle(PlanPen::Main, Vec2::ZERO, small);
            }
            (Outline::circle(Vec2::ZERO, r, TOL), size(*height)?, 0.0)
        }
        Shape3d::Sphere { radius } => {
            let r = size(*radius)?;
            (Outline::circle(Vec2::ZERO, r, TOL), 0.0, -r)
        }
        Shape3d::Torus { radius, tube } => {
            let (r, t) = (size(*radius)?, size(*tube)?);
            if r > t {
                s.circle(PlanPen::Main, Vec2::ZERO, r - t);
            }
            (Outline::circle(Vec2::ZERO, r + t, TOL), 0.0, -t)
        }
        Shape3d::Extrude { profile, height, taper } if *taper == 0.0 && height.is_finite() => {
            (Ok(shape::outline(profile, k, TOL)?), height.abs() * k, height.min(0.0) * k)
        }
        Shape3d::Slab { profile, thickness } => {
            let o = shape::outline(profile, k, TOL)?;
            let pen = if m.category == Category3d::Ceiling { PlanPen::Dashed } else { PlanPen::Main };
            o.loops().for_each(|l| s.ring(pen, l));
            return Ok((s, -size(*thickness)?));
        }
        Shape3d::Roof { .. } => return Ok((roof_lines(m, k)?, 0.0)),
        Shape3d::Building { rule } => {
            for (i, l) in crate::build::building_plan(rule, k)?.iter().enumerate() {
                s.ring(if i == 0 { PlanPen::Main } else { PlanPen::Fine }, l);
            }
            return Ok((s, 0.0));
        }
        Shape3d::Text { .. } => {
            let (band, z) = crate::build::letter_plan(&m.shape, k)?;
            let o = Outline::new(&band, &[], TOL).map_err(|e| e.to_string())?;
            o.loops().for_each(|l| s.ring(PlanPen::Main, l));
            return Ok((s, z[0]));
        }
        Shape3d::Stair { railing, .. } => return Ok((stair(&sizes(&m.shape, k)?, *railing), 0.0)),
        Shape3d::Railing { path, glass, .. } => return Ok((balustrade(&metres(path, k)?, *glass)?, 0.0)),
        _ => return Err("It has no symbol of its own.".into()),
    };
    let o = o.map_err(|e| e.to_string())?;
    // Columns are cut like walls.
    let cut = matches!(m.category, Category3d::Structure) && height > CUT;
    if cut {
        s.fill(&o);
    }
    o.loops().for_each(|l| s.ring(if cut { PlanPen::Cut } else { PlanPen::Main }, l));
    Ok((s, low))
}

/// Eaves, ridges, hips and valleys, all of them above the cut.
fn roof_lines(m: &Model3d, k: f64) -> Res<PlanSymbol> {
    let form = roof::form(&m.shape, k, 0.002)?;
    let mut s = PlanSymbol::default();
    form.eaves.loops().for_each(|l| s.ring(PlanPen::Dashed, l));
    let key = |p: &Vec3| ((p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64);
    let mut edges: BTreeMap<_, Vec<(Vec3, Vec2, Vec2)>> = BTreeMap::new();
    for [a, b, c] in form.faces() {
        let n = mat::unit((*b - *a).cross(*c - *a));
        for (p, q) in [(a, b), (b, c), (c, a)] {
            let (u, w) = (key(p), key(q));
            edges.entry((u.min(w), u.max(w))).or_default().push((n, p.xy(), q.xy()));
        }
    }
    let folds: Vec<(Vec2, Vec2)> = edges
        .values()
        .filter_map(|e| match e.as_slice() {
            // Neighbours of a round roof turn only a little.
            [(n, p, q), (o, ..)] if n.dot(*o) < 0.995 => Some((*p, *q)),
            _ => None,
        })
        .collect();
    super::draw::chain(&folds).into_iter().for_each(|l| s.line(PlanPen::Dashed, l));
    Ok(s)
}

/// Two lines for the handrail, or three for a glass balustrade.
fn balustrade(path: &[Vec3], glass: bool) -> Res<PlanSymbol> {
    let (p, closed) = railing::clean(path);
    let mut p: Vec<Vec2> = p.iter().map(|p| p.xy()).collect();
    p.dedup_by(|a, b| a.dist(*b) < 1e-4);
    if p.len() < 2 || p.len() > MAX_POINTS {
        return Err("The railing needs at least two different points.".into());
    }
    if closed && p.len() > 3 {
        p.pop();
    }
    let mut s = PlanSymbol::default();
    band(&mut s, PlanPen::Main, &p, 0.021, closed && p.len() > 2);
    if glass {
        s.line(PlanPen::Fine, p);
    }
    Ok(s)
}

/// A strip of constant width around a path.
fn band(s: &mut PlanSymbol, pen: PlanPen, p: &[Vec2], half: f64, closed: bool) {
    let (left, mut right) = (beside(p, half, closed), beside(p, -half, closed));
    if closed {
        s.ring(pen, &left);
        s.ring(pen, &right);
    } else {
        right.reverse();
        s.ring(pen, &[left, right].concat());
    }
}

/// Treads, an arrow that points up, and a break line where the plan cuts the stair.
fn stair(z: &Sizes, railing: bool) -> PlanSymbol {
    let mut s = PlanSymbol::default();
    if z.kind == StairKind::Spiral {
        spiral(&mut s, z);
        return s;
    }
    let (flights, landing) = z.flights();
    let w = z.width;
    let mut way: Vec<Vec2> = Vec::new();
    for f in &flights {
        let across = -f.dir.perp();
        let at = |x: f64, y: f64| f.o.xy() + across * x + f.dir * y;
        let n = f.risers.saturating_sub(1);
        let far = z.going * f64::from(n);
        // How far along the flight the treads are below the cut.
        let below = ((CUT - f.o.z) / z.rise * z.going).clamp(0.0, far);
        let cut = below > z.going * 0.5 && below < far - z.going * 0.5;
        let low = if cut {
            below
        } else if f.o.z >= CUT {
            0.0
        } else {
            far
        };
        for i in 0..=n {
            let y = z.going * f64::from(i);
            let pen = if y > low + 1e-9 { PlanPen::Dashed } else { PlanPen::Fine };
            s.line(pen, [at(0.0, y), at(w, y)]);
        }
        for x in [0.0, w] {
            for (a, b, pen) in [(0.0, low, PlanPen::Main), (low, far, PlanPen::Dashed)] {
                if b - a > 1e-6 {
                    s.line(pen, [at(x, a), at(x, b)]);
                }
            }
        }
        if cut {
            // A slanting line with a kink, and a second one beside it.
            let lean = (z.going * 0.8).min(far - low).min(low);
            for d in [0.0, 0.04] {
                let p = |x: f64, y: f64| at(w * x, low - lean / 2.0 + lean * x + y + d);
                s.line(PlanPen::Fine, [p(-0.05, 0.0), p(0.42, 0.0), p(0.47, 0.1), p(0.53, -0.1), p(0.58, 0.0), p(1.05, 0.0)]);
            }
        }
        if way.is_empty() {
            way.push(at(w / 2.0, 0.0));
        } else if let Some((o, size)) = landing {
            // Round the middle of the landing.
            let y = o.y + w / 2.0;
            way.push(Vec2::new(w / 2.0, y));
            if z.kind == StairKind::UShaped {
                way.push(Vec2::new(size.x - w / 2.0, y));
            }
        }
        way.push(at(w / 2.0, far));
    }
    if let Some((o, size)) = landing {
        // The sides of the landing where no flight starts.
        let pen = if o.z > CUT { PlanPen::Dashed } else { PlanPen::Main };
        let (a, b) = (o.xy(), o.xy() + size);
        let mut p = vec![a, Vec2::new(a.x, b.y), b];
        if z.kind == StairKind::UShaped {
            p.push(Vec2::new(b.x, a.y));
            s.line(pen, [Vec2::new(w, a.y), Vec2::new(b.x - w, a.y)]);
        } else {
            s.line(pen, [Vec2::new(w, a.y), Vec2::new(b.x, a.y)]);
        }
        s.line(pen, p);
    }
    arrow(&mut s, way, (w * 0.12).min(0.12));
    if railing {
        // Only what is below the cut: above it the dashed edge of the stair is enough.
        for l in rails(z, &flights, landing) {
            let mut low: Vec<Vec2> = Vec::new();
            let mut last: Option<Vec3> = None;
            for p in l {
                if let Some(a) = last.filter(|a| a.z < CUT && p.z > CUT) {
                    low.push(a.xy().lerp(p.xy(), (CUT - a.z) / (p.z - a.z)));
                }
                if p.z > CUT {
                    break;
                }
                low.push(p.xy());
                last = Some(p);
            }
            if low.len() > 1 {
                s.line(PlanPen::Fine, low);
            }
        }
    }
    s
}

/// A line with a circle where it starts and a head where it ends.
fn arrow(s: &mut PlanSymbol, way: Vec<Vec2>, size: f64) {
    if let [first, ..] = way.as_slice() {
        s.circle(PlanPen::Fine, *first, size * 0.35);
    }
    if let [.., a, b] = way.as_slice() {
        let d = (*b - *a).normalized() * size;
        let n = d.perp() * 0.4;
        s.line(PlanPen::Fine, [*b - d + n, *b, *b - d - n]);
    }
    s.line(PlanPen::Fine, way);
}

fn spiral(s: &mut PlanSymbol, z: &Sizes) {
    let (walk, step) = z.spiral();
    let (c, outer) = (z.centre(), z.outer());
    let treads = z.steps - 1;
    // From above, the last turn covers the ones below it.
    let turns = (step * f64::from(treads)).min(TAU);
    let all = (turns / step).round() as u32;
    let cut = ((CUT / z.rise).floor() as u32).min(all);
    s.circle(PlanPen::Main, c, POLE);
    for i in 0..=all {
        let pen = if i > cut { PlanPen::Dashed } else { PlanPen::Fine };
        let d = Vec2::from_angle(step * f64::from(i));
        s.line(pen, [c + d * POLE, c + d * outer]);
    }
    let low = step * f64::from(cut);
    s.line(PlanPen::Main, arc(c, outer, 0.0, low));
    if turns > low + 1e-6 {
        s.line(PlanPen::Dashed, arc(c, outer, low, turns));
        for a in [low, low + 0.04 / outer] {
            let at = |r: f64, turn: f64| c + Vec2::from_angle(a + turn / r) * r;
            let half = POLE + (outer - POLE) / 2.0;
            s.line(PlanPen::Fine, [at(POLE, 0.0), at(half - 0.04, 0.0), at(half, 0.08), at(half + 0.04, -0.08), at(outer * 1.05, 0.0)]);
        }
    }
    // The arrow stays clear of the pole and of the edge.
    let mut way = arc(c, walk, 0.0, turns - step * 0.3);
    let head = way.last().copied();
    if let Some(p) = head {
        // The head follows the curve.
        let d = (p - c).normalized().perp();
        way.push(p + d * 0.01);
    }
    arrow(s, way, 0.1);
}

/// Lights and cameras: a sign with the size of a lamp, whatever the scale of the plan.
pub(super) fn glyph(m: &Model3d, unit: f64) -> PlanSymbol {
    let mut s = PlanSymbol { screen_only: true, ..PlanSymbol::default() };
    let at = walk::aim(&m.placement, unit);
    let c = mat::origin(&at).xy();
    // Down is where it points without a direction in the plan.
    let ahead = -mat::turn(&at, Vec3::Z).xy();
    let tilted = ahead.len() > 0.05;
    let ray = |a: f64, r: (f64, f64)| [Vec2::polar(c, r.0, a), Vec2::polar(c, r.1, a)];
    match &m.shape {
        Shape3d::Light { kind, size, .. } => {
            match kind {
                LightKind::Point => {
                    s.circle(PlanPen::Main, c, 0.08);
                    (0..4).for_each(|i| s.line(PlanPen::Fine, ray(FRAC_PI_2 * (f64::from(i) + 0.5), (0.0, 0.08))));
                }
                LightKind::Spot => {
                    s.circle(PlanPen::Main, c, 0.08);
                    s.circle(PlanPen::Fine, c, 0.04);
                }
                LightKind::Sun => {
                    s.circle(PlanPen::Main, c, 0.15);
                    (0..8).for_each(|i| s.line(PlanPen::Fine, ray(TAU / 8.0 * f64::from(i), (0.2, 0.3))));
                }
                LightKind::Area => {
                    let h = if size.is_finite() { *size * (unit * 0.5) } else { Vec2::ZERO };
                    let (w, d) = (h.x.max(0.02), if h.y > 0.0 { h.y } else { h.x }.max(0.02));
                    let p = |x: f64, y: f64| at.apply(Vec3::new(x * w, y * d, 0.0)).xy();
                    s.ring(PlanPen::Main, &[p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)]);
                    s.line(PlanPen::Fine, [p(-1.0, -1.0), p(1.0, 1.0)]);
                    s.line(PlanPen::Fine, [p(1.0, -1.0), p(-1.0, 1.0)]);
                }
            }
            if tilted && *kind != LightKind::Point {
                arrow(&mut s, vec![c, c + ahead.normalized() * 0.4], 0.08);
            }
        }
        Shape3d::Camera { fov, .. } => {
            // Seen from above when it looks straight down.
            let d = if tilted { ahead.normalized() } else { mat::turn(&at, mat::Y).xy().normalized() };
            let n = d.perp();
            let p = |x: f64, y: f64| c + d * x + n * y;
            s.ring(PlanPen::Main, &[p(-0.25, -0.08), p(-0.05, -0.08), p(-0.05, 0.08), p(-0.25, 0.08)]);
            s.ring(PlanPen::Main, &[p(-0.05, -0.03), p(0.0, -0.06), p(0.0, 0.06), p(-0.05, 0.03)]);
            if tilted {
                let half = if fov.is_finite() { (fov / 2.0).clamp(0.02, 1.4) } else { 0.5 };
                for a in [-half, half] {
                    let e = d.rotate(a);
                    s.line(PlanPen::Fine, [c + e * 0.1, c + e]);
                }
            }
        }
        _ => {}
    }
    s
}

/// The way of a camera tour with an arrow where it ends, and its stops with the way they look.
pub(super) fn tour(stops: &[bidcad_doc::TourStop3d], closed: bool, m: &Model3d, unit: f64) -> PlanSymbol {
    let mut s = PlanSymbol::default();
    let list = crate::tour::placed(stops, &m.placement, unit);
    let Some(way) = crate::tour::Motion::new(&list, closed) else { return s };
    // Long tours get fewer points for each stretch.
    let each = (MAX_POINTS / 2 / way.stretches().max(1)).clamp(1, 12);
    // One line for each part without a cut.
    for part in way.lines(each) {
        let mut line: Vec<Vec2> = Vec::new();
        for (_, p) in part {
            if !line.last().is_some_and(|l| l.dist(p.xy()) < TOL) {
                line.push(p.xy());
            }
        }
        if line.len() > 1 {
            arrow(&mut s, line, 0.2);
        }
    }
    for k in list.iter().filter(|k| crate::tour::usable(k)) {
        let c = k.position.xy();
        s.circle(PlanPen::Main, c, 0.06);
        let d = (k.target - k.position).xy();
        if d.len() > 0.05 {
            s.line(PlanPen::Fine, [c + d.normalized() * 0.06, c + d.normalized() * 0.35]);
        }
    }
    s
}

/// Something to see and to pick for an object that cannot be drawn: its outline from the
/// definition, or a cross.
pub(super) fn fallback(m: &Model3d, unit: f64) -> PlanSymbol {
    let mut s = PlanSymbol::default();
    let good = |p: &Vec2| p.is_finite() && p.len() < 1e12;
    for (v, closed) in m.shape.plan_outline() {
        let p = bidcad_geom::Polyline { vertices: v, closed }.tessellate(TOL / unit);
        let p: Vec<Vec2> = p.iter().map(|p| m.placement.apply(p.to3(0.0)).xy() * unit).collect();
        if p.len() > 1 && p.len() < MAX_POINTS && p.iter().all(good) && p.iter().any(|q| p.first().is_some_and(|f| f.dist(*q) > TOL)) {
            s.line(PlanPen::Main, p);
        }
    }
    let c = m.origin().xy() * unit;
    if s.lines.is_empty() && good(&c) {
        for d in [Vec2::new(0.1, 0.1), Vec2::new(0.1, -0.1)] {
            s.line(PlanPen::Main, [c - d, c + d]);
        }
    }
    s
}
