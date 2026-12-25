//! Columns on a sheet whose layers do not name them: equal filled boxes that stand in rows both
//! ways. The search for walls takes them for short pieces of wall, which is right where a wall ends
//! at one and wrong everywhere else: a row of them along a thinner wall would be a second wall with
//! windows between its pieces, and one that stands in a window would cut the window in two.

use std::collections::BTreeSet;

use bidcad_geom::{Bounds2, Vec2};

use super::{
    LayerRole, Work,
    bands::Band,
    flatten::{LayerP, Sheet},
    poly,
};

/// The layer that the columns found by their shape are put on.
pub(super) const LAYER: &str = "columns by their shape";
/// Sides of a column, and how much longer one can be than the other.
const SIDE: std::ops::RangeInclusive<f64> = 0.15..=0.9;
const FLAT: f64 = 2.0;
/// Fewest equal boxes that are the columns of a building, and how many of them have to do with
/// its walls.
const ROWS: usize = 6;
const AT_WALLS: usize = 3;
/// How far the end of a wall stays behind the face of the column that hides it.
const HIDDEN: f64 = 0.01;
/// Caps on what is looked at.
const BOXES: usize = 2_000;
const LOOKED: usize = 400;

/// A filled box, with every outline that draws it.
struct Post {
    c: Vec2,
    /// Half sizes along `u` and across it.
    h: Vec2,
    u: Vec2,
    loops: BTreeSet<usize>,
}

impl Post {
    fn at(&self, p: Vec2) -> Vec2 {
        Vec2::new((p - self.c).dot(self.u), (p - self.c).dot(self.u.perp()))
    }
    fn holds(&self, p: Vec2, by: f64) -> bool {
        let q = self.at(p);
        q.x.abs() < self.h.x + by && q.y.abs() < self.h.y + by
    }
    fn like(&self, o: &Post) -> bool {
        let turned = Vec2::new(o.h.y, o.h.x);
        [o.h, turned].iter().any(|h| (h.x - self.h.x).abs() < 0.008 && (h.y - self.h.y).abs() < 0.008)
    }
    /// Its half size along a direction that is one of its own.
    fn half(&self, d: Vec2) -> f64 {
        if d.dot(self.u).abs() > 0.7 { self.h.x } else { self.h.y }
    }
}

/// How a post stands to the walls.
enum Stands {
    /// On a wall that runs on under it.
    On,
    /// Lines of a window run through it, from here to there.
    Crossed(Vec2, Vec2),
    /// The walls that end at it: the band and which end.
    Held(Vec<(usize, usize)>),
    /// The glass beside it ends at it and no wall goes on behind: a pier between windows.
    Glazed,
    Free,
}

/// Put the columns on a layer of their own and take them out of the walls; a wall that ends at one
/// goes on to its middle. How many there are.
pub(super) fn find(s: &mut Sheet, bands: &mut Vec<Band>, work: &mut Work) -> usize {
    let posts = posts(s, work);
    if posts.is_empty() || bands.is_empty() {
        return 0;
    }
    let plan = bands.iter().fold(Bounds2::EMPTY, |b, w| b.union(&Bounds2::new(w.c.at(w.s0), w.c.at(w.s1)))).expand(0.3);
    let own = |p: &Post, b: &Band| p.holds(b.c.at(b.s0), 0.03) && p.holds(b.c.at(b.s1), 0.03);
    let group = groups(&posts, work);
    let mut looked: Vec<(usize, Stands)> = Vec::new();
    for (i, p) in posts.iter().enumerate().filter(|(_, p)| plan.contains(p.c)) {
        if looked.len() >= LOOKED || !work.take((bands.len() + s.lines.len() / 4) as u64) {
            break;
        }
        // One that is alone only counts where a window runs through a piece of wall.
        if group.get(i).copied().flatten().is_some() || bands.iter().any(|b| own(p, b)) {
            looked.push((i, stands(s, p, bands, &own)));
        }
    }
    let of = |i: usize| group.get(i).copied().flatten();
    let known = |i: usize| of(i).is_some() && looked.iter().filter(|(j, how)| of(*j) == of(i) && !matches!(how, Stands::Free)).count() >= AT_WALLS;
    let mut columns: Vec<&Post> = Vec::new();
    let mut longer: Vec<(usize, usize, f64)> = Vec::new();
    let mut glass: Vec<(Vec2, Vec2)> = Vec::new();
    for (i, how) in &looked {
        let Some(p) = posts.get(*i) else { continue };
        let is = match how {
            Stands::Crossed(a, b) => {
                glass.push((*a, *b));
                true
            }
            Stands::On | Stands::Free => known(*i),
            Stands::Glazed => false,
            Stands::Held(ends) => {
                // As thick as the wall it is a piece of it like any other.
                let walls = || ends.iter().filter_map(|(k, e)| Some((*k, *e, bands.get(*k)?)));
                let other = walls().all(|(_, _, b)| (b.t / 2.0 - p.half(b.c.tangent(b.s0).perp())).abs() > 0.015);
                let is = other && known(*i);
                if is {
                    // To its middle, where the next one begins, or right through it when none does.
                    longer.extend(walls().map(|(k, e, b)| {
                        let along = b.c.tangent(b.s0);
                        let next = walls().any(|(j, i, o)| (j, i) != (k, e) && o.c.tangent(o.s0).dot(along).abs() > 0.99);
                        let to = b.c.param(p.c);
                        let far = p.half(along) - HIDDEN;
                        (k, e, if next { to } else { to + if e == 0 { -far } else { far } })
                    }));
                }
                is
            }
        };
        if is {
            columns.push(p);
        }
    }
    if columns.is_empty() {
        return 0;
    }
    for (k, e, to) in longer {
        if let Some(b) = bands.get_mut(k) {
            if e == 0 { b.s0 = b.s0.min(to) } else { b.s1 = b.s1.max(to) }
        }
    }
    bands.retain(|b| !columns.iter().any(|p| own(p, b)));
    for (a, b) in glass {
        opened(bands, a, b);
    }
    let layer = s.layers.len() as u32;
    s.layers.push(LayerP { name: LAYER.into(), role: LayerRole::Column });
    let loops: BTreeSet<usize> = columns.iter().flat_map(|p| p.loops.iter().copied()).collect();
    for i in &loops {
        if let Some(l) = s.loops.get_mut(*i) {
            l.tag.layer = layer;
        }
    }
    for l in s.lines.iter_mut().filter(|l| l.of_loop.is_some_and(|i| loops.contains(&(i as usize)))) {
        l.tag.layer = layer;
    }
    columns.len()
}

/// The column cuts the box of a window in two, and each half looks like a piece of wall. What lies
/// along the glass is taken out of the walls when they go on past both of its ends; lines that run
/// the whole length of a wall are its layers.
fn opened(bands: &mut Vec<Band>, a: Vec2, b: Vec2) {
    let along = |w: &Band| -> Option<(f64, f64)> {
        let on = |p: Vec2| w.c.side(p).abs() < w.t / 2.0;
        let (p, q) = (w.c.param(a), w.c.param(b));
        (on(a) && on(b) && w.c.tangent(w.s0).dot((b - a).normalized()).abs() > 0.99).then_some((p.min(q), p.max(q)))
    };
    let past = |end: Vec2, out: Vec2| {
        bands.iter().filter(|w| along(w).is_some()).any(|w| {
            let (near, far) = (w.c.param(end + out * 0.06), w.c.param(end + out * 0.16));
            [near, far].iter().all(|s| (w.s0..=w.s1).contains(s))
        })
    };
    let d = (b - a).normalized();
    if !past(a, -d) || !past(b, d) {
        return;
    }
    let mut out = Vec::with_capacity(bands.len());
    for w in bands.drain(..) {
        match along(&w) {
            Some((lo, hi)) if w.s0 < hi - 0.02 && w.s1 > lo + 0.02 => {
                let rest = [(w.s0, w.s1.min(lo)), (w.s0.max(hi), w.s1)];
                out.extend(rest.into_iter().filter(|(s0, s1)| s1 - s0 > 0.03).map(|(s0, s1)| Band { s0, s1, ..w.clone() }));
            }
            _ => out.push(w),
        }
    }
    *bands = out;
}

/// The filled boxes of the size of a column, each with all the outlines that draw it.
fn posts(s: &Sheet, work: &mut Work) -> Vec<Post> {
    let mut out: Vec<Post> = Vec::new();
    let boxed = |i: usize| -> Option<Post> {
        let l = s.loops.get(i)?;
        if !matches!(s.role(l.tag), LayerRole::Unknown | LayerRole::Pattern) || l.verts.len() > 80 {
            return None;
        }
        let p = l.points();
        let (c, h, u) = poly::as_rect(&p, 0.01).or_else(|| {
            let (c, r) = poly::as_circle(&p).filter(|_| p.len() > 10)?;
            Some((c, Vec2::new(r, r), Vec2::X))
        })?;
        let (least, most) = (h.x.min(h.y) * 2.0, h.x.max(h.y) * 2.0);
        (SIDE.contains(&least) && SIDE.contains(&most) && most < FLAT * least).then(|| Post { c, h, u, loops: BTreeSet::from([i]) })
    };
    let (filled, hollow): (Vec<usize>, Vec<usize>) = (0..s.loops.len()).partition(|i| s.loops.get(*i).is_some_and(|l| l.fill));
    for (i, fill) in filled.into_iter().map(|i| (i, true)).chain(hollow.into_iter().map(|i| (i, false))) {
        if !work.take(1 + out.len() as u64 / 8) {
            break;
        }
        let Some(p) = boxed(i) else { continue };
        if let Some(o) = out.iter_mut().find(|o| o.c.dist(p.c) < 0.02 && o.like(&p)) {
            o.loops.extend(p.loops);
        } else if fill && out.len() < BOXES {
            out.push(p);
        }
    }
    out
}

/// Which posts are of one size and stand in rows both ways: the number of the first of them.
fn groups(posts: &[Post], work: &mut Work) -> Vec<Option<usize>> {
    let mut out: Vec<Option<usize>> = vec![None; posts.len()];
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    for (i, p) in posts.iter().enumerate() {
        if seen.contains(&i) || !work.take(posts.len() as u64) {
            continue;
        }
        let same: Vec<(usize, Vec2)> = posts.iter().enumerate().skip(i).filter(|(_, q)| p.like(q)).map(|(j, q)| (j, p.at(q.c))).collect();
        seen.extend(same.iter().map(|x| x.0));
        if same.len() < ROWS || !work.take((same.len() * same.len()) as u64) {
            continue;
        }
        let row = |a: &(usize, Vec2), along: fn(Vec2) -> f64| same.iter().any(|b| b.0 != a.0 && (along(a.1) - along(b.1)).abs() < 0.05);
        let lined = same.iter().filter(|a| row(a, |v| v.x) && row(a, |v| v.y)).count();
        if 4 * lined < 3 * same.len() {
            continue;
        }
        for (j, _) in same {
            if let Some(g) = out.get_mut(j) {
                *g = Some(i);
            }
        }
    }
    out
}

fn stands(s: &Sheet, p: &Post, bands: &[Band], own: &dyn Fn(&Post, &Band) -> bool) -> Stands {
    let mut ends = Vec::new();
    for (k, b) in bands.iter().enumerate().filter(|(_, b)| !own(p, b)) {
        let at = b.c.param(p.c);
        if at > b.s0 - 0.02 && at < b.s1 + 0.02 && b.c.side(p.c).abs() < b.t / 2.0 + 0.02 {
            return Stands::On;
        }
        ends.extend([b.s0, b.s1].iter().enumerate().filter(|(_, e)| p.holds(b.c.at(**e), 0.06)).map(|(e, _)| (k, e)));
    }
    // Lines through it, by how far they are from its middle, for both ways; and those that end at
    // its faces.
    let mut through: [Vec<[f64; 3]>; 2] = [Vec::new(), Vec::new()];
    // The two faces of a wall end at a column just as glass does.
    let faces = |a: Vec2, c: Vec2| {
        let on = |b: &Band, q: Vec2| (b.c.side(q).abs() - b.t / 2.0).abs() < 0.012;
        bands.iter().any(|b| on(b, a) && on(b, c) && (b.s0 - 0.05..=b.s1 + 0.05).contains(&b.c.param(a.mid(c))))
    };
    let mut glass = [0; 2];
    for l in s.lines.iter().filter(|l| s.role(l.tag) == LayerRole::Unknown) {
        if l.of_loop.is_some_and(|i| p.loops.contains(&(i as usize))) || l.a.dist(l.b) > 12.0 {
            continue;
        }
        let (a, b) = (p.at(l.a), p.at(l.b));
        for (way, (list, glass)) in through.iter_mut().zip(&mut glass).enumerate() {
            let turn = |v: Vec2| if way == 0 { v } else { Vec2::new(v.y, v.x) };
            let (a, b, h) = (turn(a), turn(b), turn(p.h));
            if (a.y - b.y).abs() > 0.01 || a.y.abs() > h.y - 0.006 {
                continue;
            }
            let (from, to) = (a.x.min(b.x), a.x.max(b.x));
            if from < -h.x - 0.05 && to > h.x + 0.05 {
                list.push([a.y, from, to]);
            } else if to - from > 0.3 && ((from - h.x).abs() < 0.03 || (to + h.x).abs() < 0.03) && !faces(l.a, l.b) {
                *glass += 1;
            }
        }
    }
    // (One line alone is an axis.)
    let crossed = through.iter_mut().enumerate().find_map(|(way, l)| {
        l.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let (a, b) = l.first().zip(l.last()).filter(|(a, b)| b[0] - a[0] > 0.015)?;
        let (y, from, to) = ((a[0] + b[0]) / 2.0, a[1].max(b[1]), a[2].min(b[2]));
        let out = |x: f64| if way == 0 { Vec2::new(x, y) } else { Vec2::new(y, x) };
        Some([out(from), out(to)].map(|q| p.c + p.u * q.x + p.u.perp() * q.y))
    });
    let goes_on = |way: usize| {
        let d = if way == 0 { p.u } else { p.u.perp() };
        ends.iter().filter_map(|(k, _): &(usize, usize)| bands.get(*k)).any(|b| b.c.tangent(b.s0).dot(d).abs() > 0.99)
    };
    match crossed {
        Some([a, b]) => Stands::Crossed(a, b),
        None if glass.iter().enumerate().any(|(way, n)| *n > 1 && !goes_on(way)) => Stands::Glazed,
        None if !ends.is_empty() => Stands::Held(ends),
        None => Stands::Free,
    }
}
