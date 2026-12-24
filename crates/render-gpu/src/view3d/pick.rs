//! Picking on the CPU: triangle trees built on first use per shared mesh, rays against the scene's
//! nodes, window selection by projected bounds and snapping to mesh features.

use bidcad_engine::doc::Handle;
use bidcad_engine::geom::{Mat4, Vec3};
use bidcad_scene::SceneMesh;

use super::View3d;
use super::camera::{Ray, corners};

/// Triangles in a leaf of the tree.
const LEAF: usize = 6;

/// A point as f64; `None` when it does not exist or is not finite.
pub(super) fn vertex(m: &SceneMesh, i: u32) -> Option<Vec3> {
    let p = m.positions.get(i as usize)?;
    let v = Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    v.is_finite().then_some(v)
}

pub(super) fn vec3(p: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

pub(super) fn lower(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z))
}

pub(super) fn upper(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z))
}

/// The lowest and highest corner of points.
pub(super) fn bounds_of(points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    points.filter(|p| p.is_finite()).fold(None, |b, p| Some(b.map_or((p, p), |(lo, hi)| (lower(lo, p), upper(hi, p)))))
}

struct BvhNode {
    lo: Vec3,
    hi: Vec3,
    /// A leaf holds triangles `at..at + count`; an inner node (count 0) has its children at `at`
    /// and `at + 1`.
    at: u32,
    count: u32,
}

/// A tree of a mesh's triangles.
pub struct Bvh {
    nodes: Vec<BvhNode>,
    /// First index of each triangle in the mesh's index list, in tree order.
    tris: Vec<u32>,
}

fn triangle(m: &SceneMesh, first: u32) -> Option<[Vec3; 3]> {
    let i = first as usize;
    let [a, b, c] = m.indices.get(i..i.checked_add(3)?)? else { return None };
    Some([vertex(m, *a)?, vertex(m, *b)?, vertex(m, *c)?])
}

pub(super) fn coord(v: Vec3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

/// Where the ray enters a box (at least 0), if it hits it before `far`.
fn enter(lo: Vec3, hi: Vec3, o: Vec3, inv: Vec3, far: f64) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, far);
    for a in 0..3 {
        let (p, i) = (coord(o, a), coord(inv, a));
        let (u, v) = ((coord(lo, a) - p) * i, (coord(hi, a) - p) * i);
        // `min`/`max` ignore the NaN of a ray running in the box's own face.
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    (t0 <= t1 * (1.0 + 1e-12) + 1e-12).then_some(t0)
}

impl Bvh {
    pub fn build(m: &SceneMesh) -> Bvh {
        let mut items: Vec<(Vec3, u32)> = (0..m.indices.len() / 3)
            .filter_map(|t| {
                let first = u32::try_from(t * 3).ok()?;
                let [a, b, c] = triangle(m, first)?;
                Some(((a + b + c) * (1.0 / 3.0), first))
            })
            .collect();
        let mut nodes = vec![BvhNode { lo: Vec3::ZERO, hi: Vec3::ZERO, at: 0, count: 0 }];
        let mut todo = vec![(0usize, 0usize, items.len())];
        while let Some((node, from, to)) = todo.pop() {
            let Some(run) = items.get_mut(from..to) else { continue };
            let Some((lo, hi)) = bounds_of(run.iter().filter_map(|t| triangle(m, t.1)).flatten()) else { continue };
            let (mut at, mut count) = (from, run.len());
            if run.len() > LEAF {
                // Halves by count along the longest side of the centres: the depth is log2(n).
                let (a, b) = bounds_of(run.iter().map(|t| t.0)).unwrap_or((lo, hi));
                let d = b - a;
                let axis = if d.x >= d.y && d.x >= d.z { 0 } else { usize::from(d.y < d.z) + 1 };
                let mid = run.len() / 2;
                run.select_nth_unstable_by(mid, |p, q| coord(p.0, axis).total_cmp(&coord(q.0, axis)));
                (at, count) = (nodes.len(), 0);
                for (f, t) in [(from, from + mid), (from + mid, to)] {
                    todo.push((nodes.len(), f, t));
                    nodes.push(BvhNode { lo: Vec3::ZERO, hi: Vec3::ZERO, at: 0, count: 0 });
                }
            }
            if let Some(n) = nodes.get_mut(node) {
                *n = BvhNode { lo, hi, at: at as u32, count: count as u32 };
            }
        }
        Bvh { nodes, tris: items.into_iter().map(|t| t.1).collect() }
    }

    /// A box of the tree and the first of the two in it, none in a leaf.
    pub(super) fn part(&self, i: u32) -> Option<(Vec3, Vec3, Option<u32>)> {
        self.nodes.get(i as usize).filter(|_| !self.tris.is_empty()).map(|n| (n.lo, n.hi, (n.count == 0).then_some(n.at)))
    }

    /// The nearest triangle the ray (any direction length) crosses between `near` and `far`: the
    /// ray parameter and the triangle's first index.
    pub fn hit(&self, m: &SceneMesh, o: Vec3, d: Vec3, near: f64, far: f64) -> Option<(f64, u32)> {
        if self.tris.is_empty() {
            return None;
        }
        let inv = Vec3::new(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let mut best: Option<(f64, u32)> = None;
        let mut far = far;
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let Some(n) = self.nodes.get(i as usize) else { continue };
            if enter(n.lo, n.hi, o, inv, far).is_none() {
                continue;
            }
            if n.count == 0 {
                // The nearer child is looked at first.
                let entry = |c: u32| self.nodes.get(c as usize).and_then(|b| enter(b.lo, b.hi, o, inv, far));
                let (a, b) = (n.at, n.at.saturating_add(1));
                match (entry(a), entry(b)) {
                    (Some(x), Some(y)) => stack.extend(if x < y { [b, a] } else { [a, b] }),
                    (Some(_), None) => stack.push(a),
                    (None, Some(_)) => stack.push(b),
                    (None, None) => {}
                }
                continue;
            }
            for &first in self.tris.get(n.at as usize..(n.at as usize).saturating_add(n.count as usize)).unwrap_or(&[]) {
                if let Some(t) = triangle(m, first).and_then(|t| crossing(o, d, t))
                    && t >= near
                    && t <= far
                {
                    far = t;
                    best = Some((t, first));
                }
            }
        }
        best
    }
}

/// The ray parameter where the ray crosses a triangle, from either side.
fn crossing(o: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let s = o - a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    // A hair of tolerance: a ray along a shared edge must not slip between two triangles.
    const E: f64 = 1e-9;
    if u < -E || v < -E || u + v > 1.0 + E {
        return None;
    }
    let t = e2.dot(q) / det;
    t.is_finite().then_some(t)
}

/// An affine transform with its inverse.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub m: Mat4,
    /// Rows of the inverse's linear part.
    inv: [Vec3; 3],
    /// The transform mirrors (triangles turn the other way).
    pub mirrored: bool,
}

impl Placement {
    /// `None` when it is degenerate or not finite.
    pub fn new(m: &Mat4) -> Option<Placement> {
        let [a, b, c] = columns(m);
        let det = a.dot(b.cross(c));
        if !m.m.iter().flatten().all(|v| v.is_finite()) || !det.is_finite() || det.abs() < 1e-18 {
            return None;
        }
        let k = 1.0 / det;
        Some(Placement { m: *m, inv: [b.cross(c) * k, c.cross(a) * k, a.cross(b) * k], mirrored: det < 0.0 })
    }
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.m.apply(p)
    }
    /// Metres from a point of the scene to a box in the object's coordinates, about.
    pub fn distance(&self, p: Vec3, (lo, hi): (Vec3, Vec3)) -> f64 {
        let q = self.local_point(p);
        let near = upper(lower(q, hi), lo);
        (self.point(near) - p).len()
    }
    /// The object's own directions in the scene, as long as it is stretched along them.
    pub(super) fn axes(&self) -> [Vec3; 3] {
        columns(&self.m)
    }
    /// A point of the scene in the object's coordinates.
    pub(super) fn local_point(&self, p: Vec3) -> Vec3 {
        let [x, y, z, _] = self.m.m.map(|r| r[3]);
        self.local(p - Vec3::new(x, y, z))
    }
    fn local(&self, v: Vec3) -> Vec3 {
        Vec3::new(self.inv[0].dot(v), self.inv[1].dot(v), self.inv[2].dot(v))
    }
    /// A ray in local coordinates; its parameter stays the distance in the scene.
    pub(super) fn ray(&self, r: &Ray) -> (Vec3, Vec3) {
        (self.local_point(r.origin), self.local(r.dir))
    }
    /// A surface normal in the scene (inverse transpose).
    fn normal(&self, n: Vec3) -> Vec3 {
        (self.inv[0] * n.x + self.inv[1] * n.y + self.inv[2] * n.z).normalized()
    }
}

/// The columns of the linear part of a transform.
fn columns(m: &Mat4) -> [Vec3; 3] {
    let r = &m.m;
    [0, 1, 2].map(|i: usize| Vec3::new(*r[0].get(i).unwrap_or(&0.0), *r[1].get(i).unwrap_or(&0.0), *r[2].get(i).unwrap_or(&0.0)))
}

/// What a ray hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub handle: Handle,
    /// Index in [`bidcad_scene::Scene::nodes`].
    pub node: usize,
    pub point: Vec3,
    /// Unit length, facing the ray's origin.
    pub normal: Vec3,
    pub distance: f64,
}

/// Which features [`View3d::snap`] looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapModes {
    pub vertex: bool,
    pub midpoint: bool,
    pub edge: bool,
    pub face: bool,
}

impl SnapModes {
    pub const ALL: SnapModes = SnapModes { vertex: true, midpoint: true, edge: true, face: true };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SnapKind {
    Vertex,
    Midpoint,
    Edge,
    Face,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snap3d {
    pub kind: SnapKind,
    pub point: Vec3,
    pub handle: Handle,
    /// CSS pixels from the cursor.
    pub offset: f64,
}

/// The parameters (of the line a + t (b - a)) nearest to a pixel, given both ends' pixels and
/// depths (a perspective view does not divide a line evenly).
fn along(p: [f64; 2], a: ([f64; 2], f64), b: ([f64; 2], f64), parallel: bool) -> (f64, f64) {
    let d = [b.0[0] - a.0[0], b.0[1] - a.0[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let s = if l2 > 1e-12 { (((p[0] - a.0[0]) * d[0] + (p[1] - a.0[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let off = (a.0[0] + d[0] * s - p[0]).hypot(a.0[1] + d[1] * s - p[1]);
    let t = if parallel { s } else { s * a.1 / (b.1 + (a.1 - b.1) * s) };
    (t, off)
}

impl View3d {
    /// The stretch of `ray` the section leaves, and the plane it starts at if it starts at one.
    fn uncut(&self, ray: &Ray) -> Option<(f64, f64, Option<Vec3>)> {
        let (mut t0, mut t1, mut cap) = (0.0f64, f64::INFINITY, None);
        for &(n, d) in &self.planes {
            // Kept where n.p + d >= 0.
            let (at, slope) = (n.dot(ray.origin) + d, n.dot(ray.dir));
            if slope.abs() < 1e-12 {
                if at < 0.0 {
                    return None;
                }
                continue;
            }
            let t = -at / slope;
            if slope > 0.0 && t > t0 {
                (t0, cap) = (t, Some(-n));
            } else if slope < 0.0 {
                t1 = t1.min(t);
            }
        }
        (t0 < t1).then_some((t0, t1, cap))
    }

    /// What a ray hits first among the visible objects. Material cut away by the section is not
    /// there; a cut solid is hit on its cut face.
    pub fn pick_ray(&self, ray: Ray) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        self.cast(ray, |h| {
            best = Some(h);
            true
        });
        best
    }

    /// Every object a ray goes through, nearest first, `limit` at most.
    pub fn pick_through(&self, ray: Ray, limit: usize) -> Vec<Hit> {
        let mut found: Vec<Hit> = Vec::new();
        self.cast(ray, |h| {
            match found.iter_mut().find(|f| f.handle == h.handle) {
                Some(f) if f.distance > h.distance => *f = h,
                Some(_) => {}
                None => found.push(h),
            }
            false
        });
        found.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        found.truncate(limit);
        found
    }

    /// Where a ray first meets each node. `found` says whether what lies farther is of no
    /// interest any more.
    pub(super) fn cast(&self, ray: Ray, mut found: impl FnMut(Hit) -> bool) {
        if !(ray.origin.is_finite() && ray.dir.is_finite()) {
            return;
        }
        let Some((near, mut far, cap)) = self.uncut(&ray) else { return };
        for n in self.nodes.iter().filter(|n| n.visible) {
            // The bounding sphere first.
            let to = n.center - ray.origin;
            let along = to.dot(ray.dir);
            if (to - ray.dir * along).len() > n.radius || along + n.radius < near || along - n.radius > far {
                continue;
            }
            let Some(mesh) = self.meshes.get(n.mesh as usize) else { continue };
            let bvh = mesh.bvh.get_or_init(|| Bvh::build(&mesh.data));
            let (o, d) = n.place.ray(&ray);
            let Some((t, first)) = bvh.hit(&mesh.data, o, d, near, far) else { continue };
            let Some([a, b, c]) = triangle(&mesh.data, first) else { continue };
            let out = n.place.normal((b - a).cross(c - a));
            let inside = out.dot(ray.dir) > 0.0;
            let hit = Hit {
                handle: n.handle,
                node: n.source as usize,
                point: ray.origin + ray.dir * t,
                normal: if inside { -out } else { out },
                distance: t,
            };
            let hit = match cap {
                Some(normal) if inside => Hit { point: ray.origin + ray.dir * near, normal, distance: near, ..hit },
                _ => hit,
            };
            if found(hit) {
                far = t;
            }
        }
    }

    /// The ray through a CSS pixel, starting in front of everything in a parallel view.
    pub fn ray(&self, px: [f64; 2]) -> Ray {
        let back = self.bounds.map_or(0.0, |(lo, hi)| -self.camera.clip_range(lo, hi).0);
        self.camera.ray_from(px, back.max(0.0))
    }

    /// What shows at a CSS pixel.
    pub fn pick(&self, px: [f64; 2]) -> Option<Hit> {
        self.pick_ray(self.ray(px))
    }

    /// The objects in a window from CSS pixel `a` to `b`, by their projected bounds: entirely
    /// inside it, or with `crossing` also partly. Each handle once, in scene order.
    pub fn pick_window(&self, a: [f64; 2], b: [f64; 2], crossing: bool) -> Vec<Handle> {
        let (lo, hi) = ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]);
        let mut found: Vec<(u32, Handle, bool)> = Vec::new();
        let near = self.camera.eye() + self.camera.basis().forward * 1e-3;
        for n in self.nodes.iter().filter(|n| n.visible) {
            let Some((mlo, mhi)) = self.meshes.get(n.mesh as usize).and_then(|m| m.bounds) else { continue };
            let c = corners(mlo, mhi).map(|p| n.place.point(p));
            let mut r = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            let mut add = |p: Vec3| {
                if let Some((q, _)) = self.camera.project(p) {
                    r = [r[0].min(q[0]), r[1].min(q[1]), r[2].max(q[0]), r[3].max(q[1])];
                }
            };
            c.iter().for_each(|&p| add(p));
            // Edges of the box that pass the eye end at its plane.
            let mut behind = false;
            if !self.camera.pose().parallel {
                let f = self.camera.basis().forward;
                for (i, &p) in c.iter().enumerate() {
                    for q in [1, 2, 4].iter().filter(|&&k| i & k == 0).filter_map(|&k| c.get(i | k)) {
                        let (dp, dq) = ((p - near).dot(f), (*q - near).dot(f));
                        behind |= dp < 0.0 || dq < 0.0;
                        if dp * dq < 0.0 {
                            add(p + (*q - p) * (dp / (dp - dq)) + f * 1e-6);
                        }
                    }
                }
            }
            let inside = !behind && r[0] >= lo[0] && r[1] >= lo[1] && r[2] <= hi[0] && r[3] <= hi[1];
            let touches = r[0] <= hi[0] && r[1] <= hi[1] && r[2] >= lo[0] && r[3] >= lo[1];
            found.push((n.source, n.handle, if crossing { touches } else { inside }));
        }
        found.sort_unstable_by_key(|f| f.0);
        // An object of several nodes: all of them inside a window, any of them for a crossing.
        let mut out: Vec<Handle> = Vec::new();
        let mut seen = std::collections::HashMap::new();
        for (_, h, ok) in &found {
            seen.entry(*h).and_modify(|v: &mut bool| *v = if crossing { *v || *ok } else { *v && *ok }).or_insert(*ok);
        }
        for (_, h, _) in found {
            if seen.remove(&h) == Some(true) {
                out.push(h);
            }
        }
        out
    }

    /// The feature within `aperture` CSS pixels of the cursor: a corner before a midpoint before a
    /// point of an edge, else the face under the cursor. Features hidden behind faces are left
    /// out unless the style shows through them.
    pub fn snap(&self, px: [f64; 2], aperture: f64, modes: SnapModes) -> Option<Snap3d> {
        /// Candidates checked for being hidden.
        const CHECKED: usize = 24;
        let aperture = if aperture.is_finite() { aperture.clamp(0.0, 200.0) } else { 10.0 };
        let parallel = self.camera.pose().parallel;
        let mut found: Vec<Snap3d> = Vec::new();
        let mut add = |kind: SnapKind, point: Vec3, handle: Handle| {
            if let Some((q, _)) = self.camera.project(point) {
                let offset = (q[0] - px[0]).hypot(q[1] - px[1]);
                if offset <= aperture && self.planes.iter().all(|(n, d)| n.dot(point) + d >= -1e-6) {
                    found.push(Snap3d { kind, point, handle, offset });
                }
            }
        };
        let ray = self.ray(px);
        if modes.vertex || modes.midpoint || modes.edge {
            for n in self.nodes.iter().filter(|n| n.visible) {
                let to = n.center - ray.origin;
                let along_ray = to.dot(ray.dir);
                let reach = n.radius + aperture * self.camera.pixel_size(along_ray + n.radius);
                if (to - ray.dir * along_ray).len() > reach || along_ray < -n.radius {
                    continue;
                }
                let Some(mesh) = self.meshes.get(n.mesh as usize) else { continue };
                for e in &mesh.data.edges {
                    let [a, b] = e.map(|p| n.place.point(vec3(p)));
                    let (Some(pa), Some(pb)) = (self.camera.project(a), self.camera.project(b)) else { continue };
                    let (t, off) = along(px, pa, pb, parallel);
                    if off > aperture {
                        continue;
                    }
                    if modes.vertex {
                        add(SnapKind::Vertex, a, n.handle);
                        add(SnapKind::Vertex, b, n.handle);
                    }
                    if modes.midpoint {
                        add(SnapKind::Midpoint, (a + b) * 0.5, n.handle);
                    }
                    if modes.edge {
                        add(SnapKind::Edge, a + (b - a) * t, n.handle);
                    }
                }
            }
        }
        found.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.offset.total_cmp(&b.offset)));
        let through = self.style.sees_through();
        let shown = |s: &&Snap3d| {
            let Some((q, _)) = self.camera.project(s.point) else { return false };
            let r = self.ray(q);
            let d = (s.point - r.origin).dot(r.dir);
            through || self.pick_ray(r).is_none_or(|h| h.distance >= d - (d.abs() * 1e-4).max(1e-4))
        };
        // The nearest few of each kind.
        for kind in [SnapKind::Vertex, SnapKind::Midpoint, SnapKind::Edge] {
            if let Some(s) = found.iter().filter(|s| s.kind == kind).take(CHECKED).find(shown) {
                return Some(*s);
            }
        }
        let h = if modes.face { self.pick_ray(ray) } else { None }?;
        Some(Snap3d { kind: SnapKind::Face, point: h.point, handle: h.handle, offset: 0.0 })
    }

    /// Height of the floor under the eye, looked for down to `reach` metres below it.
    pub fn floor_below(&self, reach: f64) -> Option<f64> {
        let hit = self.pick_ray(Ray { origin: self.camera.eye(), dir: -Vec3::Z })?;
        (hit.distance <= reach && hit.normal.z > 0.5).then_some(hit.point.z)
    }
}
