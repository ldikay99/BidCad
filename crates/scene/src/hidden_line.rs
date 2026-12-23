//! Line drawings of a scene: elevations, sections and axonometric views.
//!
//! Every edge that shows (sharp edges, the outline of round surfaces, and the lines where objects
//! run into each other) is compared with every face in front of it. The places where an edge
//! disappears are solved for, not sampled, so the drawing is as exact as the model: within a
//! fifth of a millimetre.
//!
//! In a section everything in front of the view plane is removed, and what the plane cuts gives
//! cut lines and areas.

use std::collections::HashMap;

use bidcad_doc::{Category3d, Handle};
use bidcad_geom::{Mat4, Vec2, Vec3};

use crate::build::{corners, mat};
use crate::{Scene, SceneMesh};

mod faces;
pub(crate) mod lines;
mod topology;

use faces::{Face, Faces};
use lines::{Edge, mix};
use topology::Topology;

/// A parallel view of the scene. Lengths are metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewSpec {
    /// A point of the view plane. Coordinates of the drawing count from it.
    pub origin: Vec3,
    /// From the viewer into the scene, any length.
    pub direction: Vec3,
    /// What points up in the drawing. It does not have to be perpendicular to `direction`.
    pub up: Vec3,
    /// Cut everything with the view plane and draw only what lies behind it.
    pub section: bool,
    /// Leave out what is farther than this behind the view plane.
    pub depth: f64,
    /// Also give the lines that are covered by something.
    pub hidden: bool,
    /// Glass covers nothing.
    pub through_glass: bool,
}

impl ViewSpec {
    /// A view of everything along a direction.
    pub fn along(direction: Vec3) -> ViewSpec {
        let steep = direction.x.hypot(direction.y) <= direction.z.abs() * 1e-6;
        let up = if steep { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::Z };
        ViewSpec { origin: Vec3::ZERO, direction, up, section: false, depth: f64::INFINITY, hidden: false, through_glass: false }
    }

    /// A section through `origin`, looking along `direction`.
    pub fn section(origin: Vec3, direction: Vec3) -> ViewSpec {
        ViewSpec { origin, section: true, ..ViewSpec::along(direction) }
    }

    /// Unit axes of the drawing: right, up, and towards the viewer.
    pub fn axes(&self) -> Option<(Vec3, Vec3, Vec3)> {
        let unit = |v: Vec3| Some(v * (1.0 / v.len())).filter(|u| u.is_finite() && (u.len() - 1.0).abs() < 1e-6);
        let back = -unit(self.direction)?;
        let right = unit(self.up).and_then(|u| unit(u.cross(back)).filter(|_| u.cross(back).len() > 1e-6))?;
        Some((right, back.cross(right), back))
    }

    /// Scene to view: x right, y up, z towards the viewer from the view plane.
    fn matrix(&self) -> Option<Mat4> {
        let (x, y, z) = self.axes()?;
        let o = self.origin;
        let row = |a: Vec3| [a.x, a.y, a.z, -a.dot(o)];
        o.is_finite().then(|| Mat4 { m: [row(x), row(y), row(z), [0.0, 0.0, 0.0, 1.0]] })
    }
}

/// In order of importance: of lines on top of each other only the first is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LineKind {
    /// Outline of what the view plane cuts.
    Cut,
    Visible,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewLine {
    /// Metres from the origin of the view.
    pub a: Vec2,
    pub b: Vec2,
    pub kind: LineKind,
    /// Index in [`Scene::nodes`].
    pub node: u32,
    pub handle: Handle,
    pub category: Category3d,
}

/// Material that the view plane cuts, for hatching.
#[derive(Clone, Debug, PartialEq)]
pub struct CutArea {
    /// The outer loop, counter-clockwise, and its holes.
    pub loops: Vec<Vec<Vec2>>,
    pub node: u32,
    pub handle: Handle,
    pub category: Category3d,
    /// Index in [`Scene::materials`].
    pub material: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineDrawing {
    pub lines: Vec<ViewLine>,
    pub areas: Vec<CutArea>,
    /// What could not be drawn as asked, in plain English.
    pub problems: Vec<(Handle, String)>,
}

/// Most triangles and edges that one view goes through.
const MAX_FACES: usize = 12_000_000;
/// Shortest line (metres) worth drawing.
const SHORT: f64 = 1e-4;

/// Draws the scene as lines. Objects that cannot be cut cleanly are drawn uncut and reported.
pub fn hidden_line(scene: &Scene, view: &ViewSpec) -> LineDrawing {
    let mut out = LineDrawing::default();
    let Some(to_view) = view.matrix() else {
        out.problems.push((Handle(0), "The view needs a direction, and an up direction that is not parallel to it.".into()));
        return out;
    };
    let near = if view.section { 0.0 } else { f64::INFINITY };
    let far = if view.depth.is_finite() && view.depth > 0.0 { -view.depth } else { f64::NEG_INFINITY };
    let mut known: Vec<Option<Topology>> = Vec::new();
    known.resize_with(scene.meshes.len(), || None);
    let mut extent: HashMap<u32, [Vec3; 8]> = HashMap::new();
    let mut faces = Faces::default();
    let mut edges: Vec<Edge> = Vec::new();
    let mut boxes: Vec<lines::Seen> = Vec::new();
    for (i, n) in scene.nodes.iter().enumerate() {
        let (Some(mesh), Some(slot)) = (scene.meshes.get(n.mesh as usize), known.get_mut(n.mesh as usize)) else { continue };
        let mut at = to_view.mul(&n.transform);
        // Most of a site is outside a section or beyond its depth: a look at the corners first.
        let corners = extent.entry(n.mesh).or_insert_with(|| corners(&mesh.positions)).map(|p| at.apply(p).z);
        if corners.iter().all(|z| *z >= near - 1e-6 || !z.is_finite()) || corners.iter().all(|z| *z <= far + 1e-6) {
            continue;
        }
        // Its normals and angles are those of the mesh only when it was just turned and moved.
        let formed = formed(mesh, &n.transform).map(|(m, to)| (Topology::new(&m), m, to));
        let (topology, mesh) = match &formed {
            Some((t, m, to)) => {
                at = to_view.mul(to);
                (t, m)
            }
            None => (&*slot.get_or_insert_with(|| Topology::new(mesh)), &**mesh),
        };
        let points: Vec<Vec3> = topology.points.iter().map(|p| at.apply(*p)).collect();
        if !points.iter().all(|p| p.is_finite()) {
            continue;
        }
        let (low, high) = points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.z), b.max(p.z)));
        // A millionth more or less than touching the plane is not cut by it.
        if !(low < high || low.is_finite()) || low >= near - 1e-6 || high <= far + 1e-6 {
            continue;
        }
        if faces.len() + topology.tris.len() > MAX_FACES {
            out.problems.push((n.handle, "The scene is too large for a line drawing; the rest is left out.".into()));
            break;
        }
        let object = Object { scene, mesh, topology, points: &points, at: &at, node: i as u32, near, far };
        let mut open = !topology.closed;
        if high > near + 1e-6 {
            match object.cut(&mut faces, &mut out.areas) {
                Ok(()) => {}
                Err(e) => {
                    open = true;
                    out.problems.push((n.handle, format!("{}: {e}", n.name)));
                }
            }
        }
        object.faces(view, open, &mut faces);
        object.edges(view.hidden, open, &mut edges);
        boxes.push(lines::Seen::new(&points, i as u32));
    }
    lines::crossings(scene, &boxes, &faces, near, &mut edges);
    lines::cut_lines(scene, &out.areas, &mut out.lines);
    faces.arrange();
    // What shows, and what is behind something else if that is wanted too.
    let mut covered: Vec<(f64, f64)> = Vec::new();
    let mut shown: Vec<Edge> = Vec::new();
    for e in &edges {
        faces.cover(e.a, e.b, &mut covered);
        let short = SHORT / e.a.xy().dist(e.b.xy());
        let mut add = |s: f64, t: f64, hidden: bool| {
            if t - s > short {
                shown.push(Edge { a: mix(e.a, e.b, s), b: mix(e.a, e.b, t), hidden, ..*e });
            }
        };
        let mut from = 0.0;
        for (s, t) in covered.iter().copied().chain([(1.0, 1.0)]) {
            add(from, s, false);
            if view.hidden {
                add(s, t, true);
            }
            from = t;
        }
    }
    lines::drop_flush(scene, &mut shown);
    out.lines.extend(shown.iter().filter_map(|e| {
        let n = scene.nodes.get(e.node as usize)?;
        let kind = if e.hidden { LineKind::Hidden } else { LineKind::Visible };
        Some(ViewLine { a: e.a.xy(), b: e.b.xy(), kind, node: e.node, handle: n.handle, category: n.category })
    }));
    lines::merge(&mut out.lines);
    out
}

/// A mesh that its place scales or mirrors, in its real form, facing out; and the rest of its place.
fn formed(m: &SceneMesh, place: &Mat4) -> Option<(SceneMesh, Mat4)> {
    let [x, y, z] = mat::columns(place);
    let is = |v: f64, to: f64| (v - to).abs() < 1e-7;
    let mirrored = mat::det(place) < 0.0;
    if !mirrored && [x, y, z].iter().all(|v| is(v.len(), 1.0)) && is(x.dot(y), 0.0) && is(y.dot(z), 0.0) && is(z.dot(x), 0.0) {
        return None;
    }
    let form = mat::basis(x, y, z, Vec3::ZERO);
    let point = |p: &[f32; 3]| {
        let p = form.apply(Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])));
        [p.x as f32, p.y as f32, p.z as f32]
    };
    let edges = m.edges.iter().map(|e| [point(&e[0]), point(&e[1])]).collect();
    let mut out = SceneMesh { positions: m.positions.iter().map(point).collect(), edges, ..m.clone() };
    if mirrored {
        out.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
    }
    Some((out, mat::translate(mat::origin(place))))
}

/// One node of the scene, seen in the view.
struct Object<'a> {
    scene: &'a Scene,
    mesh: &'a SceneMesh,
    topology: &'a Topology,
    /// Points of the topology in the view.
    points: &'a [Vec3],
    at: &'a Mat4,
    node: u32,
    near: f64,
    far: f64,
}

impl Object<'_> {
    fn corners(&self, t: [u32; 3]) -> [Vec3; 3] {
        t.map(|i| self.points.get(i as usize).copied().unwrap_or_default())
    }

    /// The part and material of a triangle.
    fn material(&self, tri: usize) -> u32 {
        let at = tri as u32 * 3;
        let i = self.mesh.parts.partition_point(|p| p.start <= at).saturating_sub(1);
        self.mesh.parts.get(i).map_or(0, |p| p.material)
    }

    /// What the view plane cuts: areas, and faces that close the opened solids.
    fn cut(&self, faces: &mut Faces, areas: &mut Vec<CutArea>) -> Result<(), String> {
        let mut whole = bidcad_mesh::TriMesh::from_triangles(self.points.to_vec(), self.topology.tris.clone(), 0).map_err(|e| e.to_string())?;
        for (i, p) in whole.part.iter_mut().enumerate() {
            let at = self.topology.origin.get(i).copied().unwrap_or(0) * 3;
            *p = self.mesh.parts.partition_point(|p| p.start <= at).saturating_sub(1).min(usize::from(u16::MAX - 1)) as u16;
        }
        let plane = bidcad_mesh::Plane::new(Vec3::ZERO, Vec3::Z);
        let cut = bidcad_mesh::section(&whole, &plane).map_err(|_| "it could not be cut cleanly.".to_owned())?;
        let Some(n) = self.scene.nodes.get(self.node as usize) else { return Ok(()) };
        for s in cut {
            if let Ok((points, tris)) = s.outline.triangulate() {
                for t in tris {
                    let v = t.map(|i| points.get(i as usize).copied().unwrap_or_default().to3(0.0));
                    faces.add(Face::new(v, self.node));
                }
            }
            areas.push(CutArea {
                loops: s.outline.loops().map(<[Vec2]>::to_vec).collect(),
                node: self.node,
                handle: n.handle,
                category: n.category,
                material: self.mesh.parts.get(usize::from(s.part)).map_or(0, |p| p.material),
            });
        }
        Ok(())
    }

    fn faces(&self, view: &ViewSpec, open: bool, out: &mut Faces) {
        for (t, origin) in self.topology.tris.iter().zip(&self.topology.origin) {
            let glass =
                view.through_glass && self.scene.materials.get(self.material(*origin as usize) as usize).is_some_and(|m| m.transmission > 0.3);
            if glass {
                continue;
            }
            let v = self.corners(*t);
            let [a, b, c] = v;
            // The far side of a closed solid is always covered by its near side.
            if !open && (b - a).xy().cross((c - a).xy()) <= 0.0 {
                continue;
            }
            if a.z.max(b.z).max(c.z) <= self.near && a.z.min(b.z).min(c.z) >= self.far {
                out.add(Face::new(v, self.node));
                continue;
            }
            let ring = clip(&clip(&v, |p| self.near - p.z), |p| p.z - self.far);
            for w in ring.windows(2).skip(1) {
                if let (Some(o), [p, q]) = (ring.first(), w) {
                    out.add(Face::new([*o, *p, *q], self.node));
                }
            }
        }
    }

    fn edges(&self, hidden: bool, open: bool, out: &mut Vec<Edge>) {
        let mut add = |a: Vec3, b: Vec3, sides: [Option<lines::Beside>; 2]| {
            let (mut s, mut t) = (0.0f64, 1.0f64);
            for (p, q) in [(self.near - a.z, self.near - b.z), (a.z - self.far, b.z - self.far)] {
                if p < 0.0 && q < 0.0 {
                    return;
                }
                if p < 0.0 {
                    s = s.max(p / (p - q));
                } else if q < 0.0 {
                    t = t.min(p / (p - q));
                }
            }
            let (p, q) = (if s > 0.0 { mix(a, b, s) } else { a }, if t < 1.0 { mix(a, b, t) } else { b });
            if s < t && p.xy().dist(q.xy()) > SHORT {
                out.push(Edge { a: p, b: q, node: self.node, sides, hidden: false });
            }
        };
        let turn = |v: Vec3| self.at.apply(v) - self.at.apply(Vec3::ZERO);
        for f in &self.topology.features {
            let sides =
                f.sides.map(|s| s.map(|s| lines::Beside { normal: turn(s.normal), into: turn(s.into), material: self.material(s.tri as usize) }));
            // Both faces look away: the solid itself covers this edge.
            let away = sides.iter().all(|s| s.is_some_and(|s| s.normal.z < -1e-6));
            if hidden || open || !away {
                add(self.at.apply(f.a), self.at.apply(f.b), sides);
            }
        }
        for r in &self.topology.round {
            // Where a round surface turns away from the viewer.
            let (n, m) = (turn(r.normals[0]).z, turn(r.normals[1]).z);
            if (n > 1e-9) != (m > 1e-9) {
                let [a, b, _] = self.corners([r.a, r.b, r.b]);
                add(a, b, [None, None]);
            }
        }
    }
}

/// Keeps the part of a convex polygon where `side` is not negative.
fn clip(ring: &[Vec3], side: impl Fn(&Vec3) -> f64) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(ring.len() + 1);
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let (s, t) = (side(a), side(b));
        if s >= 0.0 {
            out.push(*a);
        }
        if (s < 0.0 && t > 0.0) || (s > 0.0 && t < 0.0) {
            out.push(mix(*a, *b, s / (s - t)));
        }
    }
    out
}
