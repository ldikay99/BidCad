//! Cutting meshes with planes.

use bidcad_geom::{Vec2, Vec3};

use crate::boolean::intersect;
use crate::cdt::{fill, trace_loops};
use crate::outline::{Outline, group_loops, straighten};
use crate::solids::cuboid;
use crate::util::{Aabb, At, FastMap, NONE, edge_key, in_range3, invalid, lerp3, plane_axes, unit};
use crate::{Result, TriMesh};

/// A plane through `origin`. Cuts keep the side that `normal` points away from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub origin: Vec3,
    /// Any length but zero.
    pub normal: Vec3,
}

impl Plane {
    pub fn new(origin: Vec3, normal: Vec3) -> Plane {
        Plane { origin, normal }
    }

    /// Horizontal plane at height `z`, keeping what is below: the cut of a floor plan.
    pub fn horizontal(z: f64) -> Plane {
        Plane { origin: Vec3::new(0.0, 0.0, z), normal: Vec3::Z }
    }

    /// Axes of the flat coordinates used by [`section`], as unit vectors `(right, up)` for
    /// someone looking against the normal. `right` is horizontal and `up` points up; for a
    /// horizontal plane seen from above they are X and Y.
    pub fn axes(&self) -> (Vec3, Vec3) {
        plane_axes(unit(self.normal))
    }

    /// Flat coordinates of a point, measured from `origin`.
    pub fn flatten(&self, p: Vec3) -> Vec2 {
        let (u, v) = self.axes();
        Vec2::new(u.dot(p - self.origin), v.dot(p - self.origin))
    }

    /// The point in space with the given flat coordinates.
    pub fn lift(&self, p: Vec2) -> Vec3 {
        let (u, v) = self.axes();
        self.origin + u * p.x + v * p.y
    }

    fn validated(&self) -> Result<Plane> {
        let normal = unit(self.normal);
        if !in_range3(self.origin) || !self.normal.is_finite() || normal == Vec3::ZERO {
            return Err(invalid("the cutting plane needs a point and a direction"));
        }
        Ok(Plane { origin: self.origin, normal })
    }
}

/// One closed area of a section.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionOutline {
    /// In the flat coordinates of the plane (see [`Plane::axes`]).
    pub outline: Outline,
    /// Part number of the material that was cut.
    pub part: u16,
}

/// What a plane leaves of a mesh and the lines of the cut.
struct Clipped {
    /// Everything behind the plane, still open where it was cut.
    mesh: TriMesh,
    /// Borders of the cut as directed edges with the material on the left, seen against the
    /// normal, and the part each comes from.
    rim: Vec<(u32, u32)>,
    part: Vec<u16>,
}

fn clip(mesh: &TriMesh, plane: &Plane) -> Clipped {
    let tol = Aabb::of(mesh.points.iter().copied().chain([plane.origin])).tolerance();
    let height: Vec<f64> = mesh.points.iter().map(|p| plane.normal.dot(*p - plane.origin)).collect();
    // Points in the plane count as in front of it: a face lying in the plane is replaced by the
    // cut face, and no edge ever has to be cut in a point that already exists.
    let behind = |p: u32| height.at(p) < -tol;
    let mut out = Clipped { mesh: TriMesh { points: mesh.points.clone(), ..TriMesh::default() }, rim: Vec::new(), part: Vec::new() };
    let mut cuts: FastMap<(u32, u32), u32> = FastMap::default();
    let mut cut = |points: &mut Vec<Vec3>, a: u32, b: u32| -> u32 {
        let (inner, outer) = if behind(a) { (a, b) } else { (b, a) };
        if height.at(outer) <= tol {
            return outer;
        }
        *cuts.entry(edge_key(a, b)).or_insert_with(|| {
            let (a, b) = edge_key(inner, outer);
            let (h, k) = (height.at(a), height.at(b));
            points.push(lerp3(mesh.points.at(a), mesh.points.at(b), h / (h - k)));
            points.len() as u32 - 1
        })
    };
    for (t, v) in mesh.tris.iter().enumerate() {
        let part = mesh.part.at(t);
        let count = v.iter().filter(|p| behind(**p)).count();
        if count == 0 {
            continue;
        }
        if count == 3 {
            out.mesh.push(*v, part);
            continue;
        }
        // Turn the triangle so that the corner that is alone on its side comes first.
        let alone = v.iter().position(|p| behind(*p) == (count == 1)).unwrap_or(0);
        let [a, b, c] = [v.at(alone), v.at((alone + 1) % 3), v.at((alone + 2) % 3)];
        let points = &mut out.mesh.points;
        let (x, y) = (cut(points, a, b), cut(points, c, a));
        let mut pieces = Vec::with_capacity(2);
        if count == 1 {
            pieces.push([a, x, y]);
        } else {
            let (p, q) = (points.at(b) - points.at(y), points.at(c) - points.at(x));
            pieces.extend(if p.len() <= q.len() { [[x, b, y], [b, c, y]] } else { [[x, b, c], [x, c, y]] });
        }
        for p in pieces {
            if crate::mesh::distinct(p) {
                out.mesh.push(p, part);
            }
        }
        if x != y {
            // The kept triangles run along the cut one way, the cut face runs the other way.
            out.rim.push(if count == 1 { (y, x) } else { (x, y) });
            out.part.push(part);
        }
    }
    // An edge of the mesh lying in the plane is met from both sides: nothing was cut there.
    let mut balance: FastMap<(u32, u32), i32> = FastMap::default();
    for (a, b) in &out.rim {
        *balance.entry(edge_key(*a, *b)).or_insert(0) += if a < b { 1 } else { -1 };
    }
    let mut keep = Vec::with_capacity(out.rim.len());
    for ((a, b), p) in out.rim.iter().zip(&out.part) {
        if let Some(n) = balance.get_mut(&edge_key(*a, *b)) {
            let sign = if a < b { 1 } else { -1 };
            if *n * sign > 0 {
                *n -= sign;
                keep.push(((*a, *b), *p));
            }
        }
    }
    (out.rim, out.part) = keep.into_iter().unzip();
    out
}

/// The cut areas as groups of loops (outer loop first), with their part numbers.
fn areas(c: &Clipped, plane: &Plane) -> (Vec<Vec2>, Vec<(Vec<Vec<u32>>, u16)>) {
    let mut used: Vec<u32> = c.rim.iter().flat_map(|(a, b)| [*a, *b]).collect();
    used.sort_unstable();
    used.dedup();
    let (u, v) = plane.axes();
    let mut flat = vec![Vec2::ZERO; c.mesh.points.len()];
    for i in used {
        let d = c.mesh.points.at(i) - plane.origin;
        flat.put(i, Vec2::new(u.dot(d), v.dot(d)));
    }
    let part_of: FastMap<(u32, u32), u16> = c.rim.iter().copied().zip(c.part.iter().copied()).collect();
    let groups = group_loops(&flat, trace_loops(&flat, &c.rim));
    let groups = groups
        .into_iter()
        .map(|g| {
            // The part along most of the outer border.
            let mut share: Vec<(u16, f64)> = Vec::new();
            for l in g.iter().take(1) {
                for (i, a) in l.iter().enumerate() {
                    let b = l.at((i + 1) % l.len());
                    let part = part_of.get(&(*a, b)).copied().unwrap_or(0);
                    let len = flat.at(*a).dist(flat.at(b));
                    match share.iter_mut().find(|s| s.0 == part) {
                        Some(s) => s.1 += len,
                        None => share.push((part, len)),
                    }
                }
            }
            let part = share.iter().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))).map_or(0, |s| s.0);
            (g, part)
        })
        .collect();
    (flat, groups)
}

/// Keeps the part of a mesh behind the plane (where the normal points away from) and closes the
/// cut with new faces, which take the part number of the material they cut. A mesh completely in
/// front gives an empty mesh. An open mesh is cut as well; its cut is closed as far as its border
/// runs full circle.
pub fn cut_by_plane(mesh: &TriMesh, plane: &Plane) -> Result<TriMesh> {
    mesh.validate()?;
    let plane = plane.validated()?;
    let mut c = clip(mesh, &plane);
    let (flat, groups) = areas(&c, &plane);
    let mut complete = true;
    for (loops, part) in groups {
        let edges: Vec<(u32, u32)> = loops.iter().flat_map(|l| (0..l.len()).map(|i| (l.at(i), l.at((i + 1) % l.len())))).collect();
        let mut ids: Vec<u32> = edges.iter().map(|e| e.0).collect();
        ids.sort_unstable();
        ids.dedup();
        let local = |i: u32| ids.binary_search(&i).map_or(NONE, |k| k as u32);
        let points: Vec<Vec2> = ids.iter().map(|i| flat.at(*i)).collect();
        match fill(&points, &edges.iter().map(|(a, b)| (local(*a), local(*b))).collect::<Vec<_>>()) {
            Ok(tris) => tris.into_iter().for_each(|t| c.mesh.push(t.map(|i| ids.at(i)), part)),
            Err(_) => complete = false,
        }
    }
    c.mesh.weld(0.0)?;
    if (complete && c.mesh.check().is_closed()) || !mesh.check().is_closed() {
        return Ok(c.mesh);
    }
    // The solid touches itself in the plane: take the slower way, which resolves that.
    behind_box(mesh, &plane)
}

/// The same as a boolean with a box that reaches beyond the mesh on every side but the cut.
fn behind_box(mesh: &TriMesh, plane: &Plane) -> Result<TriMesh> {
    let b = mesh.aabb();
    let size = b.diagonal();
    let middle = plane.flatten(b.lo + (b.hi - b.lo) * 0.5);
    let depth = [b.lo, b.hi].iter().fold(0.0, |m, p| f64::max(m, (*p - plane.origin).len())) + size;
    let mut tool = cuboid(Vec3::new(4.0 * size, 4.0 * size, depth))?;
    let (u, v) = plane.axes();
    for p in &mut tool.points {
        let (x, y) = (p.x - 2.0 * size + middle.x, p.y - 2.0 * size + middle.y);
        *p = plane.origin + u * x + v * y + plane.normal * (p.z - depth);
    }
    tool.set_part(mesh.part.at(0u32));
    intersect(mesh, &tool)
}

/// The part of a mesh inside an axis-aligned box, closed where it is cut: a section box.
pub fn clip_to_box(mesh: &TriMesh, low: Vec3, high: Vec3) -> Result<TriMesh> {
    if !(low.x < high.x && low.y < high.y && low.z < high.z) {
        return Err(invalid("the section box must have a positive size in every direction"));
    }
    let mut m = mesh.clone();
    for axis in [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Z] {
        m = cut_by_plane(&m, &Plane::new(high, axis))?;
        m = cut_by_plane(&m, &Plane::new(low, -axis))?;
    }
    Ok(m)
}

/// The closed areas in which a plane cuts a mesh: the faces that [`cut_by_plane`] would add. A
/// solid that only touches the plane from the front is not cut by it.
pub fn section(mesh: &TriMesh, plane: &Plane) -> Result<Vec<SectionOutline>> {
    mesh.validate()?;
    let plane = plane.validated()?;
    let c = clip(mesh, &plane);
    let (flat, groups) = areas(&c, &plane);
    let tol = mesh.aabb().tolerance();
    let mut out = Vec::with_capacity(groups.len());
    for (loops, part) in groups {
        let mut loops = loops.iter().map(|l| straighten(&flat, l, tol, &[])).filter(|l| l.len() > 2);
        if let Some(outer) = loops.next() {
            out.push(SectionOutline { outline: Outline::from_clean(outer, loops.collect()), part });
        }
    }
    Ok(out)
}
