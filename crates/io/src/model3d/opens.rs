//! Things that open in exported files: every leaf, sash, drawer and lid is an object of its own. Its
//! origin is on its hinge, and it is closed when it is not turned or moved, so that whoever opens the
//! file in another program can go on from there. What a tour opens moves in the animation of the
//! tour.

use std::collections::HashMap;
use std::sync::Arc;

use bidcad_doc::Handle;
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::moving::{Mover, MoverKind, Piece, Way};
use bidcad_scene::tour::Tracks;
use bidcad_scene::{Node, Scene, SceneMesh, Shared};
use serde_json::{Value, json};

use super::{NormalMap, columns, fits_node, is_finite, mirrors, tours, vec3};

/// Positions of a moving part in a second.
const RATE: f64 = 30.0;
/// Most positions of one part.
const MAX_KEYS: f64 = 60_000.0;

/// A part of an object that opens.
pub(super) struct Part {
    /// Its mesh in [`Opened::scene`]: closed, around its hinge.
    pub mesh: u32,
    /// Where its hinge is in the object.
    pin: Vec3,
    piece: Piece,
    /// The number of the piece in its object: a leaf that folds is two of them.
    nth: usize,
    movers: Shared<Mover>,
}

/// A scene whose objects are taken apart.
pub(super) struct Opened {
    /// The objects first, and then all their parts, for whoever looks at where meshes are used.
    pub scene: Scene,
    pub objects: usize,
    /// The parts by the number of the mesh of their object.
    parts: HashMap<u32, Vec<Part>>,
}

/// A node that only moves, turns and grows, as glTF wants what is animated.
pub(super) struct Place {
    pub at: [f32; 3],
    pub turn: [f32; 4],
    pub size: [f32; 3],
}

impl Place {
    fn of(m: &Mat4) -> Option<Place> {
        if !is_finite(m) || !fits_node(m) || mirrors(m) {
            return None;
        }
        let size = columns(m).map(Vec3::len);
        let mut r = *m;
        for row in r.m.iter_mut().take(3) {
            row.iter_mut().zip(size).for_each(|(v, s)| *v /= s);
        }
        let at = [m.m[0][3], m.m[1][3], m.m[2][3]].map(|v| v as f32);
        Some(Place { at, turn: tours::turn(&r).map(|v| v as f32), size: size.map(|v| v as f32) })
    }

    /// What a node says of it.
    pub fn put(&self, node: &mut serde_json::Map<String, Value>) {
        node.insert("translation".into(), json!(self.at));
        if self.turns() {
            node.insert("rotation".into(), json!(self.turn));
        }
        if self.grows() {
            node.insert("scale".into(), json!(self.size));
        }
    }

    fn turns(&self) -> bool {
        self.turn.iter().take(3).any(|v| v.abs() > 1e-6)
    }

    fn grows(&self) -> bool {
        self.size.iter().any(|v| (v - 1.0).abs() > 1e-6)
    }
}

fn shift(by: Vec3) -> Mat4 {
    let mut m = Mat4::IDENTITY;
    (m.m[0][3], m.m[1][3], m.m[2][3]) = (by.x, by.y, by.z);
    m
}

fn moved(mesh: &SceneMesh, m: &Mat4) -> SceneMesh {
    let turn = NormalMap::new(m);
    SceneMesh {
        positions: mesh.positions.iter().map(|p| m.apply(vec3(*p))).map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect(),
        normals: mesh.normals.iter().map(|n| turn.apply(*n)).collect(),
        // Drawn by the program that reads the file.
        edges: Shared::default(),
        pieces: Shared::default(),
        ..mesh.clone()
    }
}

/// The scene with its moving parts as meshes of their own; `None` when nothing in it opens.
pub(super) fn apart(scene: &Scene) -> Option<Opened> {
    if scene.meshes.iter().all(|m| m.pieces.is_empty()) {
        return None;
    }
    // A placement that no node can have stays in the points of its mesh, and that in one piece.
    let mut whole = vec![false; scene.meshes.len()];
    for n in scene.nodes.iter().filter(|n| !fits_node(&n.transform)) {
        whole.iter_mut().skip(n.mesh as usize).take(1).for_each(|w| *w = true);
    }
    let mut out = Opened { scene: scene.clone(), objects: scene.nodes.len(), parts: HashMap::new() };
    for (i, m) in scene.meshes.iter().enumerate().filter(|(i, _)| whole.get(*i) == Some(&false)) {
        let Some(a) = m.apart() else { continue };
        let (drawn, closed) = (m.drawn(), vec![0.0; m.movers.len()]);
        let mut parts = Vec::with_capacity(a.pieces.len());
        for (k, mesh) in a.pieces {
            let Some(piece) = m.pieces.get(k).cloned() else { continue };
            let pin = piece.pivot().map(|p| p.0).filter(|p| p.is_finite()).unwrap_or(Vec3::ZERO);
            let mesh = moved(&mesh, &shift(-pin).mul(&piece.motion(&drawn, &closed)));
            parts.push(Part { mesh: out.scene.meshes.len() as u32, pin, piece, nth: k, movers: m.movers.clone() });
            out.scene.meshes.push(Arc::new(mesh));
        }
        if let Some(rest) = out.scene.meshes.get_mut(i) {
            *rest = Arc::new(a.rest);
        }
        out.parts.insert(i as u32, parts);
    }
    for n in &scene.nodes {
        for p in out.parts.get(&n.mesh).into_iter().flatten() {
            out.scene.nodes.push(Node { mesh: p.mesh, ..n.clone() });
        }
    }
    Some(out)
}

impl Opened {
    pub fn parts(&self, mesh: u32) -> &[Part] {
        self.parts.get(&mesh).map_or(&[], Vec::as_slice)
    }
}

impl Part {
    /// Where it is in its object with these shares.
    fn place(&self, shares: &[f64]) -> Option<Place> {
        Place::of(&self.piece.motion(&vec![0.0; self.movers.len()], shares).mul(&shift(self.pin)))
    }

    /// As it is drawn.
    pub fn drawn(&self) -> Option<Place> {
        self.place(&self.movers.iter().map(|m| m.share).collect::<Vec<_>>())
    }

    fn mover(&self) -> Option<(usize, &Mover)> {
        let i = self.piece.mover()? as usize;
        Some((i, self.movers.get(i)?))
    }

    pub fn name(&self) -> &'static str {
        self.mover().map(|m| m.1.name).filter(|n| !n.is_empty()).unwrap_or("part")
    }

    /// How it moves, for programs and people who read the file: lengths in metres, angles in degrees,
    /// all of it in the coordinates of the object.
    pub fn json(&self) -> Value {
        let along = |v: Vec3| {
            let q = self.piece.place.apply(v) - self.piece.place.apply(Vec3::ZERO);
            [q.x, q.y, q.z].map(|v| (v * 1e6).round() / 1e6)
        };
        let steps: Vec<Value> = self
            .piece
            .steps
            .iter()
            .map(|s| {
                let mut v = match s.way {
                    Way::Turn { axis, from, to, .. } => {
                        json!({ "way": "turns", "axis": along(axis), "degrees": [from.to_degrees(), to.to_degrees()] })
                    }
                    Way::Slide { by } => json!({ "way": "slides", "by": along(by) }),
                    Way::Fold { from, to, .. } => json!({ "way": "folds", "degrees": [from.to_degrees(), to.to_degrees()] }),
                    Way::Track(t) => json!({ "way": "rolls", "metres": t.lift }),
                    Way::Gather { axis, left, .. } => json!({ "way": "gathers", "axis": along(axis), "left": left }),
                };
                if let Some(o) = v.as_object_mut() {
                    o.insert("part".into(), json!(s.mover));
                }
                v
            })
            .collect();
        let Some((i, m)) = self.mover() else { return json!({ "piece": self.nth, "moves": steps }) };
        let kind = match m.kind {
            MoverKind::Leaf => "leaf",
            MoverKind::Sash => "sash",
            MoverKind::Drawer => "drawer",
            MoverKind::Lid => "lid",
            MoverKind::Curtain => "curtain",
            MoverKind::Lamp => "lamp",
            MoverKind::Screen => "screen",
        };
        json!({ "part": i, "piece": self.nth, "kind": kind, "share": m.share, "lowest": m.low, "moves": steps })
    }
}

/// How a part moves in a tour.
pub(super) struct Course {
    pub times: Vec<f32>,
    pub places: Vec<[f32; 3]>,
    /// Empty when it never turns, or never grows.
    pub turns: Vec<[f32; 4]>,
    pub sizes: Vec<[f32; 3]>,
}

impl Course {
    /// `None` when the tour leaves it where it is.
    pub fn new(p: &Part, object: Handle, tracks: &Tracks, end: f64) -> Option<Course> {
        let (from, to) = tracks.span(object)?;
        let (from, to) = (from.clamp(0.0, end), to.clamp(0.0, end));
        let count = ((to - from) * RATE).ceil().clamp(1.0, MAX_KEYS) as usize;
        let mut out = Course { times: Vec::new(), places: Vec::new(), turns: Vec::new(), sizes: Vec::new() };
        let mut last = [0.0f32; 4];
        let mut all: Vec<Place> = Vec::with_capacity(count + 1);
        for i in 0..=count {
            let time = from + (to - from) * i as f64 / count as f64;
            if out.times.last().is_some_and(|l| time as f32 <= *l) {
                continue;
            }
            let mut q = p.place(&tracks.shares(object, &p.movers, time)?)?;
            // A turn and its opposite are the same: programs go the short way between equal signs.
            if q.turn.iter().zip(&last).map(|(a, b)| a * b).sum::<f32>() < 0.0 {
                q.turn = q.turn.map(|v| -v);
            }
            last = q.turn;
            out.times.push(time as f32);
            all.push(q);
        }
        out.places = all.iter().map(|q| q.at).collect();
        if all.iter().any(Place::turns) {
            out.turns = all.iter().map(|q| q.turn).collect();
        }
        if all.iter().any(Place::grows) {
            out.sizes = all.iter().map(|q| q.size).collect();
        }
        Some(out)
    }
}
