//! Which object of the model is which object of the plan as it is read now.
//!
//! The lines and blocks an object was made from say it nearly always: they keep their handles when
//! they are moved, stretched, turned or trimmed. What is left (a block that makes a table and its
//! chairs, lamps laid out in a room, slabs that come from the whole plan, lines that were drawn
//! again) is told apart by what it is called, by where it stands and by the order it comes in.
//! Everything is compared with what the plan gave before, never with what somebody made of it.

use std::collections::BTreeMap;

use bidcad_doc::{Handle, Model3d, Shape3d};
use bidcad_geom::{Bounds2, Mat4, Vec2, Vec3};

use super::shape::{is_upright, spots};
use crate::order::Arrange as _;

/// Best candidates kept for one object.
const MAX_CANDIDATES: usize = 32;
/// Within a metre and a half things of the same kind are the same thing drawn again.
const AGAIN: f64 = 0.5;
/// The same for what was erased by hand: only what is drawn where it was.
const AGAIN_ERASED: f64 = 0.05;
/// Part of the plan that has to move as one for the plan to have moved.
const WHOLE: f64 = 0.6;

/// The storey of a thing. Storeys repeat: their walls, slabs and rooms stand over each other, often
/// with the same names and, where one plan stands for several storeys, from the same lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Storey {
    /// Outside the building.
    Outside,
    /// Its number in the plan as it is read now.
    On(usize),
    Unknown,
}

impl Storey {
    fn may_be(self, o: Storey) -> bool {
        self == o || self == Storey::Unknown || o == Storey::Unknown
    }
}

/// One side of a pair.
#[derive(Clone, Copy)]
pub struct Thing<'a> {
    pub model: &'a Model3d,
    pub sources: &'a [Handle],
    pub called: &'a str,
    pub storey: Storey,
    /// Erased from the model by hand.
    pub erased: bool,
    /// Nothing is known of where it comes from: it is told by its name and place alone.
    pub unknown: bool,
}

/// What two things must have in common to be the same: walls are not floors.
type Kind<'a> = (&'static str, bidcad_doc::Category3d);

fn kind<'a>(t: &Thing<'a>) -> Kind<'a> {
    let own = match t.model.shape {
        // A block may stand for something else now.
        Shape3d::Component { .. } | Shape3d::Box { .. } => bidcad_doc::Category3d::Generic,
        _ => t.model.category,
    };
    (t.model.shape.type_name(), own)
}

fn component(m: &Model3d) -> &str {
    if let Shape3d::Component { id, .. } = &m.shape { id } else { "" }
}

/// Where a thing is in the plan.
#[derive(Clone, Copy)]
struct Look {
    min: Vec2,
    max: Vec2,
    /// Its insertion point, or the middle of what lies where it was drawn.
    at: Vec2,
}

fn look(m: &Model3d, by: &Mat4) -> Look {
    let p = m.placement;
    let b = Bounds2::from_points(spots(&m.shape).into_iter().map(|q| by.apply(p.apply(q)).xy()));
    Look { min: b.min, max: b.max, at: (b.min + b.max) * 0.5 }
}

impl Look {
    fn apart(&self, o: &Look) -> f64 {
        self.min.dist(o.min).max(self.max.dist(o.max))
    }
}

/// How something moved, as a transform in the plan: `None` when it also changed its form.
fn motion(a: &Model3d, b: &Model3d, tol: f64) -> Option<Mat4> {
    let (p, q) = (spots(&a.shape), spots(&b.shape));
    if p.len() != q.len() || !is_upright(&a.placement) || !is_upright(&b.placement) {
        return None;
    }
    let world = |m: &Model3d, p: &[Vec3]| -> Vec<Vec2> { p.iter().map(|v| m.placement.apply(*v).xy()).collect() };
    let (u, v) = (world(a, &p), world(b, &q));
    let (u0, v0) = (*u.first()?, *v.first()?);
    let far = u.iter().enumerate().max_by(|x, y| x.1.dist(u0).total_cmp(&y.1.dist(u0))).map(|x| x.0)?;
    let (du, dv) = (*u.get(far)? - u0, *v.get(far)? - v0);
    let turn = if du.len() > 1e3 * tol {
        dv.angle() - du.angle()
    } else {
        let front = |m: &Model3d| {
            let r = &m.placement.m;
            Vec2::new(r[0][0], r[1][0]).angle()
        };
        front(b) - front(a)
    };
    let (sin, cos) = turn.sin_cos();
    // No turn at all is written exactly, so that nothing moves by a rounding.
    let (sin, cos) = if sin.abs() < 1e-9 && cos > 0.0 { (0.0, 1.0) } else { (sin, cos) };
    let mut t = Mat4::IDENTITY;
    t.m[0][0] = cos;
    t.m[0][1] = -sin;
    t.m[1][0] = sin;
    t.m[1][1] = cos;
    t.m[0][3] = v0.x - (cos * u0.x - sin * u0.y);
    t.m[1][3] = v0.y - (sin * u0.x + cos * u0.y);
    let there = |(a, b): (&Vec2, &Vec2)| t.apply(a.to3(0.0)).xy().dist(*b) <= 50.0 * tol;
    u.iter().zip(&v).all(there).then_some(t)
}

fn still(t: &Mat4) -> bool {
    *t == Mat4::IDENTITY
}

/// The middle of what lies where it was drawn, or the insertion point.
pub fn middle(m: &Model3d) -> Vec2 {
    look(m, &Mat4::IDENTITY).at
}

/// The same thing at the same place.
pub fn same_place(a: &Model3d, b: &Model3d, tol: f64) -> bool {
    let z = (a.placement.m[2][3] - b.placement.m[2][3]).abs();
    a.shape.type_name() == b.shape.type_name() && component(a) == component(b) && z <= tol && takes(&Mat4::IDENTITY, a, b, tol)
}

/// Whether `t` takes one thing to the other.
fn takes(t: &Mat4, a: &Model3d, b: &Model3d, tol: f64) -> bool {
    look(a, t).apart(&look(b, &Mat4::IDENTITY)) <= tol
}

/// The pairs, and how the plan moved when it moved as a whole.
pub struct Pairs {
    /// For each old thing, the new one it is.
    pub of: Vec<Option<usize>>,
    pub moved: Option<Mat4>,
}

/// Pair what the plan gave before with what it gives now. `tol` is what counts as the same place,
/// drawing units, and `metre` a metre in them.
pub fn pairs(old: &[Thing], new: &[Thing], tol: f64, metre: f64) -> Pairs {
    let mut p = Pairing { old, new, of: vec![None; old.len()], taken: vec![false; new.len()], tol, metre };
    let by_source = Sources::of(new);
    p.unchanged(&by_source);
    let moved = p.moved();
    let by = moved.unwrap_or(Mat4::IDENTITY);
    p.alone();
    p.together();
    p.likely(&by_source, &by);
    p.drawn_again(&by);
    p.by_name();
    Pairs { of: p.of, moved }
}

/// The things of each object of the plan; those of the plan as a whole under none.
struct Sources(BTreeMap<Option<Handle>, Vec<usize>>);

impl Sources {
    fn of(list: &[Thing]) -> Sources {
        let mut m: BTreeMap<Option<Handle>, Vec<usize>> = BTreeMap::new();
        for (i, t) in list.iter().enumerate() {
            if t.sources.is_empty() {
                m.entry(None).or_default().push(i);
            }
            for h in t.sources {
                m.entry(Some(*h)).or_default().push(i);
            }
        }
        Sources(m)
    }
    /// The things that share a source with `t`, and how many they share.
    fn sharing(&self, t: &Thing) -> BTreeMap<usize, usize> {
        let mut n: BTreeMap<usize, usize> = BTreeMap::new();
        let keys = if t.sources.is_empty() { vec![None] } else { t.sources.iter().map(|h| Some(*h)).collect() };
        for i in keys.iter().filter_map(|k| self.0.get(k)).flatten() {
            *n.entry(*i).or_default() += 1;
        }
        n
    }
}

struct Pairing<'a> {
    old: &'a [Thing<'a>],
    new: &'a [Thing<'a>],
    of: Vec<Option<usize>>,
    taken: Vec<bool>,
    tol: f64,
    metre: f64,
}

impl<'a> Pairing<'a> {
    fn free(&self, j: usize) -> bool {
        self.taken.get(j) == Some(&false)
    }
    fn open(&self) -> Vec<usize> {
        (0..self.old.len()).filter(|i| self.of.get(*i) == Some(&None)).collect()
    }
    fn pair(&mut self, i: usize, j: usize) {
        if let (Some(o), Some(t)) = (self.of.get_mut(i), self.taken.get_mut(j))
            && o.is_none()
            && !*t
        {
            *o = Some(j);
            *t = true;
        }
    }
    fn two(&self, i: usize, j: usize) -> Option<(&Thing<'a>, &Thing<'a>)> {
        self.old.get(i).zip(self.new.get(j))
    }

    /// What is exactly as it was.
    fn unchanged(&mut self, by: &Sources) {
        for (i, t) in self.old.iter().enumerate() {
            let keys = t.sources.first().copied();
            let same = |j: &&usize| {
                let n = self.new.get(**j);
                self.free(**j)
                    && n.is_some_and(|n| {
                        n.model.placement == t.model.placement && n.storey.may_be(t.storey) && kind(n) == kind(t) && n.model.shape == t.model.shape
                    })
            };
            if let Some(j) = by.0.get(&keys).and_then(|l| l.iter().find(same)).copied() {
                self.pair(i, j);
            }
        }
    }

    /// Groups of things with the same sources, storey, kind and name, by themselves or by the block they
    /// come from.
    fn groups(&self) -> Vec<(Vec<usize>, Vec<usize>)> {
        type Key<'b> = (Vec<Handle>, Storey, &'static str, bidcad_doc::Category3d, &'b str);
        let key = |t: &Thing<'a>| -> Key<'a> {
            let mut s = t.sources.to_vec();
            s.sort_unstable();
            let k = kind(t);
            (s, t.storey, k.0, k.1, t.called)
        };
        let mut g: BTreeMap<Key, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
        for i in self.open() {
            if let Some(t) = self.old.get(i) {
                g.entry(key(t)).or_default().0.push(i);
            }
        }
        for (j, t) in self.new.iter().enumerate().filter(|(j, _)| self.free(*j)) {
            if let Some(e) = g.get_mut(&key(t)) {
                e.1.push(j);
            }
        }
        g.into_values().collect()
    }

    /// How the plan moved, when most of it moved as one.
    fn moved(&self) -> Option<Mat4> {
        let singles: Vec<(&Model3d, &Model3d)> = self
            .groups()
            .into_iter()
            .filter_map(|(a, b)| match (a.as_slice(), b.as_slice()) {
                ([i], [j]) => self.two(*i, *j).filter(|(t, _)| !t.sources.is_empty()).map(|(t, n)| (t.model, n.model)),
                _ => None,
            })
            .collect();
        let stayed = self.of.iter().flatten().count();
        let least = ((singles.len() + stayed) as f64 * WHOLE).max(4.0);
        // The largest say best how far it was turned.
        let size = |m: &Model3d| {
            let l = look(m, &Mat4::IDENTITY);
            l.min.dist(l.max)
        };
        let mut large: Vec<usize> = (0..singles.len()).collect();
        large.arrange_by(|a, b| {
            let of = |i: &usize| singles.get(*i).map_or(0.0, |s| size(s.0));
            of(b).total_cmp(&of(a))
        });
        large.iter().take(5).filter_map(|i| singles.get(*i)).filter_map(|(a, b)| motion(a, b, self.tol)).filter(|t| !still(t)).find(|t| {
            let with = singles.iter().filter(|(a, b)| takes(t, a, b, 1e3 * self.tol)).count();
            with as f64 >= least
        })
    }

    /// One of a kind on both sides.
    fn alone(&mut self) {
        for (a, b) in self.groups() {
            if let ([i], [j]) = (a.as_slice(), b.as_slice()) {
                self.pair(*i, *j);
            }
        }
    }

    /// As many of a kind on both sides, moved as one: a block and what it stands for.
    fn together(&mut self) {
        for (a, b) in self.groups() {
            if a.len() != b.len() || a.len() < 2 {
                continue;
            }
            let of = |k: usize| a.get(k).zip(b.get(k)).and_then(|(i, j)| self.two(*i, *j)).map(|(t, n)| (t.model, n.model));
            let Some(t) = of(0).and_then(|(x, y)| motion(x, y, self.tol)) else { continue };
            if (0..a.len()).all(|k| of(k).is_some_and(|(x, y)| component(x) == component(y) && takes(&t, x, y, 1e3 * self.tol))) {
                for (i, j) in a.iter().zip(&b) {
                    self.pair(*i, *j);
                }
            }
        }
    }

    /// The likeliest first among those that share something.
    fn likely(&mut self, by: &Sources, moved: &Mat4) {
        let looks: Vec<Look> = self.new.iter().map(|t| look(t.model, &Mat4::IDENTITY)).collect();
        // Their place among those of the same sources and name.
        let rank = |l: &[Thing<'a>]| -> Vec<usize> {
            let mut n: BTreeMap<(&[Handle], Storey, &str), usize> = BTreeMap::new();
            l.iter()
                .map(|t| {
                    let r = n.entry((t.sources, t.storey, t.called)).or_default();
                    *r += 1;
                    *r
                })
                .collect()
        };
        let (ranks, theirs) = (rank(self.old), rank(self.new));
        let mut all: Vec<(f64, usize, usize)> = Vec::new();
        for i in self.open() {
            let Some(t) = self.old.get(i) else { continue };
            let here = look(t.model, moved);
            let mut own: Vec<(f64, usize, usize)> = Vec::new();
            for (j, shared) in by.sharing(t) {
                let Some((n, there)) = self.new.get(j).zip(looks.get(j)) else { continue };
                if !self.free(j) || kind(t) != kind(n) {
                    continue;
                }
                let whole = t.sources.is_empty();
                if whole && (t.called != n.called || !t.storey.may_be(n.storey)) {
                    continue;
                }
                let common = if whole { 1.0 } else { shared as f64 / (t.sources.len() + n.sources.len()).saturating_sub(shared).max(1) as f64 };
                let near = (-here.apart(there) / self.metre).exp();
                if common + near < 0.5 {
                    continue;
                }
                let yes = |b: bool| if b { 1.0 } else { 0.0 };
                // (Something may be carried to another storey: it is still that thing.)
                let alike = 3.0 * yes(t.storey.may_be(n.storey))
                    + 2.0 * yes(t.called == n.called)
                    + yes(component(t.model) == component(n.model))
                    + 0.5 * yes(ranks.get(i) == theirs.get(j));
                own.push((4.0 * common + 2.0 * near + alike, i, j));
            }
            own.arrange_by(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)));
            all.extend(own.into_iter().take(MAX_CANDIDATES));
        }
        self.best_first(all);
    }

    /// Lines drawn again where they were, exploded or joined have other handles.
    fn drawn_again(&mut self, moved: &Mat4) {
        let cell = |p: Vec2| ((p.x / self.metre).floor() as i64, (p.y / self.metre).floor() as i64);
        let mut near: BTreeMap<(i64, i64), Vec<(usize, Look)>> = BTreeMap::new();
        for (j, t) in self.new.iter().enumerate().filter(|(j, _)| self.free(*j)) {
            let l = look(t.model, &Mat4::IDENTITY);
            near.entry(cell(l.at)).or_default().push((j, l));
        }
        if near.is_empty() {
            return;
        }
        let mut all = Vec::new();
        for i in self.open() {
            let Some(t) = self.old.get(i) else { continue };
            let here = look(t.model, moved);
            let (x, y) = cell(here.at);
            let most = self.metre * if t.erased { AGAIN_ERASED } else { AGAIN };
            let mut own = Vec::new();
            for c in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                for (j, there) in near.get(&(x.saturating_add(c.0), y.saturating_add(c.1))).into_iter().flatten() {
                    let Some(n) = self.new.get(*j) else { continue };
                    let apart = here.apart(there);
                    if apart <= most && t.storey.may_be(n.storey) && kind(t) == kind(n) && component(t.model) == component(n.model) {
                        own.push((if t.called == n.called { self.metre } else { 0.0 } - apart, i, *j));
                    }
                }
            }
            own.arrange_by(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)));
            all.extend(own.into_iter().take(MAX_CANDIDATES));
        }
        self.best_first(all);
    }

    /// Things nothing is known of, wherever they are now.
    fn by_name(&mut self) {
        let mut all = Vec::new();
        let named = |t: &Thing<'a>| (t.called, kind(t), component(t.model));
        let mut of: BTreeMap<_, Vec<(usize, Look)>> = BTreeMap::new();
        for (j, t) in self.new.iter().enumerate().filter(|(j, _)| self.free(*j)) {
            of.entry(named(t)).or_default().push((j, look(t.model, &Mat4::IDENTITY)));
        }
        for i in self.open() {
            let Some(t) = self.old.get(i).filter(|t| t.unknown) else { continue };
            let here = look(t.model, &Mat4::IDENTITY);
            all.extend(of.get(&named(t)).into_iter().flatten().take(1000).map(|(j, there)| (-here.apart(there), i, *j)));
        }
        self.best_first(all);
    }

    fn best_first(&mut self, mut all: Vec<(f64, usize, usize)>) {
        all.arrange_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        for (_, i, j) in all {
            self.pair(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use bidcad_doc::Category3d;

    use super::*;

    fn wall(z: f64) -> Model3d {
        let mut m = Model3d::new("Wall", Category3d::Wall, Shape3d::Box { size: Vec3::new(5.0, 0.2, 2.7) });
        m.placement.m[2][3] = z;
        m
    }

    #[test]
    fn storeys_made_of_the_same_lines_are_told_apart() {
        // One plan stands for three storeys, and their heights change.
        let (old, new) = ([0.0, 3.0, 6.0].map(wall), [0.0, 3.4, 6.4].map(wall));
        let sources = [Handle(7)];
        let list = |l: &'static [usize], m: &'static [Model3d]| -> Vec<Thing<'static>> {
            let sources: &'static [Handle] = Box::leak(Box::new(sources));
            let thing = |(s, model): (&usize, &'static Model3d)| Thing {
                model,
                sources,
                called: "Wall",
                storey: Storey::On(*s),
                erased: false,
                unknown: false,
            };
            l.iter().zip(m).map(thing).collect()
        };
        let leak = |m: [Model3d; 3]| -> &'static [Model3d] { Box::leak(Box::new(m)) };
        let (old, new) = (leak(old), leak(new));
        // In another order now.
        let now = [leak([new[2].clone(), new[0].clone(), new[1].clone()])];
        let p = pairs(&list(&[0, 1, 2], old), &list(&[2, 0, 1], now[0]), 1e-6, 1.0);
        assert_eq!(p.of, [Some(1), Some(2), Some(0)]);
        // Without lines (slabs, roofs) neither is one of another storey, even in the same place.
        let whole =
            |s: usize, model: &'static Model3d| Thing { model, sources: &[], called: "Slab", storey: Storey::On(s), erased: false, unknown: false };
        let p = pairs(&[whole(1, &old[0])], &[whole(0, &old[0]), whole(1, &old[1])], 1e-6, 1.0);
        assert_eq!(p.of, [Some(1)]);
    }

    #[test]
    fn a_thing_carried_to_another_storey_is_still_that_thing() {
        let (a, b) = (wall(0.0), wall(3.0));
        let sources = [Handle(7)];
        let on = |s: usize, model| Thing { model, sources: &sources, called: "Wall", storey: Storey::On(s), erased: false, unknown: false };
        assert_eq!(pairs(&[on(0, &a)], &[on(1, &b)], 1e-6, 1.0).of, [Some(0)]);
    }
}
