//! What the host draws over the model: the crosshair, the snap marker, the selection window, the
//! rubber band of a running command and grips. Points of the scene are projected on the CPU, so
//! the same meshes serve the GPU and the 2D canvas.

use bidcad_engine::doc::Handle;
use bidcad_engine::geom::Vec3;
use bidcad_engine::snap::mode;

use super::pick::vec3;
use super::{Hit, SnapKind, View3d};
use crate::marks::Marks;
use crate::mesh::MeshData;
use crate::overlay::{self, GripState};
use crate::theme::Rgba;

/// Dash period of the dashed outline, CSS pixels.
pub(crate) const DASH: f32 = 8.0;
/// Most lines drawn over the model.
pub const MAX_OVER_LINES: usize = 20_000;

/// The marks over the model. Positions on screen are CSS pixels, the others metres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Over3d {
    pub pointer: Option<[f64; 2]>,
    /// Length of the crosshair's arms, CSS pixels.
    pub arm: f32,
    /// Half the side of the pick box, CSS pixels.
    pub pickbox: Option<f32>,
    pub snap: Option<(Vec3, SnapKind)>,
    /// The selection window's corners; the second one left of the first makes it a crossing.
    pub window: Option<([f64; 2], [f64; 2])>,
    pub window_fill: Option<Rgba>,
    /// The rubber band.
    pub lines: Vec<[Vec3; 2]>,
    /// Pieces of a surface marked under them, where all three corners are in front of the eye.
    pub fill: Vec<[Vec3; 3]>,
    pub grips: Vec<(Vec3, GripState)>,
    /// Half the side of a grip, CSS pixels.
    pub grip: f32,
}

impl SnapKind {
    /// The object snap whose marker shows it.
    fn marker(self) -> u32 {
        match self {
            SnapKind::Vertex => mode::END,
            SnapKind::Midpoint => mode::MID,
            SnapKind::Edge | SnapKind::Face => mode::NEA,
        }
    }
}

impl View3d {
    pub fn over(&self) -> &Over3d {
        &self.over
    }

    pub fn set_over(&mut self, over: Over3d) {
        self.dirty |= self.over != over;
        self.over = over;
    }

    /// Draw cameras and their ways over the model: `path` changes seldom, `marks` as the camera moves.
    pub fn set_path(&mut self, path: Marks) {
        self.dirty |= self.path != path;
        self.path = path;
    }
    pub fn set_marks(&mut self, marks: Marks) {
        self.dirty |= self.marks != marks;
        self.marks = marks;
    }

    pub fn path(&self) -> &Marks {
        &self.path
    }
    pub fn marks(&self) -> &Marks {
        &self.marks
    }

    /// Where a mark shows, CSS pixels: nothing behind the eye or right at it.
    pub fn mark_at(&self, p: Vec3) -> Option<[f64; 2]> {
        let c = &self.camera;
        (c.pose().parallel || c.depth(p) > 0.05).then(|| c.project(p)).flatten().map(|q| q.0)
    }

    /// A stretch between two points of the scene on screen, CSS pixels: the part in front of the
    /// eye.
    pub fn segment(&self, a: Vec3, b: Vec3) -> Option<[[f64; 2]; 2]> {
        let near = 1e-3;
        let (mut a, mut b) = (a, b);
        if !self.camera.pose().parallel {
            let (da, db) = (self.camera.depth(a), self.camera.depth(b));
            if da < near && db < near {
                return None;
            }
            if da < near {
                a = b + (a - b) * ((db - near) / (db - da));
            } else if db < near {
                b = a + (b - a) * ((da - near) / (da - db));
            }
        }
        Some([self.camera.project(a)?.0, self.camera.project(b)?.0])
    }

    /// The feature lines of some objects, `limit` at most: what a drag shows of them.
    pub fn edges_of(&self, handles: &[Handle], limit: usize) -> Vec<[Vec3; 2]> {
        let set: std::collections::HashSet<Handle> = handles.iter().copied().collect();
        self.nodes
            .iter()
            .filter(|n| set.contains(&n.handle))
            .filter_map(|n| self.meshes.get(n.mesh as usize).map(|m| (n, m)))
            .flat_map(|(n, m)| m.data.edges.iter().map(|e| e.map(|p| n.place.point(vec3(p)))))
            .take(limit)
            .collect()
    }

    /// Everything under a CSS pixel, nearest first, each object once, `limit` at most.
    pub fn pick_all(&self, px: [f64; 2], limit: usize) -> Vec<Hit> {
        self.pick_through(self.ray(px), limit)
    }

    /// The meshes of the marks, in device pixels: the solid ones and the dashed ones.
    pub(crate) fn over_meshes(&self) -> [MeshData; 2] {
        let (mut solid, mut dashed) = (MeshData::default(), MeshData::default());
        let dpr = self.camera.canvas().dpr;
        let ppp = dpr as f32;
        let px = |p: [f64; 2]| p.map(|c| (c * dpr).clamp(-1e6, 1e6) as f32);
        let (o, t) = (&self.over, &self.theme);
        let (halo, line) = (t.background.premul(), t.crosshair.premul());
        for marks in [&self.path, &self.marks] {
            marks.draw(&mut solid, t, ppp, |a, b| self.segment(a, b).map(|s| s.map(px)), |p| self.mark_at(p).map(px));
        }
        let marked = t.grip.alpha(0.28).premul();
        for f in o.fill.iter().take(MAX_OVER_LINES) {
            let ahead = f.iter().all(|p| self.camera.pose().parallel || self.camera.depth(*p) > 0.05);
            if ahead && let [Some(a), Some(b), Some(c)] = f.map(|p| self.camera.project(p)) {
                solid.tri(px(a.0), px(b.0), px(c.0), marked);
            }
        }
        for [a, b] in o.lines.iter().take(MAX_OVER_LINES) {
            if let Some(s) = self.segment(*a, *b) {
                // A band of the background under it keeps the line legible over any material.
                solid.wide(px(s[0]), px(s[1]), halo, 3.0, 0.0);
            }
        }
        for [a, b] in o.lines.iter().take(MAX_OVER_LINES) {
            if let Some(s) = self.segment(*a, *b) {
                solid.wide(px(s[0]), px(s[1]), line, 1.4, 0.0);
            }
        }
        for (p, state) in o.grips.iter().take(overlay::MAX_GRIPS) {
            if let Some((q, _)) = self.camera.project(*p) {
                overlay::grip(&mut solid, px(q), o.grip, ppp, *state, t);
            }
        }
        self.handle.draw(&mut solid, ppp);
        if let Some((a, b)) = o.window {
            let (p, q) = (px(a), px(b));
            let (min, max) = ([p[0].min(q[0]), p[1].min(q[1])], [p[0].max(q[0]), p[1].max(q[1])]);
            if let Some(f) = o.window_fill {
                solid.rect_fill(min, max, f.premul());
            }
            if b[0] < a[0] {
                dashed.rect_stroke(min, max, t.crossing_stroke.premul(), 1.0);
            } else {
                solid.rect_stroke(min, max, t.window_stroke.premul(), 1.0);
            }
        }
        if let Some((p, kind)) = o.snap
            && let Some((q, _)) = self.camera.project(p)
        {
            overlay::snap_marker(&mut solid, px(q), kind.marker(), ppp, t.snap);
        }
        if let Some(p) = o.pointer {
            overlay::crosshair(&mut solid, px(p), ppp, o.arm.max(6.0), [0.0, std::f64::consts::FRAC_PI_2], o.pickbox, t.crosshair);
        }
        [solid, dashed]
    }
}
