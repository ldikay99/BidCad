//! Edges of a mesh with the faces beside them, worked out once for all copies of an object.

use std::collections::{BTreeMap, HashMap};

use bidcad_geom::Vec3;

use crate::SceneMesh;

/// The face on one side of an edge.
#[derive(Clone, Copy, Debug)]
pub(super) struct Side {
    pub normal: Vec3,
    /// From the edge into the face, along the face.
    pub into: Vec3,
    /// Number of the triangle in the mesh.
    pub tri: u32,
}

/// A sharp edge.
pub(super) struct Feature {
    pub a: Vec3,
    pub b: Vec3,
    pub sides: [Option<Side>; 2],
}

/// An edge inside a round surface.
pub(super) struct Round {
    pub a: u32,
    pub b: u32,
    pub normals: [Vec3; 2],
}

pub(super) struct Topology {
    pub points: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    /// Number of each triangle in the mesh.
    pub origin: Vec<u32>,
    pub features: Vec<Feature>,
    pub round: Vec<Round>,
    /// Every edge has as many faces on one side as on the other.
    pub closed: bool,
}

fn wide([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(x), f64::from(y), f64::from(z))
}

fn bits(p: [f32; 3]) -> [u32; 3] {
    // Adding zero makes one zero of two.
    p.map(|v| (v + 0.0).to_bits())
}

impl Topology {
    pub fn new(m: &SceneMesh) -> Topology {
        let mut index: HashMap<[u32; 3], u32> = HashMap::new();
        let mut points = Vec::new();
        let place: Vec<u32> = m
            .positions
            .iter()
            .map(|p| {
                *index.entry(bits(*p)).or_insert_with(|| {
                    points.push(wide(*p));
                    points.len() as u32 - 1
                })
            })
            .collect();
        let at = |i: u32| points.get(i as usize).copied().unwrap_or_default();
        let (mut tris, mut origin, mut normal) = (Vec::new(), Vec::new(), Vec::new());
        // Every edge: smaller point, larger point, triangle, and whether it runs that way round.
        let mut edges: Vec<(u32, u32, u32, bool)> = Vec::new();
        for (i, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let v = t.map(|i| place.get(i as usize).copied().unwrap_or(0));
            let [a, b, c] = v;
            let n = (at(b) - at(a)).cross(at(c) - at(a));
            let longest = (at(b) - at(a)).len().max((at(c) - at(b)).len()).max((at(a) - at(c)).len());
            if a == b || b == c || c == a {
                continue;
            }
            let k = tris.len() as u32;
            edges.extend([(a, b), (b, c), (c, a)].map(|(p, q)| (p.min(q), p.max(q), k, p < q)));
            tris.push(v);
            origin.push(i as u32);
            // A sliver has no direction worth using.
            normal.push(if n.len() > longest * 1e-7 { n * (1.0 / n.len()) } else { Vec3::ZERO });
        }
        edges.sort_unstable();
        let mut round = Vec::new();
        let mut closed = !tris.is_empty();
        // Edges by the points they start from.
        let mut from: BTreeMap<u32, Vec<(u32, [Option<u32>; 2])>> = BTreeMap::new();
        let normal_of = |t: u32| normal.get(t as usize).copied().unwrap_or_default();
        for run in edges.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            closed &= run.iter().map(|e| if e.3 { 1 } else { -1 }).sum::<i32>() == 0;
            let Some((a, b, first, _)) = run.first().copied() else { continue };
            let second = run.get(1).map(|e| e.2);
            if let ([_, _], Some(s)) = (run, second) {
                let (n, o) = (normal_of(first), normal_of(s));
                if n.dot(o) > 1.0 - 1e-9 {
                    continue;
                }
                if shares_normals(m, &origin, &tris, (first, s), (a, b)) && n != Vec3::ZERO && o != Vec3::ZERO {
                    round.push(Round { a, b, normals: [n, o] });
                    continue;
                }
            }
            for (p, q) in [(a, b), (b, a)] {
                from.entry(p).or_default().push((q, [Some(first), second]));
            }
        }
        let side = |t: u32, a: Vec3, d: Vec3| {
            let v = tris.get(t as usize)?.map(at);
            let far = v.iter().map(|p| *p - a - d * (*p - a).dot(d)).max_by(|p, q| p.len().total_cmp(&q.len()))?;
            let n = normal_of(t);
            (n != Vec3::ZERO && far.len() > 0.0).then(|| Side {
                normal: n,
                into: far * (1.0 / far.len()),
                tri: origin.get(t as usize).copied().unwrap_or(0),
            })
        };
        let features = m
            .edges
            .iter()
            .filter_map(|[a, b]| {
                let start = index.get(&bits(*a)).copied();
                let (a, b) = (wide(*a), wide(*b));
                let d = (b - a) * (1.0 / (b - a).len());
                if !d.is_finite() {
                    return None;
                }
                let along = |q: u32| ((at(q) - a) * (1.0 / (at(q) - a).len())).dot(d);
                let own = start
                    .and_then(|s| from.get(&s))
                    .and_then(|l| l.iter().max_by(|x, y| along(x.0).total_cmp(&along(y.0))))
                    .filter(|e| along(e.0) > 0.9999);
                Some(Feature { a, b, sides: own.map_or([None, None], |e| e.1.map(|t| t.and_then(|t| side(t, a, d)))) })
            })
            .collect();
        Topology { points, tris, origin, features, round, closed }
    }
}

/// Whether two triangles are shaded as one surface over their common edge.
fn shares_normals(m: &SceneMesh, origin: &[u32], tris: &[[u32; 3]], (s, t): (u32, u32), (a, b): (u32, u32)) -> bool {
    let normal = |tri: u32, point: u32| {
        let corner = tris.get(tri as usize)?.iter().position(|p| *p == point)?;
        let i = m.indices.get(*origin.get(tri as usize)? as usize * 3 + corner)?;
        m.normals.get(*i as usize).map(|n| wide(*n))
    };
    [a, b].iter().all(|p| matches!((normal(s, *p), normal(t, *p)), (Some(n), Some(o)) if n.dot(o) > 0.9999))
}
