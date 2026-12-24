//! What is outside the window it was drawn through is not on the sheet.

use bidcad_geom::{Bounds2, Vec2, point_in_polygon};

use super::shapes::on_curve;
use crate::ink::{Clip, Seg, Way};
use crate::plan::{Corner, Ring};

/// More corners than this and only the window's rectangle counts.
const CORNERS: usize = 4_000;
/// Points: what touches the edge is inside.
const EDGE: f64 = 0.02;

/// A window, ready to be asked.
pub(crate) struct Window {
    pub rect: Bounds2,
    /// Every one of them must hold a point; each with its own holes.
    holds: Vec<(Vec<Vec<Vec2>>, bool)>,
}

impl Window {
    pub fn new(clip: &Clip) -> Window {
        let mut left = CORNERS;
        let mut holds = Vec::new();
        for w in &clip.ways {
            let rings: Vec<Vec<Vec2>> = w.0.iter().map(flat).collect();
            let n: usize = rings.iter().map(Vec::len).sum();
            if n <= left {
                left -= n;
                holds.push((rings, w.1));
            }
        }
        Window { rect: clip.rect.expand(EDGE), holds }
    }

    pub fn is_empty(&self) -> bool {
        self.rect.is_empty()
    }

    fn holds(&self, p: Vec2) -> bool {
        self.rect.contains(p)
            && self.holds.iter().all(|(rings, even_odd)| {
                if *even_odd {
                    rings.iter().filter(|r| point_in_polygon(r, p)).count() % 2 == 1
                } else {
                    rings.iter().map(|r| winding(r, p)).sum::<i32>() != 0
                }
            })
    }

    /// All of a box is seen, as far as that is cheap to know.
    fn all_of(&self, b: &Bounds2) -> bool {
        self.holds.is_empty() && self.rect.contains_box(b)
    }

    /// The seen parts of a way.
    pub fn way(&self, way: &Way, bounds: &Bounds2) -> Vec<Way> {
        if self.all_of(bounds) {
            return vec![way.clone()];
        }
        if !self.rect.intersects(bounds) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut run = Way::default();
        let mut whole = true;
        for s in &way.segs {
            for (from, to) in self.seen(s) {
                if from > 0.0 && !run.segs.is_empty() {
                    out.push(std::mem::take(&mut run));
                }
                run.segs.push(part(s, from, to));
                if to < 1.0 {
                    out.push(std::mem::take(&mut run));
                }
                whole &= from == 0.0 && to == 1.0;
            }
            // Nothing of it, or not its end.
            if !run.segs.last().is_some_and(|l| l.to().dist(s.to()) < 1e-9) {
                whole = false;
                if !run.segs.is_empty() {
                    out.push(std::mem::take(&mut run));
                }
            }
        }
        if !run.segs.is_empty() {
            run.closed = whole && way.closed;
            out.push(run);
        }
        out
    }

    /// The parts of a piece that are seen, from 0 to 1.
    fn seen(&self, s: &Seg) -> Vec<(f64, f64)> {
        let mut cuts = vec![0.0, 1.0];
        match s {
            Seg::Line(a, b) => self.cuts(*a, *b, &mut |t| cuts.push(t)),
            Seg::Curve(a, c, d, b) => {
                const N: usize = 16;
                let mut from = *a;
                for i in 0..N {
                    let to = on_curve(*a, *c, *d, *b, (i + 1) as f64 / N as f64);
                    self.cuts(from, to, &mut |t| cuts.push((i as f64 + t) / N as f64));
                    from = to;
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let at = |t: f64| match s {
            Seg::Line(a, b) => a.lerp(*b, t),
            Seg::Curve(a, c, d, b) => on_curve(*a, *c, *d, *b, t),
        };
        let mut out: Vec<(f64, f64)> = Vec::new();
        for (from, to) in cuts.iter().zip(cuts.iter().skip(1)) {
            if !self.holds(at((from + to) / 2.0)) {
                continue;
            }
            match out.last_mut() {
                Some(l) if l.1 == *from => l.1 = *to,
                _ => out.push((*from, *to)),
            }
        }
        out
    }

    /// Where the line from `a` to `b` crosses the window's edges.
    fn cuts(&self, a: Vec2, b: Vec2, hit: &mut dyn FnMut(f64)) {
        let d = b - a;
        let mut take = |t: f64| {
            if t > 0.0 && t < 1.0 {
                hit(t);
            }
        };
        for (p, q, lo, hi) in [(a.x, d.x, self.rect.min.x, self.rect.max.x), (a.y, d.y, self.rect.min.y, self.rect.max.y)] {
            if q != 0.0 {
                take((lo - p) / q);
                take((hi - p) / q);
            }
        }
        for r in self.holds.iter().flat_map(|h| &h.0) {
            for (p, q) in r.iter().zip(r.iter().skip(1).chain(r.first())) {
                let e = *q - *p;
                let k = d.cross(e);
                if k != 0.0 {
                    let u = (*p - a).cross(d) / k;
                    if (0.0..=1.0).contains(&u) {
                        take((*p - a).cross(e) / k);
                    }
                }
            }
        }
    }

    /// The seen part of a filled area. `None`: nothing of it.
    pub fn fill(&self, rings: Vec<Ring>, bounds: &Bounds2) -> Option<Vec<Ring>> {
        if !self.rect.intersects(bounds) {
            return None;
        }
        // A large rectangle through a window of some shape: the shape is what is filled.
        if let ([(shape, _)], [r]) = (self.holds.as_slice(), rings.as_slice())
            && is_rect(r)
        {
            let b = Bounds2::from_points(shape.iter().flatten().copied());
            if bounds.expand(EDGE).contains_box(&b) || !self.holds(bounds.center()) {
                let shape = shape.iter().map(|r| r.iter().map(|p| Corner(*p, 0.0)).collect()).collect();
                return trim(shape, &self.rect).and_then(|r| trim(r, &bounds.expand(EDGE)));
            }
        }
        if self.rect.contains_box(bounds) { Some(rings) } else { trim(rings, &self.rect) }
    }

    /// Whether the middle of something is seen.
    pub fn shows(&self, p: Vec2) -> bool {
        self.holds(p)
    }
}

fn is_rect(r: &Ring) -> bool {
    let b = Bounds2::from_points(r.iter().map(|c| c.0));
    let edge =
        |p: Vec2| ((p.x - b.min.x).abs() < 1e-3 || (p.x - b.max.x).abs() < 1e-3) && ((p.y - b.min.y).abs() < 1e-3 || (p.y - b.max.y).abs() < 1e-3);
    r.len() == 4 && r.iter().all(|c| c.1 == 0.0 && edge(c.0))
}

fn winding(r: &[Vec2], p: Vec2) -> i32 {
    let mut n = 0;
    for (a, b) in r.iter().zip(r.iter().skip(1).chain(r.first())) {
        let side = (*b - *a).cross(p - *a);
        if a.y <= p.y && b.y > p.y && side > 0.0 {
            n += 1;
        } else if a.y > p.y && b.y <= p.y && side < 0.0 {
            n -= 1;
        }
    }
    n
}

fn flat(w: &Way) -> Vec<Vec2> {
    let mut out = Vec::new();
    for s in &w.segs {
        out.push(s.from());
        if let Seg::Curve(a, c, d, b) = s {
            out.extend((1..12).map(|i| on_curve(*a, *c, *d, *b, f64::from(i) / 12.0)));
        }
    }
    out.extend(w.segs.last().map(Seg::to));
    out
}

/// The part of a piece from `from` to `to`.
fn part(s: &Seg, from: f64, to: f64) -> Seg {
    if from == 0.0 && to == 1.0 {
        return *s;
    }
    match s {
        Seg::Line(a, b) => Seg::Line(a.lerp(*b, from), a.lerp(*b, to)),
        Seg::Curve(a, c, d, b) => {
            // Cut its head off, then its tail.
            let cut = |a: Vec2, c: Vec2, d: Vec2, b: Vec2, t: f64| {
                let (p, q, r) = (a.lerp(c, t), c.lerp(d, t), d.lerp(b, t));
                let (u, w) = (p.lerp(q, t), q.lerp(r, t));
                let m = u.lerp(w, t);
                ((a, p, u, m), (m, w, r, b))
            };
            let ((..), (a, c, d, b)) = cut(*a, *c, *d, *b, from);
            let t = if from < 1.0 { (to - from) / (1.0 - from) } else { 1.0 };
            let ((a, c, d, b), _) = cut(a, c, d, b, t);
            Seg::Curve(a, c, d, b)
        }
    }
}

/// `rings` inside `rect`, arcs as short lines.
fn trim(rings: Vec<Ring>, rect: &Bounds2) -> Option<Vec<Ring>> {
    let out: Vec<Ring> = rings
        .into_iter()
        .filter_map(|r| {
            let mut p = points(&r);
            for (inside, axis) in [(rect.min.x, 0), (-rect.max.x, 1), (rect.min.y, 2), (-rect.max.y, 3)] {
                let depth = |p: Vec2| match axis {
                    0 => p.x - inside,
                    1 => -p.x - inside,
                    2 => p.y - inside,
                    _ => -p.y - inside,
                };
                let mut kept = Vec::with_capacity(p.len() + 4);
                for (a, b) in p.iter().zip(p.iter().skip(1).chain(p.first())) {
                    let (u, w) = (depth(*a), depth(*b));
                    if u >= 0.0 {
                        kept.push(*a);
                    }
                    if (u >= 0.0) != (w >= 0.0) {
                        kept.push(a.lerp(*b, u / (u - w)));
                    }
                }
                p = kept;
            }
            (p.len() >= 3).then(|| p.into_iter().map(|p| Corner(p, 0.0)).collect())
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// The corners of a ring with its arcs as short lines.
pub(crate) fn points(r: &Ring) -> Vec<Vec2> {
    if r.iter().all(|c| c.1 == 0.0) {
        return r.iter().map(|c| c.0).collect();
    }
    let vertices = r.iter().map(|c| bidcad_geom::PolyVertex::with_bulge(c.0, c.1)).collect();
    let mut p = bidcad_geom::Polyline { vertices, closed: true }.tessellate(0.02);
    if p.len() > 1 && p.first().zip(p.last()).is_some_and(|(a, b)| a.near(*b, 1e-9)) {
        p.pop();
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Bounds2 {
        Bounds2::new(Vec2::new(x, y), Vec2::new(x + w, y + h))
    }
    fn line(a: (f64, f64), b: (f64, f64)) -> (Way, Bounds2) {
        let (a, b) = (Vec2::new(a.0, a.1), Vec2::new(b.0, b.1));
        (Way { segs: vec![Seg::Line(a, b)], closed: false }, Bounds2::new(a, b))
    }

    #[test]
    fn lines_end_at_the_window() {
        let w = Window::new(&Clip { rect: rect(0.0, 0.0, 10.0, 10.0), ways: Vec::new() });
        let (l, b) = line((-5.0, 5.0), (20.0, 5.0));
        let got = w.way(&l, &b);
        assert_eq!(got.len(), 1);
        assert!(got[0].segs[0].from().near(Vec2::new(0.0, 5.0), 0.03) && got[0].segs[0].to().near(Vec2::new(10.0, 5.0), 0.03));
        let (l, b) = line((-5.0, 15.0), (20.0, 15.0));
        assert!(w.way(&l, &b).is_empty());
        let (l, b) = line((0.0, 0.0), (10.0, 0.0));
        assert_eq!(w.way(&l, &b), [l]);
    }

    #[test]
    fn a_window_with_a_hole() {
        let ring = |b: Bounds2| {
            let c = b.corners();
            Way { segs: (0..4).map(|i| Seg::Line(c[i], c[(i + 1) % 4])).collect(), closed: true }
        };
        let ways = std::rc::Rc::new((vec![ring(rect(0.0, 0.0, 10.0, 10.0)), ring(rect(4.0, 4.0, 2.0, 2.0))], true));
        let w = Window::new(&Clip { rect: rect(0.0, 0.0, 10.0, 10.0), ways: vec![ways] });
        let (l, b) = line((-1.0, 5.0), (11.0, 5.0));
        let got = w.way(&l, &b);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got[0].segs[0].to().near(Vec2::new(4.0, 5.0), 1e-9) && got[1].segs[0].from().near(Vec2::new(6.0, 5.0), 1e-9));
        // A rectangle poured through it takes its shape.
        let c = rect(-5.0, -5.0, 30.0, 30.0);
        let r = c.corners().iter().map(|p| Corner(*p, 0.0)).collect();
        assert_eq!(w.fill(vec![r], &c).map(|r| r.len()), Some(2));
    }

    #[test]
    fn a_curve_is_cut_where_it_leaves() {
        let s = Seg::Curve(Vec2::new(0.0, 0.0), Vec2::new(0.0, 20.0), Vec2::new(10.0, 20.0), Vec2::new(10.0, 0.0));
        let w = Window::new(&Clip { rect: rect(-1.0, -1.0, 20.0, 9.0), ways: Vec::new() });
        let got = w.way(&Way { segs: vec![s], closed: false }, &rect(0.0, 0.0, 10.0, 20.0));
        assert_eq!(got.len(), 2);
        assert!((got[0].segs[0].to().y - 8.0).abs() < 0.2 && got[1].segs[0].to().near(Vec2::new(10.0, 0.0), 1e-9));
    }
}
