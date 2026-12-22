//! A scene made one object at a time, for a thread that has to answer in between.
//!
//! [`Steps::new`] goes through the drawing once without evaluating anything: what the [`Cache`]
//! already has is in the scene at once, everything else waits. [`Steps::step`] evaluates the next
//! object, walls, floors and roofs first, then what is largest on the screen, plants last.
//! [`Steps::scene`] is the scene as far as it is known, with plain boxes for furniture that waits;
//! once nothing waits it is the scene of [`build_with`](super::build_with).
//!
//! Materials keep their numbers from one of these scenes to the next (the cache remembers them), so
//! a finished mesh stays the same `Arc` in all of them and a renderer uploads it once.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bidcad_doc::{Category3d, Drawing, Model3d, Shape3d};
use bidcad_geom::Vec3;

use super::context::Around;
use super::{BuildOptions, Cache, Key, Making, body, moved_bounds, walk};
use crate::components::{self, Component};
use crate::{Scene, SceneMesh};

/// How large something is on the screen, from its middle and radius in metres: any number that
/// grows with it.
pub type OnScreen<'a> = &'a dyn Fn(Vec3, f64) -> f64;

/// A scene being made. See the [module](self).
pub struct Steps {
    d: Arc<Drawing>,
    options: BuildOptions,
    /// The next one last.
    waiting: Vec<Waiting>,
    /// The one being evaluated.
    current: Option<(Waiting, Making)>,
    /// Definitions evaluated so far.
    done: usize,
}

/// A definition that has not been evaluated, wherever it stands.
pub(super) struct Waiting {
    key: Key,
    around: Around,
    rank: Rank,
    on_screen: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    /// What makes a building: without it nothing can be recognised.
    Building,
    Thing,
    Plant,
}

/// What a walk that evaluates nothing finds.
pub(super) struct Later<'a> {
    list: Vec<Waiting>,
    /// Positions in the list by hash of the key.
    known: HashMap<u64, Vec<usize>>,
    on_screen: OnScreen<'a>,
}

impl<'a> Later<'a> {
    fn new(on_screen: OnScreen<'a>) -> Later<'a> {
        Later { list: Vec::new(), known: HashMap::new(), on_screen }
    }

    /// Another object with a definition that is not in the cache. `about`: its middle and radius.
    pub fn add(&mut self, key: Key, around: &Around, m: &Model3d, about: Option<(Vec3, f64)>) {
        let on_screen = about.map_or(0.0, |(c, r)| (self.on_screen)(c, r));
        let same = self.known.entry(key.hash()).or_default();
        if let Some(w) = same.iter().find_map(|i| self.list.get(*i).filter(|w| w.key.is(&key)).map(|_| *i)).and_then(|i| self.list.get_mut(i)) {
            w.on_screen = w.on_screen.max(on_screen);
            return;
        }
        same.push(self.list.len());
        let rank = match (&m.shape, m.category) {
            (_, Category3d::Vegetation) => Rank::Plant,
            (Shape3d::Wall { .. } | Shape3d::Slab { .. } | Shape3d::Roof { .. }, _) => Rank::Building,
            (Shape3d::Component { .. } | Shape3d::Mesh { .. }, _) => Rank::Thing,
            (_, Category3d::Structure) => Rank::Building,
            _ => Rank::Thing,
        };
        self.list.push(Waiting { key, around: around.clone(), rank, on_screen });
    }
}

impl Steps {
    /// Starts on the scene of a drawing. `on_screen` puts the objects in order.
    pub fn new(d: Arc<Drawing>, options: BuildOptions, cache: &mut Cache, on_screen: OnScreen<'_>) -> (Steps, Scene) {
        cache.begin();
        cache.numbers.tidy();
        let mut s = Steps { d, options, waiting: Vec::new(), current: None, done: 0 };
        let scene = s.scene(cache, on_screen);
        (s, scene)
    }

    /// The scene with what has been evaluated; what still waits is put in order again.
    pub fn scene(&mut self, cache: &mut Cache, on_screen: OnScreen<'_>) -> Scene {
        let (mut scene, later) = walk::scene(&self.d, &self.options, cache, Some(Later::new(on_screen)));
        self.waiting = later.map(|l| l.list).unwrap_or_default();
        if let Some((c, _)) = &self.current {
            self.waiting.retain(|w| !w.key.is(&c.key));
        }
        // Equals in the order of the drawing.
        self.waiting.reverse();
        self.waiting.sort_by(|a, b| b.rank.cmp(&a.rank).then(a.on_screen.total_cmp(&b.on_screen)));
        if self.waiting.is_empty() && self.current.is_none() {
            scene.ground_openings = crate::ground::openings(&scene);
            cache.numbers.used = scene.materials.len() - scene.materials.iter().filter(|m| m.name.is_empty()).count();
            cache.sweep();
        }
        scene
    }

    /// Evaluates the next object, or a part of a large one. False when nothing waits.
    pub fn step(&mut self, cache: &mut Cache) -> bool {
        let (w, made) = match self.current.take() {
            Some((w, mut m)) => match m.step() {
                Ok(true) => {
                    self.current = Some((w, m));
                    return true;
                }
                Ok(false) => (w, Ok(m.finish())),
                Err(e) => (w, Err(e)),
            },
            None => {
                let Some(w) = self.waiting.pop() else { return false };
                match Making::new(&w.key, &w.around, &cache.joinery) {
                    Ok(m) => {
                        self.current = Some((w, m));
                        return true;
                    }
                    Err(e) => (w, Err(e)),
                }
            }
        };
        cache.keep(w.key, made);
        self.done += 1;
        true
    }

    /// Definitions evaluated since the start, and all there were to evaluate.
    pub fn progress(&self) -> (usize, usize) {
        (self.done, self.done + self.waiting.len() + usize::from(self.current.is_some()))
    }

    /// Walls, floors and roofs are missing.
    pub fn building_waits(&self) -> bool {
        self.next().is_some_and(|w| w.rank == Rank::Building)
    }

    /// Everything else is there.
    pub fn only_plants_wait(&self) -> bool {
        self.next().is_some_and(|w| w.rank == Rank::Plant)
    }

    fn next(&self) -> Option<&Waiting> {
        self.current.as_ref().map(|c| &c.0).or(self.waiting.last())
    }

    /// The drawing the scene is made from.
    pub fn drawing(&self) -> &Arc<Drawing> {
        &self.d
    }
}

/// The numbers materials have in the scenes of [`Steps`].
#[derive(Default)]
pub(super) struct Numbers {
    names: BTreeMap<String, u32>,
    colors: BTreeMap<[u8; 3], u32>,
    /// How many of them the last whole scene used.
    used: usize,
}

impl Numbers {
    fn len(&self) -> usize {
        self.names.len() + self.colors.len()
    }

    /// Starts again when most of the numbers belong to materials nobody uses any more.
    fn tidy(&mut self) {
        if self.len() > 64 && self.len() > self.used * 2 {
            *self = Numbers::default();
        }
    }

    pub fn name(&mut self, name: &str) -> u32 {
        let next = self.len() as u32;
        *self.names.entry(name.to_owned()).or_insert(next)
    }

    pub fn color(&mut self, c: [u8; 3]) -> u32 {
        let next = self.len() as u32;
        *self.colors.entry(c).or_insert(next)
    }
}

/// Lowest and highest corner that a component of the library will have, about, in metres.
/// `k`: metres per unit of its lengths.
pub(super) fn size(shape: &Shape3d, k: f64) -> Option<(Vec3, Vec3)> {
    let Shape3d::Component { id, params } = shape else { return None };
    let c = components::find(id)?;
    let get = |n: &str| {
        let v = params.get(n).map_or_else(|| c.default(n), |v| Some(if Component::is_length(n) { v * k } else { *v }))?;
        (v.is_finite() && v > 0.0 && v < 1e4).then_some(v)
    };
    // The long part of a corner sofa has a length of its own.
    let (w, d, h) = (get("w")?, get("d")?.max(get("chaise").unwrap_or(0.0)), get("h")?);
    let hangs = matches!(
        c.id,
        "lamp.downlight"
            | "lamp.pendant"
            | "lamp.chandelier"
            | "lamp.linear"
            | "lamp.ceiling"
            | "diffuser.supply"
            | "grille.return"
            | "fan.exhaust"
            | "smoke.alarm"
            | "pool"
            | "kitchen.sink"
    );
    let (low, high) = if hangs { (-h, 0.0) } else { (0.0, h) };
    Some((Vec3::new(-w / 2.0, 0.0, low), Vec3::new(w / 2.0, d, high)))
}

/// Whether a box is a fair picture of an object while it waits. Plants, canopies, lamps and
/// fences would hide what they do not hide in the end.
pub(super) fn boxy(m: &Model3d) -> bool {
    let solid = matches!(m.category, Category3d::Furniture | Category3d::Appliance | Category3d::Fixture | Category3d::Vehicle);
    solid && matches!(&m.shape, Shape3d::Component { id, .. } if !matches!(id.as_str(), "umbrella" | "shower"))
}

/// A plain box in the renderer's default material.
pub(super) fn plain_box((lo, hi): (Vec3, Vec3)) -> SceneMesh {
    let mut m = SceneMesh::default();
    let v = Vec3::new;
    let size = hi - lo;
    // Each face from its normal and two directions along it, counter-clockwise from outside.
    let (x, y, z) = (v(size.x, 0.0, 0.0), v(0.0, size.y, 0.0), v(0.0, 0.0, size.z));
    for (n, at, a, b) in [
        (v(1.0, 0.0, 0.0), lo + x, y, z),
        (v(-1.0, 0.0, 0.0), lo, z, y),
        (v(0.0, 1.0, 0.0), lo + y, z, x),
        (v(0.0, -1.0, 0.0), lo, x, z),
        (v(0.0, 0.0, 1.0), lo + z, x, y),
        (v(0.0, 0.0, -1.0), lo, y, x),
    ] {
        let first = m.positions.len() as u32;
        for (p, uv) in
            [(at, [0.0, 0.0]), (at + a, [a.len() as f32, 0.0]), (at + a + b, [a.len() as f32, b.len() as f32]), (at + b, [0.0, b.len() as f32])]
        {
            m.positions.push([p.x as f32, p.y as f32, p.z as f32]);
            m.normals.push([n.x as f32, n.y as f32, n.z as f32]);
            m.uvs.push(uv);
        }
        m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 7), (1, 6), (2, 5), (3, 4)] {
        if let (Some(a), Some(b)) = (m.positions.get(a), m.positions.get(b)) {
            m.edges.push([*a, *b]);
        }
    }
    m
}

/// The place of an object that waits: corners in the scene, and middle and radius.
pub(super) fn about(size: (Vec3, Vec3), world: &bidcad_geom::Mat4) -> Option<((Vec3, Vec3), (Vec3, f64))> {
    let f = |v: Vec3| [v.x as f32, v.y as f32, v.z as f32];
    let (a, b) = size;
    let corners: Vec<[f32; 3]> = (0..8)
        .map(|i| f(Vec3::new(if i & 1 == 0 { a.x } else { b.x }, if i & 2 == 0 { a.y } else { b.y }, if i & 4 == 0 { a.z } else { b.z })))
        .collect();
    let bounds = moved_bounds(&corners, world)?;
    Some((bounds, ((bounds.0 + bounds.1) * 0.5, (bounds.1 - bounds.0).len() / 2.0)))
}

/// Bounds of a scene with one more object in it.
pub(super) fn grow(bounds: &mut Option<(Vec3, Vec3)>, b: (Vec3, Vec3)) {
    *bounds = Some(bounds.map_or(b, |a| body::join(a, b)));
}
