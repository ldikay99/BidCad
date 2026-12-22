//! Roofs: flat, shed, gable and hip, over any simple outline.
//!
//! The outer face is a surface of constant slope above the eaves. A hip roof slopes up from every
//! side. A gable roof is made of wings, one for every rectangle of the outline, whose ridges run
//! into each other; an outline that is not made of rectangles gets a single ridge in the given
//! direction. The space between the walls and a sloping roof is closed by gables, unless walls
//! already stand there.

use bidcad_doc::{RoofKind, Shape3d};
use bidcad_geom::{Mat3, Vec2, Vec3};
use bidcad_mesh::{Op, Outline, Plane, TriMesh};

use super::body::{Body, Finish, Part, make, text};
use super::path::length;
use super::shape::{Eval, long_side, scaled};
use super::{Res, mat};

/// The wall that stands under one side of the outline.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Gable {
    /// Number of the side in the outline of the roof.
    pub side: usize,
    /// Its top, metres in the coordinates of the roof.
    pub top: f64,
    pub thickness: f64,
}

/// Gables of a roof without walls: thickness in metres.
const GABLE: f64 = 0.15;
/// A wall that ends lower than this below the roof does not carry a gable.
const NEAR_TOP: f64 = 0.6;
/// Most rectangles of a gable roof.
const MAX_WINGS: usize = 64;
/// Most sides of an outline that gets gables.
const MAX_SIDES: usize = 256;

/// A roof before it has a thickness, in metres.
pub(crate) struct Form {
    pub kind: RoofKind,
    /// Line of the walls.
    pub walls: Outline,
    /// Everything below the outer face, down to `floor`.
    under: TriMesh,
    /// Triangles of the outer face.
    faces: Vec<[Vec3; 3]>,
    pub eaves: Outline,
    floor: f64,
    /// Vertical distance from the outer face to the underside.
    pub drop: f64,
    /// Height of the underside where a slope crosses the line of the walls.
    pub seat: f64,
}

pub(crate) fn form(shape: &Shape3d, k: f64, tol: f64) -> Res<Form> {
    let Shape3d::Roof { outline, kind, angle, overhang, thickness, ridge } = shape else { return Err("This is not a roof.".into()) };
    // Triangles along a round eave follow it less closely than those of a wall.
    let walls = Outline::new(&scaled(outline, k), &[], (tol * 4.0).max(0.005)).map_err(text)?;
    let t = length(*thickness, k, "thickness of the roof")?;
    let over = if *overhang == 0.0 { 0.0 } else { length(*overhang, k, "overhang of the roof")? };
    let eaves = walls.offset(over).map_err(text)?.into_iter().next().ok_or("The outline of the roof is empty.")?;
    if *kind == RoofKind::Flat {
        let mut under = bidcad_mesh::extrude(&eaves, 1.0, 0.0).map_err(text)?;
        under.points.iter_mut().for_each(|p| p.z -= 1.0);
        let faces = upper(&under);
        return Ok(Form { kind: *kind, walls, under, faces, eaves, floor: -1.0, drop: t, seat: -t });
    }
    if !(angle.is_finite() && *angle > 0.005 && *angle < 1.5) || !ridge.is_finite() {
        return Err("The slope of the roof must be between 0 and 85 degrees.".into());
    }
    let (slope, drop) = (angle.tan(), t / angle.cos());
    let floor = -(2.0 * drop + 1.0);
    let under = match kind {
        RoofKind::Hip => hip(&eaves, *angle, floor)?,
        RoofKind::Shed => {
            let n = Vec2::from_angle(*ridge).perp();
            let low = eaves.outer().iter().map(|p| p.dot(n)).fold(f64::INFINITY, f64::min);
            prism(&eaves, floor, &[Lean { n, low }], slope)?
        }
        _ => gable(&eaves, *ridge, floor, slope)?,
    };
    let faces = upper(&under);
    Ok(Form { kind: *kind, walls, under, faces, eaves, floor, drop, seat: slope * over - drop })
}

fn upper(m: &TriMesh) -> Vec<[Vec3; 3]> {
    (0..m.tris.len()).filter(|i| looks(m, *i) > 0).filter_map(|i| m.triangle(i)).collect()
}

fn moved(m: &TriMesh, z: f64) -> TriMesh {
    let mut m = m.clone();
    m.points.iter_mut().for_each(|p| p.z += z);
    m
}

/// A roof face: it rises from the line `p . n = low` in the direction `n`.
#[derive(Clone, Copy)]
struct Lean {
    n: Vec2,
    low: f64,
}

/// The space over an outline from `floor` up to the lowest of the faces.
fn prism(o: &Outline, floor: f64, faces: &[Lean], slope: f64) -> Res<TriMesh> {
    let top = faces.iter().map(|f| o.outer().iter().map(|p| (p.dot(f.n) - f.low) * slope).fold(0.0, f64::max)).fold(f64::INFINITY, f64::min).max(0.0);
    let mut m = moved(&bidcad_mesh::extrude(o, top + 1.0 - floor, 0.0).map_err(text)?, floor);
    for f in faces {
        let on = f.n * f.low;
        let up = mat::unit(Vec3::new(-f.n.x * slope, -f.n.y * slope, 1.0));
        m = bidcad_mesh::cut_by_plane(&m, &Plane::new(on.to3(0.0), up)).map_err(text)?;
    }
    Ok(m)
}

fn hip(eaves: &Outline, angle: f64, floor: f64) -> Res<TriMesh> {
    let mut m = bidcad_mesh::extrude_to_ridge(eaves, angle).map_err(text)?;
    let top: Vec<[u32; 3]> = (0..m.tris.len()).filter(|i| looks(&m, *i) > 0).filter_map(|i| m.tris.get(i).copied()).collect();
    m.part = vec![0; top.len()];
    m.tris = top;
    Ok(thicken(&m, |p| Vec3::new(p.x, p.y, floor), [0; 3]))
}

/// 1 for a triangle that looks up, -1 down, 0 sideways.
fn looks(m: &TriMesh, i: usize) -> i32 {
    let Some([a, b, c]) = m.triangle(i) else { return 0 };
    let n = (b - a).cross(c - a);
    let l = n.len();
    if n.z > l * 1e-6 {
        1
    } else if n.z < -l * 1e-6 {
        -1
    } else {
        0
    }
}

/// The solid between an open surface and its image under `low`; parts are top, bottom and sides.
fn thicken(top: &TriMesh, low: impl Fn(Vec3) -> Vec3, [upper, lower, side]: [u16; 3]) -> TriMesh {
    let mut out = TriMesh::default();
    let mut index = vec![u32::MAX; top.points.len()];
    let mut edges: std::collections::BTreeMap<(u32, u32), i32> = std::collections::BTreeMap::new();
    for t in &top.tris {
        let v = t.map(|i| {
            let (Some(slot), Some(p)) = (index.get_mut(i as usize), top.points.get(i as usize)) else { return 0 };
            if *slot == u32::MAX {
                *slot = out.points.len() as u32;
                out.points.extend([*p, low(*p)]);
            }
            *slot
        });
        let [a, b, c] = v;
        out.tris.extend([[a, b, c], [a + 1, c + 1, b + 1]]);
        out.part.extend([upper, lower]);
        for (a, b) in [(a, b), (b, c), (c, a)] {
            *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
        }
    }
    for ((a, b), n) in edges {
        let (a, b) = match n {
            1 => (a, b),
            -1 => (b, a),
            _ => continue,
        };
        out.tris.extend([[a, a + 1, b + 1], [a, b + 1, b]]);
        out.part.extend([side; 2]);
    }
    out
}

struct Rect {
    lo: Vec2,
    hi: Vec2,
}

impl Rect {
    fn size(&self) -> Vec2 {
        self.hi - self.lo
    }
}

struct Wing {
    area: Rect,
    /// Its ridge runs along x.
    along: bool,
}

fn gable(eaves: &Outline, ridge: f64, floor: f64, slope: f64) -> Res<TriMesh> {
    let single = |angle: f64| {
        let n = Vec2::from_angle(angle).perp();
        let at = || eaves.outer().iter().map(|p| p.dot(n));
        let (lo, hi) = (at().fold(f64::INFINITY, f64::min), at().fold(f64::NEG_INFINITY, f64::max));
        prism(eaves, floor, &[Lean { n, low: lo }, Lean { n: -n, low: -hi }], slope)
    };
    if eaves.outer().len() <= 4 {
        return single(ridge);
    }
    let turn = long_side(eaves.outer());
    let Some(wings) = wings(eaves, turn, ridge) else { return single(ridge) };
    let back = Mat3::rotate(turn);
    let mut solids = Vec::with_capacity(wings.len());
    for w in &wings {
        let (a, b) = (w.area.lo, w.area.hi);
        let ring: Vec<Vec2> = [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)].map(|p| back.apply(p)).to_vec();
        let o = Outline::polygon(&ring).map_err(text)?;
        let n = if w.along { Vec2::Y } else { Vec2::X };
        let (lo, hi) = (a.dot(n), b.dot(n));
        let n = n.rotate(turn);
        solids.push(prism(&o, floor, &[Lean { n, low: lo }, Lean { n: -n, low: -hi }], slope)?);
    }
    let Some((first, rest)) = solids.split_first() else { return single(ridge) };
    bidcad_mesh::boolean(Op::Union, first, rest).map_err(text)
}

/// The rectangles of an outline whose sides all run along or across `turn`, turned back by it.
fn wings(o: &Outline, turn: f64, ridge: f64) -> Option<Vec<Wing>> {
    let p: Vec<Vec2> = o.outer().iter().map(|p| p.rotate(-turn)).collect();
    let square = p.iter().zip(p.iter().cycle().skip(1)).all(|(a, b)| {
        let d = (*b - *a).normalized();
        d.x.abs().min(d.y.abs()) < 0.01
    });
    if !square || p.len() > 200 {
        return None;
    }
    let lines = |f: fn(&Vec2) -> f64| {
        let mut v: Vec<f64> = p.iter().map(f).collect();
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 0.02);
        v
    };
    let (xs, ys) = (lines(|p| p.x), lines(|p| p.y));
    let (nx, ny) = (xs.len().checked_sub(1)?, ys.len().checked_sub(1)?);
    let get = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(0.0);
    // 0 outside, 1 still open, 2 covered.
    let mut grid = vec![0u8; nx * ny];
    for (i, c) in grid.iter_mut().enumerate() {
        let (x, y) = (i % nx, i / nx);
        let mid = Vec2::new(get(&xs, x).midpoint(get(&xs, x + 1)), get(&ys, y).midpoint(get(&ys, y + 1)));
        *c = u8::from(bidcad_geom::point_in_polygon(&p, mid));
    }
    let cell = |g: &[u8], x: usize, y: usize| if x < nx { g.get(y * nx + x).copied().unwrap_or(0) } else { 0 };
    let area =
        |r: &(usize, usize, usize, usize)| Rect { lo: Vec2::new(get(&xs, r.0), get(&ys, r.1)), hi: Vec2::new(get(&xs, r.2 + 1), get(&ys, r.3 + 1)) };
    // The best rectangle of open cells, by its width and then by its area.
    let best = |g: &[u8]| {
        let mut best: Option<((usize, usize, usize, usize), (i64, f64))> = None;
        for y0 in 0..ny {
            for x0 in 0..nx {
                let mut x1 = nx;
                for y1 in y0..ny {
                    let mut x = x0;
                    while x < x1 && cell(g, x, y1) == 1 {
                        x += 1;
                    }
                    x1 = x;
                    if x1 == x0 {
                        break;
                    }
                    let r = (x0, y0, x1 - 1, y1);
                    let s = area(&r).size();
                    let score = ((s.x.min(s.y) * 100.0).round() as i64, s.x * s.y);
                    if best.as_ref().is_none_or(|(_, b)| score.0 > b.0 || (score.0 == b.0 && score.1 > b.1)) {
                        best = Some((r, score));
                    }
                }
            }
        }
        best.map(|b| b.0)
    };
    let fill = |g: &mut Vec<u8>, r: &(usize, usize, usize, usize)| {
        for y in r.1..=r.3 {
            for x in r.0..=r.2 {
                if let Some(c) = g.get_mut(y * nx + x) {
                    *c = 2;
                }
            }
        }
    };
    let main = best(&grid)?;
    fill(&mut grid, &main);
    let r = area(&main);
    let s = r.size();
    let wanted = (ridge - turn).cos().abs() > 0.5f64.sqrt();
    let along = if (s.x - s.y).abs() < s.x.max(s.y) * 0.05 { wanted } else { s.x > s.y };
    let mut out = vec![Wing { area: r, along }];
    let mut owner = vec![0usize; nx * ny];
    while let Some(r) = best(&grid) {
        if out.len() >= MAX_WINGS {
            return None;
        }
        // The side with the longest contact to what is already covered.
        let mut sides = [(0.0, 0usize); 4];
        for x in r.0..=r.2 {
            let w = get(&xs, x + 1) - get(&xs, x);
            for (s, y) in [(0, r.1.checked_sub(1)), (1, Some(r.3 + 1))] {
                if let (Some(y), Some(side)) = (y, sides.get_mut(s))
                    && cell(&grid, x, y) == 2
                {
                    *side = (side.0 + w, owner.get(y * nx + x).copied().unwrap_or(0));
                }
            }
        }
        for y in r.1..=r.3 {
            let w = get(&ys, y + 1) - get(&ys, y);
            for (s, x) in [(2, r.0.checked_sub(1)), (3, Some(r.2 + 1))] {
                if let (Some(x), Some(side)) = (x, sides.get_mut(s))
                    && cell(&grid, x, y) == 2
                {
                    *side = (side.0 + w, owner.get(y * nx + x).copied().unwrap_or(0));
                }
            }
        }
        let (side, (contact, to)) = sides.into_iter().enumerate().max_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
        let n = out.len();
        fill(&mut grid, &r);
        for y in r.1..=r.3 {
            for x in r.0..=r.2 {
                if let Some(o) = owner.get_mut(y * nx + x) {
                    *o = n;
                }
            }
        }
        let mut a = area(&r);
        let along = side >= 2;
        if contact > 0.0
            && let Some(host) = out.get(to)
        {
            // Into the wing it joins: to its ridge, or a little when the ridges are in line.
            let across = host.along != along;
            let mid = host.area.lo.mid(host.area.hi);
            let reach = |edge: f64, middle: f64, d: f64| if across { middle } else { edge + d };
            match side {
                0 => a.lo.y = reach(a.lo.y, mid.y, -0.5).min(a.lo.y),
                1 => a.hi.y = reach(a.hi.y, mid.y, 0.5).max(a.hi.y),
                2 => a.lo.x = reach(a.lo.x, mid.x, -0.5).min(a.lo.x),
                _ => a.hi.x = reach(a.hi.x, mid.x, 0.5).max(a.hi.x),
            }
        }
        out.push(Wing { area: a, along });
    }
    Some(out)
}

impl Form {
    /// The space above the underside, which walls must leave free.
    pub fn above(&self) -> Res<TriMesh> {
        let (_, hi) = self.under.bounds().ok_or("The roof is empty.")?;
        let column = moved(&bidcad_mesh::extrude(&self.eaves, hi.z + 30.0 - self.floor, 0.0).map_err(text)?, self.floor);
        bidcad_mesh::subtract(&column, &moved(&self.under, -self.drop)).map_err(text)
    }

    pub fn faces(&self) -> &[[Vec3; 3]] {
        &self.faces
    }

    pub fn is_sloping(&self) -> bool {
        self.kind != RoofKind::Flat
    }

    /// The roof itself: outer face, underside and edges are parts 0, 1 and 2.
    fn shell(&self) -> Res<TriMesh> {
        let m = &self.under;
        let mut top = TriMesh { points: m.points.clone(), ..TriMesh::default() };
        for (i, t) in m.tris.iter().enumerate() {
            if looks(m, i) > 0 {
                top.tris.push(*t);
                top.part.push(0);
            }
        }
        // With one unbroken surface the underside is a copy of it.
        let area: f64 = (0..top.tris.len()).filter_map(|i| top.triangle(i)).map(|[a, b, c]| (b - a).cross(c - a).z / 2.0).sum();
        let shell = thicken(&top, |p| Vec3::new(p.x, p.y, p.z - self.drop), [0, 1, 2]);
        let rim: f64 = shell.only_part(2).area();
        let around: f64 = self.eaves.loops().flat_map(|l| l.iter().zip(l.iter().cycle().skip(1))).map(|(a, b)| a.dist(*b)).sum();
        if (area - self.eaves.area()).abs() < 1e-6 * area.max(1.0) && rim <= around * self.drop * (1.0 + 1e-6) + 1e-9 && shell.check().is_closed() {
            return Ok(shell);
        }
        let mut m = bidcad_mesh::subtract(m, &moved(m, -self.drop)).map_err(text)?;
        for i in 0..m.tris.len() {
            let part = match looks(&m, i) {
                1 => 0,
                -1 => 1,
                _ => 2,
            };
            if let Some(p) = m.part.get_mut(i) {
                *p = part;
            }
        }
        Ok(m)
    }

    /// Walls between the seat of the roof and its underside.
    fn gables(&self, known: Option<&[Gable]>) -> Res<Vec<TriMesh>> {
        let ring = self.walls.outer();
        let n = ring.len();
        if !self.is_sloping() || n > MAX_SIDES {
            return Ok(Vec::new());
        }
        let space = moved(&self.under, -self.drop);
        let top = space.bounds().map_or(0.0, |b| b.1.z) + 1.0;
        let get = |i: usize| ring.get(i % n).copied().unwrap_or_default();
        let wall = |i: usize| known.and_then(|k| k.iter().find(|g| g.side == i % n));
        let thick = |i: usize| wall(i).map_or(GABLE, |g| g.thickness);
        let mut out = Vec::new();
        for i in 0..n {
            let base = match wall(i) {
                // A wall that rises into the roof is its own gable.
                Some(g) if g.top > self.seat + 0.3 => continue,
                Some(g) if g.top > self.seat - NEAR_TOP => g.top,
                _ => self.seat,
            };
            let (a, b) = (get(i), get(i + 1));
            let d = (b - a).normalized();
            // Mitred with the sides before and after it.
            let p = inner_corner(a, d, (a - get(i + n - 1)).normalized(), thick(i), thick(i + n - 1));
            let q = inner_corner(b, d, (get(i + 2) - b).normalized(), thick(i), thick(i + 1));
            if (b - a).dot(q - p) <= 0.0 {
                continue;
            }
            let at = |z: f64| [a.to3(z), b.to3(z), q.to3(z), p.to3(z)];
            let panel = make::block(at(base), at(top));
            let m = bidcad_mesh::intersect(&panel, &space).map_err(text)?;
            if m.volume() > 1e-6 {
                out.push(m);
            }
        }
        Ok(out)
    }
}

/// Where the inner faces of two sides that meet in `at` cross. `d` is the direction of this side,
/// `o` that of the other, both counter-clockwise around the outline.
fn inner_corner(at: Vec2, d: Vec2, o: Vec2, own: f64, other: f64) -> Vec2 {
    let (p, q) = (at + d.perp() * own, at + o.perp() * other);
    let turn = d.cross(o);
    if turn.abs() < 0.02 { p } else { p + d * ((q - p).cross(o) / turn) }
}

pub(crate) fn evaluate(shape: &Shape3d, e: &Eval) -> Res<Body> {
    let f = form(shape, e.k, e.tol)?;
    let mut b = Body::default();
    b.part(Part::new("roof", Finish::Or(if f.is_sloping() { "roof.shingle" } else { "roof.membrane" })));
    b.part(Part::new("soffit", Finish::Named("paint.white")));
    b.part(Part::new("fascia", Finish::Named("lacquer.white")));
    let gable = b.part(Part::new("gable", Finish::Named("render.white")));
    b.solids.push(f.shell()?);
    for g in f.gables(e.gables)? {
        b.add(g, gable);
    }
    Ok(b)
}
