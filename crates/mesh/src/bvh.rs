//! Rays and inside tests against a mesh.

use bidcad_geom::Vec3;

use crate::tree::Tree;
use crate::util::{Aabb, At, area_vector, unit};
use crate::{Result, TriMesh};

/// Where a ray meets a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Distance from the origin of the ray, in lengths of its direction vector.
    pub t: f64,
    /// Index of the triangle.
    pub tri: u32,
    pub point: Vec3,
    /// Unit normal of the triangle, pointing out of the solid.
    pub normal: Vec3,
}

/// A mesh prepared for fast queries. It keeps its own copy of the triangles, so it can be stored
/// and used for as long as the mesh does not change.
#[derive(Clone, Debug, Default)]
pub struct Bvh {
    tris: Vec<[Vec3; 3]>,
    tree: Tree,
    size: f64,
}

/// Ray against triangle: distance, side (positive when leaving through the front face) and how
/// clear of the triangle's edges the hit is (0 on an edge).
pub(crate) fn ray_triangle(o: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> Option<(f64, f64, f64)> {
    let (e1, e2) = (b - a, c - a);
    let n = e1.cross(e2);
    let det = d.dot(n);
    if det == 0.0 {
        return None;
    }
    // Volumes spanned by the ray and each edge: all of one sign when the ray passes inside.
    let (oa, ob, oc) = (a - o, b - o, c - o);
    let (u, v, w) = (d.dot(ob.cross(oc)), d.dot(oc.cross(oa)), d.dot(oa.cross(ob)));
    let sum = u + v + w;
    if sum == 0.0 {
        return None;
    }
    let margin = (u / sum).min(v / sum).min(w / sum);
    (margin >= -1e-12).then(|| (oa.dot(n) / det, det, margin))
}

impl Bvh {
    pub fn new(mesh: &TriMesh) -> Result<Bvh> {
        mesh.validate()?;
        Ok(Bvh::of(mesh.tris.iter().map(|t| mesh.corners(*t)).collect()))
    }

    pub(crate) fn of(tris: Vec<[Vec3; 3]>) -> Bvh {
        let boxes: Vec<Aabb> = tris.iter().map(|t| Aabb::of(*t)).collect();
        let tree = Tree::new(&boxes, |i| i);
        let size = Aabb::of(tris.iter().flatten().copied()).diagonal();
        Bvh { tris, tree, size }
    }

    /// The nearest triangle hit by the ray from `origin` along `direction` no farther than `limit`
    /// (in lengths of `direction`; use infinity for no limit). Both sides of a triangle count.
    pub fn ray(&self, origin: Vec3, direction: Vec3, limit: f64) -> Option<Hit> {
        if !origin.is_finite() || !direction.is_finite() || limit.is_nan() || direction == Vec3::ZERO {
            return None;
        }
        let mut best: Option<(f64, u32)> = None;
        let mut reach = limit;
        self.tree.ray(origin, direction, limit, |i| {
            if let Some((t, _, _)) = ray_triangle(origin, direction, self.tris.at(i))
                && t >= 0.0
                && t <= reach
                && best.is_none_or(|(b, j)| t < b || t == b && i < j)
            {
                best = Some((t, i));
                reach = t;
            }
            reach
        });
        best.map(|(t, tri)| {
            let [a, b, c] = self.tris.at(tri);
            Hit { t, tri, point: origin + direction * t, normal: unit(area_vector(a, b, c)) }
        })
    }

    /// Whether a point is inside the solid. Overlapping solids count as one. Points exactly on the
    /// surface can go either way.
    pub fn contains(&self, p: Vec3) -> bool {
        p.is_finite() && self.winding(p, Vec3::ZERO, 0.0, |_| Some(0)).at(0u32) > 0
    }

    /// How many times the triangles of each of two groups enclose `p`. `group` gives the group of
    /// a triangle, or `None` to leave it out. With a `side`, the point is taken to be a hair away
    /// from `p` in that direction, which matters when triangles that are left out pass through it;
    /// nothing else may be closer to `p` than about `room`.
    pub(crate) fn winding(&self, p: Vec3, side: Vec3, room: f64, group: impl Fn(u32) -> Option<usize>) -> [i32; 2] {
        let near = 1e-12 * self.size;
        let rays = self.probe(p, side, near, 1e-7, &group).or_else(|| self.probe(p, side, near, 1e-10, &group));
        rays.unwrap_or_else(|| self.winding_by_angle(p, side, room, &group))
    }

    /// The winding by rays, or `None` when there is a triangle within `near` of `p` or every ray
    /// passes an edge closer than `edge` (as a share of the triangle).
    pub(crate) fn probe(&self, p: Vec3, side: Vec3, near: f64, edge: f64, group: &impl Fn(u32) -> Option<usize>) -> Option<[i32; 2]> {
        // Directions without any relation to the axes or to each other.
        const DIRECTIONS: [(f64, f64, f64); 9] = [
            (0.362_517, 0.486_311, 0.795_031),
            (-0.571_133, 0.244_781, 0.783_514),
            (0.217_391, -0.713_257, 0.666_329),
            (0.804_231, -0.161_803, 0.571_931),
            (-0.389_417, -0.642_287, 0.660_173),
            (0.093_971, 0.913_343, 0.396_193),
            (-0.891_037, 0.107_531, 0.440_987),
            (0.673_109, 0.715_223, 0.188_017),
            (-0.271_829, -0.951_137, 0.146_459),
        ];
        for (x, y, z) in DIRECTIONS {
            let mut d = Vec3::new(x, y, z);
            if side != Vec3::ZERO {
                let k = d.dot(side) / side.len();
                if k.abs() < 0.05 {
                    continue;
                }
                if k < 0.0 {
                    d = -d;
                }
            }
            let mut count = [0i32; 2];
            let mut clear = true;
            // The search starts a little behind the point: a triangle that touches it from there is
            // near as well.
            self.tree.ray(p - d * (near * 100.0), d, f64::INFINITY, |i| {
                let Some(g) = group(i) else { return f64::INFINITY };
                let t = self.tris.at(i);
                let Some((t, det, margin)) = ray_triangle(p, d, t) else { return f64::INFINITY };
                let [a, b, c] = self.tris.at(i);
                let slant = det.abs() / (area_vector(a, b, c).len() * d.len());
                if t * slant < -near {
                    return f64::INFINITY;
                }
                if margin < edge || slant < 1e-6 || t * slant < near {
                    clear = false;
                    return -1.0;
                }
                let old = count.at(g);
                count.put(g, old + if det > 0.0 { 1 } else { -1 });
                f64::INFINITY
            });
            if clear {
                return Some(count);
            }
        }
        None
    }

    /// The same from the solid angles of all triangles: slower, but it has no special directions.
    fn winding_by_angle(&self, p: Vec3, side: Vec3, room: f64, group: &impl Fn(u32) -> Option<usize>) -> [i32; 2] {
        let q = if side == Vec3::ZERO { p } else { p + unit(side) * (room * 0.1).clamp(self.size * 1e-12, self.size * 1e-7) };
        let mut sum = [0.0f64; 2];
        for (i, t) in self.tris.iter().enumerate() {
            let Some(g) = group(i as u32) else { continue };
            let [a, b, c] = t.map(|v| v - q);
            let (la, lb, lc) = (a.len(), b.len(), c.len());
            let num = a.dot(b.cross(c));
            let den = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
            let old = sum.at(g);
            sum.put(g, old + 2.0 * num.atan2(den));
        }
        sum.map(|s| (s / (4.0 * std::f64::consts::PI)).round() as i32)
    }
}
