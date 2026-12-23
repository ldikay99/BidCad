//! Floors and roofs: what they leave open, and where two are in each other.
//!
//! They are looked at on a grid, away from the walls: what is thinner than the step between two
//! points, half a metre, is not seen.

use std::collections::{BTreeSet, VecDeque};

use bidcad_geom::{Bounds2, Vec2};
use bidcad_scene::plan::RoofChoice;
use serde_json::json;

use super::super::metres;
use super::{Finding, House, Severity, Thing, What};

/// Between two points, metres; more where there would be too many.
const STEP: f64 = 0.5;
const MOST: f64 = 4_000.0;
/// From the outer face of the walls, metres.
const EDGE: f64 = 0.35;
/// The smallest hole and the smallest overlap that are told, square metres.
const HOLE: f64 = 1.0;
const DOUBLE: f64 = 0.5;

struct Grid {
    step: f64,
    min: Vec2,
}

impl Grid {
    fn new(b: &Bounds2, u: f64) -> Grid {
        let step = (STEP * u).max((b.width() * b.height() / MOST).sqrt());
        Grid { step, min: b.min }
    }
    fn at(&self, c: (i64, i64)) -> Vec2 {
        self.min + Vec2::new(c.0 as f64 + 0.5, c.1 as f64 + 0.5) * self.step
    }
    /// The cells of a box whose middle is wanted.
    fn cells(&self, b: &Bounds2, want: impl Fn(Vec2) -> bool) -> BTreeSet<(i64, i64)> {
        let n = |v: f64| (v / self.step).ceil().clamp(0.0, 2.0 * MOST) as i64;
        let (w, h) = (n(b.width()), n(b.height()));
        let all = (0..w).flat_map(|x| (0..h).map(move |y| (x, y)));
        all.take(4 * MOST as usize).filter(|c| want(self.at(*c))).collect()
    }
    /// Cells beside each other, each patch by itself, the largest first.
    fn patches(&self, mut l: BTreeSet<(i64, i64)>) -> Vec<Vec<(i64, i64)>> {
        let mut out = Vec::new();
        while let Some(first) = l.pop_first() {
            let (mut patch, mut next) = (vec![first], VecDeque::from([first]));
            while let Some((x, y)) = next.pop_front() {
                for c in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                    if l.remove(&c) {
                        patch.push(c);
                        next.push_back(c);
                    }
                }
            }
            out.push(patch);
        }
        out.sort_by_key(|p| std::cmp::Reverse(p.len()));
        out
    }
    fn area(&self, n: usize) -> f64 {
        n as f64 * self.step * self.step
    }
    /// The cell nearest to the middle of the patch: a point of it.
    fn middle(&self, p: &[(i64, i64)]) -> Vec2 {
        let n = p.len().max(1) as f64;
        let m = p.iter().fold(Vec2::ZERO, |a, c| a + self.at(*c)) / n;
        p.iter().map(|c| self.at(*c)).min_by(|a, b| a.dist(m).total_cmp(&b.dist(m))).unwrap_or(m)
    }
}

/// Well inside of the building.
fn deep(h: &House, level: usize, p: Vec2) -> bool {
    let e = EDGE * h.u;
    [(0.0, 0.0), (e, e), (-e, e), (-e, -e), (e, -e)].into_iter().all(|(x, y)| h.inside(level, p + Vec2::new(x, y)))
}

fn bounds(h: &House, level: usize) -> Bounds2 {
    Bounds2::from_points(h.levels.get(level).into_iter().flat_map(|l| l.prints.iter().flatten().copied()))
}

pub(super) fn check(h: &House, out: &mut Vec<Finding>) {
    if h.built {
        let slabs: Vec<&Thing> = h.things.iter().filter(|t| matches!(t.what, What::Slab | What::Sheet | What::Landing)).collect();
        for l in 0..h.levels.len() {
            if h.with_floors() {
                floors(h, l, &slabs, out);
            }
            if !matches!(h.options().roof, RoofChoice::None) {
                roofs(h, l, out);
            }
        }
    }
    twice(h, out);
}

/// Places of a storey without a floor.
fn floors(h: &House, l: usize, slabs: &[&Thing], out: &mut Vec<Finding>) {
    let (u, b) = (h.u, bounds(h, l));
    let Some(level) = h.levels.get(l).filter(|_| !b.is_empty()) else { return };
    let heights: Vec<f64> = std::iter::once(level.floor).chain(level.parts.iter().copied()).collect();
    let own: Vec<&&Thing> = slabs.iter().filter(|t| heights.iter().any(|f| t.hi > f - 0.15 * u && t.hi < f + 0.08 * u)).collect();
    // Stairs come up and shafts run through. (A stair takes the whole of its opening, also one that
    // ends under the floor and needs the room over the head.)
    let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let stairs: Vec<Bounds2> = h
        .things
        .iter()
        .filter(|t| matches!(t.what, What::Stair | What::Landing) && t.lo < level.floor - 0.2 * u && t.hi > low - 2.3 * u)
        .map(|t| t.b.expand(0.4 * u))
        .collect();
    let shaft = |p: Vec2| h.r.found.shafts.iter().any(|s| s.level + 1 == l && Bounds2::from_points([s.min, s.max]).expand(0.2 * u).contains(p));
    let g = Grid::new(&b, u);
    let open = |p: Vec2| deep(h, l, p) && !own.iter().any(|t| t.covers(p)) && !stairs.iter().any(|s| s.contains(p)) && !shaft(p);
    for patch in g.patches(g.cells(&b, open)) {
        let area = g.area(patch.len());
        if area < HOLE * u * u {
            break;
        }
        let p = g.middle(&patch);
        let f = Finding::new(
            "slab-missing",
            Severity::Error,
            p.to3(level.floor),
            format!("\"{}\" has no floor on about {} m2, and neither a stair nor a shaft goes through there.", level.name, metres(area / (u * u))),
            "Make the model again from the plan, draw the slab, or dismiss this if the room below is as high as two storeys.",
        );
        let f = f.says("slab-missing", json!({ "level": level.name, "area": square(area / (u * u)) }));
        out.push(h.again(f.on(h, Some(l)).because(place(h, l, p), format!("{:.0}", area / (u * u)))));
    }
}

fn square(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Places of a storey with nothing over it.
fn roofs(h: &House, l: usize, out: &mut Vec<Finding>) {
    let (u, b) = (h.u, bounds(h, l));
    let Some(level) = h.levels.get(l).filter(|_| !b.is_empty()) else { return };
    let low = level.parts.iter().copied().fold(level.floor, f64::min) + 1.8 * u;
    let over: Vec<&Thing> = h.things.iter().filter(|t| matches!(t.what, What::Slab | What::Roof) && t.hi > low).collect();
    let stairs: Vec<Bounds2> = h.of(What::Stair).filter(|t| t.hi > low).map(|t| t.b.expand(0.4 * u)).collect();
    let above = |p: Vec2| (l + 1..h.levels.len()).any(|k| h.inside(k, p));
    let g = Grid::new(&b, u);
    let open = |p: Vec2| deep(h, l, p) && !above(p) && !over.iter().any(|t| t.covers(p)) && !stairs.iter().any(|s| s.contains(p));
    for patch in g.patches(g.cells(&b, open)) {
        let area = g.area(patch.len());
        if area < HOLE * u * u {
            break;
        }
        let p = g.middle(&patch);
        let f = Finding::new(
            "roof-missing",
            Severity::Error,
            p.to3(level.floor + level.height),
            format!("\"{}\" has neither a storey nor a roof over it on about {} m2.", level.name, metres(area / (u * u))),
            "Make the model again from the plan or draw the roof, or dismiss this if it is meant to be open.",
        );
        let f = f.says("roof-missing", json!({ "level": level.name, "area": square(area / (u * u)) }));
        out.push(h.again(f.on(h, Some(l)).because(place(h, l, p), format!("{:.0}", area / (u * u)))));
    }
}

/// A place by its square of the building, so that it is the same one after a small change.
fn place(h: &House, l: usize, p: Vec2) -> String {
    let at = |v: f64| (v / (2.0 * h.u)).round();
    format!("{}/{}/{}", h.levels.get(l).and_then(|l| l.storey).unwrap_or(0), at(p.x), at(p.y))
}

/// Slabs that are in each other, and roofs.
fn twice(h: &House, out: &mut Vec<Finding>) {
    let u = h.u;
    let list: Vec<&Thing> = h.things.iter().filter(|t| matches!(t.what, What::Slab | What::Roof)).take(5_000).collect();
    for (i, a) in list.iter().enumerate() {
        for b in list.iter().skip(i + 1) {
            let deep = a.hi.min(b.hi) - a.lo.max(b.lo);
            if a.what != b.what || deep < 0.02 * u {
                continue;
            }
            let both = Bounds2 { min: a.b.min.max(b.b.min), max: a.b.max.min(b.b.max) };
            if both.min.x >= both.max.x || both.min.y >= both.max.y {
                continue;
            }
            let g = Grid::new(&both, u * 0.5);
            // (Thin strips are a slab let into the edge of another.)
            let e = 0.15 * u;
            let common = |p: Vec2| {
                [(e, 0.0), (-e, 0.0), (0.0, e), (0.0, -e)].into_iter().all(|(x, y)| {
                    let q = p + Vec2::new(x, y);
                    a.covers(q) && b.covers(q)
                })
            };
            let patches = g.patches(g.cells(&both, common));
            let area = g.area(patches.first().map_or(0, Vec::len));
            if area < DOUBLE * u * u {
                continue;
            }
            let p = patches.first().map(|p| g.middle(p)).unwrap_or_default();
            let level = h.level_at(a.hi.min(b.hi) + 0.1 * u);
            let what = if a.what == What::Roof { "roofs" } else { "slabs" };
            let f = Finding::new(
                "slab-overlap",
                Severity::Warning,
                p.to3(a.hi.min(b.hi)),
                format!("The {what} \"{}\" and \"{}\" are in each other on about {} m2.", a.name(), b.name(), metres(area / (u * u))),
                "Erase one of them, or cut it where the other is.",
            )
            .says(
                if a.what == What::Roof { "roof-overlap" } else { "slab-overlap" },
                json!({ "first": a.name(), "second": b.name(), "area": square(area / (u * u)) }),
            );
            let about =
                if a.sources.is_empty() || b.sources.is_empty() { place(h, level.unwrap_or(0), p) } else { format!("{}-{}", a.key(), b.key()) };
            out.push(f.on(h, level).of(&[a, b]).because(about, format!("{} {:.0}", metres(deep / u), area / (u * u))));
            if out.len() > 2_000 {
                return;
            }
        }
    }
}
