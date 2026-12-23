//! Things that open in the view: doors, windows, drawers and lamps ([`bidcad_scene::moving`]).
//!
//! When something in the drawing is opened or closed, by a click, a slider, a command or an undo,
//! the view goes there softly: the new scene is shown with its parts where they were, and they move
//! to where the drawing says.
//!
//! On foot the drawing stays as it is. Walking through a house opens a dozen doors, and nobody wants
//! to undo them, or to have them in the next picture; so what a hand opens there is open for whoever
//! walks and closes when the walk ends. Doors open ahead of somebody who walks through them, as they
//! always did, and close behind. A leaf that somebody moves by hand stops at a person, and a person
//! at a leaf that stands open.

use std::collections::HashMap;
use std::sync::Arc;

use bidcad_engine::doc::{Handle, OpeningKind};
use bidcad_engine::geom::{Mat4, Vec2, Vec3};
use bidcad_protocol as p;
use bidcad_render_gpu::view3d::{Hit, Ray, View3d};
use bidcad_scene::moving::{Going, Mover, MoverKind, Slab, Standing, allowed, ask, ask_all};
use bidcad_scene::tour::Door;
use bidcad_scene::{Node, Scene, SceneMesh};

/// A door that nobody opened by hand stays open while somebody is this near, metres.
const STAYS: f64 = 1.6;
/// Doors farther off than this are not made ready for somebody who walks, metres.
const NEAR: f64 = 45.0;
/// Room for shoulders beside the opening, metres.
const SHOULDER: f64 = 0.25;
/// As far as an arm and a step reach, metres.
pub(crate) const REACH: f64 = 2.5;
/// Half the width of somebody who meets a leaf, metres.
const BODY: f64 = 0.26;
/// Heights over the floor at which a leaf meets somebody, metres.
const TALL: (f64, f64) = (0.12, 1.75);
/// Less than this shows no gap.
const SHUT: f64 = 0.02;
/// In a scene with more nodes than this a leaf is not given a node of its own only to light it up.
const LIGHTS: usize = 20_000;

/// What the pointer is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Under {
    thing: usize,
    pub handle: Handle,
    pub mover: usize,
}

/// An object in which something opens.
struct Thing {
    /// Its node in both scenes.
    node: usize,
    handle: Handle,
    mesh: Arc<SceneMesh>,
    rest: Mat4,
    /// Its pieces as nodes of their own, by their numbers in the mesh.
    nodes: Vec<(usize, usize)>,
    slabs: Vec<(usize, Slab)>,
    /// The middle and the size of where they can be.
    near: (Vec2, f64),
    /// As the scene was made.
    drawn: Vec<f64>,
    going: Going,
    /// Where each part is while nobody goes through: as drawn, or as a hand left it.
    kept: Vec<f64>,
    /// Somebody stands in its way.
    waits: bool,
}

impl Thing {
    /// Where its pieces are with these shares, or those of one mover.
    fn standing(&self, shares: &[f64], mover: Option<usize>) -> Vec<Standing> {
        let of = |n: usize, m: usize| self.mesh.pieces.get(n).is_some_and(|p| p.steps.iter().any(|s| s.mover as usize == m));
        self.slabs.iter().filter(|(n, _)| mover.is_none_or(|m| of(*n, m))).map(|(_, s)| s.at(&self.rest, shares)).collect()
    }

    fn put(&self, view: &mut View3d) {
        let there = self.going.there() || self.waits;
        for (piece, node) in &self.nodes {
            if let Some(p) = self.mesh.pieces.get(*piece) {
                view.move_node(*node, &self.rest.mul(&p.motion(&self.drawn, &self.going.now)), there);
            }
        }
    }

    /// All open, to the side away from whoever comes where it opens to both.
    fn away(&self, d: &Door, m: usize, shares: &[f64], person: Vec3) -> f64 {
        if d.kind != OpeningKind::SwingDoor {
            return 1.0;
        }
        let across = |p: Vec2| (p - d.at.xy()).dot(d.along.perp());
        let mut open = shares.to_vec();
        open.iter_mut().skip(m).take(1).for_each(|s| *s = 1.0);
        let swung: f64 = self.standing(&open, Some(m)).into_iter().flat_map(|s| s.outline).map(across).sum();
        if swung * across(person.xy()) > 0.0 { -1.0 } else { 1.0 }
    }

    /// Where it can be, from above: what is farther off need not be looked at.
    fn reach(&self) -> (Vec2, f64) {
        let n = self.drawn.len();
        let shares = [self.drawn.clone(), vec![0.0; n], vec![0.5; n], vec![1.0; n], vec![-1.0; n]];
        let all: Vec<Vec2> = shares.iter().flat_map(|s| self.standing(s, None)).flat_map(|s| s.outline).collect();
        let middle = all.iter().fold(Vec2::ZERO, |a, b| a + *b) * (1.0 / all.len().max(1) as f64);
        (middle, all.iter().map(|p| p.dist(middle)).fold(0.0, f64::max) * 1.2 + 0.2)
    }

    fn mover(&self, i: usize) -> Option<&Mover> {
        self.mesh.movers.get(i)
    }

    /// Whether it is open or on, where it is seen.
    fn on(&self, i: usize) -> bool {
        self.going.now.get(i).is_some_and(|s| s.abs() >= SHUT)
    }

    /// How open each part is after a hand put this one there, with `all` the other leaves of its
    /// door as well.
    fn after(&self, i: usize, share: f64, all: bool) -> Vec<f64> {
        let movers = &self.mesh.movers;
        let Some(m) = self.mover(i).filter(|_| all) else { return ask(movers, &self.kept, i, share) };
        let group: Vec<f64> = movers.iter().zip(&self.kept).map(|(o, s)| if o.of == m.of { share } else { *s }).collect();
        allowed(movers, &group)
    }
}

/// A door on foot.
struct Way {
    door: Door,
    thing: usize,
    movers: Vec<usize>,
    open: bool,
    /// Somebody closed or opened it by hand and is still beside it.
    quiet: bool,
}

/// Objects that are being taken apart.
struct Work {
    scene: Scene,
    left: Vec<usize>,
}

#[derive(Default)]
pub(crate) struct Hands {
    /// The scene as it was made, and the one with moving parts of their own.
    base: Option<Arc<Scene>>,
    hung: Option<Arc<Scene>>,
    things: Vec<Thing>,
    by_node: HashMap<usize, usize>,
    /// Nodes of pieces: the thing and the piece.
    pieces: HashMap<usize, (usize, usize)>,
    ways: Vec<Way>,
    work: Option<Work>,
    /// Somebody walks, and [`Self::ways`] are the doors of this scene.
    walked: bool,
    /// Half a scene was shown since: too late to go there softly.
    missed: bool,
}

impl Hands {
    /// Whether these are the things of `scene`.
    pub fn of(&self, scene: &Arc<Scene>) -> bool {
        [&self.base, &self.hung].into_iter().flatten().any(|s| Arc::ptr_eq(s, scene))
    }

    /// The scene without moving parts of its own.
    pub fn base(&self) -> Option<&Arc<Scene>> {
        self.base.as_ref()
    }

    /// How many objects are shown: moving parts are not objects of their own.
    pub fn objects(&self, view: &View3d) -> usize {
        self.base.as_ref().filter(|_| self.of(view.scene())).unwrap_or(view.scene()).nodes.len()
    }

    /// Whether the doors of the scene are known to somebody who walks.
    pub fn walked(&self) -> bool {
        self.walked
    }

    /// A part of a new scene is shown.
    pub fn half(&mut self, view: &View3d) {
        self.missed |= !self.of(view.scene());
    }

    /// Look at the scene shown. When it is a new one, what is open otherwise than before goes there
    /// from where it was.
    pub fn follow(&mut self, view: &mut View3d) {
        if self.of(view.scene()) {
            return;
        }
        let (scene, missed) = (Arc::clone(view.scene()), self.missed);
        let mut before: HashMap<Handle, Thing> = std::mem::take(&mut self.things).into_iter().map(|t| (t.handle, t)).collect();
        *self = Hands::default();
        for (node, n) in scene.nodes.iter().enumerate() {
            let Some(mesh) = scene.meshes.get(n.mesh as usize).filter(|m| !m.movers.is_empty()) else { continue };
            let drawn = mesh.drawn();
            let (mut going, mut kept) = (Going::new(drawn.clone()), drawn.clone());
            if let Some(b) = before.remove(&n.handle).filter(|b| b.drawn.len() == drawn.len()) {
                // A hand on foot has its way until the drawing says something else about that part.
                kept = drawn.iter().zip(&b.drawn).zip(&b.kept).map(|((now, was), kept)| if now == was { *kept } else { *now }).collect();
                going = Going::new(if missed { kept.clone() } else { b.going.now });
                going.to.clone_from(&kept);
            }
            self.by_node.insert(node, self.things.len());
            self.things.push(Thing {
                node,
                handle: n.handle,
                mesh: Arc::clone(mesh),
                rest: n.transform,
                nodes: Vec::new(),
                slabs: Vec::new(),
                near: (Vec2::ZERO, 0.0),
                drawn,
                going,
                kept,
                waits: false,
            });
        }
        self.base = Some(scene);
        let moved = |t: &Thing| t.going.now != t.drawn || !t.going.there();
        let list = (0..self.things.len()).filter(|i| self.things.get(*i).is_some_and(moved)).collect();
        self.prepare(list);
        // At once: nobody sees where they are going before they went.
        while self.hang(view) {}
    }

    /// Give these things parts of their own, one after the other ([`Self::hang`]).
    fn prepare(&mut self, list: Vec<usize>) {
        let Some(scene) = self.hung.as_ref().or(self.base.as_ref()) else { return };
        let new = |i: &usize| self.things.get(*i).is_some_and(|t| t.nodes.is_empty() && !t.mesh.pieces.is_empty());
        let mut left: Vec<usize> = list.into_iter().filter(new).collect();
        if let Some(w) = &mut self.work {
            left.retain(|i| !w.left.contains(i));
            w.left.extend(left);
        } else if !left.is_empty() {
            self.work = Some(Work { scene: Scene::clone(scene), left });
        }
    }

    /// One more thing; true while there is something left to do.
    pub fn hang(&mut self, view: &mut View3d) -> bool {
        let Some(w) = &mut self.work else { return false };
        if let Some(i) = w.left.pop() {
            let Some(t) = self.things.get_mut(i) else { return true };
            let Some(apart) = t.mesh.apart() else { return true };
            let mut add = |m: SceneMesh| {
                w.scene.meshes.push(Arc::new(m));
                w.scene.meshes.len() as u32 - 1
            };
            let rest = add(apart.rest);
            let parts: Vec<(usize, u32)> = apart.pieces.into_iter().map(|(n, m)| (n, add(m))).collect();
            let Some(n) = w.scene.nodes.get_mut(t.node) else { return true };
            n.mesh = rest;
            let n = n.clone();
            for (piece, mesh) in parts {
                t.nodes.push((piece, w.scene.nodes.len()));
                self.pieces.insert(w.scene.nodes.len(), (i, piece));
                w.scene.nodes.push(Node { mesh, ..n.clone() });
            }
            t.slabs = t.mesh.pieces.iter().enumerate().filter_map(|(n, p)| Some((n, Slab::of(&t.mesh, p)?))).collect();
            t.near = t.reach();
            return true;
        }
        if let Some(w) = self.work.take() {
            let scene = Arc::new(w.scene);
            view.set_scene(Arc::clone(&scene));
            self.hung = Some(scene);
            self.things.iter().filter(|t| !t.nodes.is_empty()).for_each(|t| t.put(view));
        }
        false
    }

    pub fn working(&self) -> bool {
        self.work.is_some()
    }

    /// Somebody walks: the doors around, that open for them.
    pub fn walk(&mut self, doors: Vec<Door>, around: Vec2) {
        let of = |d: &Door| {
            let thing = self.things.iter().position(|t| t.handle == d.wall)?;
            let movers: Vec<usize> = self.things.get(thing)?.mesh.movers_of(d.index as u32).map(|m| m.0).collect();
            (!movers.is_empty()).then_some((thing, movers))
        };
        self.ways = doors
            .into_iter()
            .filter(|d| d.kind != OpeningKind::Hole)
            .filter_map(|d| of(&d).map(|(thing, movers)| Way { door: d, thing, movers, open: false, quiet: false }))
            .collect();
        self.walked = true;
        self.come_near(around);
    }

    /// Somebody who walks came here.
    pub fn come_near(&mut self, at: Vec2) {
        let list = self.ways.iter().filter(|w| (w.door.at.xy() - at).len() < NEAR).map(|w| w.thing).collect::<Vec<_>>();
        self.prepare(list);
    }

    /// The door of a wall at a point of it.
    pub fn door_at(&self, wall: Handle, p: Vec3) -> Option<&Door> {
        self.ways.iter().map(|w| &w.door).find(|d| {
            let q = p - d.at;
            d.wall == wall
                && q.xy().dot(d.along).abs() <= d.width / 2.0 + 0.03
                && q.xy().dot(d.along.perp()).abs() <= d.thickness / 2.0 + 0.15
                && (-0.05..=d.height + 0.05).contains(&q.z)
        })
    }

    /// Nobody walks any more: all is as it is drawn.
    pub fn end_walk(&mut self, view: &mut View3d) {
        (self.ways, self.walked, self.work) = (Vec::new(), false, None);
        for t in &mut self.things {
            (t.kept, t.going, t.waits) = (t.drawn.clone(), Going::new(t.drawn.clone()), false);
            (t.nodes, t.slabs) = (Vec::new(), Vec::new());
        }
        self.pieces = HashMap::new();
        if let (Some(base), Some(hung)) = (&self.base, self.hung.take())
            && Arc::ptr_eq(&hung, view.scene())
        {
            view.set_scene(Arc::clone(base));
        }
    }

    pub fn moving(&self) -> bool {
        self.hung.is_some() && self.things.iter().any(|t| !t.nodes.is_empty() && !t.waits && !t.going.there())
    }

    /// Go on for `seconds`. `ahead`: the way of somebody on foot, who is at its beginning; on a
    /// `trip` they do not look where they go.
    pub fn step(&mut self, view: &mut View3d, seconds: f64, ahead: &[Vec3], trip: bool) {
        if !self.hung.as_ref().is_some_and(|h| Arc::ptr_eq(h, view.scene())) {
            return;
        }
        self.things.iter_mut().filter(|t| !t.nodes.is_empty()).for_each(|t| t.going.to.clone_from(&t.kept));
        let mut by_itself: Vec<(usize, usize)> = Vec::new();
        for w in &mut self.ways {
            let Some(t) = self.things.get_mut(w.thing).filter(|t| !t.nodes.is_empty()) else { continue };
            let d = &w.door;
            let here = ahead.first().copied().filter(|p| (-0.8..=1.2).contains(&(p.z - d.at.z)));
            let off = here.map_or(f64::INFINITY, |p| {
                let q = p.xy() - d.at.xy();
                (q.dot(d.along).abs() - d.width / 2.0).max(0.0).hypot(q.dot(d.along.perp()))
            });
            let level = |p: &&[Vec3]| p.iter().all(|p| (-0.8..=1.2).contains(&(p.z - d.at.z)));
            let through = ahead.windows(2).filter(level).any(|w| crosses(d, w));
            w.quiet &= off < STAYS;
            w.open = through || (!w.quiet && (off < 0.5 || (w.open && off < STAYS)));
            // What is open far enough stays as it is.
            if !w.open || w.movers.iter().any(|m| t.kept.get(*m).is_some_and(|s| s.abs() >= bidcad_scene::walk::OPEN)) {
                continue;
            }
            let (all, person) = (ask_all(&t.mesh.movers, 1.0), here.unwrap_or(d.at));
            for m in &w.movers {
                let share = if all.get(*m) == Some(&0.0) { 0.0 } else { t.away(d, *m, &t.kept, person) };
                if let Some(s) = t.going.to.get_mut(*m) {
                    *s = share;
                }
                by_itself.push((w.thing, *m));
            }
        }
        let person = ahead.first().copied();
        if trip {
            // What a hand left open across the way is pushed shut.
            for (i, t) in self.things.iter_mut().enumerate().filter(|(_, t)| !t.nodes.is_empty() && t.kept != t.drawn) {
                for m in 0..t.kept.len() {
                    let open = t.kept.get(m).is_some_and(|s| s.abs() >= SHUT) && !by_itself.contains(&(i, m));
                    let across = |s: &Standing| ahead.iter().skip(1).take(6).any(|p| meets(s, *p));
                    if open && t.standing(&t.kept, Some(m)).iter().any(across) {
                        t.kept = ask(&t.mesh.movers, &t.kept, m, 0.0);
                        t.going.to.clone_from(&t.kept);
                    }
                }
            }
        }
        for (i, t) in self.things.iter_mut().enumerate().filter(|(_, t)| !t.nodes.is_empty()) {
            if t.going.there() {
                t.waits = false;
                continue;
            }
            if seconds <= 0.0 {
                continue;
            }
            let mut going = std::mem::take(&mut t.going);
            let now = going.now.clone();
            let free = |m: usize, shares: &[f64]| {
                let Some(p) = person.filter(|_| !by_itself.contains(&(i, m))) else { return true };
                let hits = |shares: &[f64]| t.standing(shares, Some(m)).iter().any(|s| meets(s, p));
                // Who is in it already gets out of it.
                !hits(shares) || hits(&now)
            };
            let moved = going.step(&t.mesh.movers, seconds, free);
            t.going = going;
            if moved || !std::mem::replace(&mut t.waits, !moved) {
                t.waits = !moved;
                t.put(view);
            }
        }
    }

    /// What of the things shown a ray meets that hit something in the view.
    pub fn under(&self, view: &View3d, hit: &Hit, ray: Ray) -> Option<Under> {
        if !self.of(view.scene()) {
            return None;
        }
        let of = |thing: usize, piece: usize| {
            let t = self.things.get(thing)?;
            Some(Under { thing, handle: t.handle, mover: t.mesh.pieces.get(piece)?.mover()? as usize })
        };
        if let Some((thing, piece)) = self.pieces.get(&hit.node) {
            return of(*thing, *piece);
        }
        let thing = *self.by_node.get(&hit.node)?;
        let t = self.things.get(thing)?;
        // Lamps are switched wherever one takes hold of them.
        if let Some(mover) = t.mesh.movers.iter().position(|m| matches!(m.kind, MoverKind::Lamp | MoverKind::Screen)) {
            return Some(Under { thing, handle: t.handle, mover });
        }
        let (piece, far) = t.mesh.touched(&t.rest, ray.origin, ray.dir)?;
        ((far - hit.distance).abs() < 0.005).then(|| of(thing, piece)).flatten()
    }

    /// What a hand does with it, and its name.
    pub fn act(&self, u: Under) -> Option<(p::HandAct, &'static str)> {
        let t = self.things.get(u.thing)?;
        let m = t.mover(u.mover)?;
        let act = match (matches!(m.kind, MoverKind::Lamp | MoverKind::Screen), t.on(u.mover)) {
            (true, false) => p::HandAct::SwitchOn,
            (true, true) => p::HandAct::SwitchOff,
            (false, false) => p::HandAct::Open,
            (false, true) => p::HandAct::Close,
        };
        Some((act, m.name))
    }

    /// The nodes of what would move, to light them up: the leaf and not its wall. Empty while it
    /// moves, and until it has nodes of its own, which are made then.
    pub fn moves(&mut self, view: &View3d, u: Under, all: bool) -> Vec<usize> {
        let Some(t) = self.things.get(u.thing) else { return Vec::new() };
        if t.mover(u.mover).is_some_and(|m| matches!(m.kind, MoverKind::Lamp | MoverKind::Screen)) {
            return std::iter::once(t.node).chain(t.nodes.iter().map(|n| n.1)).collect();
        }
        if t.nodes.is_empty() && view.scene().nodes.len() < LIGHTS {
            self.prepare(vec![u.thing]);
            return Vec::new();
        }
        if !t.going.there() && !t.waits {
            return Vec::new();
        }
        let after = t.after(u.mover, f64::from(u8::from(!t.on(u.mover))), all);
        let goes = |m: usize| t.kept.get(m) != after.get(m);
        let of = |(piece, node): &(usize, usize)| {
            let steps = &t.mesh.pieces.get(*piece)?.steps;
            steps.iter().any(|s| goes(s.mover as usize)).then_some(*node)
        };
        t.nodes.iter().filter_map(of).collect()
    }

    /// Open it, or close it when it is open, for somebody on foot at `person`; with `all` the other
    /// leaves of the door as well.
    pub fn take(&mut self, view: &mut View3d, u: Under, all: bool, person: Vec3) {
        self.prepare(vec![u.thing]);
        while self.hang(view) {}
        let Some(t) = self.things.get(u.thing) else { return };
        if t.mover(u.mover).is_none() {
            return;
        }
        let way = self.ways.iter_mut().find(|w| w.thing == u.thing && w.movers.contains(&u.mover));
        let mut share = f64::from(u8::from(!t.on(u.mover)));
        if let Some(w) = way {
            w.quiet = true;
            if share > 0.0 {
                share = t.away(&w.door, u.mover, &t.kept, person);
            }
        }
        let kept = t.after(u.mover, share, all);
        if let Some(t) = self.things.get_mut(u.thing) {
            (t.kept, t.waits) = (kept, false);
            t.going.to.clone_from(&t.kept);
        }
    }

    /// The way out for somebody at `at` who stands in a leaf.
    pub fn push(&self, at: Vec3) -> Option<Vec2> {
        let mut out = Vec2::ZERO;
        for t in self.things.iter().filter(|t| (t.near.0 - at.xy()).len() < t.near.1 + BODY) {
            for (n, s) in &t.slabs {
                // One that opens by itself lets everybody pass.
                let still = |m: usize| t.waits || t.going.now.get(m) == t.going.to.get(m);
                if t.mesh.pieces.get(*n).and_then(|p| p.mover()).is_some_and(|m| still(m as usize)) {
                    let s = s.at(&t.rest, &t.going.now);
                    if s.between(at.z + TALL.0, at.z + TALL.1)
                        && let Some(by) = s.push(at.xy() + out, BODY)
                    {
                        out += by;
                    }
                }
            }
        }
        (out != Vec2::ZERO && out.is_finite()).then_some(out)
    }

    /// Whether a door on the way of somebody who comes to it is still closed: they wait for it.
    pub fn waits_for(&self, a: Vec3, b: Vec3) -> bool {
        self.ways.iter().filter(|w| w.open && crosses(&w.door, &[a, b])).any(|w| {
            self.things.get(w.thing).is_some_and(|t| {
                let on = |l: &[f64]| w.movers.iter().map(|m| l.get(*m).map_or(0.0, |s| s.abs())).fold(0.0, f64::max);
                on(&t.going.now) < 0.7 * on(&t.going.to)
            })
        })
    }

    /// Give a copy of the scene shown its parts as they stand open now.
    pub fn pose(&self, view: &View3d, scene: &mut Scene) {
        if !self.hung.as_ref().is_some_and(|s| Arc::ptr_eq(s, view.scene())) {
            return;
        }
        for (_, node) in self.things.iter().flat_map(|t| &t.nodes) {
            if let (Some(n), Some(m)) = (scene.nodes.get_mut(*node), view.node_at(*node)) {
                n.transform = m;
            }
        }
    }

    /// The middle of the leaf of a door where it stands now, at the height of a handle.
    #[cfg(test)]
    pub fn middle(&self, way: usize) -> Option<Vec3> {
        let w = self.ways.get(way)?;
        let t = self.things.get(w.thing)?;
        let all: Vec<Vec2> = t.standing(&t.going.now, w.movers.first().copied()).into_iter().flat_map(|s| s.outline).collect();
        let sum = all.iter().fold(Vec2::ZERO, |a, b| a + *b);
        Some((sum * (1.0 / all.len().max(1) as f64)).to3(1.2))
    }

    /// How open every part is in the view.
    #[cfg(test)]
    pub fn now(&self) -> Vec<f64> {
        self.things.iter().flat_map(|t| t.going.now.clone()).collect()
    }

    /// How far each door is open in the view, 0 to 1.
    #[cfg(test)]
    pub fn opened(&self) -> Vec<f64> {
        let of = |w: &Way| w.movers.iter().filter_map(|m| self.things.get(w.thing)?.going.now.get(*m)).map(|s| s.abs()).fold(0.0, f64::max);
        self.ways.iter().map(of).collect()
    }
}

fn meets(s: &Standing, feet: Vec3) -> bool {
    s.between(feet.z + TALL.0, feet.z + TALL.1) && s.push(feet.xy(), BODY).is_some()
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

#[cfg(test)]
#[path = "hands3d_tests.rs"]
mod tests;
