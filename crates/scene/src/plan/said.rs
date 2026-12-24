//! What somebody said about shapes of the plan: this is a wall, this is a sofa, this is nothing.
//!
//! It is known by the objects of the drawing it was said about, or for a wall by its place, so it
//! holds when the plan is read again. Said of the same shape elsewhere too, it is looked for
//! stroke by stroke, also turned and mirrored.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::{Handle, OpeningKind};
use bidcad_geom::Vec2;

use super::{
    LayerRole, Said, SaidIs, Work,
    bands::Band,
    carrier::Carrier,
    flatten::{LayerP, Sheet, Symbol},
    openings::{Hint, Spot},
    pieces, words,
};
use crate::components;

/// Most things said that are read, and most places each stands for.
const MOST: usize = 2_000;
const PLACES: usize = 500;

/// What was said, on the sheet.
#[derive(Default)]
pub(super) struct Told {
    pub walls: Vec<Band>,
    /// Lines along which there is no wall.
    pub none: Vec<(Vec2, Vec2)>,
    pub hints: Vec<Hint>,
    pub things: Vec<(Symbol, &'static str)>,
    /// What could not be used, in plain words.
    pub notes: Vec<String>,
}

/// The component a word means: its id, or a word of any language for it.
pub(super) fn component(word: &str) -> Option<&'static str> {
    let word = word.trim();
    components::find(word).map(|c| c.id).or_else(|| words::block_kind(word).filter(|id| !id.starts_with('@') && components::find(id).is_some()))
}

/// Read what was said, and take the objects it is about away from the rest of the recognition.
pub(super) fn read(s: &mut Sheet, said: &[Said], thickness: f64, work: &mut Work) -> Told {
    let mut out = Told::default();
    if said.is_empty() {
        return out;
    }
    let of: BTreeMap<Handle, u32> = s.sources.iter().enumerate().filter_map(|(i, h)| Some((*h, u32::try_from(i).ok()?))).collect();
    let mut gone: BTreeSet<u32> = BTreeSet::new();
    let mut lost = 0usize;
    let mut found: Vec<(&Said, Symbol, (bool, usize))> = Vec::new();
    for (n, x) in said.iter().take(MOST).enumerate() {
        let line = x.line.map(|l| l.map(|p| (p - s.origin) * s.mpu)).filter(|[a, b]| {
            let d = a.dist(*b);
            d.is_finite() && d > 1e-4
        });
        if let (Some([a, b]), SaidIs::Nothing | SaidIs::Wall) = (line, &x.is) {
            if x.is == SaidIs::Nothing {
                out.none.push((a, b));
            } else {
                let t = x.thickness.map(|t| t * s.mpu).filter(|t| t.is_finite() && *t > 0.01 && *t < 2.0).unwrap_or(thickness);
                out.walls.push(Band { c: Carrier::Line { o: a, d: (b - a).normalized() }, s0: 0.0, s1: a.dist(b), t, src: sources(&of, &x.handles) });
            }
            continue;
        }
        let src: BTreeSet<u32> = sources(&of, &x.handles).into_iter().collect();
        let places = pieces::drawn(s, &src, x.alike, PLACES, work);
        if places.is_empty() {
            lost += 1;
            continue;
        }
        // (The first place is what it was said about, the others are drawn like it.)
        found.extend(places.into_iter().enumerate().map(|(i, y)| (x, y, (i == 0, n))));
    }
    // What was said last about a shape holds, and what was said about itself before what was said
    // about one like it.
    let mut holds: BTreeMap<u32, (bool, usize)> = BTreeMap::new();
    for (_, y, by) in &found {
        for src in &y.sources {
            holds.entry(*src).and_modify(|b| *b = (*b).max(*by)).or_insert(*by);
        }
    }
    found.retain(|(_, y, by)| 2 * y.sources.iter().filter(|src| holds.get(src) == Some(by)).count() >= y.sources.len().max(1));
    for (x, y, _) in found {
        let size = y.size();
        // Along the longer side, through the middle.
        let (half, deep, along) = if size.x >= size.y { (size.x / 2.0, size.y, Vec2::X) } else { (size.y / 2.0, size.x, Vec2::Y) };
        let (c, d) = (y.center(), y.place.apply_vec(along).normalized());
        match &x.is {
            SaidIs::Nothing => gone.extend(&y.sources),
            SaidIs::Wall => {
                let t = x.thickness.map(|t| t * s.mpu).filter(|t| *t > 0.01 && *t < 2.0).unwrap_or(if deep > 0.03 { deep } else { thickness });
                out.walls.push(Band { c: Carrier::Line { o: c - d * half, d }, s0: 0.0, s1: 2.0 * half, t, src: y.sources });
            }
            SaidIs::Door | SaidIs::Window | SaidIs::Passage => {
                let kind = match x.is {
                    SaidIs::Door => OpeningKind::Door,
                    SaidIs::Window => OpeningKind::Window,
                    _ => OpeningKind::Hole,
                };
                let n = d.perp();
                let spot = |a: Vec2, b: Vec2| Spot { a, b, hinge: None, swing: None };
                let mut spots = vec![spot(c - d * half, c + d * half)];
                // A leaf and its arc stand before the wall: one side of their box lies in it.
                if deep > 0.3 {
                    let e = deep / 2.0;
                    spots.extend([n * e, -n * e].map(|o| spot(c - d * half + o, c + d * half + o)));
                    spots.extend([d * half, -d * half].map(|o| spot(c - n * e + o, c + n * e + o)));
                }
                out.hints.push(Hint { kind, spots, firm: true, sill: None, head: None, mark: String::new(), src: y.sources, doubt: None });
            }
            SaidIs::Thing(word) => match component(word) {
                Some(id) => {
                    gone.extend(&y.sources);
                    out.things.push((y, id));
                }
                None => lost += 1,
            },
        }
    }
    if !gone.is_empty() {
        let layer = u32::try_from(s.layers.len()).unwrap_or(u32::MAX);
        s.layers.push(LayerP { name: "said".into(), role: LayerRole::Ignore });
        let put = |t: &mut super::flatten::Tag| {
            if gone.contains(&t.src) {
                t.layer = layer;
            }
        };
        s.lines.iter_mut().for_each(|l| put(&mut l.tag));
        s.arcs.iter_mut().for_each(|l| put(&mut l.tag));
        s.circles.iter_mut().for_each(|l| put(&mut l.2));
        s.ellipses.iter_mut().for_each(|l| put(&mut l.1));
        s.loops.iter_mut().for_each(|l| put(&mut l.tag));
        s.wides.iter_mut().for_each(|l| put(&mut l.tag));
        s.symbols.iter_mut().for_each(|l| put(&mut l.tag));
    }
    if lost > 0 {
        let n = if lost == 1 { "One correction of the plan was".into() } else { format!("{lost} corrections of the plan were") };
        out.notes.push(format!("{n} not used: the objects they were said about are not on the plan any more."));
    }
    out
}

fn sources(of: &BTreeMap<Handle, u32>, handles: &[Handle]) -> Vec<u32> {
    let mut v: Vec<u32> = handles.iter().take(10_000).filter_map(|h| of.get(h)).copied().collect();
    v.sort_unstable();
    v.dedup();
    v
}

impl Told {
    /// The walls that were found with those that were said, and without those that are none.
    pub fn correct(&self, bands: &mut Vec<Band>) {
        if self.walls.is_empty() && self.none.is_empty() {
            return;
        }
        let ends = |b: &Band| match b.c {
            Carrier::Line { o, d } => Some((o + d * b.s0, o + d * b.s1)),
            _ => None,
        };
        // A piece along another line: how much of it lies on that.
        let on = |b: &Band, p: Vec2, q: Vec2| -> bool {
            let Some((a, e)) = ends(b) else { return false };
            let d = (q - p).normalized();
            let len = p.dist(q);
            let (x, y) = ((a - p).dot(d), (e - p).dot(d));
            let common = x.max(y).min(len) - x.min(y).max(0.0);
            d.cross(a - p).abs() < 0.06 && d.cross(e - p).abs() < 0.06 && common > 0.5 * a.dist(e)
        };
        bands.retain(|b| !self.none.iter().any(|(p, q)| on(b, *p, *q)));
        for w in &self.walls {
            if let Some((p, q)) = ends(w) {
                bands.retain(|b| !on(b, p, q));
            }
            bands.push(w.clone());
        }
    }
    /// Whether an opening lies where there is no wall: a door goes with its wall.
    pub fn opens_nothing(&self, h: &Hint) -> bool {
        let on = |s: &Spot, p: Vec2, q: Vec2| [s.a, s.b].iter().all(|e| super::poly::seg_dist(*e, p, q) < 0.15);
        self.none.iter().any(|(p, q)| h.spots.iter().any(|s| on(s, *p, *q)))
    }
    /// Whether something was said about a line that may be a wall.
    pub fn settles(&self, a: Vec2, b: Vec2) -> bool {
        let m = a.mid(b);
        let near = |p: Vec2, q: Vec2| super::poly::seg_dist(m, p, q) < 0.08;
        self.none.iter().any(|(p, q)| near(*p, *q))
            || self.walls.iter().any(|w| match w.c {
                Carrier::Line { o, d } => near(o + d * w.s0, o + d * w.s1),
                _ => false,
            })
    }
}
