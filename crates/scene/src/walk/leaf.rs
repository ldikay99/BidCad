//! Door leaves: which triangles of a wall are one, and how it moves.

use std::f64::consts::FRAC_PI_2;

use bidcad_doc::{Drawing, EntityKind, Handle, OpeningKind, Shape3d};
use bidcad_geom::{Mat4, Vec3};

use crate::build::mat;
use crate::tour::Door;
use crate::{MeshPart, Node, SceneMesh};

/// Open this far a leaf is out of the way.
const OPEN: f64 = 0.75;
/// Lever handles stand this far off a leaf, metres.
const LEVER: f64 = 0.07;

/// How a leaf moves, in the coordinates of its opening: x along the wall from its start, y from
/// the middle of the wall to its left, z up.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Move {
    /// About an upright line, by so much when it is all open.
    Swing(Vec3, f64),
    Shift(f64),
    /// Rolled up under the lintel at that height.
    Roll(f64),
}

/// A leaf of a door that is not open in the drawing.
#[derive(Clone, Debug)]
pub struct Leaf {
    pub wall: Handle,
    /// Number of its door in [`super::doors`].
    pub door: usize,
    place: Mat4,
    back: Mat4,
    moves: Move,
    /// How open it is drawn.
    pub rest: f64,
    /// Where it is when closed.
    lo: Vec3,
    hi: Vec3,
    /// A pane of a glass slider: its frame has the name of the frame around it.
    pane: bool,
}

/// All leaves that are in the way of somebody who walks.
pub fn leaves(d: &Drawing, doors: &[Door]) -> Vec<Leaf> {
    let mut out = Vec::new();
    for (i, door) in doors.iter().enumerate() {
        let Some(EntityKind::Model3d(m)) = d.entity(door.wall).map(|e| &e.kind) else { continue };
        let Shape3d::Wall { openings, .. } = &m.shape else { continue };
        let Some(o) = openings.get(door.index) else { continue };
        let rest = if o.open.is_finite() { o.open.clamp(0.0, 1.0) } else { 0.0 };
        if rest >= OPEN {
            continue;
        }
        let x = door.along.to3(0.0);
        // The left of the path, also in a mirrored wall.
        let y = door.along.perp().to3(0.0) * if mat::det(&m.placement) < 0.0 { -1.0 } else { 1.0 };
        let place = mat::basis(x, y, Vec3::Z, door.at - x * (door.width / 2.0));
        let Some(back) = mat::inverse(&place) else { continue };
        let (w, h, t) = (door.width, door.height, door.thickness);
        let side = if o.swing_right { -1.0 } else { 1.0 };
        let mut add = |moves: Move, x: (f64, f64), y: (f64, f64), top: f64, pane: bool| {
            let (lo, hi) = (Vec3::new(x.0, y.0.min(y.1), -0.05), Vec3::new(x.1, y.0.max(y.1), top));
            out.push(Leaf { wall: door.wall, door: i, place, back, moves, rest, lo, hi, pane });
        };
        let jamb = 0.032f64.min(w * 0.1).min(h * 0.05);
        let thick = (-t / 2.0 - LEVER, t / 2.0 + LEVER);
        match door.kind {
            OpeningKind::Door | OpeningKind::DoubleDoor => {
                let double = door.kind == OpeningKind::DoubleDoor;
                let halves = if double { vec![(0.0, w / 2.0, false), (w / 2.0, w, true)] } else { vec![(0.0, w, o.hinge_end)] };
                for (a, b, end) in halves {
                    let pin = Vec3::new(if end { w - jamb } else { jamb }, side * t / 2.0, 0.0);
                    add(Move::Swing(pin, FRAC_PI_2 * side * if end { -1.0 } else { 1.0 }), (a, b), thick, h + 0.05, false);
                }
            }
            OpeningKind::SlidingDoor => {
                let far = (w - 2.0 * jamb - 0.03).max(0.0) * if o.hinge_end { 1.0 } else { -1.0 };
                add(Move::Shift(far), (-0.05, w + 0.05), thick, h + 0.05, false);
            }
            OpeningKind::GarageDoor => {
                // Drawn partly open it goes round a bend and on under the ceiling.
                let (deep, over) = if rest > 0.0 { (h + 0.5, 2.0) } else { (0.0, 0.1) };
                add(Move::Roll(h + 0.02), (-0.1, w + 0.1), (0.0, side * (t / 2.0 + 0.12 + deep)), h + over, false);
            }
            OpeningKind::GlassSlider => {
                let depth = 0.13f64.min(t * 0.95);
                let j = 0.045f64.min(w * 0.05).min(h * 0.06);
                let n = if o.panels > 0 { o.panels } else { ((w / 1.3).round() as u32).max(2) }.clamp(1, 40);
                let count = f64::from(n);
                let clear = w - 2.0 * j;
                let stile = 0.06f64.min(clear / count * 0.2);
                let each = (clear + stile * (count - 1.0)) / count;
                for i in 0..n {
                    let half = n / 2;
                    let (to, moving) = if n > 2 && n.is_multiple_of(2) {
                        if i < half { (-1.0, (half - 1 - i).is_multiple_of(2)) } else { (1.0, (i - half).is_multiple_of(2)) }
                    } else if o.hinge_end {
                        (1.0, (n - 1 - i) % 2 == 1)
                    } else {
                        (-1.0, i % 2 == 1)
                    };
                    if !moving {
                        continue;
                    }
                    let a = j + (each - stile) * f64::from(i);
                    // Its own track, without the frame around both.
                    let track = (side * depth * 0.04 - side * 0.001, side * depth * 0.44 + side * 0.001);
                    add(Move::Shift(to * (each - stile)), (a - 0.002, a + each + 0.002), track, h, true);
                }
            }
            _ => {}
        }
    }
    out
}

impl Leaf {
    fn at(&self, open: f64) -> Mat4 {
        match self.moves {
            Move::Swing(pin, turn) => mat::turn_z(turn * open, pin),
            Move::Shift(far) => mat::translate(Vec3::new(far * open, 0.0, 0.0)),
            Move::Roll(top) => {
                let k = (1.0 - open * 0.96).max(0.04);
                mat::translate(Vec3::new(0.0, 0.0, top * (1.0 - k))).mul(&mat::scale(Vec3::new(1.0, 1.0, k)))
            }
        }
    }

    /// How the leaf goes from where it is drawn to where it is when `open` (0 to 1).
    pub fn motion(&self, open: f64) -> Mat4 {
        let open = if open.is_finite() { open.clamp(0.0, 1.0) } else { self.rest };
        let closed = mat::inverse(&self.at(self.rest)).unwrap_or(mat::translate(Vec3::ZERO));
        self.place.mul(&self.at(open)).mul(&closed).mul(&self.back)
    }

    /// Whether a part of the wall with this name may be of a leaf.
    fn named(&self, part: &str) -> bool {
        match part {
            "leaf" => !self.pane,
            "handle" => true,
            "frame" | "glass" => self.pane,
            _ => false,
        }
    }

    /// Whether a point of the scene is in it, as it is drawn.
    fn holds(&self, back: &Mat4, p: Vec3, handle: bool) -> bool {
        let q = back.apply(p);
        let more = if handle && self.pane { LEVER } else { 0.0 };
        (self.lo.x - 1e-3..=self.hi.x + 1e-3).contains(&q.x)
            && (self.lo.y - more - 1e-4..=self.hi.y + more + 1e-4).contains(&q.y)
            && (self.lo.z..=self.hi.z).contains(&q.z)
    }

    /// From the scene to the closed leaf.
    fn closed(&self) -> Mat4 {
        mat::inverse(&self.at(self.rest)).unwrap_or(mat::translate(Vec3::ZERO)).mul(&self.back)
    }
}

/// The leaf each triangle of a wall belongs to, by the triangles' order (`None`: to the wall).
fn sorted(node: &Node, mesh: &SceneMesh, own: &[&Leaf]) -> Vec<Option<usize>> {
    let point = |i: u32| mesh.positions.get(i as usize).map(|p| node.transform.apply(vec(*p)));
    let closed: Vec<Mat4> = own.iter().map(|l| l.closed()).collect();
    let mut out = vec![None; mesh.indices.len() / 3];
    for part in &mesh.parts {
        let may: Vec<usize> = own.iter().enumerate().filter(|(_, l)| l.named(&part.name)).map(|(i, _)| i).collect();
        if may.is_empty() {
            continue;
        }
        let handle = part.name == "handle";
        let first = part.start as usize / 3;
        for n in first..first + part.count as usize / 3 {
            let Some([a, b, c]) =
                mesh.indices.get(n * 3..n * 3 + 3).and_then(|t| Some([point(*t.first()?)?, point(*t.get(1)?)?, point(*t.get(2)?)?]))
            else {
                continue;
            };
            let leaf =
                may.iter().copied().find(|i| own.get(*i).zip(closed.get(*i)).is_some_and(|(l, m)| [a, b, c].iter().all(|p| l.holds(m, *p, handle))));
            if let Some(o) = out.get_mut(n) {
                *o = leaf;
            }
        }
    }
    out
}

fn vec(p: [f32; 3]) -> Vec3 {
    let [x, y, z] = p.map(f64::from);
    Vec3::new(x, y, z)
}

/// Triangles of a node without the leaves that open by themselves.
pub(super) fn without(node: &Node, mesh: &SceneMesh, leaves: &[Leaf]) -> Vec<[u32; 3]> {
    let own: Vec<&Leaf> = leaves.iter().filter(|l| l.wall == node.handle).collect();
    let all = mesh.indices.as_chunks::<3>().0;
    if own.is_empty() {
        return all.to_vec();
    }
    all.iter().zip(sorted(node, mesh, &own)).filter(|(_, l)| l.is_none()).map(|(t, _)| *t).collect()
}

/// A wall taken apart.
pub struct Split {
    pub wall: SceneMesh,
    /// Each leaf that has triangles, by its number in the list given.
    pub leaves: Vec<(usize, SceneMesh)>,
}

/// Takes the leaves out of the mesh of a wall, so that they can move. `None` without any.
pub fn split(node: &Node, mesh: &SceneMesh, leaves: &[Leaf]) -> Option<Split> {
    let own: Vec<(usize, &Leaf)> = leaves.iter().enumerate().filter(|(_, l)| l.wall == node.handle).collect();
    let list: Vec<&Leaf> = own.iter().map(|l| l.1).collect();
    let of = sorted(node, mesh, &list);
    if of.iter().all(Option::is_none) {
        return None;
    }
    // Lines have no part: they go with the leaf they lie in.
    let closed: Vec<Mat4> = list.iter().map(|l| l.closed()).collect();
    let line = |e: &[[f32; 3]; 2]| {
        let ends = e.map(|p| node.transform.apply(vec(p)));
        list.iter().zip(&closed).position(|(l, m)| {
            // Not those of the frame the leaf closes against.
            let thin = 0.001;
            ends.iter().all(|p| {
                let q = m.apply(*p);
                l.holds(m, *p, false)
                    && q.x > l.lo.x + 0.033 * f64::from(u8::from(!l.pane)) - thin
                    && q.x < l.hi.x - 0.033 * f64::from(u8::from(!l.pane)) + thin
            })
        })
    };
    let edges: Vec<Option<usize>> = mesh.edges.iter().map(line).collect();
    let take = |which: Option<usize>| {
        let mut m =
            SceneMesh { edges: mesh.edges.iter().zip(&edges).filter(|(_, l)| **l == which).map(|(e, _)| *e).collect(), ..SceneMesh::default() };
        let mut index = vec![u32::MAX; mesh.positions.len()];
        for part in &mesh.parts {
            let start = m.indices.len() as u32;
            let first = part.start as usize / 3;
            for n in first..first + part.count as usize / 3 {
                if of.get(n).copied().flatten() != which {
                    continue;
                }
                for i in mesh.indices.get(n * 3..n * 3 + 3).unwrap_or(&[]) {
                    let Some(to) = index.get_mut(*i as usize) else { continue };
                    if *to == u32::MAX {
                        let i = *i as usize;
                        let (Some(p), Some(q), Some(uv)) = (mesh.positions.get(i), mesh.normals.get(i), mesh.uvs.get(i)) else { continue };
                        *to = m.positions.len() as u32;
                        m.positions.push(*p);
                        m.normals.push(*q);
                        m.uvs.push(*uv);
                    }
                    m.indices.push(*to);
                }
            }
            let count = m.indices.len() as u32 - start;
            if count > 0 {
                m.parts.push(MeshPart { name: part.name.clone(), start, count, material: part.material });
            }
        }
        m
    };
    let moved = own.iter().enumerate().map(|(k, (i, _))| (*i, take(Some(k)))).filter(|(_, m)| !m.indices.is_empty()).collect();
    Some(Split { wall: take(None), leaves: moved })
}
