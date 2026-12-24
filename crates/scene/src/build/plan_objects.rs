//! Surfaces of 2D objects: walls raised from lines by their thickness, 3D faces, filled areas.

use bidcad_doc::{Common, Entity, EntityKind, HatchLoop, LwPolyline, Solid};
use bidcad_geom::{PolyVertex, Vec2, Vec3, bulge_to_arc};
use bidcad_mesh::{Outline, TriMesh};

use super::body::{Body, Part};
use super::mat;
use super::shape::scaled;

/// Filled areas lie this much (metres) above their elevation, so that they show on a floor at
/// the same height.
const LIFT: f64 = 0.001;
const MAX_POINTS: usize = 200_000;

/// The surface of a 2D object in metres, or `None` when it has none.
pub(crate) fn surface(e: &Entity, k: f64, tol: f64) -> Option<Body> {
    let mut m = TriMesh::default();
    let c = &e.common;
    let up = extrusion(c) * k;
    let raised = up.len() > 1e-9;
    match &e.kind {
        EntityKind::Line(l) if raised => strip(&mut m, &[l.a * k, l.b * k], up),
        EntityKind::Circle(q) if raised => {
            let r = (q.radius * k).abs();
            m = bidcad_mesh::cylinder(r, r, up.len(), tol).ok()?;
            let low = q.center.z * k + up.z.min(0.0);
            m.points.iter_mut().for_each(|p| *p = *p + Vec3::new(q.center.x * k, q.center.y * k, low));
        }
        EntityKind::Arc(a) if raised => {
            let sweep = bidcad_geom::ccw_sweep(a.start, a.end);
            let r = (a.radius * k).abs();
            let n = (f64::from(bidcad_mesh::circle_segments(r, tol)) * sweep / std::f64::consts::TAU).ceil().clamp(1.0, 1024.0) as u32;
            let o = a.center * k;
            let line: Vec<Vec3> = (0..=n).map(|i| Vec2::polar(o.xy(), r, a.start + sweep * f64::from(i) / f64::from(n)).to3(o.z)).collect();
            strip(&mut m, &line, up);
        }
        EntityKind::LwPolyline(p) => {
            let z = p.elevation * k;
            if is_wide(p) {
                wide(&mut m, p, k, tol, z, up);
            } else if raised {
                strip(&mut m, &line_of(&p.vertices, p.closed, k, tol, z)?, up);
            }
        }
        EntityKind::Solid(s) | EntityKind::Trace(s) => plate(&mut m, s, k, up),
        EntityKind::Face3d(f) => {
            let [a, b, c, d] = f.corners.map(|p| p * k);
            face(&mut m, a, b, c);
            face(&mut m, a, c, d);
        }
        EntityKind::Hatch(h) if h.solid || h.gradient.is_some() => {
            areas(&mut m, &h.loops, k, tol, h.elevation * k, up);
        }
        EntityKind::Region(r) => areas(&mut m, &r.loops, k, tol, 0.0, up),
        _ => {}
    }
    if m.tris.is_empty() || !m.points.iter().all(|p| p.is_finite() && bidcad_geom::in_range(p.len())) {
        return None;
    }
    m.part = vec![0; m.tris.len()];
    Some(Body::solid(m, Part::body()))
}

/// Direction and height of the thickness.
pub(super) fn extrusion(c: &Common) -> Vec3 {
    if !c.thickness.is_finite() || c.thickness == 0.0 {
        return Vec3::ZERO;
    }
    let n = mat::unit(c.extrusion);
    // Coordinates are world coordinates: a mirrored object keeps its thickness downwards.
    (if n == Vec3::ZERO { Vec3::Z } else { n }) * c.thickness
}

fn face(m: &mut TriMesh, a: Vec3, b: Vec3, c: Vec3) {
    if (b - a).cross(c - a).len() > 1e-12 {
        let n = m.points.len() as u32;
        m.points.extend([a, b, c]);
        m.tris.push([n, n + 1, n + 2]);
    }
}

fn strip(m: &mut TriMesh, line: &[Vec3], up: Vec3) {
    let n = m.points.len() as u32;
    for p in line {
        m.points.extend([*p, *p + up]);
    }
    for i in 1..line.len() as u32 {
        let (a, b) = (n + i * 2 - 2, n + i * 2);
        m.tris.extend([[a, b, b + 1], [a, b + 1, a + 1]]);
    }
}

/// Points of a polyline with bulges.
fn line_of(v: &[PolyVertex], closed: bool, k: f64, tol: f64, z: f64) -> Option<Vec<Vec3>> {
    let mut out: Vec<Vec3> = Vec::with_capacity(v.len() + 1);
    let n = v.len();
    for (i, a) in v.iter().enumerate() {
        let p = a.p * k;
        out.push(p.to3(z));
        let next = if i + 1 < n { v.get(i + 1) } else { v.first().filter(|_| closed) };
        let Some(b) = next else { break };
        let q = b.p * k;
        if let Some((arc, ccw)) = bulge_to_arc(p, q, a.bulge) {
            let sweep = 4.0 * a.bulge.abs().atan();
            let full = f64::from(bidcad_mesh::circle_segments(arc.radius, tol));
            let steps = (full * sweep / std::f64::consts::TAU).ceil().clamp(1.0, 1024.0) as u32;
            let from = arc.center.angle_to(p);
            let turn = if ccw { sweep } else { -sweep };
            out.extend((1..steps).map(|s| Vec2::polar(arc.center, arc.radius, from + turn * f64::from(s) / f64::from(steps)).to3(z)));
        }
        if i + 1 == n {
            out.push(q.to3(z));
        }
        if out.len() > MAX_POINTS {
            return None;
        }
    }
    (out.len() > 1).then_some(out)
}

fn is_wide(p: &LwPolyline) -> bool {
    p.const_width > 0.0 || p.vertices.iter().any(|v| v.start_width > 0.0 || v.end_width > 0.0)
}

/// A polyline with width: flat, or a low wall when it has a thickness too.
fn wide(m: &mut TriMesh, p: &LwPolyline, k: f64, tol: f64, z: f64, up: Vec3) {
    let n = p.vertices.len();
    let pairs = if p.closed { n } else { n.saturating_sub(1) };
    // Edges of the band: left and right points along the line.
    let mut runs: Vec<Vec<(Vec2, Vec2)>> = Vec::new();
    for i in 0..pairs {
        let (Some(a), Some(b)) = (p.vertices.get(i), p.vertices.get((i + 1) % n)) else { continue };
        let Some(line) = line_of(&[*a, *b], false, k, tol, 0.0) else { continue };
        let (w0, w1) = if p.const_width > 0.0 { (p.const_width, p.const_width) } else { (a.start_width, a.end_width) };
        let total = (line.len() - 1).max(1) as f64;
        let mut band: Vec<(Vec2, Vec2)> = Vec::with_capacity(line.len());
        for (j, q) in line.iter().enumerate() {
            let before = j.checked_sub(1).and_then(|h| line.get(h)).unwrap_or(q);
            let after = line.get(j + 1).unwrap_or(q);
            let side = (*after - *before).xy().normalized().perp() * ((w0 + (w1 - w0) * j as f64 / total) * k / 2.0);
            band.push((q.xy() + side, q.xy() - side));
        }
        runs.push(band);
    }
    // Straight neighbours of one width share their corner.
    let count = runs.len();
    for i in 0..if p.closed { count } else { count.saturating_sub(1) } {
        let j = (i + 1) % count.max(1);
        let last = runs.get(i).and_then(|r| Some((*r.get(r.len().checked_sub(2)?)?, *r.last()?)));
        let next = runs.get(j).and_then(|r| Some((*r.first()?, *r.get(1)?)));
        if let (Some((a, b)), Some((c, d))) = (last, next)
            && i != j
        {
            let meet = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| bidcad_geom::line_line_infinite(a, b, c, d).map(|m| m.0);
            let limit = b.0.dist(b.1) * 2.0 + 1e-9;
            if (b.0 - a.0).normalized().cross((d.0 - c.0).normalized()).abs() > 0.02
                && let (Some(l), Some(r)) = (meet(a.0, b.0, c.0, d.0), meet(a.1, b.1, c.1, d.1))
                && l.dist(b.0) < limit
                && r.dist(b.1) < limit
            {
                if let Some(e) = runs.get_mut(i).and_then(|r| r.last_mut()) {
                    *e = (l, r);
                }
                if let Some(s) = runs.get_mut(j).and_then(|r| r.first_mut()) {
                    *s = (l, r);
                }
            }
        }
    }
    let raised = up.len() > 1e-9;
    let (low, high) = if up.z < 0.0 { (up, Vec3::ZERO) } else { (Vec3::ZERO, up) };
    let lift = if raised { 0.0 } else { LIFT };
    for r in runs {
        for w in r.windows(2) {
            let [a, b] = w else { continue };
            let ring = [a.1, b.1, b.0, a.0];
            let at = |o: Vec3| ring.map(|p| p.to3(z + lift) + o);
            slab(m, at(low), raised.then(|| at(high)));
        }
    }
}

/// A flat quad facing up, or a block when it has a top.
fn slab(m: &mut TriMesh, low: [Vec3; 4], high: Option<[Vec3; 4]>) {
    let [a, b, c, d] = low;
    let Some([e, f, g, h]) = high else {
        face(m, a, b, c);
        face(m, a, c, d);
        return;
    };
    face(m, e, f, g);
    face(m, e, g, h);
    face(m, a, c, b);
    face(m, a, d, c);
    for (p, q, r, s) in [(a, b, f, e), (b, c, g, f), (c, d, h, g), (d, a, e, h)] {
        face(m, p, q, r);
        face(m, p, r, s);
    }
}

/// A 2D solid: its third and fourth corners are stored crosswise.
fn plate(m: &mut TriMesh, s: &Solid, k: f64, up: Vec3) {
    let [a, b, d, c] = s.corners.map(|p| p * k);
    let area = (b - a).xy().cross((c - a).xy()) + (c - a).xy().cross((d - a).xy());
    let mut ring = [a, b, c, d];
    if area < 0.0 {
        ring.reverse();
    }
    let raised = up.len() > 1e-9;
    let lift = if raised { Vec3::ZERO } else { Vec3::Z * LIFT };
    let (low, high) = if up.z < 0.0 { (up, Vec3::ZERO) } else { (Vec3::ZERO, up) };
    slab(m, ring.map(|p| p + low + lift), raised.then(|| ring.map(|p| p + high)));
}

/// Filled areas bounded by loops, islands left free.
fn areas(m: &mut TriMesh, loops: &[HatchLoop], k: f64, tol: f64, z: f64, up: Vec3) {
    let outers = loops.iter().filter(|l| l.outer).count();
    let outlines: Vec<Outline> = if outers <= 1 {
        let outer = loops.iter().find(|l| l.outer).or(loops.first());
        let holes: Vec<Vec<PolyVertex>> =
            loops.iter().filter(|l| !outer.is_some_and(|o| std::ptr::eq(*l, o))).map(|l| scaled(&l.vertices, k)).collect();
        outer.and_then(|o| Outline::new(&scaled(&o.vertices, k), &holes, tol).ok()).into_iter().collect()
    } else {
        // Several areas: every island belongs to the area it lies in.
        let outer: Vec<Outline> = loops.iter().filter(|l| l.outer).filter_map(|l| Outline::new(&scaled(&l.vertices, k), &[], tol).ok()).collect();
        let mut holes: Vec<Vec<Vec<PolyVertex>>> = vec![Vec::new(); outer.len()];
        for l in loops.iter().filter(|l| !l.outer) {
            let v = scaled(&l.vertices, k);
            let inside = v.first().and_then(|p| outer.iter().position(|o| o.contains(p.p)));
            if let Some(h) = inside.and_then(|i| holes.get_mut(i)) {
                h.push(v);
            }
        }
        outer
            .iter()
            .zip(holes)
            .filter_map(|(o, h)| {
                let v: Vec<PolyVertex> = o.outer().iter().map(|p| PolyVertex::new(*p)).collect();
                Outline::new(&v, &h, tol).ok()
            })
            .collect()
    };
    for o in outlines {
        let made = if up.len() > 1e-9 { bidcad_mesh::extrude(&o, if up.z < 0.0 { -up.len() } else { up.len() }, 0.0) } else { o.to_mesh() };
        let Ok(mut t) = made else { continue };
        let lift = if up.len() > 1e-9 { 0.0 } else { LIFT };
        t.points.iter_mut().for_each(|p| p.z += z + lift);
        let n = m.points.len() as u32;
        m.points.extend(t.points);
        m.tris.extend(t.tris.iter().map(|t| t.map(|i| i + n)));
    }
}
