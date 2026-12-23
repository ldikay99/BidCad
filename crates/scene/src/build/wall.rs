//! Walls: their pieces, openings and joints, cut as one closed solid.

use std::sync::Arc;

use bidcad_doc::{Opening3d, OpeningKind, Shape3d, WallSide};
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_mesh::{Op, TriMesh};

use super::body::{Body, Finish, Part, Uv, UvFn, make, text};
use super::cells::{Cell, Side, raise};
use super::joints::{Cap, Cut, Ends, WallLine, resolve};
use super::opening::{self, Fill};
use super::path::{Curve, length, pieces};
use super::shape::Eval;
use super::{Res, mat};

/// Most openings of one wall; the rest is left out and reported.
pub(crate) const MAX_OPENINGS: usize = 1000;
/// A strip of wall thinner than this beside or above an opening is not left standing.
const SLIVER: f64 = 0.001;

/// An opening where it fits, in the plan of the wall.
#[derive(Clone, Debug)]
pub(crate) struct Placed {
    /// Its number in the definition.
    pub index: usize,
    pub fill: Fill,
    /// Start of the opening in the middle of the wall, and the direction of the wall there.
    pub at: Vec2,
    pub dir: Vec2,
    pub sill: f64,
    piece: usize,
    /// Stations of its start and end on the right and left face.
    start: (f64, f64),
    end: (f64, f64),
}

impl Placed {
    /// Clear height range, as cut out of the wall.
    pub fn void(&self) -> (f64, f64) {
        (self.sill, self.sill + self.fill.h)
    }

    /// The same, going beyond the foot and the top of the wall where it reaches them.
    fn gap(&self, height: f64) -> (f64, f64) {
        let (a, b) = self.void();
        (if a <= 0.0 { -1.0 } else { a }, if b >= height { height + 1.0 } else { b })
    }
}

/// A wall laid out in its plan.
pub(crate) struct Layout {
    pub cells: Vec<Cell>,
    pub height: f64,
    pub openings: Vec<Placed>,
    pub notes: Vec<String>,
    line: WallLine,
    /// The wall without its cells, for the slower way of building it.
    ends: Ends,
}

/// The wall as the plan of its container sees it.
pub(crate) fn line(shape: &Shape3d, k: f64) -> Res<WallLine> {
    let Shape3d::Wall { path, closed, thickness, height, side, .. } = shape else { return Err("This is not a wall.".into()) };
    let t = length(*thickness, k, "thickness of the wall")?;
    let h = length(*height, k, "height of the wall")?;
    let curves = pieces(path, *closed, k)?;
    let (left, right) = match side {
        WallSide::Left => (0.0, -t),
        WallSide::Center => (t / 2.0, -t / 2.0),
        WallSide::Right => (t, 0.0),
    };
    let closed = *closed && curves.len() > 1;
    let line = WallLine { curves, closed, left, right, z: (0.0, h) };
    if line.curves.iter().any(|c| c.offset(left).is_none() || c.offset(right).is_none()) {
        return Err("A curve of the wall is too tight for its thickness.".into());
    }
    Ok(line)
}

/// A crosswise line through a piece: stations on its right and left face, and the points there.
#[derive(Clone, Copy)]
struct Station {
    r: f64,
    l: f64,
    right: Vec2,
    left: Vec2,
}

struct PieceOf<'a> {
    curve: Curve,
    right: Curve,
    left: Curve,
    caps: &'a [Cap; 2],
}

impl PieceOf<'_> {
    /// A line across the piece at a station of its path.
    fn at(&self, r: f64, l: f64) -> Station {
        let along = |c: &Curve, s: f64| c.at(s * c.len() / self.curve.len());
        Station { r, l, right: along(&self.right, r), left: along(&self.left, l) }
    }
    fn through(&self, right: Vec2, left: Vec2) -> Station {
        Station { r: self.curve.station(right), l: self.curve.station(left), right, left }
    }
    fn ends(&self) -> (Station, Station) {
        let [a, b] = self.caps;
        (self.through(a.right, a.left), self.through(b.right, b.left))
    }
    fn spread(&self) -> (f64, f64) {
        let (a, b) = self.ends();
        (a.r.max(a.l), b.r.min(b.l))
    }
}

fn piece<'a>(line: &WallLine, ends: &'a Ends, i: usize) -> Option<PieceOf<'a>> {
    let curve = *line.curves.get(i)?;
    Some(PieceOf { curve, right: curve.offset(line.right)?, left: curve.offset(line.left)?, caps: ends.caps.get(i)? })
}

pub(crate) fn layout(shape: &Shape3d, k: f64, tol: f64, ends: Option<&Ends>) -> Res<Layout> {
    let line = line(shape, k)?;
    let Shape3d::Wall { openings, .. } = shape else { return Err("This is not a wall.".into()) };
    let ends = match ends {
        Some(e) if e.caps.len() == line.curves.len() => e.clone(),
        _ => resolve(std::slice::from_ref(&line)).pop().unwrap_or_default(),
    };
    let height = line.z.1;
    let mut out = Layout { cells: Vec::new(), height, openings: Vec::new(), notes: Vec::new(), line, ends };
    out.place(openings, k);
    let mut cells = Vec::new();
    for i in 0..out.line.curves.len() {
        out.cut_piece(i, tol, &mut cells)?;
    }
    cells.extend(out.ends.extra.iter().map(|e| e.cell()));
    out.cells = cells;
    Ok(out)
}

impl Layout {
    /// Openings that a plan at a height above the base shows: those at that height, and higher
    /// and lower ones where there is no other.
    pub fn shown(&self, level: f64) -> Vec<&Placed> {
        let there = |p: &&Placed| p.sill < level && level < p.void().1;
        let mut out: Vec<&Placed> = self.openings.iter().filter(there).collect();
        for p in self.openings.iter().filter(|p| !there(p)) {
            if !out.iter().any(|q| q.piece == p.piece && q.start.0.max(p.start.0) < q.end.0.min(p.end.0) - SLIVER) {
                out.push(p);
            }
        }
        out
    }

    /// Outlines of the wall in that plan, side by side, counter-clockwise.
    pub fn plan(&self, level: f64) -> Vec<Vec<Vec2>> {
        let gaps: Vec<_> = self.openings.iter().map(|o| o.gap(self.height)).collect();
        let solid = |c: &&Cell| !c.void.iter().any(|v| (v.0 < level && level < v.1) || gaps.contains(v));
        self.cells.iter().filter(solid).map(|c| c.ring.iter().map(|r| r.0).collect()).collect()
    }

    fn place(&mut self, openings: &[Opening3d], k: f64) {
        if openings.len() > MAX_OPENINGS {
            self.notes.push(format!("The wall has {} openings; only the first {MAX_OPENINGS} are made.", openings.len()));
        }
        let mut starts = Vec::with_capacity(self.line.curves.len());
        let mut total = 0.0;
        for c in &self.line.curves {
            starts.push(total);
            total += c.len();
        }
        for (index, o) in openings.iter().take(MAX_OPENINGS).enumerate() {
            let name = if o.mark.is_empty() { format!("Opening {}", index + 1) } else { format!("Opening \"{}\"", o.mark) };
            let (w, h, at, sill) = (o.width * k, o.height * k, o.offset * k, o.sill * k);
            if !(w.is_finite() && h.is_finite() && at.is_finite() && sill.is_finite() && w > SLIVER && h > SLIVER) {
                self.notes.push(format!("{name} is left out: its sizes must be positive numbers."));
                continue;
            }
            let middle = at + w / 2.0;
            let i = starts.partition_point(|s| *s <= middle).saturating_sub(1);
            let from = starts.get(i).copied().unwrap_or(0.0);
            match self.fit(i, (at - from, w), (sill, h), o.kind == OpeningKind::Hole) {
                Some((mut p, moved)) => {
                    p.index = index;
                    p.fill = Fill::new(o, (p.fill.w, p.fill.h, self.line.left - self.line.right));
                    if moved {
                        self.notes.push(format!("{name} does not fit where it is; it was moved or made smaller to stay inside the wall."));
                    }
                    let clash = self.openings.iter().any(|q| {
                        let (a, b) = (p.void(), q.void());
                        q.piece == p.piece && q.start.0.max(p.start.0) < q.end.0.min(p.end.0) - SLIVER && a.0.max(b.0) < a.1.min(b.1) - SLIVER
                    });
                    if clash {
                        self.notes.push(format!("{name} overlaps another opening."));
                    }
                    self.openings.push(p);
                }
                None => self.notes.push(format!("{name} is left out: it is outside the wall or where another wall passes.")),
            }
        }
    }

    /// Finds room for an opening in a piece. `true` when it is not exactly where it was asked for.
    /// Joinery moves aside at a corner; a bare hole ends there.
    fn fit(&self, i: usize, (from, w): (f64, f64), (sill, h): (f64, f64), bare: bool) -> Option<(Placed, bool)> {
        let p = piece(&self.line, &self.ends, i)?;
        let (z0, z1) = (sill.max(0.0), (sill + h).min(self.height));
        let z0 = if z0 < SLIVER { 0.0 } else { z0 };
        let z1 = if z1 > self.height - SLIVER { self.height } else { z1 };
        // Stretches of the piece where nothing else is.
        let mut free = vec![p.spread()];
        for c in self.ends.cuts.iter().filter(|c| c.piece == i && c.void.0 < z1 && c.void.1 > z0) {
            let (a, b) = (p.through(c.right.0, c.left.0), p.through(c.right.1, c.left.1));
            let (lo, hi) = (a.r.min(a.l), b.r.max(b.l));
            free = free.into_iter().flat_map(|(s, t)| [(s, t.min(lo)), (s.max(hi), t)]).filter(|(s, t)| t > s).collect();
        }
        let to = from + w;
        let (s, t) = free.into_iter().max_by(|a, b| {
            let shared = |r: &(f64, f64)| to.min(r.1) - from.max(r.0);
            shared(a).total_cmp(&shared(b))
        })?;
        if z1 - z0 < SLIVER || t - s < SLIVER || from >= t || to <= s {
            return None;
        }
        // Inside the thickness of the wall that it meets there is nothing to cut.
        let edge = (self.line.left - self.line.right).max(p.spread().0).max(p.curve.len() - p.spread().1) + SLIVER;
        let (from, w) = if bare && s - from < edge && to - t < edge { (from.max(s), to.min(t) - from.max(s)) } else { (from, w) };
        let size = if w > t - s - SLIVER { t - s } else { w };
        let mut a = from.clamp(s, t - size);
        if a - s < SLIVER {
            a = s;
        } else if t - (a + size) < SLIVER {
            a = t - size;
        }
        let moved = (a - from).abs() > 0.01 || (size - w).abs() > 0.01 || (z0 - sill).abs() > 0.01 || (z1 - sill - h).abs() > 0.01;
        let mid = a + size / 2.0;
        let centre = self.line.left.midpoint(self.line.right);
        let dir = p.curve.dir(mid);
        // The jambs of an opening in a curved wall are parallel.
        let half = |c: &Curve| match (&p.curve, c) {
            (Curve::Arc { r, .. }, Curve::Arc { r: own, .. }) if size / 2.0 < own * 0.95 => r * (size / 2.0 / own).asin(),
            _ => size / 2.0,
        };
        let (r, l) = (half(&p.right), half(&p.left));
        let fill = Fill::new(&Opening3d { kind: OpeningKind::Hole, ..Opening3d::default() }, (size, z1 - z0, 0.0));
        let at = p.curve.beside(mid, centre) - dir * (size / 2.0);
        Some((Placed { index: 0, fill, at, dir, sill: z0, piece: i, start: (mid - r, mid - l), end: (mid + r, mid + l) }, moved))
    }

    fn cut_piece(&self, i: usize, tol: f64, cells: &mut Vec<Cell>) -> Res<()> {
        const TANGLED: &str = "The pieces of the wall are too short for its thickness.";
        let Some(p) = piece(&self.line, &self.ends, i) else { return Ok(()) };
        let (first, last) = p.ends();
        if last.r - first.r < 1e-6 && last.l - first.l < 1e-6 || last.r - first.r < -1e-6 || last.l - first.l < -1e-6 {
            return Err(TANGLED.into());
        }
        let mut lines: Vec<(Station, bool)> = Vec::new();
        for o in self.openings.iter().filter(|o| o.piece == i) {
            lines.push((p.at(o.start.0, o.start.1), true));
            lines.push((p.at(o.end.0, o.end.1), true));
        }
        for c in self.ends.cuts.iter().filter(|c| c.piece == i) {
            lines.push((p.through(c.right.0, c.left.0), true));
            lines.push((p.through(c.right.1, c.left.1), true));
        }
        let steps = p.curve.steps(self.line.left.abs().max(self.line.right.abs()), tol);
        for s in 1..steps {
            let s = p.curve.len() * s as f64 / steps as f64;
            lines.push((p.at(s, s), false));
        }
        lines.sort_by(|a, b| (a.0.r + a.0.l).total_cmp(&(b.0.r + b.0.l)));
        // Lines must not cross each other or the ends; one that would is moved along.
        let mut row = vec![first];
        for (s, needed) in lines {
            let Some(before) = row.last().copied() else { break };
            let ordered = s.r >= before.r && s.l >= before.l && s.r <= last.r && s.l <= last.l;
            if ordered {
                if needed || (s.r - before.r > 1e-4 && s.l - before.l > 1e-4) {
                    row.push(s);
                }
            } else if needed {
                let (r, l) = (s.r.clamp(before.r, last.r), s.l.clamp(before.l, last.l));
                let pick = |s: f64, own: f64, from: Station, face: fn(&Station) -> Vec2, at: Vec2| {
                    if s == own {
                        at
                    } else if s == from.r || s == from.l {
                        face(&from)
                    } else {
                        face(&last)
                    }
                };
                let right = pick(r, s.r, before, |s| s.right, s.right);
                let left = pick(l, s.l, before, |s| s.left, s.left);
                row.push(Station { r, l, right, left });
            }
        }
        row.push(last);
        let n = row.len();
        for (j, w) in row.windows(2).enumerate() {
            let [a, b] = w else { continue };
            let (r, l) = (a.r.midpoint(b.r), a.l.midpoint(b.l));
            let mut ring = vec![(a.right, Side::Right), (b.right, Side::Core)];
            if j + 2 == n {
                ring.extend(p.caps.get(1).into_iter().flat_map(|c| &c.mid).map(|m| (*m, Side::Core)));
            }
            ring.extend([(b.left, Side::Left), (a.left, Side::Core)]);
            if j == 0 {
                ring.extend(p.caps.first().into_iter().flat_map(|c| c.mid.iter().rev()).map(|m| (*m, Side::Core)));
            }
            let mut void: Vec<(f64, f64)> = Vec::new();
            let inside = |s: (f64, f64), e: (f64, f64)| (s.0 + s.1) < r + l && r + l < (e.0 + e.1);
            for o in self.openings.iter().filter(|o| o.piece == i && inside(o.start, o.end)) {
                void.push(o.gap(self.height));
            }
            for c in self.ends.cuts.iter().filter(|c| c.piece == i) {
                let (a, b) = (p.through(c.right.0, c.left.0), p.through(c.right.1, c.left.1));
                if inside((a.r, a.l), (b.r, b.l)) {
                    void.push(c.void);
                }
            }
            cells.push(Cell { ring, void });
        }
        Ok(())
    }

    /// The same wall made by combining solids: slower, for paths whose pieces run into each other.
    fn combined(&self, tol: f64) -> Res<TriMesh> {
        let mut parts: Vec<TriMesh> = Vec::new();
        let h = self.height;
        for (i, c) in self.line.curves.iter().enumerate() {
            let Some(p) = piece(&self.line, &self.ends, i) else { continue };
            let steps = c.steps(self.line.left.abs().max(self.line.right.abs()), tol);
            // Pieces reach half a thickness into each other at the corners of the path.
            let over = |inner: bool| if inner { (self.line.left - self.line.right) / 2.0 } else { 0.0 };
            let n = self.line.curves.len();
            let (from, to) = (-over(self.line.closed || i > 0), c.len() + over(self.line.closed || i + 1 < n));
            for s in 0..steps {
                let at = |s: usize| {
                    let s = from + (to - from) * s as f64 / steps as f64;
                    p.at(s, s)
                };
                let (a, b) = (at(s), at(s + 1));
                let ring = |z: f64| [a.right, b.right, b.left, a.left].map(|p| p.to3(z));
                parts.push(make::block(ring(0.0), ring(h)));
            }
        }
        let Some((first, rest)) = parts.split_first() else { return Err("The wall has no length.".into()) };
        let mut m = bidcad_mesh::boolean(Op::Union, first, rest).map_err(text)?;
        let mut tools: Vec<TriMesh> = Vec::new();
        for o in &self.openings {
            let (a, b) = o.void();
            let (a, b) = (if a <= 0.0 { -0.1 } else { a }, if b >= h { h + 0.1 } else { b });
            let half = o.dir.perp() * (o.fill.t / 2.0 + 0.01);
            let (s, e) = (o.at, o.at + o.dir * o.fill.w);
            let ring = |z: f64| [s - half, e - half, e + half, s + half].map(|p| p.to3(z));
            tools.push(make::block(ring(a), ring(b)));
        }
        for Cut { right, left, void, .. } in &self.ends.cuts {
            let d0 = (left.0 - right.0) * 0.05;
            let d1 = (left.1 - right.1) * 0.05;
            let ring = |z: f64| [right.0 - d0, right.1 - d1, left.1 + d1, left.0 + d0].map(|p| p.to3(z));
            tools.push(make::block(ring(void.0.max(-0.1)), ring(void.1.min(h + 0.1))));
        }
        if !tools.is_empty() {
            m = bidcad_mesh::boolean(Op::Subtract, &m, &tools).map_err(text)?;
        }
        for i in 0..m.tris.len() {
            let Some([a, b, c]) = m.triangle(i) else { continue };
            let n = mat::unit((b - a).cross(c - a));
            let q = ((a + b + c) * (1.0 / 3.0)).xy();
            let near = |d: f64, s: f64| {
                self.line.curves.iter().any(|c| {
                    let at = c.station(q);
                    at > -1.0 && at < c.len() + 1.0 && (c.lateral(q) - d).abs() < tol * 2.0 && c.dir(at).perp().dot(n.xy()) * s > 0.9
                })
            };
            let side = if n.z.abs() > 0.5 {
                Side::Core
            } else if near(self.line.left, 1.0) {
                Side::Left
            } else if near(self.line.right, -1.0) {
                Side::Right
            } else {
                Side::Core
            };
            if let Some(p) = m.part.get_mut(i) {
                *p = side as u16;
            }
        }
        Ok(m)
    }
}

/// Distance along one face of the wall, continuous round its corners, and height.
fn face_map(line: &WallLine, ends: &Ends, left: bool) -> Arc<UvFn> {
    let mut faces: Vec<(Curve, f64)> = Vec::new();
    let mut total = 0.0;
    for (i, c) in line.curves.iter().enumerate() {
        let Some(f) = c.offset(if left { line.left } else { line.right }) else { continue };
        let [a, b] = ends.caps.get(i).map(|c| c.each_ref().map(|c| f.station(if left { c.left } else { c.right }))).unwrap_or([0.0, f.len()]);
        faces.push((f, total - a));
        total += (b - a).max(0.0);
    }
    let sign = if left { -1.0 } else { 1.0 };
    Arc::new(move |t: &[Vec3; 3], n: Vec3| {
        let q = ((t[0] + t[1] + t[2]) * (1.0 / 3.0)).xy();
        let miss = |c: &Curve| {
            let s = c.station(q);
            let outside = (-s).max(s - c.len()).max(0.0);
            let turned = 1.0 - (c.dir(s).perp().dot(n.xy()) * -sign).min(1.0);
            c.lateral(q).abs() + outside + turned
        };
        let best = faces.iter().min_by(|a, b| miss(&a.0).total_cmp(&miss(&b.0)));
        let Some((c, from)) = best else { return [Vec2::ZERO; 3] };
        t.map(|p| Vec2::new(sign * (from + c.station(p.xy())), p.z))
    })
}

pub(crate) fn evaluate(shape: &Shape3d, e: &Eval) -> Res<Body> {
    let (plan, mesh) = match layout(shape, e.k, e.tol, e.joints).and_then(|l| raise(&l.cells, l.height).map(|m| (l, m))) {
        Ok(r) => r,
        Err(_) => {
            // Pieces shorter than the wall is thick, or a path that runs into itself.
            let mut l = Layout { cells: Vec::new(), ..lay_loose(shape, e)? };
            let m = l.combined(e.tol)?;
            l.notes.dedup();
            (l, m)
        }
    };
    let mut b = Body::default();
    let part = |name, left| Part::new(name, Finish::Object).uv(Uv::Map(face_map(&plan.line, &plan.ends, left)));
    b.part(part("left", true));
    b.part(part("right", false));
    b.part(Part::new("core", Finish::Object));
    if !mesh.is_empty() {
        b.solids.push(mesh);
    }
    for o in &plan.openings {
        if let Some(store) = e.pieces {
            b.pieces.push((store.get(&o.fill)?, o.stands(), o.index as u32));
            continue;
        }
        o.put(&mut b)?;
    }
    b.notes.extend(plan.notes);
    Ok(b)
}

impl Placed {
    fn stands(&self) -> Mat4 {
        mat::basis(self.dir.to3(0.0), self.dir.perp().to3(0.0), Vec3::Z, self.at.to3(self.sill))
    }

    /// Its door or window, where it is in the wall.
    fn put(&self, b: &mut Body) -> Res<()> {
        let mut f = opening::fill(&self.fill)?;
        f.movers.iter_mut().for_each(|m| m.of = self.index as u32);
        if !f.is_empty() {
            f.transform(&self.stands())?;
            b.append(f)?;
        }
        Ok(())
    }
}

/// The doors and windows of a wall without the wall.
pub(crate) fn filled(shape: &Shape3d, e: &Eval) -> Res<Body> {
    let mut b = Body::default();
    for o in &lay_loose(shape, e)?.openings {
        o.put(&mut b)?;
    }
    Ok(b)
}

/// A layout without cells, whose openings only keep clear of the ends of the pieces.
fn lay_loose(shape: &Shape3d, e: &Eval) -> Res<Layout> {
    let line = line(shape, e.k)?;
    let Shape3d::Wall { openings, .. } = shape else { return Err("This is not a wall.".into()) };
    let square = |c: &Curve| {
        let cap = |s: f64| Cap { right: c.beside(s, line.right), mid: Vec::new(), left: c.beside(s, line.left) };
        [cap(0.0), cap(c.len())]
    };
    let cuts = e.joints.map(|j| j.cuts.clone()).unwrap_or_default();
    let ends = Ends { caps: line.curves.iter().map(square).collect(), cuts, extra: Vec::new() };
    let mut out = Layout { cells: Vec::new(), height: line.z.1, openings: Vec::new(), notes: Vec::new(), line, ends };
    out.place(openings, e.k);
    Ok(out)
}
