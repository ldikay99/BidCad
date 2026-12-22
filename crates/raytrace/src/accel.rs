//! The scene as the rays see it: one hierarchy per mesh, stored once, and one over the placed
//! objects.

use std::sync::Arc;

use bidcad_geom::Vec3;
use bidcad_scene::{Scene, SceneMesh};

use crate::bvh::{Aabb, Bvh, Stack};
use crate::material::Mat;
use crate::math::{V3, Xf, placement, v3};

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

struct Blas {
    bvh: Bvh,
    tris: Vec<Tri>,
}

pub struct Instance {
    /// Its tree, unless its triangles are among the fixed ones.
    blas: u32,
    pub mesh: Arc<SceneMesh>,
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
    /// Material and flags.
    pub mat: u32,
    pub inst: u32,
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
    pub instances: Vec<Instance>,
    /// The object of each item of `top`.
    placed: Vec<u32>,
    top: Option<Bvh>,
    /// Local triangles of the meshes that glow or are glass.
    special: Vec<Vec<Tri>>,
    pub triangle_count: usize,
}

impl Accel {
    pub fn build(scene: &Scene, mats: &[Mat], origin: Vec3) -> Accel {
        let mut uses = vec![0usize; scene.meshes.len()];
        let placed: Vec<_> = scene
            .nodes
            .iter()
            .filter_map(|n| {
                let at = placement(&n.transform, origin)?;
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
                if *uses == 1 || tris.len().saturating_mul(*uses) <= SMALL {
                    return Made { tris, blas: None, special, bounds };
                }
                a.blas.push(Blas::new(tris));
                Made { tris: Vec::new(), blas: Some(a.blas.len() as u32 - 1), special, bounds }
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
            a.instances.push(Instance { blas: m.blas.unwrap_or(FIXED), mesh: mesh.clone(), to_world, to_local, special: m.special });
            match m.blas {
                Some(b) => {
                    a.triangle_count += a.blas.get(b as usize).map_or(0, |b| b.tris.len());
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
        a.fixed = (!fixed.is_empty()).then(|| Blas::new(fixed));
        a.top = (!boxes.is_empty()).then(|| Bvh::build(&boxes, 1));
        a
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
            let mut tmax = tmax;
            let blocked = top.walk(outer, o, d, &mut tmax, |a, b, tmax| {
                top.order[a..b].iter().any(|&i| {
                    let inst = &self.instances[self.placed[i as usize] as usize];
                    self.blas[inst.blas as usize].blocks(inner, mats, inst.to_local.point(o), inst.to_local.dir(d), *tmax, rule, &mut left)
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
        let t = blas.tris.get(h.tri as usize)?;
        let id = if fixed { t.inst } else { h.place };
        let inst = self.instances.get(id as usize)?;
        let mesh = &inst.mesh;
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
                n += V3::from(*a) * w;
            }
        }
        let ns = if n.is_finite() { inst.to_local.normal(n).unit_or(ng) } else { ng };
        let ns = if ns.dot(ng) < 0.0 { -ns } else { ns };
        let (mut uv, mut tangents) = ([0.0; 2], None);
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
                    tangents = Some((du.unit_or(V3::ZERO), dv.unit_or(V3::ZERO)));
                }
            }
        }
        Some(Point { p, ng, ns, uv, tangents, mat: t.mat, inst: id })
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
    let mut b = Blas::new(tris);
    b.find_panes(mats);
    b.tris
}

impl Blas {
    fn new(tris: Vec<Tri>) -> Blas {
        let boxes: Vec<Aabb> = tris
            .iter()
            .map(|t| {
                let mut b = Aabb::EMPTY;
                t.corners().into_iter().for_each(|p| b.add(p));
                b
            })
            .collect();
        let bvh = Bvh::build(&boxes, 4);
        let tris = bvh.order.iter().filter_map(|i| tris.get(*i as usize).copied()).collect();
        Blas { bvh, tris }
    }

    #[inline]
    fn closest(&self, stack: &mut Stack, o: V3, d: V3, tmax: &mut f32, place: u32, best: &mut Option<Hit>) {
        self.bvh.walk(stack, o, d, tmax, |a, b, tmax| {
            for (k, t) in self.tris[a..b].iter().enumerate() {
                if let Some((dist, u, v)) = intersect(t, o, d, *tmax) {
                    *tmax = dist;
                    *best = Some(Hit { t: dist, place, tri: (a + k) as u32, u, v });
                }
            }
            false
        });
    }

    /// Whether nothing is left of light along the ray; `left` is dimmed by what lets it through.
    #[inline]
    fn blocks(&self, stack: &mut Stack, mats: &[Mat], o: V3, d: V3, mut tmax: f32, rule: Shadow, left: &mut V3) -> bool {
        self.bvh.walk(stack, o, d, &mut tmax, |a, b, tmax| {
            for t in &self.tris[a..b] {
                if intersect(t, o, d, *tmax).is_none() || (rule.skip_emissive && t.mat & EMISSIVE != 0) {
                    continue;
                }
                if t.mat & SEE_THROUGH == 0 {
                    return true;
                }
                let Some(m) = mats.get((t.mat & MATERIAL) as usize) else { return true };
                // In local coordinates: right for placements that do not stretch.
                let cos = t.e1.cross(t.e2).unit_or(-d).dot(d.unit_or(d)).abs();
                *left *= m.shadow(cos, t.mat, rule.solid_blocks);
                if left.max_part() < 1e-4 {
                    return true;
                }
            }
            false
        })
    }

    /// Mark the glass triangles that are faces of a thin plate, or single sheets.
    fn find_panes(&mut self, mats: &[Mat]) {
        let flag = |t: &Tri| -> u32 {
            let Some(m) = mats.get((t.mat & MATERIAL) as usize) else { return 0 };
            if t.mat & SEE_THROUGH == 0 || m.transmission <= 0.0 || m.water {
                return 0;
            }
            let n = t.e1.cross(t.e2).unit_or(V3::ZERO);
            let c = t.v0 + (t.e1 + t.e2) * (1.0 / 3.0);
            let o = c - n * 2e-5;
            let mut found: Option<(f32, f32)> = None;
            self.bvh.walk(&mut Stack::new(), o, -n, &mut 1e6, |a, b, tmax| {
                for x in &self.tris[a..b] {
                    if x.id != t.id
                        && (x.mat ^ t.mat) & MATERIAL == 0
                        && let Some((d, _, _)) = intersect(x, o, -n, *tmax)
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
        let flags: Vec<u32> = self.tris.iter().map(flag).collect();
        for (t, f) in self.tris.iter_mut().zip(flags) {
            t.mat |= f;
        }
    }
}

/// Distance and barycentric coordinates where the ray crosses the triangle, from either side.
#[inline(always)]
fn intersect(t: &Tri, o: V3, d: V3, tmax: f32) -> Option<(f32, f32, f32)> {
    let p = d.cross(t.e2);
    let det = t.e1.dot(p);
    if det == 0.0 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - t.v0;
    let u = s.dot(p) * inv;
    if !(-EDGE..=1.0 + EDGE).contains(&u) {
        return None;
    }
    let q = s.cross(t.e1);
    let v = d.dot(q) * inv;
    if !(v >= -EDGE && u + v <= 1.0 + 2.0 * EDGE) {
        return None;
    }
    let dist = t.e2.dot(q) * inv;
    (dist > 0.0 && dist < tmax).then_some((dist, u, v))
}
