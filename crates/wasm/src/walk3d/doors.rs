//! Doors that open ahead of somebody who walks and close behind. Only the picture changes: the
//! drawing keeps its doors as they are.

use std::sync::Arc;

use bidcad_engine::doc::Handle;
use bidcad_engine::geom::{Mat4, Vec2, Vec3};
use bidcad_render_gpu::view3d::View3d;
use bidcad_scene::tour::Door;
use bidcad_scene::walk::{Leaf, split};
use bidcad_scene::{Node, Scene};

/// How long a door takes to open, seconds.
const OPENS: f64 = 0.45;
/// It stays open while somebody is this near, metres.
const STAYS: f64 = 1.6;
/// Doors farther off than this do not move, metres.
const NEAR: f64 = 45.0;
/// Room for shoulders beside the opening, metres.
const SHOULDER: f64 = 0.25;

/// A leaf as a node of its own.
struct Hung {
    leaf: usize,
    node: usize,
    rest: Mat4,
}

/// Walls that are being taken apart.
struct Work {
    scene: Scene,
    walls: Vec<usize>,
    nodes: Vec<Hung>,
}

#[derive(Default)]
pub(super) struct Doors {
    list: Vec<Door>,
    pub leaves: Arc<Vec<Leaf>>,
    /// The scene as it was made, and the one with leaves of their own.
    base: Option<Arc<Scene>>,
    hung: Option<Arc<Scene>>,
    work: Option<Work>,
    nodes: Vec<Hung>,
    /// How far each door is on its way open, 0 to 1, and which should be open.
    open: Vec<f64>,
    wanted: Vec<bool>,
}

impl Doors {
    pub fn new(list: Vec<Door>, leaves: Arc<Vec<Leaf>>, base: Arc<Scene>) -> Doors {
        let n = list.len();
        Doors { list, leaves, base: Some(base), open: vec![0.0; n], wanted: vec![false; n], ..Doors::default() }
    }

    /// Whether these are the doors of `scene`.
    pub fn of(&self, scene: &Arc<Scene>) -> bool {
        [&self.base, &self.hung].into_iter().flatten().any(|s| Arc::ptr_eq(s, scene))
    }

    pub fn base(&self) -> Option<&Arc<Scene>> {
        self.base.as_ref()
    }

    /// The door of a wall at a point of it.
    pub fn at(&self, wall: Handle, p: Vec3) -> Option<&Door> {
        self.list.iter().find(|d| {
            let q = p - d.at;
            d.wall == wall
                && q.xy().dot(d.along).abs() <= d.width / 2.0 + 0.03
                && q.xy().dot(d.along.perp()).abs() <= d.thickness / 2.0 + 0.15
                && (-0.05..=d.height + 0.05).contains(&q.z)
        })
    }

    /// Give the leaves of the doors around a place nodes of their own, wall after wall
    /// ([`Self::hang`]).
    pub fn start(&mut self, around: Vec2) {
        let Some(base) = &self.base else { return };
        let mut walls: Vec<Handle> =
            self.leaves.iter().filter(|l| self.list.get(l.door).is_some_and(|d| (d.at.xy() - around).len() < NEAR)).map(|l| l.wall).collect();
        walls.sort_unstable();
        walls.dedup();
        let walls: Vec<usize> = base.nodes.iter().enumerate().filter(|(_, n)| walls.binary_search(&n.handle).is_ok()).map(|(i, _)| i).collect();
        if !walls.is_empty() {
            self.work = Some(Work { scene: Scene::clone(base), walls, nodes: Vec::new() });
        }
    }

    /// One more wall; true while there is something left to do.
    pub fn hang(&mut self, view: &mut View3d) -> bool {
        let Some(w) = &mut self.work else { return false };
        if let Some(i) = w.walls.pop() {
            let made = w.scene.nodes.get(i).and_then(|n| split(n, w.scene.meshes.get(n.mesh as usize)?, &self.leaves));
            if let Some(made) = made {
                let mut add = |m| {
                    w.scene.meshes.push(Arc::new(m));
                    w.scene.meshes.len() as u32 - 1
                };
                let wall = add(made.wall);
                let parts: Vec<(usize, u32)> = made.leaves.into_iter().map(|(l, m)| (l, add(m))).collect();
                if let Some(n) = w.scene.nodes.get_mut(i) {
                    n.mesh = wall;
                    let n = n.clone();
                    for (leaf, mesh) in parts {
                        w.nodes.push(Hung { leaf, node: w.scene.nodes.len(), rest: n.transform });
                        w.scene.nodes.push(Node { mesh, ..n.clone() });
                    }
                }
            }
            return true;
        }
        if let Some(w) = self.work.take()
            && !w.nodes.is_empty()
        {
            let scene = Arc::new(w.scene);
            view.set_scene(Arc::clone(&scene));
            (self.hung, self.nodes) = (Some(scene), w.nodes);
            for i in 0..self.list.len() {
                self.put(view, i, true);
            }
        }
        false
    }

    pub fn working(&self) -> bool {
        self.work.is_some()
    }

    pub fn moving(&self) -> bool {
        self.hung.is_some() && self.open.iter().zip(&self.wanted).any(|(o, w)| *o != f64::from(u8::from(*w)))
    }

    /// Open the doors on the way `ahead` of somebody at its beginning, and close those left behind.
    /// Without anybody on foot all of them close.
    pub fn step(&mut self, view: &mut View3d, seconds: f64, ahead: &[Vec3]) {
        if self.hung.is_none() {
            return;
        }
        for i in 0..self.list.len() {
            let (Some(d), Some(open)) = (self.list.get(i), self.open.get(i).copied()) else { continue };
            let here = ahead.first().copied().filter(|p| (-0.8..=1.2).contains(&(p.z - d.at.z)));
            let off = here.map_or(f64::INFINITY, |p| {
                let q = p.xy() - d.at.xy();
                (q.dot(d.along).abs() - d.width / 2.0).max(0.0).hypot(q.dot(d.along.perp()))
            });
            let level = |p: &&[Vec3]| p.iter().all(|p| (-0.8..=1.2).contains(&(p.z - d.at.z)));
            let want = off < 0.5 || (open > 0.0 && off < STAYS) || ahead.windows(2).filter(level).any(|w| crosses(d, w));
            if let Some(w) = self.wanted.get_mut(i) {
                *w = want;
            }
            let to = f64::from(u8::from(want));
            if open != to {
                let part = (seconds / OPENS).clamp(0.0, 1.0);
                let now = if want { (open + part).min(1.0) } else { (open - part).max(0.0) };
                if let Some(o) = self.open.get_mut(i) {
                    *o = now;
                }
                self.put(view, i, now == to);
            }
        }
    }

    fn put(&self, view: &mut View3d, door: usize, there: bool) {
        let t = self.open.get(door).copied().unwrap_or(0.0);
        let t = t * t * (3.0 - 2.0 * t);
        for h in &self.nodes {
            if let Some(l) = self.leaves.get(h.leaf).filter(|l| l.door == door) {
                view.move_node(h.node, &l.motion(l.rest + (1.0 - l.rest) * t).mul(&h.rest), there);
            }
        }
    }

    /// Give a copy of the scene shown the doors as they stand open now.
    pub fn pose(&self, view: &View3d, scene: &mut Scene) {
        for h in self.nodes.iter().filter(|_| self.hung.as_ref().is_some_and(|s| Arc::ptr_eq(s, view.scene()))) {
            if let (Some(n), Some(m)) = (scene.nodes.get_mut(h.node), view.node_at(h.node)) {
                n.transform = m;
            }
        }
    }

    /// The view shows the scene as it was made again.
    pub fn take_down(&mut self, view: &mut View3d) {
        if let (Some(base), Some(hung)) = (&self.base, &self.hung)
            && Arc::ptr_eq(hung, view.scene())
        {
            view.set_scene(Arc::clone(base));
        }
        *self = Doors::default();
    }

    /// How far a door is open in the view, 0 to 1.
    #[cfg(test)]
    pub fn opened(&self) -> &[f64] {
        &self.open
    }
}

/// Whether a stretch of a way goes through a door.
fn crosses(d: &Door, w: &[Vec3]) -> bool {
    let [a, b] = w else { return false };
    let across = d.along.perp();
    let (p, q) = (a.xy() - d.at.xy(), b.xy() - d.at.xy());
    let (s, t) = (p.dot(across), q.dot(across));
    if s * t > 0.0 || s == t {
        return false;
    }
    let at = p + (q - p) * (s / (s - t));
    at.dot(d.along).abs() <= d.width / 2.0 + SHOULDER
}
