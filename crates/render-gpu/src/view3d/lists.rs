//! What a frame draws (pure): objects in view, the order of see-through parts, the area the sun
//! shadow map covers, and the painter's view for a canvas without a GPU.

use bidcad_engine::doc::{Category3d, LightKind};
use bidcad_engine::geom::{Vec2, Vec3};

use super::pick::vertex;
use super::{Style3d, View3d};
use crate::theme::Rgba;

/// Objects smaller than this on screen (CSS pixels across) are left out, and edges of objects
/// smaller than the second value.
const MIN_PX: f64 = 1.0;
const MIN_EDGE_PX: f64 = 14.0;
/// Triangles out of view, or too small to see, that are drawn to save a draw of its own, in a large scene.
pub(super) const BRIDGE: u32 = 1000;
/// The shadow map covers at least this radius, metres.
const MIN_SUN_RADIUS: f64 = 25.0;

/// One indexed draw: `count` indices from `start` of a mesh, for nodes `first..last`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Draw {
    pub mesh: u32,
    /// Which copy of the mesh, 0 for itself.
    pub copy: u8,
    pub start: u32,
    pub count: u32,
    pub material: u32,
    pub first: u32,
    pub last: u32,
}

#[derive(Debug, Default)]
pub(super) struct Lists {
    pub solid: Vec<Draw>,
    /// Back to front.
    pub clear: Vec<Draw>,
    /// Whole meshes whose edges show (`start`, `count` and `material` unused).
    pub edges: Vec<Draw>,
    /// Selected and hovered nodes.
    pub marked: Vec<Draw>,
    /// Those that are built up to some height: their cut shows.
    pub built: Vec<Draw>,
    pub nodes: u32,
}

/// The sun and the part of the scene its shadow map covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sun {
    /// Unit vector to the sun.
    pub dir: Vec3,
    pub strength: f64,
    pub center: Vec3,
    pub radius: f64,
    /// Half the depth covered along the sun's direction.
    pub reach: f64,
}

/// What [`View3d::casters`] lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Casters {
    /// Everything that throws a shadow.
    Sun,
    /// What takes part in contact darkening in the picture.
    InView,
    /// What rooms are made of ([`covers`]).
    Roofs,
}

/// Rooms are made of it: no plants or furniture.
pub(super) fn covers(c: Category3d) -> bool {
    use Category3d::{Ceiling, Floor, Foundation, Generic, Roof, Stair, Structure, Wall};
    matches!(c, Generic | Wall | Floor | Ceiling | Roof | Stair | Structure | Foundation)
}

/// The part of the scene the map of roofs covers, from straight above.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Roofs {
    pub center: Vec2,
    /// Half its side, metres.
    pub half: f64,
    pub top: f64,
    pub depth: f64,
}

/// A triangle in canvas pixels (CSS) with its colour, for a canvas without a GPU.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatFace {
    pub points: [[f32; 2]; 3],
    pub color: Rgba,
    pub(super) depth: f64,
}

impl View3d {
    /// A ball of the scene is in the picture, whatever its size.
    pub(super) fn within(&self, center: Vec3, radius: f64) -> bool {
        self.ahead(center, radius).is_some()
    }

    /// How far ahead of the eye the middle of a ball in the picture is.
    fn ahead(&self, center: Vec3, radius: f64) -> Option<f64> {
        let c = self.camera.basis().to_camera(center - self.camera.eye());
        let (tx, ty) = self.camera.half_tangents();
        let pose = self.camera.pose();
        let inside = |v: f64, t: f64| {
            if pose.parallel { v.abs() <= t * pose.distance + radius } else { v.abs() <= t * c.z.max(0.0) + radius * (1.0 + t * t).sqrt() }
        };
        (inside(c.x, tx) && inside(c.y, ty) && (pose.parallel || c.z > -radius)).then_some(c.z)
    }

    /// Size on screen (CSS pixels across) of each node in view, `None` for the others.
    pub(super) fn seen(&self, center: Vec3, radius: f64) -> Option<f64> {
        let px = 2.0 * radius / self.camera.pixel_size((self.ahead(center, radius)? - radius).max(1e-3));
        (px >= MIN_PX).then_some(px)
    }

    pub(super) fn lists(&self) -> Lists {
        let mut l = Lists::default();
        let blend_all = self.style == Style3d::XRay;
        let eye = self.camera.eye();
        let forward = self.camera.basis().forward;
        let mut clear: Vec<(f64, Draw)> = Vec::new();
        let mut runs: Vec<(u32, u32, u8)> = Vec::new();
        let bridge = if self.large { BRIDGE } else { 0 };
        for (i, m) in self.meshes.iter().enumerate() {
            let mesh = i as u32;
            let whole = |first, last, copy| Draw { mesh, copy, start: 0, count: m.copy(copy).0.indices.len() as u32, material: 0, first, last };
            runs.clear();
            let mut edge_run: Option<(u32, u32, u8)> = None;
            let nodes = self.nodes.get(m.first as usize..(m.first + m.count) as usize).unwrap_or(&[]);
            for (k, n) in (m.first..).zip(nodes) {
                let px = if n.visible { self.seen(n.center, n.radius) } else { None };
                let Some(px) = px else { continue };
                l.nodes += 1;
                let copy = m.shown(n.level);
                match runs.last_mut() {
                    // What lies between is out of view, too small, or hidden and then nowhere.
                    Some(r) if r.2 == copy && (k - r.1).saturating_mul(m.triangles(copy)) <= bridge => r.1 = k + 1,
                    _ => runs.push((k, k + 1, copy)),
                }
                if n.flags & 3 != 0 {
                    match l.marked.last_mut() {
                        Some(d) if d.mesh == mesh && d.last == k && d.copy == copy => d.last = k + 1,
                        _ => l.marked.push(whole(k, k + 1, copy)),
                    }
                }
                if n.top.is_finite() {
                    let all = joined(m.copy(copy).1.iter());
                    l.built.extend(all.iter().map(|&(start, count)| Draw { start, count, ..whole(k, k + 1, copy) }));
                }
                if self.style.edges() && !m.data.edges.is_empty() && px >= MIN_EDGE_PX {
                    match &mut edge_run {
                        Some(r) if r.1 == k && r.2 == copy => r.1 = k + 1,
                        r => {
                            if let Some((a, b, c)) = r.replace((k, k + 1, copy)) {
                                l.edges.push(whole(a, b, c));
                            }
                        }
                    }
                }
                if self.style.lit() {
                    let depth = (n.center - eye).dot(forward);
                    clear.extend(
                        m.copy(copy)
                            .2
                            .iter()
                            .map(|&(start, count, material)| (depth, Draw { mesh, copy, start, count, material, first: k, last: k + 1 })),
                    );
                }
            }
            l.edges.extend(edge_run.map(|(a, b, c)| whole(a, b, c)));
            for &(first, last, copy) in &runs {
                let (_, solid, clear) = m.copy(copy);
                // Without lights glass is a face like any other, but no wire is hidden behind it.
                let also = if self.style.lit() || self.style.bare() { &[][..] } else { clear.as_slice() };
                let to = if blend_all { &mut l.clear } else { &mut l.solid };
                if self.style.lit() && self.style != Style3d::White {
                    to.extend(solid.iter().map(|&(start, count, material)| Draw { mesh, copy, start, count, material, first, last }));
                } else {
                    // One material for all: neighbouring parts draw together.
                    for (start, count) in joined(solid.iter().chain(also)) {
                        to.push(Draw { mesh, copy, start, count, material: u32::MAX, first, last });
                    }
                }
            }
        }
        l.solid.sort_by_key(|d| (d.material, d.mesh, d.copy));
        clear.sort_by(|a, b| b.0.total_cmp(&a.0));
        l.clear.extend(clear.into_iter().map(|c| c.1));
        l
    }

    /// The model without its clear parts, for a map of it.
    pub(super) fn casters(&self, which: Casters) -> Vec<Draw> {
        let roofs = |n: &super::NodeRec| self.scene.nodes.get(n.source as usize).is_some_and(|s| covers(s.category));
        let mut out = Vec::new();
        // In a large scene, what is smaller than a pixel of the shadow map throws no shadow.
        let least = if self.large { self.sun().map_or(0.0, |s| super::gpu::sun_texel(&s) / 2.0) } else { 0.0 };
        // Not what the map of roofs must not show.
        let bridge = if self.large && which != Casters::Roofs { BRIDGE } else { 0 };
        for (i, m) in self.meshes.iter().enumerate() {
            let nodes = self.nodes.get(m.first as usize..(m.first + m.count) as usize).unwrap_or(&[]);
            let mut run: Option<(u32, u32, u8)> = None;
            let mut close = |r: Option<(u32, u32, u8)>| {
                if let Some((first, last, copy)) = r {
                    let ranges = joined(m.copy(copy).1.iter());
                    out.extend(ranges.iter().map(|&(start, count)| Draw { mesh: i as u32, copy, start, count, material: 0, first, last }));
                }
            };
            for (k, n) in (m.first..).zip(nodes) {
                let left_out = match which {
                    Casters::Sun => n.radius < least,
                    Casters::InView => self.seen(n.center, n.radius).is_none_or(|px| px < 12.0),
                    Casters::Roofs => !roofs(n),
                };
                if !n.visible || left_out {
                    continue;
                }
                let copy = m.shown(if which == Casters::InView { n.level } else { n.shade });
                match &mut run {
                    Some(r) if r.2 == copy && (k - r.1).saturating_mul(m.triangles(copy)) <= bridge => r.1 = k + 1,
                    r => close(r.replace((k, k + 1, copy))),
                }
            }
            close(run);
        }
        out
    }

    /// Where to look for roofs: over the whole scene, or around what is looked at in a large one.
    pub(super) fn roofs(&self) -> Option<Roofs> {
        /// Half the side of the map at most, metres: a hand's breadth per pixel.
        const REACH: f64 = 60.0;
        let (lo, hi) = self.bounds?;
        let half = ((hi.x - lo.x).max(hi.y - lo.y) / 2.0 + 1.0).max(4.0);
        let (top, depth) = (hi.z + 0.5, hi.z - lo.z + 1.0);
        let mid = (lo.xy() + hi.xy()) * 0.5;
        if half <= REACH {
            return Some(Roofs { center: mid, half, top, depth });
        }
        let t = self.camera.pose().target;
        let snap = |v: f64| (v / 16.0).round() * 16.0;
        let center = Vec2::new(snap(t.x.clamp(lo.x, hi.x)), snap(t.y.clamp(lo.y, hi.y)));
        Some(Roofs { center, half: REACH, top, depth })
    }

    /// The sun of the scene's settings, or of its first sun light.
    pub(super) fn sun(&self) -> Option<Sun> {
        let s = &self.scene.settings;
        let (dir, strength) = if s.sun {
            let a = s.north - s.sun_azimuth;
            (Vec3::new(a.cos() * s.sun_altitude.cos(), a.sin() * s.sun_altitude.cos(), s.sun_altitude.sin()), s.sun_strength)
        } else {
            let l = self.scene.lights.iter().find(|l| l.kind == LightKind::Sun)?;
            let m = &l.transform.m;
            (Vec3::new(m[0][2], m[1][2], m[2][2]).normalized(), l.power)
        };
        let (lo, hi) = self.bounds?;
        if !(dir.is_finite() && dir.z > 0.01 && strength.is_finite() && strength > 0.0) {
            return None;
        }
        let whole = ((hi - lo).len() / 2.0).max(0.5);
        let mid = (lo + hi) * 0.5;
        let pose = self.camera.pose();
        let (tx, ty) = self.camera.half_tangents();
        let want = (pose.distance * if pose.parallel { tx.hypot(ty) } else { 1.5 }).max(MIN_SUN_RADIUS);
        // Steps of half an octave: the map is drawn again only now and then while zooming.
        let radius = 2f64.powf((want.log2() * 2.0).ceil() / 2.0);
        if radius >= whole * 0.8 {
            return Some(Sun { dir, strength, center: mid, radius: whole, reach: whole * 3.0 });
        }
        let t = super::pick::upper(lo, super::pick::lower(hi, pose.target));
        let snap = |v: f64| (v / radius * 4.0).round() * radius / 4.0;
        let center = Vec3::new(snap(t.x), snap(t.y), snap(t.z));
        Some(Sun { dir, strength, center, radius, reach: whole * 2.0 + radius + (center - mid).len() })
    }

    /// The model as flat faces in canvas pixels, back to front, at most `limit` (the nearest):
    /// what a canvas without a GPU can show.
    pub fn flat_faces(&self, limit: usize) -> Vec<FlatFace> {
        let mut out: Vec<FlatFace> = Vec::new();
        let b = self.camera.basis();
        // Over a picture only what is selected shows, as a tint.
        let over = self.has_picture();
        for n in self.nodes.iter().filter(|n| n.visible && (!over || n.flags & 3 != 0) && self.seen(n.center, n.radius).is_some_and(|px| px > 2.0)) {
            let Some(m) = self.meshes.get(n.mesh as usize) else { continue };
            // Its own materials, not those of others of its shape.
            let own = self.scene.nodes.get(n.source as usize).and_then(|s| self.scene.meshes.get(s.mesh as usize));
            for (start, count, material) in own.map(|m| super::split_parts(m, &[]).0).unwrap_or_default() {
                let mat = self.scene.materials.get(material as usize);
                let base = match self.style {
                    Style3d::White | Style3d::HiddenLine => [235; 3],
                    // As good as nothing, but it hides the lines behind it.
                    Style3d::VisibleLines => [self.look.bottom.0, self.look.bottom.1, self.look.bottom.2],
                    Style3d::Shaded | Style3d::ShadedEdges => mat.map_or([200; 3], |m| m.color.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8)),
                    _ => n.color,
                };
                let alpha = mat.map_or(1.0, super::coverage).clamp(0.2, 1.0) * if over || self.style.sees_through() { 0.35 } else { 1.0 };
                let idx = m.data.indices.get(start as usize..(start + count) as usize).unwrap_or(&[]);
                for [i, j, k] in idx.as_chunks::<3>().0 {
                    let (Some(p), Some(q), Some(r)) = (vertex(&m.data, *i), vertex(&m.data, *j), vertex(&m.data, *k)) else { continue };
                    let w = [p, q, r].map(|v| n.place.point(v));
                    let mid = (w[0] + w[1] + w[2]) * (1.0 / 3.0);
                    if self.planes.iter().any(|(n, d)| n.dot(mid) + d < 0.0) {
                        continue;
                    }
                    let [Some(a), Some(bb), Some(c)] = w.map(|v| self.camera.project(v)) else { continue };
                    let nrm = (w[1] - w[0]).cross(w[2] - w[0]).normalized();
                    let k =
                        if self.style == Style3d::VisibleLines { 1.0 } else { (0.55 + 0.3 * nrm.dot(b.forward).abs() + 0.15 * nrm.z.abs()) as f32 };
                    let [r, g, bl] = if n.flags & 3 != 0 { [self.look.selection.0, self.look.selection.1, self.look.selection.2] } else { base }
                        .map(|v| (f32::from(v) * k) as u8);
                    out.push(FlatFace {
                        points: [a.0, bb.0, c.0].map(|p| [p[0] as f32, p[1] as f32]),
                        color: Rgba::rgb(r, g, bl).alpha(alpha),
                        depth: (mid - self.camera.eye()).len(),
                    });
                }
            }
        }
        out.sort_by(|a, b| b.depth.total_cmp(&a.depth));
        out.drain(..out.len().saturating_sub(limit));
        out
    }
}

/// Index ranges with neighbouring ones joined.
fn joined<'a>(parts: impl Iterator<Item = &'a (u32, u32, u32)>) -> Vec<(u32, u32)> {
    let mut v: Vec<(u32, u32)> = parts.map(|p| (p.0, p.1)).collect();
    v.sort_unstable();
    v.dedup_by(|b, a| {
        let touch = a.0 + a.1 == b.0;
        if touch {
            a.1 += b.1;
        }
        touch
    });
    v
}
