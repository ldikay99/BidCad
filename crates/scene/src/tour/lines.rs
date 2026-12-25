//! The plan of a model as lines of light, for the beginning of a film in which it is built.
//!
//! [`draw_plan`] adds them to a scene as objects of their own, with the handle and the category of
//! what they stand for; the drawing knows nothing of them. Each straight piece is a unit ribbon of
//! its own place, so that [`Assembly`](super::Assembly) can draw it out and let it fade by a matrix
//! alone. It finds them by the name of their part, in a scene that came through a file too.

use std::collections::HashMap;
use std::sync::Arc;

use bidcad_doc::{Category3d, Drawing, EntityKind, EntityStore, Handle, MAX_BLOCK_DEPTH, Material3d};
use bidcad_geom::{Mat4, Vec2, Vec3};

use super::assembly::{Floors, boxes};
use crate::build::walk::insert_matrix;
use crate::{MeshPart, Node, PlanPen, PlanSymbols, Scene, SceneMesh};

/// Name of the part of a line, that no part of the drawing has.
const MARK: &str = "\u{1}line of the plan";
/// Straight pieces at most, the longest lines first.
const MOST: usize = 12_000;
/// Copies of blocks that are looked into.
const COPIES: usize = 20_000;
/// Shorter pieces are left out, and lines of small things, metres.
const SHORTEST: f64 = 0.03;
const SMALL: f64 = 0.15;
/// A piece this much out of line begins a new one, radians.
const BENT: f64 = 0.009;
/// Over people's heads: not part of the plan, metres.
const HUNG: f64 = 1.7;
/// Light that is as bright as white where the picture is [three stops](Material3d) darker.
const STRENGTH: f32 = 5.0;
/// What is built, what leads through it, furniture, plants, water and paths: linear red, green, blue and share of it.
const INKS: [[f32; 4]; 5] =
    [[1.0, 0.66, 0.34, 1.0], [1.0, 0.36, 0.07, 1.0], [0.10, 0.24, 0.55, 0.8], [0.06, 0.50, 0.20, 0.8], [0.12, 0.55, 1.0, 1.0]];

fn ink(c: Category3d) -> usize {
    use Category3d as C;
    match c {
        C::Door | C::Window => 1,
        C::Furniture | C::Fixture | C::Appliance | C::Lighting | C::Decoration | C::Vehicle => 2,
        C::Vegetation => 3,
        C::Site => 4,
        _ => 0,
    }
}

/// A line of light in a scene.
pub(super) fn is_line(scene: &Scene, n: &Node) -> bool {
    scene.meshes.get(n.mesh as usize).and_then(|m| m.parts.first()).is_some_and(|p| p.name == MARK)
}

/// A straight piece of a line in a scene.
#[derive(Clone, Copy, Debug)]
pub(super) struct Piece {
    pub node: usize,
    pub from: Vec2,
    pub to: Vec2,
    pub wide: f64,
}

impl Piece {
    pub fn new(node: usize, n: &Node) -> Piece {
        let at = |x: f64, y: f64| n.transform.apply(Vec3::new(x, y, 0.0)).xy();
        let from = at(0.0, 0.0);
        Piece { node, from, to: at(1.0, 0.0), wide: from.dist(at(0.0, 1.0)) }
    }
}

struct Line {
    points: Vec<Vec2>,
    long: f64,
    ink: usize,
    category: Category3d,
    handle: Handle,
}

/// Straight pieces instead of many short ones.
fn simple(points: impl Iterator<Item = Vec2>) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::new();
    let mut way = 0.0;
    let mut end = None;
    for p in points {
        end = Some(p);
        let Some(last) = out.last().copied() else {
            out.push(p);
            continue;
        };
        if last.dist(p) < SHORTEST {
            continue;
        }
        let to = (p - last).angle();
        let turned = (to - way).sin().atan2((to - way).cos()).abs();
        if out.len() > 1 && turned < BENT {
            out.pop();
        } else {
            way = to;
        }
        out.push(p);
    }
    // A closed line stays closed.
    if let (Some(e), Some(last)) = (end, out.last_mut()) {
        *last = e;
    }
    out
}

struct Collect<'a> {
    d: &'a Drawing,
    symbols: PlanSymbols<'a>,
    /// Lowest point of each object of the scene.
    feet: HashMap<Handle, f64>,
    floors: &'a Floors,
    out: Vec<Line>,
    copies: usize,
}

impl Collect<'_> {
    /// `at`: from the space to the scene, drawing units.
    fn space(&mut self, store: &EntityStore, at: &Mat4, own: Option<Handle>, depth: usize) {
        for e in store.iter() {
            let handle = own.unwrap_or(e.handle);
            // Not there: hidden, or without a shape.
            let Some(foot) = self.feet.get(&handle).copied() else { continue };
            let off = self.d.layer(&e.common.layer).is_some_and(|l| l.frozen || !l.visible() && !matches!(e.kind, EntityKind::Insert(_)));
            if depth > 0 && (off || !e.common.visible) {
                continue;
            }
            match &e.kind {
                EntityKind::Model3d(m) => {
                    let flat = matches!(m.category, Category3d::Roof | Category3d::Ceiling | Category3d::Electrical);
                    if flat || foot - self.floors.under(foot).0 > HUNG {
                        continue;
                    }
                    let symbol = self.symbols.symbol(m, Some(store));
                    if symbol.screen_only {
                        continue;
                    }
                    let k = self.symbols.unit();
                    for l in symbol.lines.iter().filter(|l| l.pen != PlanPen::Dashed) {
                        let points = simple(l.points.iter().map(|p| at.apply(p.to3(0.0)).xy() * k).filter(|p| p.is_finite()));
                        let long: f64 = points.windows(2).map(|w| if let [a, b] = w { a.dist(*b) } else { 0.0 }).sum();
                        if long >= SMALL {
                            self.out.push(Line { points, long, ink: ink(m.category), category: m.category, handle });
                        }
                    }
                }
                EntityKind::Insert(i) if depth < MAX_BLOCK_DEPTH => {
                    let d = self.d;
                    let Some(block) = d.block(&i.block) else { continue };
                    for row in 0..i.rows.clamp(1, 10_000) {
                        for col in 0..i.cols.clamp(1, 10_000) {
                            self.copies += 1;
                            if self.copies > COPIES {
                                return;
                            }
                            let at = at.mul(&insert_matrix(i, block.base, col, row));
                            self.space(&block.entities, &at, Some(handle), depth + 1);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Adds the lines of the plan of a drawing to its scene, once; how many pieces they are.
pub fn draw_plan(d: &Drawing, scene: &mut Scene) -> usize {
    if scene.nodes.iter().any(|n| is_line(scene, n)) {
        return 0;
    }
    let own = boxes(scene);
    let mut feet: HashMap<Handle, f64> = HashMap::new();
    for (n, b) in scene.nodes.iter().zip(&own) {
        if let Some(b) = b {
            feet.entry(n.handle).and_modify(|z| *z = z.min(b.0.z)).or_insert(b.0.z);
        }
    }
    let floors = Floors::new(scene);
    let mut all = Collect { d, symbols: PlanSymbols::new(d), feet, floors: &floors, out: Vec::new(), copies: 0 };
    all.space(&d.model, &Mat4::IDENTITY, None, 0);
    let Collect { feet, out: mut lines, .. } = all;
    // The longest ones, in the order of the drawing.
    let mut longest: Vec<usize> = (0..lines.len()).collect();
    longest.sort_by(|a, b| {
        let of = |i: &usize| lines.get(*i).map_or(0.0, |l| l.long);
        of(b).total_cmp(&of(a))
    });
    let mut left = MOST;
    for i in longest {
        let Some(l) = lines.get_mut(i) else { continue };
        let count = l.points.len().saturating_sub(1);
        if count > left {
            l.points.clear();
        }
        left = left.saturating_sub(count);
    }
    let points = || lines.iter().flat_map(|l| &l.points);
    let (lo, hi) = points().fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), p| {
        (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y)))
    });
    let size = (hi.x - lo.x).max(hi.y - lo.y);
    if !(size.is_finite() && size > 0.0) {
        return 0;
    }
    // Two pixels and a half where all of it is in a picture of 1080 lines, and clear of the floor there.
    let (wide, over) = ((size / 380.0).clamp(0.012, 0.8), (size / 1200.0).clamp(0.03, 0.4));
    let first = (scene.meshes.len() as u32, scene.materials.len() as u32);
    for (i, c) in INKS.iter().enumerate() {
        let [r, g, b, share] = *c;
        scene.materials.push(Material3d {
            name: format!("{MARK} {i}"),
            color: [0.0; 3],
            emission: [r, g, b],
            emission_strength: STRENGTH * share,
            ..Material3d::default()
        });
        scene.meshes.push(Arc::new(ribbon(first.1 + i as u32)));
    }
    let layers: HashMap<Handle, String> = scene.nodes.iter().map(|n| (n.handle, n.layer.clone())).collect();
    let before = scene.nodes.len();
    for l in &lines {
        let foot = feet.get(&l.handle).copied().unwrap_or(0.0);
        let z = floors.under(foot).1 + over;
        for w in l.points.windows(2) {
            let [a, b] = w else { continue };
            let (d, long) = ((*b - *a).normalized(), a.dist(*b) + wide);
            if long <= wide {
                continue;
            }
            let from = *a - d * (wide / 2.0);
            scene.nodes.push(Node {
                name: String::new(),
                handle: l.handle,
                layer: layers.get(&l.handle).cloned().unwrap_or_default(),
                category: l.category,
                mesh: first.0 + l.ink as u32,
                transform: Mat4 {
                    m: [[d.x * long, -d.y * wide, 0.0, from.x], [d.y * long, d.x * wide, 0.0, from.y], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]],
                },
            });
        }
    }
    scene.nodes.len() - before
}

/// From 0 to 1 along x, as wide as 1 along y, seen from above.
fn ribbon(material: u32) -> SceneMesh {
    SceneMesh {
        positions: vec![[0.0, -0.5, 0.0], [1.0, -0.5, 0.0], [1.0, 0.5, 0.0], [0.0, 0.5, 0.0]].into(),
        normals: vec![[0.0, 0.0, 1.0]; 4].into(),
        uvs: vec![[0.0; 2]; 4].into(),
        indices: vec![0, 1, 2, 0, 2, 3].into(),
        parts: vec![MeshPart { name: MARK.into(), start: 0, count: 6, material }],
        ..SceneMesh::default()
    }
}

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;
