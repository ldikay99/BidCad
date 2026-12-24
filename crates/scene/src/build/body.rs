//! Evaluated objects on their way to a [`SceneMesh`]: closed solids whose triangles carry part
//! numbers, and what each part is.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use bidcad_doc::MeshData3d;
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_mesh::{TriMesh, shade};

use super::hash::Fast;
use super::{Res, mat};
use crate::moving::{Mover, Piece, Step, chain};
use crate::{MeshPart, SceneMesh};

/// Two faces that meet at less than this angle are one smooth surface (30 degrees).
pub(crate) const CREASE: f64 = 0.52;

/// What a part is made of when the object does not say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Finish {
    /// The object's material, or its drawing colour.
    Object,
    /// The object's material, or this one of the library.
    Or(&'static str),
    /// This one of the library, whatever the object's own material is.
    Named(&'static str),
}

/// Texture coordinates of a triangle from its corners and its normal.
pub(crate) type UvFn = dyn Fn(&[Vec3; 3], Vec3) -> [Vec2; 3] + Send + Sync;

/// How texture coordinates lie on a part. In every case they are metres on the surface.
#[derive(Clone)]
pub(crate) enum Uv {
    /// Horizontal and up on walls and slopes, x and y on floors.
    World,
    /// As `World`, with v on horizontal faces along this direction of the plan.
    Floor(f64),
    /// v along this direction: the length of a board.
    Along(Vec3),
    Map(Arc<UvFn>),
}

#[derive(Clone)]
pub(crate) struct Part {
    pub name: &'static str,
    pub finish: Finish,
    pub crease: f64,
    pub uv: Uv,
}

impl Part {
    pub fn new(name: &'static str, finish: Finish) -> Part {
        Part { name, finish, crease: CREASE, uv: Uv::World }
    }
    pub fn uv(mut self, uv: Uv) -> Part {
        self.uv = uv;
        self
    }
    /// The object itself, in the object's own material.
    pub fn body() -> Part {
        Part::new("", Finish::Object)
    }
}

/// Closed solids side by side, in metres, whose triangles say which part they belong to.
#[derive(Clone, Default)]
pub(crate) struct Body {
    pub solids: Vec<TriMesh>,
    pub parts: Vec<Part>,
    /// What could not be made as asked, for the user.
    pub notes: Vec<String>,
    /// Objects that are finished already, where they go, and the number of their opening. Only walls
    /// that are drawn as they are have them: see [`super::shape::Eval::pieces`].
    pub pieces: Vec<(Arc<Baked>, Mat4, u32)>,
    /// What can be opened in it, and the parts that move then.
    pub movers: Vec<Mover>,
    pub loose: Vec<Loose>,
}

/// Parts of a [`Body`] that move together. Their numbers follow one another.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Loose {
    pub steps: Vec<Step>,
    pub place: Mat4,
    pub parts: Range<usize>,
}

/// The steps of a piece whose object comes after `n` other movers.
fn shifted(steps: &[Step], n: usize) -> Vec<Step> {
    steps.iter().map(|s| Step { mover: s.mover + n as u32, ..*s }).collect()
}

/// The movers of an object that comes after `n` others.
fn after(movers: &[Mover], n: usize) -> impl Iterator<Item = Mover> {
    movers.iter().map(move |m| Mover { tie: m.tie.shifted(n as u32), ..m.clone() })
}

/// Most different parts of one object. Real ones have a few dozen.
const MAX_PARTS: usize = 60_000;
/// Most triangles of one object.
const MAX_FACES: usize = 3_000_000;

impl Body {
    pub fn solid(mut mesh: TriMesh, part: Part) -> Body {
        mesh.set_part(0);
        Body { solids: vec![mesh], parts: vec![part], ..Body::default() }
    }

    /// Declares a part and returns its number.
    pub fn part(&mut self, part: Part) -> u16 {
        if self.parts.len() < MAX_PARTS {
            self.parts.push(part);
        }
        (self.parts.len() - 1) as u16
    }

    /// Adds a solid made of one part. Solids without volume are left out.
    pub fn add(&mut self, mut mesh: TriMesh, part: u16) {
        if !mesh.is_empty() {
            mesh.set_part(part);
            self.solids.push(mesh);
        }
    }

    /// Adds another object.
    pub fn append(&mut self, mut other: Body) -> Res<()> {
        let n = self.parts.len();
        if n + other.parts.len() > MAX_PARTS {
            return Err("The object has too many different parts.".into());
        }
        for p in other.solids.iter_mut().flat_map(|m| &mut m.part) {
            *p += n as u16;
        }
        let m = self.movers.len();
        self.loose.extend(other.loose.into_iter().map(|l| Loose { steps: shifted(&l.steps, m), parts: l.parts.start + n..l.parts.end + n, ..l }));
        self.movers.extend(after(&other.movers, m));
        self.parts.extend(other.parts);
        self.solids.append(&mut other.solids);
        self.notes.append(&mut other.notes);
        self.pieces.append(&mut other.pieces);
        Ok(())
    }

    /// Adds something that moves, made where it is when closed, where its movers are now.
    pub fn hang(&mut self, leaf: Body, steps: Vec<Step>) -> Res<()> {
        self.hang_at(leaf, steps, Mat4::IDENTITY)
    }

    /// [`Self::hang`] with steps in coordinates of their own; `place` takes them to those of the leaf.
    pub fn hang_at(&mut self, mut leaf: Body, steps: Vec<Step>, place: Mat4) -> Res<()> {
        let shares: Vec<f64> = self.movers.iter().map(|m| m.share).collect();
        let moved = chain(&steps, &shares);
        if moved != Mat4::IDENTITY {
            let Some(back) = mat::inverse(&place) else { return Err("The placement flattens the object.".into()) };
            leaf.transform(&place.mul(&moved).mul(&back))?;
        }
        let from = self.parts.len();
        self.append(leaf)?;
        self.loose.push(Loose { steps, place, parts: from..self.parts.len() });
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.solids.iter().all(TriMesh::is_empty)
    }

    pub fn faces(&self) -> usize {
        self.solids.iter().map(|m| m.tris.len()).sum()
    }

    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.solids.iter().filter_map(TriMesh::bounds).reduce(join)
    }

    pub fn transform(&mut self, m: &Mat4) -> Res<()> {
        for s in &mut self.solids {
            s.transform(m).map_err(text)?;
        }
        let Some(back) = mat::inverse(m) else { return Err("The placement flattens the object.".into()) };
        self.loose.iter_mut().for_each(|l| l.place = m.mul(&l.place));
        for p in &mut self.parts {
            p.uv = match &p.uv {
                Uv::World => Uv::World,
                Uv::Floor(a) => {
                    let d = mat::turn(m, Vec3::new(a.cos(), a.sin(), 0.0));
                    Uv::Floor(d.y.atan2(d.x))
                }
                Uv::Along(d) => Uv::Along(mat::unit(mat::turn(m, *d))),
                Uv::Map(f) => {
                    let f = f.clone();
                    // Normals go with the inverse transpose, so back they go with the transpose.
                    let m = *m;
                    Uv::Map(Arc::new(move |t: &[Vec3; 3], n: Vec3| {
                        let [x, y, z] = mat::columns(&m);
                        f(&t.map(|p| back.apply(p)), mat::unit(Vec3::new(x.dot(n), y.dot(n), z.dot(n))))
                    }))
                }
            };
        }
        Ok(())
    }
}

pub(crate) fn join(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> (Vec3, Vec3) {
    let ((a, b), (c, d)) = (a, b);
    (Vec3::new(a.x.min(c.x), a.y.min(c.y), a.z.min(c.z)), Vec3::new(b.x.max(d.x), b.y.max(d.y), b.z.max(d.z)))
}

pub(crate) fn text(e: bidcad_mesh::MeshError) -> String {
    let s = e.to_string();
    let mut c = s.chars();
    let mut out: String = c.next().map(|f| f.to_uppercase().collect()).unwrap_or_default();
    out.push_str(c.as_str());
    if !out.ends_with('.') {
        out.push('.');
    }
    out
}

/// A drawable object: `mesh.parts` in order of `finish`, and the point its coordinates start at.
#[derive(Clone, Debug, Default)]
pub(crate) struct Baked {
    pub mesh: SceneMesh,
    pub finish: Vec<Finish>,
    /// Position of the picture of a board, or of the part with the largest surface that is not glass.
    pub main: usize,
    pub origin: Vec3,
}

/// Coordinates larger than this (metres) are measured from a point near the object, because
/// single precision would show steps.
const FAR: f64 = 48.0;

/// Where the coordinates of an object with these bounds should start.
pub(crate) fn near_origin(lo: Vec3, hi: Vec3) -> Vec3 {
    let snap = |a: f64, b: f64| if a.abs().max(b.abs()) > FAR { a.midpoint(b).round() } else { 0.0 };
    Vec3::new(snap(lo.x, hi.x), snap(lo.y, hi.y), snap(lo.z, hi.z))
}

struct Group {
    name: String,
    finish: Finish,
    indices: Vec<u32>,
    area: f64,
    /// Pieces, and their first index and number of indices here.
    runs: Vec<(usize, u32, u32)>,
}

impl Group {
    fn new(name: String, finish: Finish) -> Group {
        Group { name, finish, indices: Vec::new(), area: 0.0, runs: Vec::new() }
    }

    /// The indices from `start` on are of a piece.
    fn of(&mut self, piece: usize, start: usize) {
        let (a, n) = (start as u32, (self.indices.len() - start) as u32);
        match self.runs.last_mut() {
            Some((p, b, m)) if *p == piece && *b + *m == a => *m += n,
            _ if n > 0 => self.runs.push((piece, a, n)),
            _ => {}
        }
    }
}

/// Normals, texture coordinates and edges of an object.
pub(crate) fn bake(body: Body) -> Res<Baked> {
    let mut b = Baking::new(body)?;
    while b.step()? {}
    Ok(b.finish())
}

/// [`bake`] one part after the other.
pub(crate) struct Baking {
    body: Body,
    /// The parts that are not finished.
    left: std::vec::IntoIter<(u16, TriMesh)>,
    out: Baked,
    groups: Vec<Group>,
    /// Edges drawn so far, by the bits of their ends: neighbouring parts share them, but not with
    /// what moves away from them.
    seen: HashSet<([u32; 6], usize), Fast>,
}

impl Baking {
    pub fn new(mut body: Body) -> Res<Baking> {
        let mut out = Baked::default();
        let mut left = Vec::new();
        if let Some((lo, hi)) = body.bounds().or(body.pieces.first().map(|p| (mat::origin(&p.1), mat::origin(&p.1)))) {
            let ready: usize = body.pieces.iter().map(|p| p.0.mesh.indices.len() / 3).sum();
            if body.faces() + ready > MAX_FACES {
                return Err("The object has too many triangles.".into());
            }
            out.origin = near_origin(lo, hi);
            left = split(&body, out.origin);
            body.solids = Vec::new();
        }
        out.mesh.movers = std::mem::take(&mut body.movers).into();
        let near = mat::translate(-out.origin);
        let piece = |l: &Loose| Piece { steps: l.steps.clone(), place: near.mul(&l.place), runs: Vec::new(), edges: [0; 2] };
        out.mesh.pieces = body.loose.iter().map(piece).collect();
        Ok(Baking { body, left: left.into_iter(), out, groups: Vec::new(), seen: HashSet::default() })
    }

    /// The next part. False when there was none.
    pub fn step(&mut self) -> Res<bool> {
        let Some((n, mesh)) = self.left.next() else { return Ok(false) };
        let Some(part) = self.body.parts.get(usize::from(n)) else { return Ok(true) };
        let piece = self.body.loose.iter().position(|l| l.parts.contains(&usize::from(n)));
        let (out, area) = (&mut self.out, mesh.area());
        let s = shade(&mesh, part.crease).map_err(text)?;
        let base = out.mesh.positions.len() as u32;
        let g = match self.groups.iter().position(|g| g.name == part.name && g.finish == part.finish) {
            Some(g) => g,
            None => {
                self.groups.push(Group::new(part.name.into(), part.finish));
                self.groups.len() - 1
            }
        };
        let Some(g) = self.groups.get_mut(g) else { return Ok(true) };
        g.area += area;
        let (first, line) = (g.indices.len(), out.mesh.edges.len() as u32);
        if matches!(part.uv, Uv::World) {
            out.mesh.positions.extend_from_slice(&s.positions);
            out.mesh.normals.extend_from_slice(&s.normals);
            out.mesh.uvs.extend_from_slice(&s.uvs);
            g.indices.extend(s.indices.iter().map(|i| i + base));
        } else {
            remap(&s, &part.uv, out.origin, &mut out.mesh, &mut g.indices);
        }
        for e in s.edges {
            let [a, b] = e.map(|p| p.map(|v| (v + 0.0).to_bits()));
            let key = if a <= b { [a[0], a[1], a[2], b[0], b[1], b[2]] } else { [b[0], b[1], b[2], a[0], a[1], a[2]] };
            if self.seen.insert((key, piece.map_or(0, |p| p + 1))) {
                out.mesh.edges.push(e);
            }
        }
        if let Some(i) = piece {
            g.of(i, first);
            if let Some(p) = out.mesh.pieces.get_mut(i) {
                // The parts of a piece follow one another, so its lines do.
                let from = if p.edges[1] == 0 { line } else { p.edges[0] };
                p.edges = [from, out.mesh.edges.len() as u32 - from];
            }
        }
        Ok(true)
    }

    /// The object, of the parts made.
    pub fn finish(self) -> Baked {
        let Baking { body, mut out, mut groups, .. } = self;
        for (piece, at, of) in &body.pieces {
            let at = mat::translate(-out.origin).mul(at).mul(&mat::translate(piece.origin));
            let base = out.mesh.positions.len() as u32;
            let place = |p: &[f32; 3]| narrow(at.apply(wide(*p)));
            out.mesh.positions.extend(piece.mesh.positions.iter().map(place));
            out.mesh.normals.extend(piece.mesh.normals.iter().map(|n| narrow(mat::turn(&at, wide(*n)))));
            out.mesh.uvs.extend_from_slice(&piece.mesh.uvs);
            let (movers, pieces, line) = (out.mesh.movers.len(), out.mesh.pieces.len(), out.mesh.edges.len() as u32);
            out.mesh.movers.extend(after(&piece.mesh.movers, movers).map(|m| Mover { of: *of, ..m }));
            out.mesh.pieces.extend(piece.mesh.pieces.iter().map(|p| Piece {
                steps: shifted(&p.steps, movers),
                place: at.mul(&p.place),
                runs: Vec::new(),
                edges: [p.edges[0] + line, p.edges[1]],
            }));
            out.mesh.edges.extend(piece.mesh.edges.iter().map(|e| e.each_ref().map(place)));
            for (p, finish) in piece.mesh.parts.iter().zip(&piece.finish) {
                let Some(own) = piece.mesh.indices.get(p.start as usize..(p.start + p.count) as usize) else { continue };
                let i = groups.iter().position(|g| g.name == p.name && g.finish == *finish).unwrap_or_else(|| {
                    groups.push(Group::new(p.name.clone(), *finish));
                    groups.len() - 1
                });
                if let Some(g) = groups.get_mut(i) {
                    let to = g.indices.len() as u32;
                    for (n, q) in piece.mesh.pieces.iter().enumerate() {
                        let here = q.runs.iter().filter(|[a, _]| (p.start..p.start + p.count).contains(a));
                        g.runs.extend(here.map(|[a, count]| (pieces + n, a - p.start + to, *count)));
                    }
                    g.indices.extend(own.iter().map(|i| i + base));
                }
            }
        }
        let mut best = -1.0;
        for (i, g) in groups.into_iter().enumerate() {
            let start = out.mesh.indices.len() as u32;
            out.mesh.indices.extend_from_slice(&g.indices);
            for (piece, a, n) in g.runs {
                if let Some(p) = out.mesh.pieces.get_mut(piece) {
                    p.runs.push([start + a, n]);
                }
            }
            // A deep box has more side than picture.
            let weight = if g.name == "picture" { f64::MAX } else { g.area };
            if weight > best && g.name != "glass" {
                best = weight;
                out.main = i;
            }
            out.mesh.parts.push(MeshPart { name: g.name, start, count: g.indices.len() as u32, material: 0 });
            out.finish.push(g.finish);
        }
        out
    }
}

/// An imported mesh that brings its own normals or texture coordinates, as it is. `None` when it
/// has neither.
pub(crate) fn given(m: &MeshData3d, k: f64, warp: Option<&Mat4>) -> Option<Res<Baked>> {
    let n = m.points.len();
    let (normals, uvs) = (m.normals.len() == n && n > 0, m.uvs.len() == n && n > 0);
    (normals || uvs).then(|| {
        let mut whole = super::shape::triangles(m, k)?;
        if let Some(w) = warp {
            whole.transform(w).map_err(text)?;
        }
        let mut out = Baked::default();
        let Some((lo, hi)) = whole.bounds() else { return Ok(out) };
        out.origin = near_origin(lo, hi);
        whole.points.iter_mut().for_each(|p| *p = *p - out.origin);
        out.mesh.edges = shade(&whole, CREASE).map_err(text)?.edges.into();
        if normals {
            out.mesh.positions = whole.points.iter().map(|p| narrow(*p)).collect();
            out.mesh.indices = whole.tris.iter().flatten().copied().collect();
            let own = m.normals.iter().map(|n| wide(*n));
            // Normals go with the inverse transpose of the map.
            let back = warp.and_then(mat::inverse).map(|b| mat::columns(&b));
            out.mesh.normals = own
                .map(|n| mat::unit(back.map_or(n, |[x, y, z]| Vec3::new(x.dot(n), y.dot(n), z.dot(n)))))
                .map(|n| narrow(if n == Vec3::ZERO || !n.is_finite() { Vec3::Z } else { n }))
                .collect();
            out.mesh.uvs = if uvs { m.uvs.clone() } else { vec![[0.0; 2]; n] }.into();
            if !uvs {
                // Horizontal and up, by the normal of each point.
                for ((uv, p), n) in out.mesh.uvs.iter_mut().zip(&out.mesh.positions).zip(&out.mesh.normals) {
                    let h = n[0].hypot(n[1]);
                    *uv = if n[2].abs() > 0.98 || h == 0.0 { [p[0], p[1]] } else { [(-n[1] * p[0] + n[0] * p[1]) / h, p[2]] };
                }
            }
        } else {
            smooth(&whole, &m.uvs, &mut out.mesh);
        }
        for v in out.mesh.uvs.iter_mut().flatten() {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
        out.mesh.parts.push(MeshPart { name: String::new(), start: 0, count: out.mesh.indices.len() as u32, material: 0 });
        out.finish.push(Finish::Object);
        Ok(out)
    })
}

/// Computed normals for a mesh whose points carry texture coordinates: the mean over the triangles
/// of a point, or that of the triangle where the mean is far from it.
fn smooth(m: &TriMesh, uvs: &[[f32; 2]], out: &mut SceneMesh) {
    let mut mean = vec![Vec3::ZERO; m.points.len()];
    let faces: Vec<Vec3> = (0..m.tris.len()).map(|i| m.triangle(i).map_or(Vec3::ZERO, |[a, b, c]| (b - a).cross(c - a))).collect();
    for (t, n) in m.tris.iter().zip(&faces) {
        for i in t {
            if let Some(s) = mean.get_mut(*i as usize) {
                *s = *s + *n;
            }
        }
    }
    let mut made: HashMap<(u32, [u32; 3]), u32> = HashMap::new();
    for (t, n) in m.tris.iter().zip(&faces) {
        let face = mat::unit(*n);
        for i in t {
            let at = *i as usize;
            let round = mat::unit(mean.get(at).copied().unwrap_or_default());
            let n = narrow(if round.dot(face) > CREASE.cos() {
                round
            } else if face == Vec3::ZERO {
                Vec3::Z
            } else {
                face
            });
            let k = *made.entry((*i, n.map(f32::to_bits))).or_insert_with(|| {
                out.positions.push(narrow(m.points.get(at).copied().unwrap_or_default()));
                out.normals.push(n);
                out.uvs.push(uvs.get(at).copied().unwrap_or_default());
                out.positions.len() as u32 - 1
            });
            out.indices.push(k);
        }
    }
}

/// The triangles of every part, moved so that `origin` is at zero.
fn split(body: &Body, origin: Vec3) -> Vec<(u16, TriMesh)> {
    let mut out: BTreeMap<u16, TriMesh> = BTreeMap::new();
    let mut index: Vec<(u32, u32)> = Vec::new();
    for m in &body.solids {
        let mut order: Vec<(u16, u32)> = m.part.iter().enumerate().map(|(i, p)| (*p, i as u32)).collect();
        order.sort_unstable();
        index.clear();
        index.resize(m.points.len(), (0, 0));
        for (list, run) in order.chunk_by(|a, b| a.0 == b.0).zip(1u32..) {
            let t = out.entry(list.first().map_or(0, |l| l.0)).or_default();
            for (_, i) in list {
                let Some(tri) = m.tris.get(*i as usize) else { continue };
                let tri = tri.map(|v| {
                    let (Some(slot), Some(q)) = (index.get_mut(v as usize), m.points.get(v as usize)) else { return 0 };
                    if slot.0 != run {
                        *slot = (run, t.points.len() as u32);
                        t.points.push(*q - origin);
                    }
                    slot.1
                });
                t.tris.push(tri);
                t.part.push(0);
            }
        }
    }
    out.into_iter().collect()
}

fn narrow(p: Vec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

fn wide([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(x), f64::from(y), f64::from(z))
}

/// u and v of a face whose pattern runs along `d`.
fn board_axes(n: Vec3, d: Vec3) -> Option<(Vec3, Vec3)> {
    let v = mat::unit(d - n * n.dot(d));
    (v != Vec3::ZERO && n.dot(d).abs() < 0.95).then(|| (v.cross(n), v))
}

fn remap(s: &bidcad_mesh::Shaded, uv: &Uv, origin: Vec3, out: &mut SceneMesh, indices: &mut Vec<u32>) {
    let mut made: HashMap<(u32, u32, u32), u32, Fast> = HashMap::with_capacity_and_hasher(s.positions.len(), Fast::default());
    for t in s.indices.as_chunks::<3>().0 {
        let at = |i: u32| s.positions.get(i as usize).copied().unwrap_or_default();
        let p = t.map(|i| wide(at(i)));
        let n = mat::unit((p[1] - p[0]).cross(p[2] - p[0]));
        let old = t.map(|i| s.uvs.get(i as usize).copied().unwrap_or_default());
        let new: [[f32; 2]; 3] = match uv {
            Uv::World => old,
            Uv::Floor(a) if n.z.abs() > 0.985 => {
                let (s, c) = a.sin_cos();
                p.map(|p| [(p.x * s - p.y * c) as f32, (p.x * c + p.y * s) as f32])
            }
            Uv::Floor(_) => old,
            Uv::Along(d) => match board_axes(n, *d) {
                Some((u, v)) => p.map(|p| [u.dot(p) as f32, v.dot(p) as f32]),
                None => old,
            },
            Uv::Map(f) => f(&p.map(|p| p + origin), n).map(|q| [q.x as f32, q.y as f32]),
        };
        for ((i, w), p) in t.iter().zip(new).zip(p) {
            // Coordinates that differ by less than 0.1 mm are the same corner of the pattern.
            let key = |v: f32| (f64::from(v) * 1e4).round() as i64 as u32;
            let k = *made.entry((*i, key(w[0]), key(w[1]))).or_insert_with(|| {
                out.positions.push([p.x as f32, p.y as f32, p.z as f32]);
                out.normals.push(s.normals.get(*i as usize).copied().unwrap_or([0.0, 0.0, 1.0]));
                out.uvs.push(w.map(|v| if v.is_finite() { v } else { 0.0 }));
                out.positions.len() as u32 - 1
            });
            indices.push(k);
        }
    }
}

/// Simple solids made without going through outlines.
pub(crate) mod make {
    use super::*;

    /// Six-sided block from its bottom and top corners, each counter-clockwise seen from above.
    pub fn block(low: [Vec3; 4], high: [Vec3; 4]) -> TriMesh {
        let points = low.into_iter().chain(high).collect();
        let quads = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
        let tris: Vec<[u32; 3]> = quads.into_iter().flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]]).collect();
        TriMesh { points, part: vec![0; tris.len()], tris }
    }

    /// Box between two corners; empty when it has no volume.
    pub fn cube(a: Vec3, b: Vec3) -> TriMesh {
        let (lo, hi) = (Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)), Vec3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)));
        let s = hi - lo;
        if !(s.x > 1e-9 && s.y > 1e-9 && s.z > 1e-9) {
            return TriMesh::default();
        }
        let at = |z: f64| [Vec3::new(lo.x, lo.y, z), Vec3::new(hi.x, lo.y, z), Vec3::new(hi.x, hi.y, z), Vec3::new(lo.x, hi.y, z)];
        block(at(lo.z), at(hi.z))
    }

    /// Straight bar of any cross-section between two points. `ring` runs counter-clockwise seen
    /// from `b` towards `a`, in the plane of `u` and `v` with `u` x `v` pointing from `a` to `b`.
    pub fn bar(a: Vec3, b: Vec3, u: Vec3, v: Vec3, ring: &[Vec2]) -> TriMesh {
        let n = ring.len() as u32;
        let mut m = TriMesh::default();
        if n < 3 || (b - a).len() < 1e-9 {
            return m;
        }
        for o in [a, b] {
            m.points.extend(ring.iter().map(|p| o + u * p.x + v * p.y));
        }
        for i in 0..n {
            let j = (i + 1) % n;
            m.tris.extend([[i, j, n + j], [i, n + j, n + i]]);
        }
        for i in 1..n - 1 {
            m.tris.extend([[0, i + 1, i], [n, n + i, n + i + 1]]);
        }
        m.part = vec![0; m.tris.len()];
        m
    }

    /// Two directions across `d`, with `u` horizontal and `u` x `v` = `d`.
    pub fn across(d: Vec3) -> (Vec3, Vec3) {
        let u = mat::unit(Vec3::new(-d.y, d.x, 0.0));
        let u = if u == Vec3::ZERO { mat::X } else { u };
        (u, mat::unit(d.cross(u)))
    }

    /// Round bar between two points.
    pub fn rod(a: Vec3, b: Vec3, radius: f64, sides: u32) -> TriMesh {
        let (u, v) = across(mat::unit(b - a));
        let ring: Vec<Vec2> = (0..sides).map(|i| Vec2::from_angle(std::f64::consts::TAU * f64::from(i) / f64::from(sides)) * radius).collect();
        bar(a, b, u, v, &ring)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_solids_are_closed_and_outward() {
        let c = make::cube(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 0.0, 0.0));
        assert!(c.check().is_manifold() && (c.volume() - 6.0).abs() < 1e-12);
        let r = make::rod(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), 0.1, 12);
        assert!(r.check().is_manifold() && r.volume() > 0.0);
        let r = make::rod(Vec3::ZERO, Vec3::new(0.0, 0.0, -2.0), 0.1, 12);
        assert!(r.check().is_manifold() && r.volume() > 0.0);
    }

    #[test]
    fn far_objects_are_measured_from_a_point_close_by() {
        let m = make::cube(Vec3::new(4.0e6, 5.0e5, 0.0), Vec3::new(4.0e6 + 0.3, 5.0e5 + 0.2, 2.5));
        let b = bake(Body::solid(m, Part::body())).unwrap();
        assert!(b.mesh.positions.iter().flatten().all(|v| v.abs() < 3.0));
        assert_eq!(b.origin, Vec3::new(4.0e6, 5.0e5, 0.0));
    }

    #[test]
    fn a_board_has_its_grain_along_its_length() {
        let m = make::cube(Vec3::ZERO, Vec3::new(2.0, 0.1, 0.03));
        let b = bake(Body::solid(m, Part::body().uv(Uv::Along(mat::X)))).unwrap();
        let v: Vec<f32> = b.mesh.uvs.iter().map(|u| u[1]).collect();
        assert!(v.iter().cloned().fold(0.0, f32::max) >= 2.0);
        assert!(b.mesh.uvs.iter().all(|u| u[0].abs() <= 2.0));
        assert_eq!(b.mesh.indices.len(), 36);
    }
}
