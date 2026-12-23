//! The scene as the rays see it: one hierarchy per mesh, stored once, and one over the placed
//! objects.

use std::collections::BTreeMap;

use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::edges::{self, Corner, KEPT};
use bidcad_scene::layer::NO_EDGE;
use bidcad_scene::{Scene, SceneMesh, Shared};

use crate::Error;
use crate::bvh::{Aabb, Bvh, GAP, Stack};
use crate::flat::{Reader, Writer, four, words};
use crate::material::Mat;
use crate::math::{V3, Xf, placement, v3};
use crate::simd::F4;

/// Light goes through this triangle, wholly or in part.
pub const SEE_THROUGH: u32 = 1 << 24;
pub const EMISSIVE: u32 = 1 << 25;
/// One face of a thin plate of glass: light goes straight through.
pub const PANE: u32 = 1 << 26;
/// Glass modelled as a single surface, standing for both faces of a plate.
pub const SHEET: u32 = 1 << 27;
pub const MATERIAL: u32 = (1 << 24) - 1;
/// The placement mirrors: `e1` and `e2` are swapped to keep the outside outside.
const SWAPPED: u32 = 1 << 28;
/// Repeated meshes with fewer triangles than this in all copies are not worth a tree of their own.
const SMALL: usize = 4096;
/// In [`Hit::place`]: the triangle is one of those placed in the scene.
const FIXED: u32 = u32::MAX;
/// Glass thinner than this (metres) is a pane.
const PANE_THICKNESS: f32 = 0.045;
/// Tolerance on barycentric coordinates, so that no ray slips between two triangles.
const EDGE: f32 = 2e-6;

#[derive(Clone, Copy, Debug)]
pub struct Tri {
    pub v0: V3,
    pub e1: V3,
    pub e2: V3,
    /// Index of the triangle in its mesh.
    pub id: u32,
    /// Material and flags.
    pub mat: u32,
    /// Its object, for triangles placed in the scene.
    inst: u32,
}

/// Four triangles side by side, so that a processor can test them at once. Missing ones have no
/// surface and are never hit.
#[derive(Clone, Copy, Debug, Default)]
struct Pack {
    v0: [F4; 3],
    e1: [F4; 3],
    e2: [F4; 3],
}

/// What a triangle is, apart from its shape: its number in its mesh, and the place of its material
/// and object in [`Blas::kinds`].
#[derive(Clone, Copy, Debug)]
struct Label {
    id: u32,
    kind: u32,
}

struct Blas {
    /// Its leaves are whole packs.
    bvh: Bvh,
    packs: Vec<Pack>,
    labels: Vec<Label>,
    /// Material with flags, and object.
    kinds: Vec<[u32; 2]>,
    /// Triangles, not counting the gaps.
    count: usize,
}

/// What shading needs of a mesh.
#[derive(Default)]
struct Looks {
    /// The corners of its triangles.
    indices: Shared<u32>,
    /// Their directions, see [`packed`].
    normals: Vec<u32>,
    /// Their places in the pattern; none when all its materials are plain.
    uvs: Shared<[f32; 2]>,
    /// How far each triangle is from the outer edges; none when nothing is worn there.
    edges: Vec<[Corner; 3]>,
}

pub struct Instance {
    /// Its tree, unless its triangles are among the fixed ones.
    blas: u32,
    /// Its mesh in [`Accel::looks`].
    look: u32,
    pub to_world: Xf,
    to_local: Xf,
    /// Index of its glowing and glass triangles.
    special: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f32,
    place: u32,
    tri: u32,
    u: f32,
    v: f32,
}

/// The geometry at a hit.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub p: V3,
    /// Of the triangle, on its front side.
    pub ng: V3,
    /// Interpolated, on the same side as `ng`.
    pub ns: V3,
    pub uv: [f32; 2],
    /// Unit directions of growing u and v, when the UVs are usable.
    pub tangents: Option<(V3, V3)>,
    /// Metres that one of u and of v is.
    pub grow: [f32; 2],
    /// Material and flags.
    pub mat: u32,
    pub inst: u32,
    /// Metres to the nearest outer edge, where a layer asks for it.
    pub edge: f32,
}

/// What a shadow ray ignores.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shadow {
    /// Glowing surfaces do not hide the lamp inside them.
    pub skip_emissive: bool,
    /// Thick glass blocks the ray instead of letting it straight through.
    pub solid_blocks: bool,
}

/// Working memory of the walks through the outer and the inner trees.
pub struct Stacks(Stack, Stack);

impl Stacks {
    pub fn new() -> Stacks {
        Stacks(Stack::new(), Stack::new())
    }
}

/// Objects placed once, and small ones, are gathered in one tree in scene coordinates, which
/// rays cross fastest; meshes placed many times are stored once and entered through their
/// placement.
#[derive(Default)]
pub struct Accel {
    fixed: Option<Blas>,
    blas: Vec<Blas>,
    looks: Vec<Looks>,
    pub instances: Vec<Instance>,
    /// The object of each item of `top`.
    placed: Vec<u32>,
    top: Option<Bvh>,
    /// Local triangles of the meshes that glow or are glass.
    special: Vec<Vec<Tri>>,
    pub triangle_count: usize,
}

impl Accel {
    /// `moved`: the nodes that stand elsewhere, in order. `done` hears now and then which share of the work is behind.
    pub fn build(scene: &Scene, moved: &[(u32, Mat4)], mats: &[Mat], origin: Vec3, done: &mut dyn FnMut(f32)) -> Accel {
        let mut uses = vec![0usize; scene.meshes.len()];
        let mut moved = moved.iter().peekable();
        let placed: Vec<_> = (0u32..)
            .zip(&scene.nodes)
            .filter_map(|(i, n)| {
                let m = moved.next_if(|m| m.0 == i).map_or(&n.transform, |m| &m.1);
                let at = placement(m, origin)?;
                *uses.get_mut(n.mesh as usize)? += 1;
                Some((n.mesh as usize, at))
            })
            .collect();
        let mut a = Accel::default();
        // Per mesh: its triangles until the last use, its tree, its glowing and glass triangles.
        struct Made {
            tris: Vec<Tri>,
            blas: Option<u32>,
            special: Option<u32>,
            look: u32,
            bounds: Aabb,
        }
        let mut made: Vec<Option<Made>> = scene.meshes.iter().map(|_| None).collect();
        let (mut fixed, mut boxes) = (Vec::new(), Vec::new());
        for (id, (to_world, to_local)) in placed {
            let (Some(mesh), Some(slot), Some(uses)) = (scene.meshes.get(id), made.get_mut(id), uses.get(id)) else { continue };
            let m = slot.get_or_insert_with(|| {
                let tris = triangles_of(mesh, mats);
                let special = tris.iter().any(|t| t.mat & (SEE_THROUGH | EMISSIVE) != 0).then(|| {
                    a.special.push(tris.iter().filter(|t| t.mat & (SEE_THROUGH | EMISSIVE) != 0).copied().collect());
                    a.special.len() as u32 - 1
                });
                let mut bounds = Aabb::EMPTY;
                tris.iter().flat_map(Tri::corners).for_each(|p| bounds.add(p));
                a.looks.push(Looks::new(mesh, mats));
                let look = a.looks.len() as u32 - 1;
                if *uses == 1 || tris.len().saturating_mul(*uses) <= SMALL {
                    return Made { tris, blas: None, special, look, bounds };
                }
                a.blas.push(Blas::new(&tris, &mut |_| ()));
                Made { tris: Vec::new(), blas: Some(a.blas.len() as u32 - 1), special, look, bounds }
            });
            if m.bounds.is_empty() {
                continue;
            }
            let (lo, hi) = (m.bounds.lo, m.bounds.hi);
            let mut bx = Aabb::EMPTY;
            for i in 0..8 {
                bx.add(to_world.point(v3(
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                )));
            }
            if !(near(bx.lo) && near(bx.hi)) {
                continue;
            }
            let inst = a.instances.len() as u32;
            a.instances.push(Instance { blas: m.blas.unwrap_or(FIXED), look: m.look, to_world, to_local, special: m.special });
            match m.blas {
                Some(b) => {
                    a.triangle_count += a.blas.get(b as usize).map_or(0, |b| b.count);
                    // Rounding of the corners must not cut the box short.
                    let grow = V3::splat(2e-6) + bx.lo.map(f32::abs).max(bx.hi.map(f32::abs)) * 1e-6;
                    boxes.push(Aabb { lo: bx.lo - grow, hi: bx.hi + grow });
                    a.placed.push(inst);
                }
                None => {
                    let mirrored = to_world.r[0].dot(to_world.r[1].cross(to_world.r[2])) < 0.0;
                    a.triangle_count += m.tris.len();
                    fixed.extend(m.tris.iter().filter_map(|t| t.placed(&to_world, mirrored, inst)));
                }
            }
        }
        drop(made);
        done(0.08);
        a.fixed = (!fixed.is_empty()).then(|| Blas::new(&fixed, &mut |k| done(0.08 + 0.92 * k)));
        a.top = (!boxes.is_empty()).then(|| Bvh::build(boxes.into_iter(), 1, &mut |_| ()));
        a
    }

    pub(crate) fn write(&self, w: &mut Writer) {
        w.count(self.triangle_count);
        w.count(self.looks.len());
        for l in &self.looks {
            w.count(l.indices.len());
            w.u32s(&l.indices);
            w.count(l.normals.len());
            w.u32s(&l.normals);
            w.count(l.uvs.len());
            l.uvs.iter().for_each(|v| w.f32s(v));
            w.count(l.edges.len());
            l.edges.iter().flatten().for_each(|v| w.f32s(v));
        }
        w.count(self.special.len());
        for s in &self.special {
            w.count(s.len());
            for t in s {
                [t.v0, t.e1, t.e2].iter().for_each(|v| w.f32s(&<[f32; 3]>::from(*v)));
                w.u32s(&[t.id, t.mat]);
            }
        }
        w.count(self.instances.len());
        for i in &self.instances {
            w.u32s(&[i.blas, i.look, i.special.unwrap_or(u32::MAX)]);
            for x in [&i.to_world, &i.to_local] {
                x.r.iter().chain([&x.t]).for_each(|v| w.f32s(&<[f32; 3]>::from(*v)));
            }
        }
        w.count(self.placed.len());
        w.u32s(&self.placed);
        w.count(self.blas.len());
        self.blas.iter().for_each(|b| b.write(w));
        w.u32(u32::from(self.fixed.is_some()));
        self.fixed.iter().for_each(|b| b.write(w));
        w.u32(u32::from(self.top.is_some()));
        self.top.iter().for_each(|t| t.write(w));
    }

    pub(crate) fn read(r: &mut Reader) -> Result<Accel, Error> {
        let mut a = Accel { triangle_count: r.count()?, ..Accel::default() };
        for _ in 0..r.count()? {
            let n = r.count()?;
            let indices = r.list::<4, _>(n, |b| u32::from_le_bytes(*b))?;
            let n = r.count()?;
            let normals = r.list::<4, _>(n, |b| u32::from_le_bytes(*b))?;
            let n = r.count()?;
            let uvs = r.list::<8, _>(n, |b| words::<2, 8>(b).map(f32::from_bits))?;
            let n = r.count()?;
            let edges = r.list::<{ KEPT * 12 }, _>(n, |b| {
                let w = words::<{ KEPT * 3 }, { KEPT * 12 }>(b).map(f32::from_bits);
                std::array::from_fn(|c| std::array::from_fn(|e| w[c * KEPT + e]))
            })?;
            a.looks.push(Looks { indices: indices.into(), normals, uvs: uvs.into(), edges });
        }
        let point = |w: &[f32]| v3(w[0], w[1], w[2]);
        for _ in 0..r.count()? {
            let n = r.count()?;
            a.special.push(r.list::<44, _>(n, |b| {
                let w: [u32; 11] = words(b);
                let f = w.map(f32::from_bits);
                Tri { v0: point(&f[..3]), e1: point(&f[3..6]), e2: point(&f[6..9]), id: w[9], mat: w[10], inst: 0 }
            })?);
        }
        let n = r.count()?;
        a.instances = r.list::<108, _>(n, |b| {
            let w: [u32; 27] = words(b);
            let f = w.map(f32::from_bits);
            let xf = |k: usize| Xf { r: [point(&f[k..]), point(&f[k + 3..]), point(&f[k + 6..])], t: point(&f[k + 9..]) };
            Instance { blas: w[0], look: w[1], special: (w[2] != u32::MAX).then_some(w[2]), to_world: xf(3), to_local: xf(15) }
        })?;
        let n = r.count()?;
        a.placed = r.list::<4, _>(n, |b| u32::from_le_bytes(*b))?;
        for _ in 0..r.count()? {
            a.blas.push(Blas::read(r)?);
        }
        a.fixed = if r.u32()? == 1 { Some(Blas::read(r)?) } else { None };
        a.top = if r.u32()? == 1 { Some(Bvh::read(r, a.placed.len())?) } else { None };
        let placed = |i: &u32| a.instances.get(*i as usize).is_some_and(|i| (i.blas as usize) < a.blas.len());
        let listed = |t: &Bvh| t.order.len() == a.placed.len() && t.order.iter().all(|i| (*i as usize) < a.placed.len());
        if !a.placed.iter().all(placed) || !a.top.as_ref().is_none_or(listed) {
            return Err(Error::Bytes("the objects of the scene are broken"));
        }
        Ok(a)
    }

    /// The glowing and glass triangles of an object: as modelled, and in the scene.
    pub fn special<'a>(&'a self, inst: &'a Instance) -> impl Iterator<Item = (&'a Tri, [V3; 3])> + 'a {
        let tris = inst.special.and_then(|i| self.special.get(i as usize)).map_or(&[][..], |v| v);
        tris.iter().map(|t| (t, t.corners().map(|p| inst.to_world.point(p))))
    }

    /// The nearest surface before `tmax`.
    pub fn closest(&self, Stacks(outer, inner): &mut Stacks, o: V3, d: V3, tmax: f32) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        let mut tmax = tmax;
        if let Some(f) = &self.fixed {
            f.closest(inner, o, d, &mut tmax, FIXED, &mut best);
        }
        if let Some(top) = &self.top {
            top.walk(outer, o, d, &mut tmax, |a, b, tmax| {
                for &i in &top.order[a..b] {
                    let place = self.placed[i as usize];
                    let inst = &self.instances[place as usize];
                    self.blas[inst.blas as usize].closest(inner, inst.to_local.point(o), inst.to_local.dir(d), tmax, place, &mut best);
                }
                false
            });
        }
        best
    }

    /// How much light passes between `o` and `o + d * tmax`, per colour.
    pub fn transmittance(&self, Stacks(outer, inner): &mut Stacks, mats: &[Mat], o: V3, d: V3, tmax: f32, rule: Shadow) -> V3 {
        let mut left = V3::ONE;
        if let Some(f) = &self.fixed
            && f.blocks(inner, mats, o, d, tmax, rule, &mut left)
        {
            return V3::ZERO;
        }
        if let Some(top) = &self.top {
            let blocked = top.any(outer, o, d, tmax, |a, b| {
                top.order[a..b].iter().any(|&i| {
                    let inst = &self.instances[self.placed[i as usize] as usize];
                    self.blas[inst.blas as usize].blocks(inner, mats, inst.to_local.point(o), inst.to_local.dir(d), tmax, rule, &mut left)
                })
            });
            if blocked {
                return V3::ZERO;
            }
        }
        left
    }

    /// Everything about the surface at a hit; `None` never happens for a hit of this scene.
    pub fn point(&self, h: &Hit) -> Option<Point> {
        let fixed = h.place == FIXED;
        let blas = if fixed { self.fixed.as_ref()? } else { self.blas.get(self.instances.get(h.place as usize)?.blas as usize)? };
        let t = &blas.tri(h.tri as usize)?;
        let id = if fixed { t.inst } else { h.place };
        let inst = self.instances.get(id as usize)?;
        let mesh = self.looks.get(inst.look as usize)?;
        let (p, e1, e2) = (t.v0 + t.e1 * h.u + t.e2 * h.v, t.e1, t.e2);
        let (p, e1, e2) = if fixed { (p, e1, e2) } else { (inst.to_world.point(p), inst.to_world.dir(e1), inst.to_world.dir(e2)) };
        let up = v3(0.0, 0.0, 1.0);
        // The inverse transpose keeps the outside of a local triangle outside, also when the
        // placement mirrors.
        let ng = if fixed { e1.cross(e2) } else { inst.to_local.normal(t.e1.cross(t.e2)) }.unit_or(up);
        let (u, v, e1, e2) = if t.mat & SWAPPED != 0 { (h.v, h.u, e2, e1) } else { (h.u, h.v, e1, e2) };
        let at = t.id as usize * 3;
        let idx = mesh.indices.get(at..at + 3)?;
        let w = [1.0 - u - v, u, v];
        let mut n = V3::ZERO;
        for (i, w) in idx.iter().zip(w) {
            if let Some(a) = mesh.normals.get(*i as usize) {
                n += unpacked(*a) * w;
            }
        }
        let ns = if n.is_finite() { inst.to_local.normal(n).unit_or(ng) } else { ng };
        let ns = if ns.dot(ng) < 0.0 { -ns } else { ns };
        let (mut uv, mut tangents, mut grow) = ([0.0; 2], None, [1.0; 2]);
        if let [Some(a), Some(b), Some(c)] = [0, 1, 2].map(|k| idx.get(k).and_then(|i| mesh.uvs.get(*i as usize)))
            && [a, b, c].iter().all(|p| p[0].is_finite() && p[1].is_finite())
        {
            uv = [0, 1].map(|k| a[k] * w[0] + b[k] * w[1] + c[k] * w[2]);
            let (u1, v1, u2, v2) = (b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]);
            let det = u1 * v2 - u2 * v1;
            if det.abs() > 1e-14 {
                let du = (e1 * v2 - e2 * v1) * (1.0 / det);
                let dv = (e2 * u1 - e1 * u2) * (1.0 / det);
                if du.len2() > 1e-12 && dv.len2() > 1e-12 {
                    grow = [du.len2().sqrt(), dv.len2().sqrt()];
                    tangents = Some((du.unit_or(V3::ZERO), dv.unit_or(V3::ZERO)));
                }
            }
        }
        let edge = mesh.edges.get(t.id as usize).map_or(NO_EDGE, |c| {
            // Of an object that is placed larger, by its size.
            let k = (inst.to_world.r[0].len2() + inst.to_world.r[1].len2() + inst.to_world.r[2].len2()) * (1.0 / 3.0);
            let d = (0..KEPT).map(|e| (c[0][e] * w[0] + c[1][e] * w[1] + c[2][e] * w[2]).abs());
            d.fold(NO_EDGE, f32::min) * k.sqrt()
        });
        Some(Point { p, ng, ns, uv, tangents, grow, mat: t.mat, inst: id, edge })
    }
}

/// Close enough for f32 to square distances without overflow.
fn near(p: V3) -> bool {
    [p.x, p.y, p.z].iter().all(|x| x.abs() < 1e8)
}

impl Tri {
    fn corners(&self) -> [V3; 3] {
        [self.v0, self.v0 + self.e1, self.v0 + self.e2]
    }

    fn placed(&self, to: &Xf, mirrored: bool, inst: u32) -> Option<Tri> {
        let (e1, e2) = (to.dir(self.e1), to.dir(self.e2));
        let (e1, e2, mat) = if mirrored { (e2, e1, self.mat | SWAPPED) } else { (e1, e2, self.mat) };
        let area = e1.cross(e2).len2();
        (area > 0.0 && area.is_finite()).then(|| Tri { v0: to.point(self.v0), e1, e2, id: self.id, mat, inst })
    }
}

/// A direction in 32 bits: folded onto a square, right to some thousandths of a degree.
fn packed(n: V3) -> u32 {
    let k = n.x.abs() + n.y.abs() + n.z.abs();
    if !(k > 0.0 && k.is_finite()) {
        return NO_DIRECTION;
    }
    let (x, y) = (n.x / k, n.y / k);
    let sign = |x: f32| if x < 0.0 { -1.0f32 } else { 1.0 };
    let (x, y) = if n.z < 0.0 { ((1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y)) } else { (x, y) };
    let whole = |x: f32| u32::from((x * 32767.0).round() as i16 as u16);
    whole(x) | whole(y) << 16
}
/// (A number no direction has.)
const NO_DIRECTION: u32 = 0x8000_8000;

#[inline]
fn unpacked(p: u32) -> V3 {
    if p == NO_DIRECTION {
        return V3::ZERO;
    }
    let part = |p: u32| f32::from(p as u16 as i16) * (1.0 / 32767.0);
    let (x, y) = (part(p), part(p >> 16));
    let z = 1.0 - x.abs() - y.abs();
    let under = (-z).max(0.0);
    let off = |x: f32| if x < 0.0 { x + under } else { x - under };
    v3(off(x), off(y), z).unit_or(V3::ZERO)
}

impl Looks {
    fn new(mesh: &SceneMesh, mats: &[Mat]) -> Looks {
        // What no part covers, and unknown materials, count as the first material.
        let covered = mesh.parts.iter().map(|p| p.count as usize).sum::<usize>() >= mesh.indices.len();
        let mut used = mesh.parts.iter().map(|p| p.material as usize).chain((!covered).then_some(0));
        let plain = used.all(|m| mats.get(m).or(mats.first()).is_none_or(|m| m.pattern.is_plain() && m.layers.is_empty() && m.anisotropy == 0.0));
        Looks {
            indices: mesh.indices.clone(),
            normals: mesh.normals.iter().map(|n| packed(V3::from(*n))).collect(),
            uvs: if plain { Shared::default() } else { mesh.uvs.clone() },
            edges: edges::distances(mesh, |m| mats.get(m as usize).or(mats.first()).is_some_and(|m| m.layers.need_edges())),
        }
    }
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
        let [Some(a), Some(b), Some(c)] = [0, 1, 2].map(|k| t.get(k).and_then(|i| mesh.positions.get(*i as usize)).map(|p| V3::from(*p))) else {
            continue;
        };
        let (e1, e2) = (b - a, c - a);
        let area = e1.cross(e2).len2();
        // Not finite, absurdly far, or without a surface.
        if !(near(a) && near(b) && near(c) && area > 0.0) {
            continue;
        }
        let mut mat = *m;
        if let Some(x) = mats.get(*m as usize) {
            if x.see_through() {
                mat |= SEE_THROUGH;
            }
            if !x.emission.is_black() {
                mat |= EMISSIVE;
            }
        }
        tris.push(Tri { v0: a, e1, e2, id: id as u32, mat, inst: 0 });
    }
    if !tris.iter().any(|t| t.mat & SEE_THROUGH != 0) {
        return tris;
    }
    let mut b = Blas::new(&tris, &mut |_| ());
    b.find_panes(mats);
    (0..b.labels.len()).filter_map(|k| b.tri(k)).collect()
}

impl Blas {
    fn new(tris: &[Tri], done: &mut dyn FnMut(f32)) -> Blas {
        let boxes = tris.iter().map(|t| {
            let mut b = Aabb::EMPTY;
            t.corners().into_iter().for_each(|p| b.add(p));
            b
        });
        let mut bvh = Bvh::build(boxes, 4, done).padded();
        let mut packs = Vec::with_capacity(bvh.order.len().div_ceil(4));
        let mut labels = Vec::with_capacity(bvh.order.len());
        let mut kinds = Vec::new();
        let mut known = BTreeMap::new();
        for four in bvh.order.chunks(4) {
            // Per corner and edge, by axis.
            let mut parts = [[[0f32; 4]; 3]; 3];
            for (k, i) in four.iter().enumerate() {
                let t = tris.get(*i as usize);
                let Some(t) = t else {
                    labels.push(Label { id: GAP, kind: 0 });
                    continue;
                };
                let kind = *known.entry([t.mat, t.inst]).or_insert_with(|| {
                    kinds.push([t.mat, t.inst]);
                    kinds.len() as u32 - 1
                });
                labels.push(Label { id: t.id, kind });
                for (part, v) in parts.iter_mut().zip([t.v0, t.e1, t.e2]) {
                    for (to, x) in part.iter_mut().zip(<[f32; 3]>::from(v)) {
                        to[k] = x;
                    }
                }
            }
            let [v0, e1, e2] = parts.map(|p| p.map(F4::new));
            packs.push(Pack { v0, e1, e2 });
        }
        // The packs are in the order of the leaves: nobody asks for it again.
        bvh.order = Vec::new();
        Blas { bvh, packs, labels, kinds, count: tris.len() }
    }

    fn write(&self, w: &mut Writer) {
        w.count(self.count);
        w.count(self.packs.len());
        self.packs.iter().for_each(|p| [&p.v0, &p.e1, &p.e2].into_iter().for_each(|v| w.f4s(v)));
        self.labels.iter().for_each(|l| w.u32s(&[l.id, l.kind]));
        w.count(self.kinds.len());
        self.kinds.iter().for_each(|k| w.u32s(k));
        self.bvh.write(w);
    }

    fn read(r: &mut Reader) -> Result<Blas, Error> {
        let (count, n) = (r.count()?, r.count()?);
        let packs = r.list::<144, _>(n, |b| {
            let w: [u32; 36] = words(b);
            let part = |k: usize| [0, 4, 8].map(|a| four(&w, k + a));
            Pack { v0: part(0), e1: part(12), e2: part(24) }
        })?;
        let labels = r.list::<8, _>(n.saturating_mul(4), |b| {
            let [id, kind] = words(b);
            Label { id, kind }
        })?;
        let n = r.count()?;
        let kinds = r.u32s::<2, 8>(n)?;
        let bvh = Bvh::read(r, labels.len())?;
        Ok(Blas { bvh, packs, labels, kinds, count })
    }

    /// Material with flags, and object, of the triangle at a place of the padded order.
    #[inline]
    fn kind(&self, k: usize) -> [u32; 2] {
        self.labels.get(k).and_then(|l| self.kinds.get(l.kind as usize)).copied().unwrap_or([0, u32::MAX])
    }

    /// The triangle at a place of the padded order.
    fn tri(&self, k: usize) -> Option<Tri> {
        let (p, l) = (self.packs.get(k / 4)?, self.labels.get(k)?);
        let at = |v: &[F4; 3]| V3::from(v.map(|x| x.array()[k % 4]));
        let [mat, inst] = self.kind(k);
        (l.id != GAP).then(|| Tri { v0: at(&p.v0), e1: at(&p.e1), e2: at(&p.e2), id: l.id, mat, inst })
    }

    #[inline]
    fn closest(&self, stack: &mut Stack, o: V3, d: V3, tmax: &mut f32, place: u32, best: &mut Option<Hit>) {
        self.bvh.walk(stack, o, d, tmax, |a, _, tmax| {
            let (hit, t, u, v) = self.packs[a / 4].hit(o, d, *tmax);
            if hit == 0 {
                return false;
            }
            let (t, u, v) = (t.array(), u.array(), v.array());
            for k in 0..4 {
                if hit >> k & 1 != 0 && t[k] < *tmax {
                    *tmax = t[k];
                    *best = Some(Hit { t: t[k], place, tri: (a + k) as u32, u: u[k], v: v[k] });
                }
            }
            false
        });
    }

    /// Whether nothing is left of light along the ray; `left` is dimmed by what lets it through.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn blocks(&self, stack: &mut Stack, mats: &[Mat], o: V3, d: V3, tmax: f32, rule: Shadow, left: &mut V3) -> bool {
        self.bvh.any(stack, o, d, tmax, |a, _| {
            let (mut hit, ..) = self.packs[a / 4].hit(o, d, tmax);
            while hit != 0 {
                let k = hit.trailing_zeros() as usize;
                hit &= hit - 1;
                let [mat, _] = self.kind(a + k);
                if rule.skip_emissive && mat & EMISSIVE != 0 {
                    continue;
                }
                if mat & SEE_THROUGH == 0 {
                    return true;
                }
                let (Some(m), Some(t)) = (mats.get((mat & MATERIAL) as usize), self.tri(a + k)) else { return true };
                // In local coordinates: right for placements that do not stretch.
                let cos = t.e1.cross(t.e2).unit_or(-d).dot(d.unit_or(d)).abs();
                *left *= m.shadow(cos, mat, rule.solid_blocks);
                if left.max_part() < 1e-4 {
                    return true;
                }
            }
            false
        })
    }

    /// Mark the glass triangles that are faces of a thin plate, or single sheets.
    fn find_panes(&mut self, mats: &[Mat]) {
        let flag = |k: usize| -> u32 {
            let Some(t) = &self.tri(k) else { return 0 };
            let Some(m) = mats.get((t.mat & MATERIAL) as usize) else { return 0 };
            if t.mat & SEE_THROUGH == 0 || m.transmission <= 0.0 || m.water {
                return 0;
            }
            let n = t.e1.cross(t.e2).unit_or(V3::ZERO);
            let c = t.v0 + (t.e1 + t.e2) * (1.0 / 3.0);
            let o = c - n * 2e-5;
            let mut found: Option<(f32, f32)> = None;
            self.bvh.walk(&mut Stack::new(), o, -n, &mut 1e6, |a, _, tmax| {
                let (hit, dist, ..) = self.packs[a / 4].hit(o, -n, *tmax);
                for (k, d) in dist.array().into_iter().enumerate() {
                    if hit >> k & 1 != 0
                        && d < *tmax
                        && let Some(x) = self.tri(a + k)
                        && x.id != t.id
                        && (x.mat ^ t.mat) & MATERIAL == 0
                    {
                        *tmax = d;
                        found = Some((d, x.e1.cross(x.e2).unit_or(V3::ZERO).dot(n)));
                    }
                }
                false
            });
            match found {
                // The far side looks the other way: a closed body.
                Some((d, side)) if side < -0.95 && d < PANE_THICKNESS => PANE,
                Some((_, side)) if side < 0.0 => 0,
                _ => SHEET,
            }
        };
        let flags: Vec<u32> = (0..self.labels.len()).map(flag).collect();
        for (l, f) in self.labels.iter_mut().zip(flags).filter(|(_, f)| *f != 0) {
            let [mat, inst] = self.kinds.get(l.kind as usize).copied().unwrap_or_default();
            let new = [mat | f, inst];
            l.kind = self.kinds.iter().position(|k| *k == new).unwrap_or_else(|| {
                self.kinds.push(new);
                self.kinds.len() - 1
            }) as u32;
        }
    }
}

impl Pack {
    /// One bit for each triangle the ray crosses before `tmax`, from either side; the distance
    /// and the barycentric coordinates there.
    #[inline(always)]
    fn hit(&self, o: V3, d: V3, tmax: f32) -> (u32, F4, F4, F4) {
        let (o, d) = (<[f32; 3]>::from(o).map(F4::splat), <[f32; 3]>::from(d).map(F4::splat));
        let cross = |a: &[F4; 3], b: &[F4; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let dot = |a: &[F4; 3], b: &[F4; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let p = cross(&d, &self.e2);
        // Without a surface this is 1 / 0, and no comparison below holds.
        let inv = F4::splat(1.0) / dot(&self.e1, &p);
        let s = [o[0] - self.v0[0], o[1] - self.v0[1], o[2] - self.v0[2]];
        let u = dot(&s, &p) * inv;
        let q = cross(&s, &self.e1);
        let v = dot(&d, &q) * inv;
        let dist = dot(&self.e2, &q) * inv;
        let least = F4::splat(-EDGE);
        let inside = least.le(u) & least.le(v) & (u + v).le(F4::splat(1.0 + 2.0 * EDGE));
        ((inside & F4::splat(0.0).lt(dist) & dist.lt(F4::splat(tmax))).bits(), dist, u, v)
    }
}
