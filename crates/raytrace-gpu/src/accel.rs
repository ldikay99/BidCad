//! The surfaces of the scene, every object placed: what the rays walk through and what is known of
//! each triangle.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use bidcad_geom::Vec3;
use bidcad_scene::edges::{self, Corner};
use bidcad_scene::layer::NO_EDGE;
use bidcad_scene::{Scene, SceneMesh, coplanar};

use crate::material::Mat;
use crate::math::{V3, Xf, placement, v3};
use crate::tree::{Aabb, COPY, LEAF, MOST_WAITING, NONE as NOTHING, Tree};
use crate::windows::MAX_GLASS;

/// Light goes through this triangle, wholly or in part.
pub const SEE_THROUGH: u32 = 1 << 24;
pub const EMISSIVE: u32 = 1 << 25;
/// One face of a thin plate of glass: light goes straight through.
pub const PANE: u32 = 1 << 26;
/// Glass modelled as a single surface, standing for both faces of a plate.
pub const SHEET: u32 = 1 << 27;
pub const MATERIAL: u32 = (1 << 24) - 1;
/// Glass thinner than this (metres) is a pane.
const PANE_THICKNESS: f32 = 0.045;
/// In scenes with more triangles than this, repeated ones are stored once: rays need a little longer to
/// enter a copy, but what the card holds need not be reached through its slower memory.
const LARGE: usize = 2_700_000;
/// Triangles that must be saved for a form to be stored once.
const WORTH: usize = 2_000;
/// Most nodes that may wait in the tree of a form.
const FORM_WAITING: u32 = 28;
/// Tolerance on barycentric coordinates, so that no ray slips between two triangles.
const EDGE: f32 = 2e-6;

#[derive(Clone, Copy, Debug)]
pub struct Tri {
    pub v0: V3,
    pub e1: V3,
    pub e2: V3,
    /// Material and flags.
    pub mat: u32,
    /// Index of the triangle in its mesh.
    pub id: u32,
}

impl Tri {
    pub fn corners(&self) -> [V3; 3] {
        [self.v0, self.v0 + self.e1, self.v0 + self.e2]
    }

    fn bounds(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        self.corners().into_iter().for_each(|p| b.add(p));
        b
    }

    fn normal(&self) -> V3 {
        self.e1.cross(self.e2).unit_or(V3::ZERO)
    }

    /// Distance at which a ray crosses it from either side, before `tmax`.
    pub fn hit(&self, o: V3, d: V3, tmax: f32) -> Option<f32> {
        let p = d.cross(self.e2);
        let inv = 1.0 / self.e1.dot(p);
        let s = o - self.v0;
        let u = s.dot(p) * inv;
        let q = s.cross(self.e1);
        let (v, t) = (d.dot(q) * inv, self.e2.dot(q) * inv);
        (u >= -EDGE && v >= -EDGE && u + v <= 1.0 + 2.0 * EDGE && t > 0.0 && t < tmax).then_some(t)
    }
}

/// What is special about a placed object.
#[derive(Default)]
pub struct Object {
    /// Its triangles in [`Accel::tris`], before they are sorted.
    pub glowing: Vec<(u32, [V3; 3])>,
    /// Its plates of glass: material and corners.
    pub glass: Vec<(u32, [V3; 3])>,
    pub to_world: Option<Xf>,
}

/// An object whose triangles are stored once for all of its form, in the coordinates of the mesh.
pub struct Copied {
    pub to_world: Xf,
    pub to_local: Xf,
    /// The first node of its form.
    pub root: u32,
    pub object: u32,
    /// How much larger it is placed; negative when it is mirrored.
    pub larger: f32,
    /// Where a triangle of a form has its material, it has the number of its part: the materials of the parts.
    pub parts: Vec<u32>,
    /// Its first row, counted from the first of the triangles, which have three rows each.
    pub at: u32,
}

impl Copied {
    /// Rows before those of its parts, of which there is one each.
    pub const ROWS: usize = 7;
}

#[derive(Default)]
pub struct Accel {
    /// The tree of the scene, then those of the forms.
    pub tree: Tree,
    /// In the order of the leaves of the scene's tree (where it has a copy, an empty one), then those of the forms.
    pub tris: Vec<Tri>,
    /// In the order of [`Copied::at`].
    pub copies: Vec<Copied>,
    /// For each triangle: normals and pattern coordinates of its corners, and its object.
    pub skins: Vec<Skin>,
    pub objects: Vec<Object>,
    /// Signed distances of the corners of triangles to outer edges, metres.
    pub edges: Vec<[Corner; 3]>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Skin {
    pub normals: [V3; 3],
    pub uvs: [[f32; 2]; 3],
    pub object: u32,
    /// Its place in [`Accel::edges`], [`NONE`] when nothing of it is worn.
    pub edge: u32,
}

/// Of a list: nothing there.
pub const NONE: u32 = u32::MAX;
/// Most triangles that know how far they are from the edges of their object.
const MAX_EDGED: usize = 800_000;

/// Close enough for f32 to square distances without overflow.
fn near(p: V3) -> bool {
    [p.x, p.y, p.z].iter().all(|x| x.abs() < 1e8)
}

/// The triangles of meshes that differ in nothing but materials.
struct Form {
    tree: Tree,
    tris: Vec<Tri>,
    skins: Vec<Skin>,
    /// Those that glow or are plates of glass, in the order of the mesh.
    special: Vec<Tri>,
}

/// For each mesh the first one of its form, when storing that form once is worth it.
fn forms(scene: &Scene, mats: &[Mat], wears: &impl Fn(u32) -> bool) -> Vec<Option<u32>> {
    let mut uses = vec![0usize; scene.meshes.len()];
    for n in &scene.nodes {
        if let Some(u) = uses.get_mut(n.mesh as usize) {
            *u += 1;
        }
    }
    // What the triangles themselves know of their materials, and glass knows which one it is.
    let parts = |m: &SceneMesh| -> Vec<[u32; 3]> {
        let kind = |i: u32| match mats.get(i as usize).or(mats.first()) {
            Some(x) if x.see_through() => i | 1 << 31,
            Some(x) => u32::from(!x.emission.is_black()) | u32::from(wears(i)) << 1,
            None => 0,
        };
        m.parts.iter().map(|p| [p.start, p.count, kind(p.material)]).collect()
    };
    let same = |a: &SceneMesh, b: &SceneMesh| {
        a.indices == b.indices && a.positions == b.positions && a.normals == b.normals && a.uvs == b.uvs && parts(a) == parts(b)
    };
    // The first mesh, how many objects have the form, and the meshes.
    let mut found: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut by_look: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, m) in scene.meshes.iter().enumerate() {
        let Some(count) = uses.get(i).copied().filter(|n| *n > 0) else { continue };
        let mut h = DefaultHasher::new();
        (m.indices.len(), m.positions.len()).hash(&mut h);
        // A few points tell nearly all apart.
        m.positions.iter().step_by(m.positions.len() / 32 + 1).flatten().for_each(|x| x.to_bits().hash(&mut h));
        let alike = by_look.entry(h.finish()).or_default();
        let known = alike.iter().copied().find(|k| {
            let first = found.get(*k).and_then(|f| f.1.first()).and_then(|j| scene.meshes.get(*j));
            first.is_some_and(|f| same(f, m))
        });
        match known.and_then(|k| found.get_mut(k)) {
            Some(f) => {
                f.0 += count;
                f.1.push(i);
            }
            None => {
                alike.push(found.len());
                found.push((count, vec![i]));
            }
        }
    }
    let mut out = vec![None; scene.meshes.len()];
    for (count, meshes) in found {
        let tris = meshes.first().and_then(|i| scene.meshes.get(*i)).map_or(0, |m| m.indices.len() / 3);
        if tris.saturating_mul(count - 1) < WORTH {
            continue;
        }
        let first = meshes.first().map(|i| *i as u32);
        meshes.iter().for_each(|i| out.iter_mut().skip(*i).take(1).for_each(|o| *o = first));
    }
    out
}

impl Accel {
    /// `most`: triangles there is room for; `None` when the scene has more.
    pub fn build(scene: &Scene, mats: &[Mat], origin: Vec3, most: usize) -> Option<Accel> {
        let mut of_mesh: Vec<Option<Vec<Tri>>> = scene.meshes.iter().map(|_| None).collect();
        let mut a = Accel::default();
        let mut worn: Vec<Option<Vec<[Corner; 3]>>> = scene.meshes.iter().map(|_| None).collect();
        let wears = |m: u32| mats.get(m as usize).or(mats.first()).is_some_and(|m| m.layers.need_edges());
        let any_wears = mats.iter().any(|m| m.layers.need_edges());
        let all: usize = scene.nodes.iter().filter_map(|n| scene.meshes.get(n.mesh as usize)).map(|m| m.indices.len() / 3).sum();
        let models = if all > most.min(LARGE) { forms(scene, mats, &wears) } else { Vec::new() };
        // Of each form: its place in the list, or that it is none to be stored once.
        let mut made: HashMap<u32, Option<usize>> = HashMap::new();
        let mut forms: Vec<Form> = Vec::new();
        // The box of each copy with what it costs to enter it, and its form.
        let (mut boxes, mut form_of) = (Vec::new(), Vec::new());
        // Triangles and rows taken so far.
        let (mut stored, mut rows) = (0usize, 0usize);
        // Of faces in one plane the same one wins as everywhere.
        let moved = coplanar::settled(scene);
        let mut moved = moved.iter().peekable();
        for (i, n) in (0u32..).zip(&scene.nodes) {
            let m = moved.next_if(|m| m.0 == i).map_or(&n.transform, |m| &m.1);
            let Some((to_world, to_local)) = placement(m, origin) else { continue };
            let (Some(mesh), Some(slot)) = (scene.meshes.get(n.mesh as usize), of_mesh.get_mut(n.mesh as usize)) else { continue };
            let form = models.get(n.mesh as usize).copied().flatten().and_then(|k| {
                *made.entry(k).or_insert_with(|| {
                    let form = Form::new(scene.meshes.get(k as usize)?, mats, any_wears.then_some(&wears), &mut a.edges);
                    let fits = form.tree.waiting <= FORM_WAITING && !form.tris.is_empty();
                    fits.then(|| {
                        stored += form.tris.len();
                        forms.push(form);
                        forms.len() - 1
                    })
                })
            });
            // Of an object that is placed larger, by its size.
            let larger = ((to_world.r[0].len2() + to_world.r[1].len2() + to_world.r[2].len2()) * (1.0 / 3.0)).sqrt();
            let mirrored = to_world.r[0].dot(to_world.r[1].cross(to_world.r[2])) < 0.0;
            let mut object = Object { to_world: Some(to_world), ..Object::default() };
            let bounds = |tris: &[Tri]| {
                let mut b = Aabb::EMPTY;
                tris.iter().flat_map(|t| t.corners()).for_each(|p| b.add(to_world.point(p)));
                Some(b).filter(|b| !tris.is_empty() && near(b.lo) && near(b.hi))
            };
            if let Some((at, form)) = form.and_then(|k| Some((k, forms.get(k)?))) {
                let Some(b) = bounds(&form.tris) else { continue };
                let parts = materials_of(mesh, mats);
                for t in &form.special {
                    let own = parts.get((t.mat & MATERIAL) as usize).copied().unwrap_or(0);
                    object.special(t.mat, own, t.corners().map(|p| to_world.point(p)));
                }
                rows += Copied::ROWS + parts.len();
                // Rounding of the corners must not cut the box short.
                let grow = V3::splat(2e-6) + b.lo.map(f32::abs).max(b.hi.map(f32::abs)) * 1e-6;
                boxes.push((Aabb { lo: b.lo - grow, hi: b.hi + grow }, 4 + 2 * (form.tris.len() as u32).max(1).ilog2()));
                form_of.push(at);
                a.copies.push(Copied {
                    to_world,
                    to_local,
                    root: 0,
                    object: a.objects.len() as u32,
                    larger: if mirrored { -larger } else { larger },
                    parts,
                    at: 0,
                });
                a.objects.push(object);
                if stored + rows / 3 + a.copies.len() > most {
                    return None;
                }
                continue;
            }
            let tris = slot.get_or_insert_with(|| triangles_of(mesh, mats));
            if bounds(tris).is_none() {
                continue;
            }
            stored += tris.len();
            if stored + rows / 3 + a.copies.len() > most {
                return None;
            }
            let edges = match worn.get_mut(n.mesh as usize) {
                Some(slot) if any_wears => slot.get_or_insert_with(|| edges::distances(mesh, wears)).as_slice(),
                _ => &[],
            };
            for t in tris.iter() {
                let (e1, e2) = (to_world.dir(t.e1), to_world.dir(t.e2));
                let area = e1.cross(e2).len2();
                if !(area > 0.0 && area.is_finite()) {
                    continue;
                }
                let v0 = to_world.point(t.v0);
                let mut skin = skin(mesh, t.id as usize, &to_local, a.objects.len() as u32);
                let own = edges.get(t.id as usize).filter(|e| **e != edges::NONE && a.edges.len() < MAX_EDGED);
                if let Some(e) = own {
                    skin.edge = a.edges.len() as u32;
                    let [p, q, r] = e.map(|c| c.map(|d| if d == NO_EDGE { d } else { d * larger }));
                    a.edges.push(if mirrored { [p, r, q] } else { [p, q, r] });
                }
                object.special(t.mat, t.mat & MATERIAL, [v0, v0 + e1, v0 + e2]);
                // Mirrored objects keep their outside outside.
                let (e1, e2, skin) = if mirrored {
                    let ([n0, n1, n2], [t0, t1, t2]) = (skin.normals, skin.uvs);
                    (e2, e1, Skin { normals: [n0, n2, n1], uvs: [t0, t2, t1], ..skin })
                } else {
                    (e1, e2, skin)
                };
                a.tris.push(Tri { v0, e1, e2, mat: t.mat, id: t.id });
                a.skins.push(skin);
            }
            a.objects.push(object);
        }
        a.join(forms, &boxes, &form_of).then_some(a)
    }

    /// Make the tree of the scene, and put the forms behind it. `false`: it is deeper than a card can walk.
    fn join(&mut self, forms: Vec<Form>, copies: &[(Aabb, u32)], form_of: &[usize]) -> bool {
        let boxes: Vec<Aabb> = self.tris.iter().map(Tri::bounds).collect();
        // One more waits while a ray is in a form: the way back.
        let inside = forms.iter().map(|f| f.tree.waiting + 1).max().unwrap_or(0);
        self.tree = Tree::of(&boxes, copies, MOST_WAITING - inside);
        if self.tree.waiting + inside > MOST_WAITING {
            return false;
        }
        let hole = Tri { v0: V3::ZERO, e1: V3::ZERO, e2: V3::ZERO, mat: 0, id: 0 };
        let order = &self.tree.order;
        self.tris = order.iter().map(|i| self.tris.get(*i as usize).copied().unwrap_or(hole)).collect();
        self.skins =
            order.iter().map(|i| self.skins.get(*i as usize).copied().unwrap_or(Skin { object: NONE, edge: NONE, ..Skin::default() })).collect();
        let top = self.tree.nodes.len();
        let mut roots = Vec::with_capacity(forms.len());
        for f in forms {
            let (root, first) = (self.tree.nodes.len() as u32, self.tris.len() as u32);
            roots.push(root);
            self.tris.extend(f.tris);
            self.skins.extend(f.skins);
            self.tree.nodes.extend(f.tree.nodes.into_iter().map(|mut n| {
                for child in n.iter_mut().skip(12).filter(|c| **c != NOTHING) {
                    *child += if *child & LEAF != 0 { first } else { root };
                }
                n
            }));
        }
        let mut at = self.tris.len() as u32 * 3;
        for (c, form) in self.copies.iter_mut().zip(form_of) {
            (c.at, c.root) = (at, roots.get(*form).copied().unwrap_or(0));
            at += (Copied::ROWS + c.parts.len()) as u32;
        }
        if self.copies.is_empty() {
            return true;
        }
        for child in self.tree.nodes.iter_mut().take(top).flat_map(|n| n.iter_mut().skip(12)).filter(|c| **c != NOTHING && **c & LEAF != 0) {
            let copy = self.tree.order.get((*child & !COPY) as usize).and_then(|i| self.copies.get((*i as usize).checked_sub(boxes.len())?));
            if let Some(c) = copy {
                *child = COPY | c.at;
            }
        }
        true
    }

    /// Distance to the nearest surface before `tmax`.
    pub fn closest(&self, o: V3, d: V3, tmax: f32) -> Option<f32> {
        let leaf = |leaf: u32, o: V3, d: V3, tmax: f32| {
            let first = (leaf & !COPY) as usize;
            let tris = self.tris.iter().skip(first).take(1 + (leaf >> 28 & 7) as usize);
            tris.fold(tmax, |tmax, t| t.hit(o, d, tmax).unwrap_or(tmax))
        };
        let t = self.tree.walk_from(0, o, d, tmax, |at, tmax| {
            if at & COPY != COPY {
                return leaf(at, o, d, tmax);
            }
            let found = self.copies.binary_search_by_key(&(at & !COPY), |c| c.at);
            let Some(c) = found.ok().and_then(|i| self.copies.get(i)) else { return tmax };
            let (o, d) = (c.to_local.point(o), c.to_local.dir(d));
            self.tree.walk_from(c.root, o, d, tmax, |at, tmax| leaf(at, o, d, tmax))
        });
        (t < tmax).then_some(t)
    }
}

impl Object {
    /// Keep what glows, and plates of glass.
    fn special(&mut self, flags: u32, material: u32, corners: [V3; 3]) {
        if flags & EMISSIVE != 0 {
            self.glowing.push((material, corners));
        }
        if flags & (PANE | SHEET) != 0 && self.glass.len() < MAX_GLASS {
            self.glass.push((material, corners));
        }
    }
}

impl Form {
    fn new(mesh: &SceneMesh, mats: &[Mat], wears: Option<&impl Fn(u32) -> bool>, edges: &mut Vec<[Corner; 3]>) -> Form {
        let far = wears.map(|w| edges::distances(mesh, w)).unwrap_or_default();
        let part = parts_of(mesh);
        let straight = Xf { r: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)], t: V3::ZERO };
        let tris = triangles_of(mesh, mats);
        let tree = Tree::of(&tris.iter().map(Tri::bounds).collect::<Vec<_>>(), &[], FORM_WAITING);
        let mut f = Form { tris: Vec::with_capacity(tris.len()), skins: Vec::with_capacity(tris.len()), special: Vec::new(), tree: Tree::default() };
        for t in tree.order.iter().filter_map(|i| tris.get(*i as usize)) {
            let mut skin = skin(mesh, t.id as usize, &straight, NONE);
            if let Some(e) = far.get(t.id as usize).filter(|e| **e != edges::NONE && edges.len() < MAX_EDGED) {
                skin.edge = edges.len() as u32;
                edges.push(*e);
            }
            f.skins.push(skin);
            f.tris.push(Tri { mat: t.mat & !MATERIAL | part.get(t.id as usize).copied().unwrap_or(0), ..*t });
        }
        f.special = f.tris.iter().filter(|t| t.mat & (EMISSIVE | PANE | SHEET) != 0).copied().collect();
        f.special.sort_unstable_by_key(|t| t.id);
        f.tree = tree;
        f
    }
}

fn skin(mesh: &SceneMesh, id: usize, to_local: &Xf, object: u32) -> Skin {
    let mut s = Skin { object, edge: NONE, ..Skin::default() };
    for k in 0..3 {
        let Some(i) = mesh.indices.get(id * 3 + k).map(|i| *i as usize) else { continue };
        let n = mesh.normals.get(i).map_or(V3::ZERO, |n| V3::from(*n));
        if n.is_finite() {
            s.normals[k] = to_local.normal(n).unit_or(V3::ZERO);
        }
        s.uvs[k] = mesh.uvs.get(i).copied().filter(|p| p[0].is_finite() && p[1].is_finite()).unwrap_or([0.0; 2]);
    }
    s
}

/// For each triangle its part, or how many there are when it is in none.
fn parts_of(mesh: &SceneMesh) -> Vec<u32> {
    let mut out = vec![mesh.parts.len() as u32; mesh.indices.len() / 3];
    for (i, p) in (0u32..).zip(&mesh.parts) {
        let from = (p.start / 3) as usize;
        let to = (p.start as usize).saturating_add(p.count as usize) / 3;
        out.iter_mut().take(to).skip(from).for_each(|x| *x = i);
    }
    out
}

/// The material of each part, and that of triangles in none.
fn materials_of(mesh: &SceneMesh, mats: &[Mat]) -> Vec<u32> {
    let known = |m: u32| if (m as usize) < mats.len() { m } else { 0 };
    mesh.parts.iter().map(|p| known(p.material)).chain([0]).collect()
}

/// The usable triangles of a mesh, with their materials and flags.
fn triangles_of(mesh: &SceneMesh, mats: &[Mat]) -> Vec<Tri> {
    let materials = materials_of(mesh, mats);
    let part_of: Vec<u32> = parts_of(mesh).iter().map(|p| materials.get(*p as usize).copied().unwrap_or(0)).collect();
    let mut tris = Vec::with_capacity(part_of.len());
    for (id, (t, m)) in mesh.indices.as_chunks::<3>().0.iter().zip(&part_of).enumerate() {
        let [Some(a), Some(b), Some(c)] = t.map(|i| mesh.positions.get(i as usize).map(|p| V3::from(*p))) else { continue };
        let (e1, e2) = (b - a, c - a);
        // Not finite, absurdly far, or without a surface.
        if !(near(a) && near(b) && near(c) && e1.cross(e2).len2() > 0.0) {
            continue;
        }
        let mut mat = *m;
        if let Some(x) = mats.get(*m as usize) {
            mat |= if x.see_through() { SEE_THROUGH } else { 0 };
            mat |= if x.emission.is_black() { 0 } else { EMISSIVE };
        }
        tris.push(Tri { v0: a, e1, e2, mat, id: id as u32 });
    }
    find_panes(&mut tris, mats);
    tris
}

/// Tell plates of glass from solid bodies.
fn find_panes(tris: &mut [Tri], mats: &[Mat]) {
    let glass = |t: &Tri| t.mat & SEE_THROUGH != 0 && mats.get((t.mat & MATERIAL) as usize).is_some_and(|m| m.transmission > 0.0 && !m.water);
    if !tris.iter().any(glass) {
        return;
    }
    let tree = Tree::build(&tris.iter().map(Tri::bounds).collect::<Vec<_>>());
    let flags: Vec<u32> = tris
        .iter()
        .map(|t| {
            if !glass(t) {
                return 0;
            }
            let n = t.normal();
            let o = t.v0 + (t.e1 + t.e2) * (1.0 / 3.0) - n * 2e-5;
            let mut found: Option<(f32, f32)> = None;
            tree.walk(o, -n, 1e6, |k, tmax| {
                let other = tree.order.get(k).and_then(|i| tris.get(*i as usize)).filter(|x| x.id != t.id && (x.mat ^ t.mat) & MATERIAL == 0);
                let Some((x, d)) = other.and_then(|x| Some((x, x.hit(o, -n, tmax)?))) else { return tmax };
                found = Some((d, x.normal().dot(n)));
                d
            });
            match found {
                // The far side looks the other way: a closed body.
                Some((d, side)) if side < -0.95 && d < PANE_THICKNESS => PANE,
                Some((_, side)) if side < 0.0 => 0,
                _ => SHEET,
            }
        })
        .collect();
    tris.iter_mut().zip(flags).for_each(|(t, f)| t.mat |= f);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bidcad_doc::Material3d;
    use bidcad_geom::Mat4;
    use bidcad_scene::{MeshPart, Node};

    use super::*;

    /// A ball of 40 x 40 pieces whose upper half is another part.
    fn ball(materials: [u32; 2]) -> SceneMesh {
        const N: u32 = 40;
        let at = |i: u32, j: u32| {
            let (a, b) = (i as f32 / N as f32 * std::f32::consts::TAU, j as f32 / N as f32 * std::f32::consts::PI);
            [a.cos() * b.sin(), a.sin() * b.sin(), -b.cos()]
        };
        let positions: Vec<[f32; 3]> = (0..=N).flat_map(|j| (0..=N).map(move |i| at(i, j))).collect();
        let k = |i: u32, j: u32| j * (N + 1) + i;
        let quads = (0..N).flat_map(|j| (0..N).map(move |i| (i, j)));
        let indices: Vec<u32> = quads.flat_map(|(i, j)| [k(i, j), k(i + 1, j), k(i + 1, j + 1), k(i, j), k(i + 1, j + 1), k(i, j + 1)]).collect();
        let half = indices.len() as u32 / 2;
        let part = |i: usize| MeshPart { start: half * i as u32, count: half, material: materials[i], ..MeshPart::default() };
        let uvs = vec![[0.5f32, 0.25]; positions.len()];
        SceneMesh {
            normals: positions.clone().into(),
            positions: positions.into(),
            uvs: uvs.into(),
            indices: indices.into(),
            parts: vec![part(0), part(1)],
            ..SceneMesh::default()
        }
    }

    fn scene() -> Scene {
        let mut s = Scene::default();
        let glows = Material3d { emission: [1.0; 3], emission_strength: 2.0, ..Material3d::default() };
        s.materials = vec![Material3d::default(), Material3d { color: [0.1, 0.5, 0.2], ..Material3d::default() }, glows];
        // The first two are one form; the last knows its triangles glow.
        s.meshes = [[0, 1], [1, 0], [0, 2]].map(|m| Arc::new(ball(m))).to_vec();
        for i in 0..12u32 {
            let (a, k) = (f64::from(i), if i % 2 == 0 { 1.0 } else { -1.5 });
            let (sin, cos) = (a * 0.7).sin_cos();
            // Turned, stretched, and every other one mirrored.
            let m = [[cos * k, -sin, 0.0, a * 2.2], [sin * k, cos, 0.0, a % 3.0], [0.0, 0.3, 0.6, 0.0], [0.0, 0.0, 0.0, 1.0]];
            let node = Node {
                name: String::new(),
                handle: Default::default(),
                layer: String::new(),
                category: Default::default(),
                mesh: i % 3,
                transform: Mat4 { m },
            };
            s.nodes.push(node);
        }
        s
    }

    #[test]
    fn copies_stand_where_their_objects_would() {
        let s = scene();
        let mats: Vec<Mat> = s.materials.iter().map(|m| Mat::new(m, 0.0)).collect();
        let build = |most| Accel::build(&s, &mats, Vec3::ZERO, most);
        let all = 12 * 40 * 40 * 2;
        let (flat, once) = (build(all).unwrap(), build(all - 1).unwrap());
        assert!(flat.copies.is_empty());
        assert_eq!(once.copies.len(), 12);
        assert!(once.tris.len() < 2 * 3200 + 12 && once.tris.len() * 5 < flat.tris.len());
        // A card with less room than that has none for the scene.
        assert!(build(once.tris.len()).is_none());
        let glowing = |a: &Accel| a.objects.iter().map(|o| o.glowing.len()).collect::<Vec<_>>();
        assert_eq!(glowing(&flat), glowing(&once));
        let mut h = 7u32;
        let mut r = || {
            h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (h >> 8) as f32 / (1u32 << 24) as f32
        };
        let (mut hits, mut apart) = (0, 0);
        for _ in 0..4000 {
            let o = v3(r() * 30.0 - 3.0, r() * 12.0 - 6.0, r() * 8.0 - 4.0);
            let near = (r() * 12.0).floor();
            let to = v3(near * 2.2 + r() - 0.5, near % 3.0 + r() - 0.5, r() - 0.5);
            let d = (to - o).unit_or(v3(0.0, 0.0, 1.0));
            match (flat.closest(o, d, 1e6), once.closest(o, d, 1e6)) {
                (Some(a), Some(b)) if (a - b).abs() < 1e-3 * (1.0 + a) => hits += 1,
                (None, None) => {}
                // Along an edge rounding may decide.
                _ => apart += 1,
            }
        }
        assert!(hits > 3000 && apart < 8, "{hits} {apart}");
        // Every copy knows the materials of its own mesh.
        assert_eq!(once.copies[0].parts, [0, 1, 0]);
        assert_eq!(once.copies[1].parts, [1, 0, 0]);
        assert_eq!(once.copies[2].parts, [0, 2, 0]);
        assert_eq!(once.copies[0].root, once.copies[1].root);
        assert_ne!(once.copies[0].root, once.copies[2].root);
    }
}
