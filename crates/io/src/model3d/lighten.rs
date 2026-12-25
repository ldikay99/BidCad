//! Lighter copies of the meshes of a scene for exported files. The shape stays within a
//! millimetre or two; normals and texture coordinates are those of the original, so what is seen
//! is the same with a fraction of the triangles.

use std::collections::HashMap;
use std::sync::Arc;

use bidcad_doc::Category3d;
use bidcad_geom::Vec3;
use bidcad_scene::{Form, MeshPart, Scene, SceneMesh};

use super::simplify::{Budget, Fast, Surface, simplify};
use super::{columns, mesh_parts, unit, vec3};

/// Meshes with fewer triangles stay as they are.
const FEWEST: usize = 64;
/// Texture coordinates closer than this, in metres, are the same.
const SAME_UV: f64 = 1e-4;

fn at<T: Copy + Default>(list: &[T], i: u32) -> T {
    usize::try_from(i).ok().and_then(|i| list.get(i)).copied().unwrap_or_default()
}

/// How far the meshes of a kind of object may be reduced, metres.
fn budget(category: Category3d, triangles: usize) -> Budget {
    let near = |error: f64| Budget { error, most: usize::MAX, loose: error, thin_out: false };
    match category {
        Category3d::Vegetation => Budget { most: (triangles / 6).max(1200), thin_out: true, ..near(0.003) },
        Category3d::Furniture | Category3d::Decoration | Category3d::Vehicle => near(0.0015),
        _ => near(0.0008),
    }
}

/// Every mesh of the scene, lighter where it can be; nothing for a small model, which stays as
/// it is.
pub(super) fn meshes(scene: &Scene) -> Vec<SceneMesh> {
    if scene.meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>() < super::SMALL_MODEL {
        return Vec::new();
    }
    // Large where it is placed large; a mesh nothing uses is not looked at.
    let mut uses: Vec<Option<(Category3d, f64)>> = vec![None; scene.meshes.len()];
    for n in &scene.nodes {
        let scale = columns(&n.transform).map(Vec3::len).into_iter().fold(0.0, f64::max);
        if let Some(u) = usize::try_from(n.mesh).ok().and_then(|i| uses.get_mut(i)) {
            *u = Some(u.map_or((n.category, scale), |(c, s)| (c, s.max(scale))));
        }
    }
    // A shape in several materials is looked at once, for the largest it is placed.
    let mut known: HashMap<(Form, u8), usize> = HashMap::new();
    let mut jobs: Vec<(&SceneMesh, Category3d, f64)> = Vec::new();
    let of: Vec<Option<usize>> = scene
        .meshes
        .iter()
        .zip(uses)
        .map(|(mesh, usage)| {
            let (category, scale) = usage.filter(|(_, s)| s.is_finite() && *s > 0.0)?;
            let job = *known.entry((mesh.form(), category as u8)).or_insert(jobs.len());
            match jobs.get_mut(job) {
                Some(j) => j.2 = j.2.max(scale),
                None => jobs.push((mesh, category, scale)),
            }
            Some(job)
        })
        .collect();
    let made = crate::parallel::map(&jobs, |(mesh, category, scale)| {
        bidcad_scene::alive::alive();
        let mut b = budget(*category, mesh.indices.len() / 3);
        b.error /= scale;
        b.loose /= scale;
        lighter(mesh, &b)
    });
    let dressed = |(mesh, job): (&Arc<SceneMesh>, Option<usize>)| {
        let Some(job) = job else { return SceneMesh::default() };
        let Some(mut m) = made.get(job).cloned().flatten() else { return mesh.as_ref().clone() };
        // It has the parts of the mesh that have triangles.
        for (p, (name, material, _)) in m.parts.iter_mut().zip(mesh_parts(mesh)) {
            (p.name, p.material) = (name, material.unwrap_or(u32::MAX));
        }
        m
    };
    scene.meshes.iter().zip(of).map(dressed).collect()
}

/// `None` when the mesh is small already, damaged, or no lighter in the end.
fn lighter(mesh: &SceneMesh, budget: &Budget) -> Option<SceneMesh> {
    let n = mesh.positions.len();
    let whole = mesh.normals.len() == n && mesh.uvs.len() == n && mesh.positions.iter().flatten().all(|v| v.is_finite());
    if mesh.indices.len() / 3 < FEWEST || !whole {
        return None;
    }
    let runs = mesh_parts(mesh);
    let (mut triangles, mut part) = (Vec::new(), Vec::new());
    for (i, (_, _, t)) in (0u32..).zip(&runs) {
        triangles.extend_from_slice(t);
        part.resize(triangles.len(), i);
    }
    // One point where several vertices meet, with the vertices it stands for.
    let mut place: HashMap<[u32; 3], u32, Fast> = HashMap::with_capacity_and_hasher(n, Fast);
    let (mut points, mut wedges): (Vec<Vec3>, Vec<Vec<u32>>) = (Vec::new(), Vec::new());
    let mut point_of = Vec::with_capacity(n);
    for (v, p) in (0u32..).zip(&mesh.positions) {
        let next = u32::try_from(points.len()).ok()?;
        let i = *place.entry(p.map(|x| (x + 0.0).to_bits())).or_insert(next);
        if i == next {
            points.push(vec3(*p));
            wedges.push(Vec::new());
        }
        wedges.get_mut(usize::try_from(i).ok()?)?.push(v);
        point_of.push(i);
    }
    let joined = triangles.iter().map(|t| t.map(|v| at(&point_of, v))).collect();
    let small = simplify(&Surface::new(points, joined).trace(), budget, &part);
    if small.triangles.len() * 10 > triangles.len() * 9 {
        return None;
    }
    let trace = small.traced.as_ref()?;
    // The vertices: a point with a normal and texture coordinates.
    let mut out = SceneMesh::default();
    let mut made: HashMap<(u32, [u32; 3], [i64; 2]), u32, Fast> = HashMap::with_capacity_and_hasher(small.triangles.len(), Fast);
    let mut lists: Vec<Vec<u32>> = vec![Vec::new(); runs.len()];
    for (t, from) in small.triangles.iter().zip(&trace.triangles) {
        let p = t.map(|i| at(&small.points, i));
        let across = (p[1] - p[0]).cross(p[2] - p[0]).normalized();
        let old = at(&triangles, *from);
        let map = Flat::new(old.map(|v| vec3(at(&mesh.positions, v))), old.map(|v| at(&mesh.uvs, v)));
        for ((i, p), v) in t.iter().zip(p).zip(old) {
            // The normal of the original here that agrees with the new triangle.
            let near = usize::try_from(at(&trace.points, *i)).ok().and_then(|i| wedges.get(i))?;
            let best = near.iter().map(|w| at(&mesh.normals, *w)).max_by(|a, b| vec3(*a).dot(across).total_cmp(&vec3(*b).dot(across)));
            let normal = best.filter(|n| vec3(*n).dot(across) > 0.5).unwrap_or_else(|| unit(across));
            let uv = map.as_ref().map_or(at(&mesh.uvs, v), |m| m.at(p));
            let key = (*i, normal.map(f32::to_bits), uv.map(|x| (f64::from(x) / SAME_UV).round() as i64));
            let next = u32::try_from(out.positions.len()).ok()?;
            let k = *made.entry(key).or_insert(next);
            if k == next {
                out.positions.push([p.x as f32, p.y as f32, p.z as f32]);
                out.normals.push(normal);
                out.uvs.push(uv);
            }
            lists.get_mut(usize::try_from(at(&part, *from)).ok()?)?.push(k);
        }
    }
    for ((name, material, _), list) in runs.into_iter().zip(lists) {
        let start = u32::try_from(out.indices.len()).ok()?;
        out.parts.push(MeshPart { name, start, count: u32::try_from(list.len()).ok()?, material: material.unwrap_or(u32::MAX) });
        out.indices.extend(list);
    }
    Some(out)
}

/// Texture coordinates that continue those of a triangle over its plane.
struct Flat {
    o: Vec3,
    uv: [f32; 2],
    /// Change of u and of v along each axis.
    slope: [Vec3; 2],
}

impl Flat {
    fn new([o, b, c]: [Vec3; 3], uv: [[f32; 2]; 3]) -> Option<Flat> {
        let (e, f) = (b - o, c - o);
        let (ee, ef, ff) = (e.dot(e), e.dot(f), f.dot(f));
        let d = ee * ff - ef * ef;
        // Too thin to tell a direction from.
        if d.partial_cmp(&(1e-6 * ee * ff)) != Some(std::cmp::Ordering::Greater) {
            return None;
        }
        // The vectors of the plane that are 1 along one side and 0 along the other.
        let (x, y) = ((e * ff - f * ef) * (1.0 / d), (f * ee - e * ef) * (1.0 / d));
        let [p, q, r] = uv.map(|t| t.map(f64::from));
        let slope = |k: usize| {
            let get = |t: [f64; 2]| t.get(k).copied().unwrap_or(0.0);
            x * (get(q) - get(p)) + y * (get(r) - get(p))
        };
        let slope = [slope(0), slope(1)];
        slope.iter().all(|s| s.is_finite()).then_some(Flat { o, uv: [p[0] as f32, p[1] as f32], slope })
    }

    fn at(&self, p: Vec3) -> [f32; 2] {
        let d = p - self.o;
        let [u, v] = self.uv;
        let [su, sv] = self.slope;
        [(f64::from(u) + su.dot(d)) as f32, (f64::from(v) + sv.dot(d)) as f32]
    }
}
