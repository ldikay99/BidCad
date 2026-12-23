//! The tools every component is made with.
//!
//! A [`Kit`] collects parts. Choose the part with [`Kit::mat`], then add shapes to it: blocks with
//! a small bevel, cushions, turned shapes, tubes and skins through rings of points. Shapes take
//! any size: one that has no thickness left (a gap wider than its door) is simply left out, so
//! objects can be made much smaller than usual without special cases. Everything but leaves is a
//! closed solid; solids of one object may run into each other.
//!
//! What opens is drawn closed, inside [`Kit::hang`]: such parts go with the movers they are given
//! ([`Kit::mover`]), and what can only be seen when one of them is open is left out as long as they
//! are all closed ([`Hold::inside`]).
//!
//! A bevel is one flat strip. The crease angle of the parts is a little above 45 degrees, so the
//! strip is shaded as a rounding between its two faces.

use std::f64::consts::{PI, TAU};

use bidcad_doc::LightKind;
use bidcad_geom::{Mat4, Vec3};
use bidcad_mesh::TriMesh;

use super::build::{Built, BuiltLight, BuiltPart, BuiltPiece, Wanted};
use crate::moving::{Mover, MoverKind, Step, Tie, settle};

/// From and to along one axis, metres.
pub type Span = [f64; 2];
/// Points around a section, counter-clockwise seen from the end of the skin.
pub type Ring = Vec<Vec3>;

/// Bevels and tubes with 8 sides are smooth, corners are not.
const CREASE: f64 = 0.9;
/// For cushions, bark and other surfaces without edges.
const SOFT: f64 = 1.35;
/// Thinner things are left out.
const THIN: f64 = 2e-5;
/// Points closer than this are one.
const SAME: f64 = 1e-9;

pub const WARM: [f32; 3] = [1.0, 0.8, 0.58];
pub const NEUTRAL: [f32; 3] = [1.0, 0.91, 0.79];

/// What a lamp gives: watts of light, and its colour from warm (0) to neutral white (1).
#[derive(Clone, Copy, Debug)]
pub struct Glow {
    pub power: f64,
    pub white: f64,
    pub on: bool,
}

impl Glow {
    pub fn warm(power: f64) -> Glow {
        Glow { power, white: 0.0, on: true }
    }
    /// As far as its switch is on.
    pub fn switched(self, h: Hold) -> Glow {
        Glow { power: self.power * h.share, on: h.share > 0.0, ..self }
    }
    /// One of `n` equal bulbs.
    pub fn share(self, n: f64) -> Glow {
        Glow { power: self.power / n, ..self }
    }
    pub fn color(self) -> [f32; 3] {
        let t = self.white.clamp(0.0, 1.0) as f32;
        std::array::from_fn(|i| WARM[i] + (NEUTRAL[i] - WARM[i]) * t)
    }
    /// Of its bulb.
    pub fn material(self) -> &'static str {
        match (self.on, self.white > 0.5) {
            (false, _) => "ceramic",
            (true, true) => "lamp.neutral",
            (true, false) => "lamp.warm",
        }
    }
    /// Of its shade, which glows with it.
    pub fn shade(self) -> &'static str {
        if self.on { "lamp.shade" } else { "fabric.cream" }
    }
}

pub fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
/// A span around its middle.
pub fn mid(center: f64, size: f64) -> Span {
    [center - size * 0.5, center + size * 0.5]
}
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
/// 0 before `a`, 1 after `b`, smooth between.
pub fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// How many pieces of about `size` fit in `length`: between `least` and `most`.
pub fn count(length: f64, size: f64, least: usize, most: usize) -> usize {
    let n = (length / size).round();
    if n.is_finite() && n > 0.0 { (n.min(1e6) as usize).clamp(least, most) } else { least }
}
/// The middles of `n` equal pieces of a span, and the size of a piece.
pub fn split([a, b]: Span, n: usize) -> (impl Iterator<Item = f64> + Clone, f64) {
    let step = (b - a) / n.max(1) as f64;
    ((0..n).map(move |i| a + step * (i as f64 + 0.5)), step)
}
/// `n` positions from the first to the last end of a span (its middle for one).
pub fn spread([a, b]: Span, n: usize) -> impl Iterator<Item = f64> + Clone {
    (0..n).map(move |i| if n == 1 { (a + b) * 0.5 } else { lerp(a, b, i as f64 / (n - 1) as f64) })
}

// ---------------------------------------------------------------- transforms (angles in degrees)

pub fn tr(x: f64, y: f64, z: f64) -> Mat4 {
    Mat4 { m: [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]] }
}
pub fn scale(x: f64, y: f64, z: f64) -> Mat4 {
    Mat4 { m: [[x, 0.0, 0.0, 0.0], [0.0, y, 0.0, 0.0], [0.0, 0.0, z, 0.0], [0.0, 0.0, 0.0, 1.0]] }
}
/// Y towards Z: a sheet lying on the floor stands up and faces -Y at 90.
pub fn rx(a: f64) -> Mat4 {
    let (s, c) = a.to_radians().sin_cos();
    Mat4 { m: [[1.0, 0.0, 0.0, 0.0], [0.0, c, -s, 0.0], [0.0, s, c, 0.0], [0.0, 0.0, 0.0, 1.0]] }
}
/// Z towards X.
pub fn ry(a: f64) -> Mat4 {
    let (s, c) = a.to_radians().sin_cos();
    Mat4 { m: [[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]] }
}
/// Counter-clockwise seen from above.
pub fn rz(a: f64) -> Mat4 {
    let (s, c) = a.to_radians().sin_cos();
    Mat4 { m: [[c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] }
}

// ---------------------------------------------------------------- numbers that look random

/// The same numbers for the same seed on every platform.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: f64) -> Rng {
        let mut r = Rng((seed.to_bits() ^ 0x9e37_79b9_7f4a_7c15) | 1);
        for _ in 0..4 {
            r.next();
        }
        r
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// Evenly spread from `a` to `b`.
    pub fn f(&mut self, a: f64, b: f64) -> f64 {
        lerp(a, b, (self.next() >> 12) as f64 / (1u64 << 52) as f64)
    }
    /// One of the items.
    pub fn pick<T: Copy>(&mut self, items: &[T], other: T) -> T {
        let i = self.f(0.0, items.len() as f64) as usize;
        items.get(i).copied().unwrap_or(other)
    }
}

// ---------------------------------------------------------------- rings

/// Rectangle with rounded corners of `steps` pieces each (0 radius: the same points on each
/// other, so it can be joined to a rounded one).
pub fn rect(x: Span, y: Span, z: f64, radius: f64, steps: usize) -> Ring {
    let r = radius.min((x[1] - x[0]) * 0.5).min((y[1] - y[0]) * 0.5).max(0.0);
    let steps = steps.max(1);
    let mut out = Vec::with_capacity(4 * (steps + 1));
    for (cx, cy, from) in [(x[1] - r, y[0] + r, -90.0), (x[1] - r, y[1] - r, 0.0), (x[0] + r, y[1] - r, 90.0), (x[0] + r, y[0] + r, 180.0f64)] {
        for i in 0..=steps {
            let (s, c) = (from + 90.0 * i as f64 / steps as f64).to_radians().sin_cos();
            out.push(v(cx + r * c, cy + r * s, z));
        }
    }
    out
}

/// Ellipse, or with an exponent `e` above 2 something between an ellipse and a rectangle.
pub fn oval(cx: f64, cy: f64, z: f64, rx: f64, ry: f64, e: f64, n: usize) -> Ring {
    egg(cx, cy, z, rx, [ry, ry], e, n)
}
/// An oval that reaches `ry[0]` towards -Y and `ry[1]` towards +Y.
pub fn egg(cx: f64, cy: f64, z: f64, rx: f64, ry: Span, e: f64, n: usize) -> Ring {
    let n = n.max(3);
    (0..n)
        .map(|i| {
            let (s, c) = (TAU * i as f64 / n as f64).sin_cos();
            let p = |x: f64| if e == 2.0 { x } else { x.signum() * x.abs().powf(2.0 / e) };
            v(cx + rx * p(c), cy + p(s) * if s < 0.0 { ry[0] } else { ry[1] }, z)
        })
        .collect()
}
pub fn circle(cx: f64, cy: f64, z: f64, r: f64, n: usize) -> Ring {
    egg(cx, cy, z, r, [r, r], 2.0, n)
}
/// The two sides of a line in the XY plane, `t` apart: the section of a curved panel.
pub fn ribbon(line: &[(f64, f64)], t: f64, z: f64) -> Ring {
    let n = line.len();
    let at = |i: usize| line.get(i.min(n.saturating_sub(1))).copied().unwrap_or_default();
    let side = |i: usize, s: f64| {
        let ((ax, ay), (x, y), (bx, by)) = (at(i.saturating_sub(1)), at(i), at(i + 1));
        let (dx, dy) = (bx - ax, by - ay);
        let l = dx.hypot(dy).max(SAME);
        v(x + dy / l * s, y - dx / l * s, z)
    };
    (0..n).map(|i| side(i, t * 0.5)).chain((0..n).rev().map(|i| side(i, -t * 0.5))).collect()
}
/// A path with its corners rounded.
pub fn bend(path: &[Vec3], radius: f64) -> Vec<Vec3> {
    const STEPS: usize = 6;
    let mut out = Vec::with_capacity(path.len() * STEPS);
    out.extend(path.first());
    for w in path.windows(3) {
        let [a, p, b] = w else { continue };
        let (la, lb) = ((*a - *p).len(), (*b - *p).len());
        let q = radius.min(la * 0.49).min(lb * 0.49);
        let (u, w) = (*p + (*a - *p) * (q / la.max(SAME)), *p + (*b - *p) * (q / lb.max(SAME)));
        for i in 0..=STEPS {
            let t = i as f64 / STEPS as f64;
            out.push(u * ((1.0 - t) * (1.0 - t)) + *p * (2.0 * t * (1.0 - t)) + w * (t * t));
        }
    }
    out.extend(path.last().filter(|_| path.len() > 1));
    out
}

// ---------------------------------------------------------------- the kit

pub struct Kit {
    parts: Vec<BuiltPart>,
    lights: Vec<BuiltLight>,
    movers: Vec<Mover>,
    pieces: Vec<BuiltPiece>,
    /// The piece that shapes belong to now.
    piece: Option<usize>,
    wanted: Wanted,
    current: usize,
    frame: Mat4,
}

/// Something that opens, for who makes the object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub n: u32,
    pub share: f64,
    /// What is behind it is to be seen: it is open, or somebody is about to open it.
    pub inside: bool,
}

impl Kit {
    pub fn new(wanted: Wanted) -> Kit {
        Kit { parts: Vec::new(), lights: Vec::new(), movers: Vec::new(), pieces: Vec::new(), piece: None, wanted, current: 0, frame: Mat4::IDENTITY }
    }

    /// Something that opens, slides or is switched.
    pub fn mover(&mut self, name: &'static str, kind: MoverKind, tie: Tie) -> Hold {
        self.mover_of(name, kind, tie, 0)
    }
    /// [`Kit::mover`] in a group of its own: movers that take turns do so within their group.
    pub fn mover_of(&mut self, name: &'static str, kind: MoverKind, tie: Tie, of: u32) -> Hold {
        let n = self.movers.len();
        let share = self.wanted.of(n, kind).unwrap_or(kind.usual());
        self.movers.push(Mover { name, kind, of, low: 0.0, share, tie, ready: true });
        settle(&mut self.movers);
        let share = self.movers.last().map_or(0.0, |m| m.share);
        let inside = share != 0.0 || self.wanted.inside;
        if let Some(m) = self.movers.last_mut() {
            m.ready = kind == MoverKind::Curtain || (inside && !kind.is_switch());
        }
        Hold { n: n as u32, share, inside }
    }

    /// Shapes added by `f` move with these steps, given in the current frame; they are drawn where
    /// they are when closed. The part has to be chosen again after it.
    pub fn hang(&mut self, steps: Vec<Step>, f: impl FnOnce(&mut Kit)) {
        self.pieces.push(BuiltPiece { steps, place: self.frame });
        self.piece = Some(self.pieces.len() - 1);
        f(self);
        self.piece = None;
    }

    /// What can be opened so far.
    pub fn movers(self) -> Vec<Mover> {
        self.movers
    }

    /// The part that the following shapes belong to.
    pub fn mat(&mut self, name: &'static str, material: &'static str) {
        self.select(name, material, CREASE);
    }
    /// Like [`Kit::mat`] for a part without edges.
    pub fn mat_soft(&mut self, name: &'static str, material: &'static str) {
        self.select(name, material, SOFT);
    }
    fn select(&mut self, name: &'static str, material: &'static str, crease: f64) {
        let piece = self.piece;
        self.current = self.parts.iter().position(|p| p.name == name && p.piece == piece).unwrap_or_else(|| {
            self.parts.push(BuiltPart { name, material, mesh: TriMesh::new(), crease, piece });
            self.parts.len() - 1
        });
    }

    /// Shapes added by `f` are moved: the last transform applies first.
    pub fn at(&mut self, moves: &[Mat4], f: impl FnOnce(&mut Kit)) {
        let before = self.frame;
        self.frame = moves.iter().fold(before, |m, t| m.mul(t));
        f(self);
        self.frame = before;
    }

    /// Shapes added by `shapes` are drawn at rest and carried to where `f` puts their points, before
    /// the frame applies.
    pub fn moved(&mut self, f: &dyn Fn(Vec3) -> Vec3, shapes: impl FnOnce(&mut Kit)) {
        let known: Vec<[usize; 2]> = self.parts.iter().map(|p| [p.mesh.points.len(), p.mesh.tris.len()]).collect();
        let frame = std::mem::replace(&mut self.frame, Mat4::IDENTITY);
        shapes(self);
        self.frame = frame;
        let [x, y, z] = std::array::from_fn(|c| v(frame.m[0][c], frame.m[1][c], frame.m[2][c]));
        for (i, p) in self.parts.iter_mut().enumerate() {
            let [points, tris] = known.get(i).copied().unwrap_or_default();
            p.mesh.points.iter_mut().skip(points).for_each(|p| *p = frame.apply(f(*p)));
            if x.cross(y).dot(z) < 0.0 {
                p.mesh.tris.iter_mut().skip(tris).for_each(|t| t.swap(1, 2));
            }
        }
    }

    /// Triangles as they are, in the current frame. `solid`: closed, to be turned the right way
    /// round if needed.
    pub fn add(&mut self, points: &[Vec3], tris: impl Iterator<Item = [u32; 3]>, solid: bool) {
        let Some(part) = self.parts.get_mut(self.current) else { return };
        let mesh = &mut part.mesh;
        let (first, start) = (mesh.points.len() as u32, mesh.tris.len());
        mesh.points.extend(points.iter().map(|p| self.frame.apply(*p)));
        mesh.tris.extend(tris.filter(|[a, b, c]| a != b && b != c && a != c).map(|t| t.map(|i| i + first)));
        mesh.part.resize(mesh.tris.len(), 0);
        if !solid {
            return;
        }
        let at = |i: u32| mesh.points.get(i as usize).copied().unwrap_or_default();
        let o = at(first);
        let new = mesh.tris.get(start..).unwrap_or_default();
        // The largest triangle comes first: textures are laid out from there, so a tabletop has one
        // straight grain and its rounded edges follow it.
        let area = |[a, b, c]: &[u32; 3]| (at(*b) - at(*a)).cross(at(*c) - at(*a)).len();
        let largest = new.iter().enumerate().max_by(|x, y| area(x.1).total_cmp(&area(y.1))).map_or(0, |x| x.0);
        let volume: f64 = new.iter().map(|[a, b, c]| (at(*a) - o).dot((at(*b) - o).cross(at(*c) - o))).sum();
        if new.len() > 1 {
            mesh.tris.swap(start, start + largest);
        }
        if volume < 0.0 {
            mesh.tris.iter_mut().skip(start).for_each(|t| t.swap(1, 2));
        }
    }

    /// The solid through rings with the same number of points. Both ends are closed, or the last
    /// ring is joined to the first when `looped`. Points of a ring that coincide are one point.
    pub fn skin(&mut self, rings: &[Ring], looped: bool) {
        let n = rings.iter().map(Vec::len).min().unwrap_or(0);
        if n < 3 || rings.len() < 2 {
            return;
        }
        let mut points: Vec<Vec3> = Vec::with_capacity(rings.len() * n);
        let mut ids: Vec<Vec<u32>> = Vec::with_capacity(rings.len());
        for r in rings {
            let mut id: Vec<u32> = Vec::with_capacity(n + 1);
            let first = points.len() as u32;
            for (i, p) in r.iter().take(n).enumerate() {
                let same = |q: Option<&Vec3>| q.is_some_and(|q| (*q - *p).len() < SAME);
                if i > 0 && same(points.last()) {
                    id.push(points.len() as u32 - 1);
                } else if i + 1 == n && same(points.get(first as usize)) {
                    id.push(first);
                } else {
                    id.push(points.len() as u32);
                    points.push(*p);
                }
            }
            id.push(first);
            ids.push(id);
        }
        let mut tris: Vec<[u32; 3]> = Vec::with_capacity(rings.len() * n * 2);
        let mut band = |a: &[u32], b: &[u32]| {
            for (a, b) in a.windows(2).zip(b.windows(2)) {
                if let ([a0, a1], [b0, b1]) = (a, b) {
                    tris.extend([[*a0, *a1, *b1], [*a0, *b1, *b0]]);
                }
            }
        };
        ids.windows(2).for_each(|w| {
            if let [a, b] = w {
                band(a, b);
            }
        });
        if let (Some(a), Some(b)) = (ids.first(), ids.last()) {
            if looped {
                band(b, a);
            } else {
                cap(a, n, true, &mut tris);
                cap(b, n, false, &mut tris);
            }
        }
        self.add(&points, tris.into_iter(), true);
    }

    /// Block with beveled edges.
    pub fn block(&mut self, x: Span, y: Span, z: Span, bevel: f64) {
        self.slab(x, y, z, bevel, bevel, 1, 1);
    }

    /// Slab with corners of radius `corner` seen from above and edges rounded by `edge`, in the
    /// given numbers of pieces.
    pub fn slab(&mut self, x: Span, y: Span, z: Span, corner: f64, edge: f64, corner_steps: usize, edge_steps: usize) {
        let least = (x[1] - x[0]).min(y[1] - y[0]).min(z[1] - z[0]);
        if least < THIN {
            return;
        }
        let e = edge.clamp(0.0, least * 0.4);
        let steps = if e > 0.0 { edge_steps.max(1) } else { 0 };
        let ring = |z: f64, inset: f64| {
            let c = (corner.max(e) - inset).max(0.0);
            rect([x[0] + inset, x[1] - inset], [y[0] + inset, y[1] - inset], z, c, corner_steps)
        };
        let mut rings = Vec::with_capacity(2 * steps + 2);
        let quarter = |i: usize| (PI * 0.5 * i as f64 / steps.max(1) as f64).sin_cos();
        rings.extend((0..=steps).map(|i| ring(z[0] + e * (1.0 - quarter(i).1), e * (1.0 - quarter(i).0))));
        rings.extend((0..=steps).rev().map(|i| ring(z[1] - e * (1.0 - quarter(i).1), e * (1.0 - quarter(i).0))));
        self.skin(&rings, false);
    }

    /// Slab with an opening through it (a worktop around a basin), both with rounded corners.
    pub fn frame(&mut self, x: Span, y: Span, z: Span, hole_x: Span, hole_y: Span, corner: f64, bevel: f64) {
        const STEPS: usize = 4;
        let room =
            [hole_x[0] - x[0], x[1] - hole_x[1], hole_y[0] - y[0], y[1] - hole_y[1], hole_x[1] - hole_x[0], hole_y[1] - hole_y[0], z[1] - z[0]];
        if room.into_iter().fold(f64::MAX, f64::min) < THIN {
            return self.block(x, y, z, bevel);
        }
        let b = bevel.min(room.into_iter().fold(f64::MAX, f64::min) * 0.4);
        let out = |z, i: f64| rect([x[0] + i, x[1] - i], [y[0] + i, y[1] - i], z, b - i, STEPS);
        let hole = |z, i: f64| rect([hole_x[0] - i, hole_x[1] + i], [hole_y[0] - i, hole_y[1] + i], z, corner + i, STEPS);
        self.skin(&[out(z[0], b), out(z[0] + b, 0.0), out(z[1] - b, 0.0), out(z[1], b), hole(z[1], b), hole(z[1] - b, 0.0), hole(z[0], 0.0)], true);
    }

    /// Cushion: edges rounded by `radius`, the two large faces swelling by `puff` in the middle.
    /// It fills the spans exactly.
    pub fn soft(&mut self, x: Span, y: Span, z: Span, radius: f64, puff: f64) {
        self.soft_by(x, y, z, radius, puff, 5, &|p| p);
    }
    /// [`Kit::soft`] with its large faces in `n` x `n` pieces, bent by `f`.
    pub fn soft_by(&mut self, x: Span, y: Span, z: Span, radius: f64, puff: f64, n: usize, f: &dyn Fn(Vec3) -> Vec3) {
        let size = [x[1] - x[0], y[1] - y[0], z[1] - z[0]];
        let least = size.into_iter().fold(f64::MAX, f64::min);
        if least < THIN {
            return;
        }
        let thin = size.iter().position(|s| *s == least).unwrap_or(2);
        let puff = puff.clamp(0.0, least * 0.3);
        let inner = |i: usize, s: Span| if i == thin { [s[0] + puff, s[1] - puff] } else { s };
        let spans = [inner(0, x), inner(1, y), inner(2, z)];
        let r = radius.min((least - 2.0 * puff) * 0.49);
        // Lines through the rounding at equal angles seen from the corner's centre.
        let k = if r > 0.02 { 3usize } else { 2 };
        let lines = |[a, b]: Span, n: usize| {
            let turn = |i: usize| r - r * (PI * 0.25 * (k - i) as f64 / k as f64).tan();
            let mut l: Vec<f64> = (0..k).map(|i| a + turn(i)).collect();
            l.extend(spread([a + r, b - r], n + 1));
            l.extend((0..k).rev().map(|i| b - turn(i)));
            l
        };
        let pieces = |i: usize| if i == thin { 1 } else { n };
        let ax = [lines(spans[0], pieces(0)), lines(spans[1], pieces(1)), lines(spans[2], pieces(2))];
        let [nx, ny, nz] = [ax[0].len(), ax[1].len(), ax[2].len()];
        let mut ids = vec![u32::MAX; nx * ny * nz];
        let mut points: Vec<Vec3> = Vec::new();
        let mut tris: Vec<[u32; 3]> = Vec::new();
        let mut id = |i: usize, j: usize, l: usize| {
            let Some(slot) = ids.get_mut(i + nx * (j + ny * l)) else { return 0 };
            if *slot == u32::MAX {
                *slot = points.len() as u32;
                let line = |a: &[f64], i: usize| a.get(i).copied().unwrap_or(0.0);
                let q = [line(&ax[0], i), line(&ax[1], j), line(&ax[2], l)];
                let core: [f64; 3] = std::array::from_fn(|a| q[a].clamp(spans[a][0] + r, spans[a][1] - r));
                let out = v(q[0] - core[0], q[1] - core[1], q[2] - core[2]);
                let out = out * (r / out.len().max(SAME));
                let mut p = [core[0] + out.x, core[1] + out.y, core[2] + out.z];
                let (mut swell, mut side) = (puff, 0.0);
                for a in 0..3 {
                    let u = ((p[a] - spans[a][0]) / (spans[a][1] - spans[a][0]) * 2.0 - 1.0).clamp(-1.0, 1.0);
                    if a == thin { side = u.signum() } else { swell *= 1.0 - u * u }
                }
                p[thin] += side * swell;
                points.push(f(v(p[0], p[1], p[2])));
            }
            *slot
        };
        let mut quad = |a: u32, b: u32, c: u32, d: u32| tris.extend([[a, b, c], [a, c, d]]);
        for (i, j) in (1..nx).flat_map(|i| (1..ny).map(move |j| (i, j))) {
            quad(id(i - 1, j - 1, nz - 1), id(i, j - 1, nz - 1), id(i, j, nz - 1), id(i - 1, j, nz - 1));
            quad(id(i - 1, j - 1, 0), id(i - 1, j, 0), id(i, j, 0), id(i, j - 1, 0));
        }
        for (i, l) in (1..nx).flat_map(|i| (1..nz).map(move |l| (i, l))) {
            quad(id(i - 1, 0, l - 1), id(i, 0, l - 1), id(i, 0, l), id(i - 1, 0, l));
            quad(id(i - 1, ny - 1, l - 1), id(i - 1, ny - 1, l), id(i, ny - 1, l), id(i, ny - 1, l - 1));
        }
        for (j, l) in (1..ny).flat_map(|j| (1..nz).map(move |l| (j, l))) {
            quad(id(nx - 1, j - 1, l - 1), id(nx - 1, j, l - 1), id(nx - 1, j, l), id(nx - 1, j - 1, l));
            quad(id(0, j - 1, l - 1), id(0, j - 1, l), id(0, j, l), id(0, j, l - 1));
        }
        self.add(&points, tris.into_iter(), true);
    }

    /// Scatter cushion lying on its middle at the origin: `t` thick there, thin at the seam.
    pub fn pillow(&mut self, w: f64, l: f64, t: f64) {
        const N: usize = 12;
        let along = |i: usize| (PI * (i as f64 / N as f64 - 0.5)).sin();
        let mut points = Vec::with_capacity((N + 1) * (N + 1) * 2);
        for side in [1.0, -1.0] {
            for (a, b) in (0..=N).flat_map(|i| (0..=N).map(move |j| (along(i), along(j)))) {
                let q = ((1.0 - a.powi(4)) * (1.0 - b.powi(4))).max(0.0).powf(0.42);
                let crease = 1.0 + 0.05 * (9.0 * a + 4.0 * b).sin();
                points.push(v(a * w * 0.5 * (1.0 - 0.06 * b * b), b * l * 0.5 * (1.0 - 0.06 * a * a), side * t * 0.476 * q * crease));
            }
        }
        // The two sides share the points of the seam.
        let id = |side: usize, i: usize, j: usize| {
            let rim = i == 0 || j == 0 || i == N || j == N;
            (if rim { 0 } else { side * (N + 1) * (N + 1) } + i * (N + 1) + j) as u32
        };
        let tris = (0..2).flat_map(|s| (0..N * N).map(move |k| (s, k / N, k % N))).flat_map(|(s, i, j)| {
            let [a, b, c, d] = [id(s, i, j), id(s, i + 1, j), id(s, i + 1, j + 1), id(s, i, j + 1)];
            if s == 0 { [[a, b, c], [a, c, d]] } else { [[a, c, b], [a, d, c]] }
        });
        self.add(&points, tris, true);
    }

    /// Shape turned around the vertical through (x, y). The profile, (radius, height), runs from
    /// the bottom to the top; for a bowl it goes on down the inside.
    pub fn lathe(&mut self, x: f64, y: f64, profile: &[(f64, f64)], sides: usize) {
        let rings: Vec<Ring> = profile.iter().map(|(r, z)| circle(x, y, *z, r.max(0.0), sides)).collect();
        self.skin(&rings, false);
    }
    /// [`Kit::lathe`] through a smooth curve along the profile; points given twice stay corners.
    pub fn turned(&mut self, x: f64, y: f64, profile: &[(f64, f64)], sides: usize) {
        const STEPS: usize = 4;
        let at = |i: usize| profile.get(i.min(profile.len().saturating_sub(1))).copied().unwrap_or_default();
        let mut line = Vec::with_capacity(profile.len() * STEPS);
        for i in 0..profile.len().saturating_sub(1) {
            let (a, b, c, d) = (at(i.saturating_sub(1)), at(i), at(i + 1), at(i + 2));
            if b == c {
                continue;
            }
            for k in 0..STEPS {
                let t = k as f64 / STEPS as f64;
                // Catmull-Rom.
                let f = |a: f64, b: f64, c: f64, d: f64| b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
                line.push((f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1)));
            }
        }
        line.extend(profile.last());
        self.lathe(x, y, &line, sides);
    }
    /// Upright cylinder with beveled ends.
    pub fn cylinder(&mut self, x: f64, y: f64, z: Span, r: f64, bevel: f64, sides: usize) {
        let h = z[1] - z[0];
        if r < THIN || h < THIN {
            return;
        }
        let b = bevel.min(r * 0.5).min(h * 0.4);
        if b > 0.0 {
            self.lathe(x, y, &[(r - b, z[0]), (r, z[0] + b), (r, z[1] - b), (r - b, z[1])], sides);
        } else {
            self.lathe(x, y, &[(r, z[0]), (r, z[1])], sides);
        }
    }
    /// Turned ring: the profile is a closed line.
    pub fn hoop(&mut self, x: f64, y: f64, profile: &[(f64, f64)], sides: usize) {
        let rings: Vec<Ring> = profile.iter().map(|(r, z)| circle(x, y, *z, r.max(0.0), sides)).collect();
        self.skin(&rings, true);
    }

    /// Round bar along a path, `r` thick from its axis.
    pub fn tube(&mut self, path: &[Vec3], r: f64, sides: usize) {
        let line: Vec<(Vec3, f64)> = path.iter().map(|p| (*p, r)).collect();
        self.limb(&line, sides, 1.0);
    }
    /// Round bar with rounded corners.
    pub fn pipe(&mut self, path: &[Vec3], r: f64, corner: f64) {
        self.tube(&bend(path, corner), r, 8);
    }
    /// Bar whose radius changes along the path. `flat` squeezes it vertically (for a path that
    /// runs level) or from back to front (for an upright one).
    pub fn limb(&mut self, line: &[(Vec3, f64)], sides: usize, flat: f64) {
        self.skin(&tube_rings(line, sides, flat, false), false);
    }
    /// Closed round bar.
    pub fn band(&mut self, path: &[Vec3], r: f64, sides: usize) {
        let line: Vec<(Vec3, f64)> = path.iter().map(|p| (*p, r)).collect();
        self.skin(&tube_rings(&line, sides, 1.0, true), true);
    }
    /// Straight square leg from `top` to `foot`, thinner at the foot.
    pub fn leg(&mut self, top: Vec3, foot: Vec3, top_size: f64, foot_size: f64) {
        let ring = |p: Vec3, s: f64| rect(mid(p.x, s), mid(p.y, s), p.z, s * 0.2, 1);
        self.skin(&[ring(foot, foot_size), ring(top, top_size)], false);
    }

    /// Leaf from `base` along `tip`, folded along its rib and bending down by `droop`: `n` x 4
    /// open triangles, or 2 for `n` = 1.
    pub fn leaf(&mut self, base: Vec3, along: Vec3, width: f64, droop: f64, n: usize) {
        let l = along.len();
        if l < THIN {
            return;
        }
        let dir = along * (1.0 / l);
        let side = dir.cross(Vec3::Z);
        let side = if side.len() < 1e-6 { v(1.0, 0.0, 0.0) } else { side.normalized() } * (width * 0.5);
        let fold = side.cross(dir) * 0.35;
        if n <= 1 {
            let (m, tip) = (base + along * 0.45, base + along - Vec3::Z * droop);
            self.add(&[base, m + side + fold, tip, m - side + fold], [[0, 1, 2], [0, 2, 3]].into_iter(), false);
            return;
        }
        let mut points = Vec::with_capacity(3 * n + 3);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let half = (PI * t.powf(0.75)).sin().max(0.0).powf(0.8);
            let c = base + along * t - Vec3::Z * (droop * t * t);
            points.extend([c + (side + fold) * half, c, c + (fold - side) * half]);
        }
        let row = |i: usize| (i as u32 - 1) * 3;
        let tris = (1..=n).flat_map(|i| {
            let (a, b) = (row(i), row(i) + 3);
            [[a, b, b + 1], [a, b + 1, a + 1], [a + 1, b + 1, b + 2], [a + 1, b + 2, a + 2]]
        });
        // At both ends the three points are one.
        let last = 3 * n as u32;
        let one = move |i: u32| {
            if i < 3 {
                1
            } else if i >= last {
                last + 1
            } else {
                i
            }
        };
        self.add(&points, tris.map(move |t| t.map(one)), false);
    }

    fn light(&mut self, kind: LightKind, p: Vec3, power: f64, color: [f32; 3], size: Span, angle: f64, blend: f64) {
        self.lights.push(BuiltLight { kind, transform: self.frame.mul(&tr(p.x, p.y, p.z)), power, color, size, angle, blend });
    }
    /// Light in all directions from a small ball.
    pub fn bulb(&mut self, p: Vec3, r: f64, power: f64, color: [f32; 3]) {
        self.light(LightKind::Point, p, power, color, [r, r], 0.0, 0.0);
    }
    /// Light downwards in a cone, `angle` degrees from side to side.
    pub fn spot(&mut self, p: Vec3, r: f64, angle: f64, power: f64, color: [f32; 3]) {
        self.light(LightKind::Spot, p, power, color, [r, r], angle.to_radians(), 0.5);
    }
    /// Light downwards from a rectangle.
    pub fn panel(&mut self, p: Vec3, size: Span, power: f64, color: [f32; 3]) {
        self.light(LightKind::Area, p, power, color, size, 0.0, 0.0);
    }

    /// Lowest and highest corner so far.
    pub fn bounds(&self) -> Option<[Span; 3]> {
        let mut b: Option<[Span; 3]> = None;
        for p in self.parts.iter().flat_map(|p| &p.mesh.points) {
            let p = [p.x, p.y, p.z];
            let b = b.get_or_insert([[p[0]; 2], [p[1]; 2], [p[2]; 2]]);
            for (s, x) in b.iter_mut().zip(p) {
                *s = [s[0].min(x), s[1].max(x)];
            }
        }
        b
    }

    /// Squeezes what sticks out of the given space back into it, and with `fill` also stretches
    /// what is smaller (plants grow freely and are fitted afterwards).
    pub fn fit(&mut self, space: [Span; 3], fill: bool) {
        let Some(b) = self.bounds() else { return };
        let map: [(f64, f64); 3] = std::array::from_fn(|a| {
            let (s, b) = (space[a], b[a]);
            let inside = b[0] >= s[0] - SAME && b[1] <= s[1] + SAME;
            let (to, from) = if fill { (s, b) } else { ([s[0].max(b[0]), s[1].min(b[1])], b) };
            if (inside && !fill) || from[1] - from[0] < SAME || to[1] < to[0] {
                return (1.0, (s[0] - b[0]).max(0.0) - (b[1] - s[1]).max(0.0));
            }
            let k = (to[1] - to[0]) / (from[1] - from[0]);
            (k, to[0] - from[0] * k)
        });
        if map.iter().all(|m| *m == (1.0, 0.0)) {
            return;
        }
        for p in self.parts.iter_mut().flat_map(|p| &mut p.mesh.points) {
            *p = v(p.x * map[0].0 + map[0].1, p.y * map[1].0 + map[1].1, p.z * map[2].0 + map[2].1);
        }
        for l in &mut self.lights {
            for (row, (k, d)) in l.transform.m.iter_mut().zip(map) {
                row[3] = row[3] * k + d;
            }
        }
        for p in &mut self.pieces {
            for (row, (k, d)) in p.place.m.iter_mut().zip(map) {
                row.iter_mut().for_each(|v| *v *= k);
                row[3] += d;
            }
        }
    }

    /// The parts that have something in them.
    pub fn finish(mut self) -> Built {
        self.parts.retain(|p| !p.mesh.is_empty());
        Built { parts: self.parts, lights: self.lights, movers: self.movers, pieces: self.pieces }
    }
}

/// Closes a ring of `n` points with a strip between its two halves: right for every convex ring
/// and for ribbons.
fn cap(ring: &[u32], n: usize, under: bool, tris: &mut Vec<[u32; 3]>) {
    let at = |i: usize| ring.get(i).copied().unwrap_or(0);
    let (mut a, mut b) = (0, n - 1);
    while b - a > 1 {
        for t in [[at(a), at(a + 1), at(b)], [at(a + 1), at(b - 1), at(b)]] {
            tris.push(if under { [t[0], t[2], t[1]] } else { t });
        }
        (a, b) = (a + 1, b - 1);
    }
}

fn tube_rings(line: &[(Vec3, f64)], sides: usize, flat: f64, closed: bool) -> Vec<Ring> {
    let n = line.len();
    let at = |i: usize| line.get(i % n.max(1)).map_or(Vec3::ZERO, |p| p.0);
    let dir = |i: usize| (at(i + 1) - at(i)).normalized();
    let mut up = Vec3::ZERO;
    line.iter()
        .enumerate()
        .map(|(i, (p, r))| {
            let (before, after) = match (closed, i) {
                (true, _) => (dir(i + n - 1), dir(i)),
                (_, 0) => (dir(0), dir(0)),
                _ if i + 1 == n => (dir(i - 1), dir(i - 1)),
                _ => (dir(i - 1), dir(i)),
            };
            let d = (before + after).normalized();
            if i == 0 {
                let z = if d.z.abs() > 0.99 { v(0.0, 1.0, 0.0) } else { Vec3::Z };
                up = z;
            }
            up = (up - d * d.dot(up)).normalized();
            let right = d.cross(up) * -1.0;
            // The section is cut across the joint: wider there by the same share.
            let cut = 1.0 / before.dot(d).clamp(0.5, 1.0);
            let bent = (after - before).normalized();
            circle(0.0, 0.0, 0.0, *r, sides)
                .iter()
                .map(|c| {
                    let o = right * c.x + up * (c.y * flat);
                    *p + o + bent * (bent.dot(o) * (cut - 1.0))
                })
                .collect()
        })
        .collect()
}
