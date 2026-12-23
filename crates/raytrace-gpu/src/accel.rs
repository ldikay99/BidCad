//! The surfaces of the scene, every object placed: what the rays walk through and what is known of
//! each triangle.

use bidcad_geom::Vec3;
use bidcad_scene::edges::{self, Corner};
use bidcad_scene::layer::NO_EDGE;
use bidcad_scene::{Scene, SceneMesh, coplanar};

use crate::material::Mat;
use crate::math::{V3, Xf, placement};
use crate::tree::{Aabb, Tree};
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

#[derive(Default)]
pub struct Accel {
    pub tree: Tree,
    /// In the order of the tree's leaves.
    pub tris: Vec<Tri>,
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

impl Accel {
    /// `most`: triangles the scene may have; `None` when it has more.
    pub fn build(scene: &Scene, mats: &[Mat], origin: Vec3, most: usize) -> Option<Accel> {
        let mut of_mesh: Vec<Option<Vec<Tri>>> = scene.meshes.iter().map(|_| None).collect();
        let mut a = Accel::default();
        let mut worn: Vec<Option<Vec<[Corner; 3]>>> = scene.meshes.iter().map(|_| None).collect();
        let wears = |m: u32| mats.get(m as usize).or(mats.first()).is_some_and(|m| m.layers.need_edges());
        let any_wears = mats.iter().any(|m| m.layers.need_edges());
        // Of faces in one plane the same one wins as everywhere.
        let moved = coplanar::settled(scene);
        let mut moved = moved.iter().peekable();
        for (i, n) in (0u32..).zip(&scene.nodes) {
            let m = moved.next_if(|m| m.0 == i).map_or(&n.transform, |m| &m.1);
            let Some((to_world, to_local)) = placement(m, origin) else { continue };
            let (Some(mesh), Some(slot)) = (scene.meshes.get(n.mesh as usize), of_mesh.get_mut(n.mesh as usize)) else { continue };
            let tris = slot.get_or_insert_with(|| triangles_of(mesh, mats));
            let mut all = Aabb::EMPTY;
            tris.iter().flat_map(|t| t.corners()).for_each(|p| all.add(to_world.point(p)));
            if tris.is_empty() || !(near(all.lo) && near(all.hi)) {
                continue;
            }
            if a.tris.len() + tris.len() > most {
                return None;
            }
            let mirrored = to_world.r[0].dot(to_world.r[1].cross(to_world.r[2])) < 0.0;
            let mut object = Object { to_world: Some(to_world), ..Object::default() };
            let edges = match worn.get_mut(n.mesh as usize) {
                Some(slot) if any_wears => slot.get_or_insert_with(|| edges::distances(mesh, wears)).as_slice(),
                _ => &[],
            };
            // Of an object that is placed larger, by its size.
            let larger = ((to_world.r[0].len2() + to_world.r[1].len2() + to_world.r[2].len2()) * (1.0 / 3.0)).sqrt();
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
                if t.mat & EMISSIVE != 0 {
                    object.glowing.push((t.mat & MATERIAL, [v0, v0 + e1, v0 + e2]));
                }
                if t.mat & (PANE | SHEET) != 0 && object.glass.len() < MAX_GLASS {
                    object.glass.push((t.mat & MATERIAL, [v0, v0 + e1, v0 + e2]));
                }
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
        let boxes: Vec<Aabb> = a.tris.iter().map(Tri::bounds).collect();
        a.tree = Tree::build(&boxes);
        a.tris = a.tree.order.iter().filter_map(|i| a.tris.get(*i as usize).copied()).collect();
        a.skins = a.tree.order.iter().filter_map(|i| a.skins.get(*i as usize).copied()).collect();
        Some(a)
    }

    /// Distance to the nearest surface before `tmax`.
    pub fn closest(&self, o: V3, d: V3, tmax: f32) -> Option<f32> {
        let mut found = None;
        self.tree.walk(o, d, tmax, |k, tmax| match self.tris.get(k).and_then(|t| t.hit(o, d, tmax)) {
            Some(t) => {
                found = Some(t);
                t
            }
            None => tmax,
        });
        found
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

/// The usable triangles of a mesh, with their materials and flags.
fn triangles_of(mesh: &SceneMesh, mats: &[Mat]) -> Vec<Tri> {
    let mut part_of = vec![0u32; mesh.indices.len() / 3];
    for p in &mesh.parts {
        let from = (p.start / 3) as usize;
        let to = (p.start as usize).saturating_add(p.count as usize) / 3;
        let m = if (p.material as usize) < mats.len() { p.material } else { 0 };
        part_of.iter_mut().take(to).skip(from).for_each(|x| *x = m);
    }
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
