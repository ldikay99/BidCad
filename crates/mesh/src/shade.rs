//! Data for drawing and exporting: normals, texture coordinates, parts and feature edges.

use bidcad_geom::{Vec2, Vec3};

use crate::util::{At, NONE, Pool, Sets, area_vector, edge_key, invalid, unit};
use crate::{Result, TriMesh};

/// Triangles with one material.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartRange {
    pub part: u16,
    /// First position in [`Shaded::indices`].
    pub start: u32,
    /// Number of indices (three per triangle).
    pub count: u32,
}

/// Vertex arrays ready for a renderer or an exporter, all of the same length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shaded {
    pub positions: Vec<[f32; 3]>,
    /// Unit length.
    pub normals: Vec<[f32; 3]>,
    /// Distances along the surface in the units of the mesh: horizontal and up on walls and
    /// slopes, x and y on floors.
    pub uvs: Vec<[f32; 2]>,
    /// Three per triangle, counter-clockwise from outside, ordered by part.
    pub indices: Vec<u32>,
    /// One range for every part in use, in order of part number.
    pub parts: Vec<PartRange>,
    /// Sharp and open edges as pairs of points; pieces in line are one edge.
    pub edges: Vec<[[f32; 3]; 2]>,
}

/// Slopes flatter than this (cosine of 10 degrees) are textured like floors.
const FLOOR: f64 = 0.984_807_753_012_208;

fn narrow(p: Vec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// Directions of u and v on a surface with unit normal `n`.
fn texture_axes(n: Vec3) -> (Vec3, Vec3) {
    let h = n.xy().len();
    if n.z.abs() >= FLOOR || h == 0.0 {
        return (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
    }
    let u = Vec3::new(-n.y / h, n.x / h, 0.0);
    (u, n.cross(u))
}

/// Prepares a mesh for display. Neighbouring triangles that meet at less than `crease_angle`
/// (radians; 30 degrees suits buildings) are shaded as one smooth surface, others get a sharp
/// edge. Texture coordinates are continuous over flat faces, around cylinders and, as far as
/// possible, over other curved surfaces.
pub fn shade(mesh: &TriMesh, crease_angle: f64) -> Result<Shaded> {
    mesh.validate()?;
    if !(0.0..=std::f64::consts::PI).contains(&crease_angle) {
        return Err(invalid("the crease angle must be between 0 and 180 degrees"));
    }
    let limit = crease_angle.cos() - 1e-9;
    // Triangles by part; everything below follows this order.
    let mut order: Vec<u32> = (0..mesh.tris.len() as u32).collect();
    order.sort_by_key(|t| (mesh.part.at(*t), *t));
    let mut pool = Pool::new(mesh.aabb().tolerance());
    let mut index = vec![NONE; mesh.points.len()];
    let mut tris: Vec<[u32; 3]> = Vec::with_capacity(order.len());
    let mut parts: Vec<PartRange> = Vec::new();
    for t in order {
        let v = mesh.tris.at(t).map(|i| {
            if index.at(i) == NONE {
                index.put(i, pool.add(mesh.points.at(i)));
            }
            index.at(i)
        });
        if !crate::mesh::distinct(v) {
            continue;
        }
        let part = mesh.part.at(t);
        if parts.last().is_none_or(|p| p.part != part) {
            parts.push(PartRange { part, start: tris.len() as u32 * 3, count: 0 });
        }
        if let Some(p) = parts.last_mut() {
            p.count += 3;
        }
        tris.push(v);
    }
    let corner = |v: [u32; 3]| v.map(|i| pool.at(i));
    let area: Vec<Vec3> = tris
        .iter()
        .map(|v| {
            let [a, b, c] = corner(*v);
            let n = area_vector(a, b, c);
            let longest = (b - a).len().max((c - b).len()).max((a - c).len());
            // A sliver has no direction worth using; it takes that of its neighbours.
            if n.len() <= longest * pool.tol { Vec3::ZERO } else { n }
        })
        .collect();
    let normal: Vec<Vec3> = area.iter().map(|n| unit(*n)).collect();

    // Edges: (from smaller to larger point, triangle, corner it starts at).
    let mut half: Vec<(u32, u32, u32, u32)> = Vec::with_capacity(tris.len() * 3);
    for (t, v) in tris.iter().enumerate() {
        for i in 0..3u32 {
            let (a, b) = edge_key(v.at(i), v.at((i + 1) % 3));
            half.push((a, b, t as u32, i));
        }
    }
    let mut half = by_point(&half, pool.pts.len(), |h| h.0);
    half.chunk_by_mut(|x, y| x.0 == y.0).for_each(|h| h.sort_unstable());
    let mut corners = Sets::new(tris.len() * 3);
    let mut smooth: Vec<[u32; 3]> = vec![[NONE; 3]; tris.len()];
    let mut features: Vec<(u32, u32)> = Vec::new();
    for run in half.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
        if let [(a, b, t, i), (_, _, s, j)] = run {
            let (n, m) = (normal.at(*t), normal.at(*s));
            let opposite = tris.at(*t).at(*i) != tris.at(*s).at(*j);
            let sliver = n == Vec3::ZERO || m == Vec3::ZERO;
            if opposite && (sliver || n.dot(m) > limit) {
                corners.join(t * 3 + i, s * 3 + (j + 1) % 3);
                corners.join(t * 3 + (i + 1) % 3, s * 3 + j);
                if let Some(x) = smooth.get_mut(*t as usize) {
                    x.put(*i, *s);
                }
                if let Some(x) = smooth.get_mut(*s as usize) {
                    x.put(*j, *t);
                }
            } else {
                features.push((*a, *b));
            }
        } else if let Some((a, b, ..)) = run.first() {
            features.push((*a, *b));
        }
    }

    // Normals of every fan of smoothly joined corners.
    let mut fan = vec![Vec3::ZERO; tris.len() * 3];
    for (t, v) in tris.iter().enumerate() {
        let p = corner(*v);
        for i in 0..3u32 {
            let (o, a, b) = (p.at(i), p.at((i + 1) % 3), p.at((i + 2) % 3));
            let (x, y) = (a - o, b - o);
            let angle = x.cross(y).len().atan2(x.dot(y));
            let r = corners.find(t as u32 * 3 + i);
            let old = fan.at(r);
            fan.put(r, old + area.at(t) * angle);
        }
    }

    let uv = texture(&tris, &normal, &smooth, |i| pool.at(i));
    let mut out = Shaded { parts, ..Shaded::default() };
    out.indices.reserve(tris.len() * 3);
    // Vertices already made for each fan: its first and last one, and the next one of each.
    let mut made = vec![[NONE; 2]; tris.len() * 3];
    let mut next: Vec<u32> = Vec::new();
    let mut exact: Vec<(Vec3, Vec2)> = Vec::new();
    for (t, v) in tris.iter().enumerate() {
        let p = corner(*v);
        let size = || (p.at(1u32) - p.at(0u32)).len().max((p.at(2u32) - p.at(1u32)).len()).max((p.at(0u32) - p.at(2u32)).len());
        for i in 0..3u32 {
            let c = t as u32 * 3 + i;
            let r = corners.find(c);
            let own = normal.at(t);
            let mut n = unit(fan.at(r));
            if own != Vec3::ZERO && (n == Vec3::ZERO || n.dot(own) < limit) {
                // The tip of a cone has no common normal.
                n = own;
            } else if n == Vec3::ZERO {
                n = Vec3::Z;
            }
            let here = uv.at(c);
            let [first, last] = made.at(r);
            let mut k = first;
            while k != NONE {
                let (m, w) = exact.at(k);
                if m.dot(n) > 1.0 - 1e-9 && w.dist(here) <= size() * 0.2 {
                    break;
                }
                k = next.get(k as usize).copied().unwrap_or(NONE);
            }
            if k == NONE {
                k = exact.len() as u32;
                exact.push((n, here));
                next.push(NONE);
                next.put(last, k);
                made.put(r, [if first == NONE { k } else { first }, k]);
                out.positions.push(narrow(p.at(i)));
                out.normals.push(narrow(n));
                out.uvs.push([here.x as f32, here.y as f32]);
            }
            out.indices.push(k);
        }
    }
    out.edges = join_lines(&features, pool.pts.len(), |i| pool.at(i)).into_iter().map(|(a, b)| [narrow(pool.at(a)), narrow(pool.at(b))]).collect();
    Ok(out)
}

/// The items in order of the point they belong to, one of `points`; those of one point keep their
/// order.
fn by_point<T: Copy + Default>(items: &[T], points: usize, of: impl Fn(&T) -> u32) -> Vec<T> {
    // Where the next item of each point goes.
    let mut to = vec![0u32; points + 1];
    for i in items {
        if let Some(n) = to.get_mut(of(i) as usize + 1) {
            *n += 1;
        }
    }
    let mut sum = 0;
    for t in &mut to {
        sum += *t;
        *t = sum;
    }
    let mut out = vec![T::default(); items.len()];
    for i in items {
        if let Some(n) = to.get_mut(of(i) as usize) {
            out.put(*n, *i);
            *n += 1;
        }
    }
    out
}

/// Texture coordinates of every corner. Each triangle is unrolled next to the smooth neighbour it
/// was reached from, so a pattern runs on around a curve.
fn texture(tris: &[[u32; 3]], normal: &[Vec3], smooth: &[[u32; 3]], at: impl Fn(u32) -> Vec3) -> Vec<Vec2> {
    let mut uv = vec![Vec2::ZERO; tris.len() * 3];
    let mut done = vec![false; tris.len()];
    let mut queue = std::collections::VecDeque::new();
    for seed in 0..tris.len() as u32 {
        if done.at(seed) || normal.at(seed) == Vec3::ZERO {
            continue;
        }
        done.put(seed, true);
        queue.push_back((seed, Vec2::ZERO));
        while let Some((t, shift)) = queue.pop_front() {
            let v = tris.at(t);
            let axes = texture_axes(normal.at(t));
            let map = |(u, w): (Vec3, Vec3), p: Vec3| Vec2::new(u.dot(p), w.dot(p));
            for i in 0..3u32 {
                uv.put(t * 3 + i, map(axes, at(v.at(i))) + shift);
            }
            let n = smooth.at(t);
            for i in 0..3u32 {
                let s = n.at(i);
                if s == NONE || done.at(s) {
                    continue;
                }
                done.put(s, true);
                if normal.at(s) == Vec3::ZERO {
                    // A sliver is painted with the triangle it leans on.
                    for (k, p) in tris.at(s).into_iter().enumerate() {
                        uv.put(s * 3 + k as u32, map(axes, at(p)) + shift);
                    }
                    continue;
                }
                let next = texture_axes(normal.at(s));
                let middle = (at(v.at(i)) + at(v.at((i + 1) % 3))) * 0.5;
                let shift = if next == axes { shift } else { map(axes, middle) + shift - map(next, middle) };
                queue.push_back((s, shift));
            }
        }
    }
    uv
}

/// Joins edges that continue each other in a straight line.
fn join_lines(edges: &[(u32, u32)], points: usize, at: impl Fn(u32) -> Vec3) -> Vec<(u32, u32)> {
    // Edge ends sorted by point: (point, edge, end).
    let ends: Vec<(u32, u32, u32)> = edges.iter().enumerate().flat_map(|(e, (a, b))| [(*a, e as u32, 0), (*b, e as u32, 1)]).collect();
    let ends = by_point(&ends, points, |e| e.0);
    let far = |e: u32, end: u32| {
        let (a, b) = edges.at(e);
        if end == 0 { b } else { a }
    };
    // The edge that carries on at each end.
    let mut next = vec![[NONE; 2]; edges.len()];
    for run in ends.chunk_by(|x, y| x.0 == y.0) {
        if run.len() > 64 {
            continue;
        }
        let dir: Vec<Vec3> = run.iter().map(|(p, e, end)| unit(at(far(*e, *end)) - at(*p))).collect();
        let mut taken = vec![false; run.len()];
        for i in 0..run.len() {
            if taken.at(i) {
                continue;
            }
            let j = (i + 1..run.len()).find(|j| !taken.at(*j) && dir.at(i).dot(dir.at(*j)) < 0.0 && dir.at(i).cross(dir.at(*j)).len() < 1e-6);
            if let Some(j) = j {
                taken.put(j, true);
                let ((_, e, x), (_, f, y)) = (run.at(i), run.at(j));
                if let Some(n) = next.get_mut(e as usize) {
                    n.put(x, f);
                }
                if let Some(n) = next.get_mut(f as usize) {
                    n.put(y, e);
                }
            }
        }
    }
    let mut used = vec![false; edges.len()];
    let mut out = Vec::new();
    for e in 0..edges.len() as u32 {
        if used.at(e) {
            continue;
        }
        used.put(e, true);
        let mut tips = [0u32; 2];
        for end in [0u32, 1] {
            let (mut here, mut side) = (e, end);
            let (a, b) = edges.at(e);
            let mut point = if end == 0 { a } else { b };
            loop {
                let n = next.at(here).at(side);
                if n == NONE || used.at(n) {
                    break;
                }
                used.put(n, true);
                let (a, b) = edges.at(n);
                side = u32::from(a == point);
                point = if side == 1 { b } else { a };
                here = n;
            }
            tips.put(end, point);
        }
        out.push((tips.at(0u32), tips.at(1u32)));
    }
    out
}
