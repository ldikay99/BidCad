//! Doors and windows: where they are drawn, which wall they are in, and how large they are.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::OpeningKind;
use bidcad_geom::Vec2;

use super::{
    LayerRole, OpeningSize, OpeningSizes, RoomKind, Work,
    carrier::Carrier,
    flatten::{Mark, Sheet, Symbol, Tag},
    walls::{Open, Run, Wall},
    words,
};

/// Shortest and longest door leaf.
const LEAF: std::ops::RangeInclusive<f64> = 0.38..=1.7;
/// Narrowest and widest window looked for.
const WINDOW: std::ops::RangeInclusive<f64> = 0.3..=12.0;
/// A passage up to this wide has a lintel; a wider one is open to the ceiling.
pub(super) const LINTEL: f64 = 1.6;

/// One way an opening can lie: along `a`-`b`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    pub a: Vec2,
    pub b: Vec2,
    pub hinge: Option<Vec2>,
    pub swing: Option<Vec2>,
}

/// Something drawn that is a door or a window, before its wall is known.
#[derive(Clone, Debug)]
pub(super) struct Hint {
    pub kind: OpeningKind,
    /// The likely one first.
    pub spots: Vec<Spot>,
    /// It is an opening even where the wall is drawn through.
    pub firm: bool,
    pub sill: Option<f64>,
    pub head: Option<f64>,
    pub mark: String,
    pub src: Vec<u32>,
    pub doubt: Option<&'static str>,
}

/// Openings found, and what they were made of.
#[derive(Debug, Default)]
pub(super) struct Hints {
    pub list: Vec<Hint>,
    /// Indices in [`Sheet::symbols`] that are doors or windows.
    pub symbols: BTreeSet<usize>,
}

/// A door's swing.
pub(super) struct Swing {
    pub hinge: Vec2,
    pub jamb: Vec2,
    /// Where the leaf ends when the door stands open.
    pub open: Vec2,
    leaf: bool,
    /// Both ends of the arc have a line from the hinge: one is the leaf, the other closes the
    /// opening, and only the wall tells which.
    pub either: bool,
    src: Vec<u32>,
}

type ArcOf = (Vec2, f64, f64, f64, u32);
type Leaf = (Vec2, Vec2, u32);

/// Door swings: a quarter arc around the hinge, with the leaf from the hinge to one of its ends.
fn swings(arcs: &[ArcOf], lines: &[Leaf]) -> Vec<Swing> {
    let cell = |p: Vec2| ((p.x / 0.25).floor() as i64, (p.y / 0.25).floor() as i64);
    let mut near: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (i, (a, b, _)) in lines.iter().enumerate() {
        if (0.3..=1.9).contains(&a.dist(*b)) {
            near.entry(cell(*a)).or_default().push(i);
            near.entry(cell(*b)).or_default().push(i);
        }
    }
    let mut out = Vec::new();
    for (c, r, start, sweep, src) in arcs {
        if !LEAF.contains(r) || !(0.35..=2.9).contains(sweep) {
            continue;
        }
        let ends = [Vec2::polar(*c, *r, *start), Vec2::polar(*c, *r, start + sweep)];
        // The best line from the hinge to each end of the arc: how far off, and which.
        let mut best: [Option<(f64, u32)>; 2] = [None; 2];
        // How far beside each end there are lines, to tell a leaf drawn as a box from a threshold.
        let mut beside: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
        let (cx, cy) = cell(*c);
        for k in (-1..=1).flat_map(|i| (-1..=1).map(move |j| (cx + i, cy + j))) {
            for (a, b, s) in near.get(&k).into_iter().flatten().take(200).filter_map(|i| lines.get(*i)) {
                for (p, q) in [(a, b), (b, a)] {
                    let at_hinge = p.dist(*c);
                    if at_hinge > 0.1 * r + 0.03 {
                        continue;
                    }
                    for ((end, best), beside) in ends.iter().zip(&mut best).zip(&mut beside) {
                        let off = q.dist(*end) + at_hinge;
                        if q.dist(*end) >= 0.1 * r + 0.03 {
                            continue;
                        }
                        if best.is_none_or(|x| off < x.0 - 1e-9) {
                            *best = Some((off, *s));
                        }
                        let side = (*end - *c).normalized().cross(p.mid(*q) - *c);
                        if at_hinge.max(q.dist(*end)) < 0.065 && !beside.iter().any(|x| (x - side).abs() < 0.004) {
                            beside.push(side);
                        }
                    }
                }
            }
        }
        // Lines to both ends: a leaf has two sides and a threshold one; else only the wall tells.
        let [first, second] = &beside;
        let either = best.iter().all(Option::is_some) && first.len() == second.len();
        let e = match best {
            [Some(_), None] => 0,
            [Some(a), Some(b)] if either => usize::from(b.0 < a.0 - 1e-9),
            [Some(_), Some(_)] => usize::from(second.len() > first.len()),
            _ => 1,
        };
        let best = best.get(e).copied().flatten();
        let (Some(open), Some(jamb)) = (ends.get(e), ends.get(1 - e)) else { continue };
        let mut from = vec![*src];
        from.extend(best.map(|b| b.1));
        out.push(Swing { hinge: *c, jamb: *jamb, open: *open, leaf: best.is_some(), either, src: from });
    }
    out
}

/// The swings with a leaf among the loose lines and arcs of some layers.
/// The ends of the doors and windows that are blocks: a wall ends there, whatever its layer.
pub(super) fn drawn_blocks(s: &Sheet, work: &mut Work) -> Vec<(Vec2, Vec2)> {
    let mut out = Vec::new();
    for y in &s.symbols {
        if out.len() >= 4_000 || !work.take(1 + y.marks.len() as u64) {
            break;
        }
        out.extend(symbol(s, y).into_iter().flatten().flat_map(|h| h.spots).map(|p| (p.a, p.b)));
    }
    out
}

pub(super) fn drawn_swings(s: &Sheet, pick: &dyn Fn(Tag) -> bool, work: &mut Work) -> Vec<Swing> {
    let arcs: Vec<ArcOf> = s.arcs.iter().filter(|a| pick(a.tag)).map(|a| (a.c, a.r, a.start, a.sweep, a.tag.src)).collect();
    let lines: Vec<Leaf> = s.lines.iter().filter(|l| pick(l.tag)).map(|l| (l.a, l.b, l.tag.src)).collect();
    if !work.take((arcs.len() + lines.len()) as u64) {
        return Vec::new();
    }
    let mut out: Vec<Swing> = Vec::new();
    for w in swings(&arcs, &lines).into_iter().filter(|w| w.leaf).take(2_000) {
        if w.either {
            out.push(Swing { jamb: w.open, open: w.jamb, src: w.src.clone(), ..w });
        }
        out.push(w);
    }
    out
}

fn swing_hint(s: &Swing, firm: bool) -> Hint {
    let spot = |jamb: Vec2, open: Vec2| {
        // The leaf may stand open less or more than a right angle: its side of the wall counts.
        let along = (jamb - s.hinge).normalized();
        let side = open - s.hinge;
        let across = side - along * side.dot(along);
        Spot { a: s.hinge, b: jamb, hinge: Some(s.hinge), swing: Some(across.normalized()) }
    };
    let mut spots = vec![spot(s.jamb, s.open)];
    if !s.leaf || s.either {
        spots.push(spot(s.open, s.jamb));
    }
    Hint { kind: OpeningKind::Door, spots, firm, sill: None, head: None, mark: String::new(), src: s.src.clone(), doubt: None }
}

/// Everything in the drawing that says "door" or "window".
pub(super) fn hints(s: &Sheet, runs: &[Run], work: &mut Work) -> Hints {
    let mut out = Hints::default();
    let role = |t: Tag| s.role(t);
    let usable = |t: Tag| matches!(role(t), LayerRole::Door | LayerRole::Unknown | LayerRole::Wall | LayerRole::Window);
    let arcs: Vec<ArcOf> = s.arcs.iter().filter(|a| usable(a.tag)).map(|a| (a.c, a.r, a.start, a.sweep, a.tag.src)).collect();
    let layer: BTreeMap<u32, LayerRole> = s.arcs.iter().map(|a| (a.tag.src, role(a.tag))).collect();
    let lines: Vec<Leaf> = s.lines.iter().filter(|l| usable(l.tag)).map(|l| (l.a, l.b, l.tag.src)).collect();
    if work.take((arcs.len() + lines.len()) as u64) {
        for w in swings(&arcs, &lines) {
            let door = w.src.first().and_then(|x| layer.get(x)) == Some(&LayerRole::Door);
            if w.leaf || door {
                out.list.push(swing_hint(&w, w.leaf && door || w.leaf));
            }
        }
    }
    for (i, y) in s.symbols.iter().enumerate() {
        if !work.take(1 + y.marks.len() as u64) {
            break;
        }
        if let Some(h) = symbol(s, y) {
            out.symbols.insert(i);
            out.list.extend(h);
        }
    }
    for r in runs {
        strips(s, r, work, &mut out.list);
    }
    out
}

/// The openings a block reference stands for; `None`: it is not a door or a window.
fn symbol(s: &Sheet, y: &Symbol) -> Option<Vec<Hint>> {
    let name = words::block_kind(&y.name);
    let role = s.role(y.tag);
    let size = y.size();
    let (long, short) = (size.x.max(size.y), size.x.min(size.y));
    let named = match name {
        Some("@door" | "@door2") => Some(OpeningKind::Door),
        Some("@slide") => Some(OpeningKind::SlidingDoor),
        Some("@garage") => Some(OpeningKind::GarageDoor),
        Some("@window") => Some(OpeningKind::Window),
        Some(_) => return None,
        None => match role {
            LayerRole::Door => Some(OpeningKind::Door),
            LayerRole::Window => Some(OpeningKind::Window),
            _ => None,
        },
    };
    if long > 12.0 || long < 0.3 {
        return None;
    }
    let to = |p: Vec2| y.place.apply(p);
    let mut arcs: Vec<ArcOf> = Vec::new();
    let mut lines: Vec<Leaf> = Vec::new();
    for m in &y.marks {
        match m {
            Mark::Arc(c, r, start, sweep) => arcs.push((*c, *r, *start, *sweep, y.tag.src)),
            Mark::Line(a, b) => lines.push((*a, *b, y.tag.src)),
            Mark::Loop(p) => lines.extend(super::poly::edges(p).map(|(a, b)| (a, b, y.tag.src))),
            _ => {}
        }
    }
    let found: Vec<Swing> = swings(&arcs, &lines)
        .into_iter()
        .map(|w| Swing { hinge: to(w.hinge), jamb: to(w.jamb), open: to(w.open), ..w })
        .filter(|w| w.leaf || named.is_some())
        .collect();
    let text = |k: &[&str]| -> Option<&str> {
        y.attribs.iter().find(|(t, _)| k.iter().any(|k| words::words(t).iter().any(|w| w == k))).map(|(_, v)| v.as_str())
    };
    let mark = y.attribs.iter().find(|(_, v)| words::is_mark(v)).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
    let sized = |mut h: Hint| {
        let w = h.spots.first().map_or(long, |s| s.a.dist(s.b));
        let door = !matches!(h.kind, OpeningKind::Window);
        for t in std::iter::once(y.name.as_str()).chain(y.attribs.iter().map(|a| a.1.as_str())) {
            if h.head.is_none() {
                h.head = words::opening_size(t, w, door).1;
            }
        }
        let metres = |v: &str, lo: f64, hi: f64| {
            let n: f64 = v.trim().trim_end_matches(|c: char| c.is_alphabetic()).trim().replace(',', ".").parse().ok()?;
            [1.0, 0.01, 0.001, 0.0254].into_iter().map(|u| n * u).find(|x| (lo..=hi).contains(x))
        };
        h.head = text(&["height", "alto", "altura", "hoehe", "hohe", "hauteur", "altezza", "h"]).and_then(|v| metres(v, 0.3, 4.0)).or(h.head);
        h.sill =
            text(&["sill", "antepecho", "peitoril", "allege", "bruestung", "brustung", "davanzale", "sillheight"]).and_then(|v| metres(v, 0.0, 2.5));
        h.mark.clone_from(&mark);
        h
    };
    if !found.is_empty() && named != Some(OpeningKind::Window) && (named.is_some() || found.iter().all(|w| w.leaf) && long < 2.6 && found.len() <= 2)
    {
        return Some(found.iter().map(|w| sized(swing_hint(w, true))).collect());
    }
    let kind = named?;
    if short > 0.7 * long && long < 0.65 {
        // A small round or square thing on a door layer is a tag.
        return None;
    }
    // Without a swing: along its longer side, through its middle, its edges or its insertion.
    let b = y.bounds;
    let c = b.center();
    let mut spots = Vec::new();
    let mut add = |a: Vec2, q: Vec2| spots.push(Spot { a: to(a), b: to(q), hinge: None, swing: None });
    let rows = |lo: f64, hi: f64, mid: f64| [mid, lo, hi, 0.0f64.clamp(lo, hi)];
    if size.x >= size.y * 0.9 {
        for v in rows(b.min.y, b.max.y, c.y) {
            add(Vec2::new(b.min.x, v), Vec2::new(b.max.x, v));
        }
    }
    if size.y >= size.x * 0.9 {
        for v in rows(b.min.x, b.max.x, c.x) {
            add(Vec2::new(v, b.min.y), Vec2::new(v, b.max.y));
        }
    }
    let mut kind = kind;
    let mut doubt = None;
    if kind == OpeningKind::Door {
        // A door block without a swing slides.
        if short < 0.35 * long && long > 1.3 {
            kind = OpeningKind::SlidingDoor;
        } else {
            doubt = Some("the block shows no swing, so the hinge side is a guess");
        }
        if name == Some("@door2") {
            kind = OpeningKind::DoubleDoor;
        }
    }
    Some(vec![sized(Hint { kind, spots, firm: true, sill: None, head: None, mark: String::new(), src: y.sources.clone(), doubt })])
}

/// Windows and sliding doors drawn as loose lines along a wall.
fn strips(s: &Sheet, r: &Run, work: &mut Work, out: &mut Vec<Hint>) {
    let (Some(first), Some(last)) = (r.pieces.first(), r.pieces.last()) else { return };
    let (lo, hi) = (first.s0 - 4.0, last.s1 + 4.0);
    let half = r.t / 2.0;
    // (start, end, offset, role, source)
    let mut found: Vec<(f64, f64, f64, LayerRole, u32)> = Vec::new();
    let mut caps: Vec<f64> = Vec::new();
    match r.c {
        Carrier::Line { d, .. } => {
            for l in &s.lines {
                if !work.take(1) {
                    return;
                }
                let role = s.role(l.tag);
                if !matches!(role, LayerRole::Window | LayerRole::Door | LayerRole::Unknown | LayerRole::Wall) {
                    continue;
                }
                let (x, y) = (r.c.side(l.a), r.c.side(l.b));
                let v = l.b - l.a;
                let len = v.len();
                if x.abs().max(y.abs()) > half + 0.05 || len < 0.05 {
                    continue;
                }
                let (a, b) = (r.c.param(l.a), r.c.param(l.b));
                let (a, b) = (a.min(b), a.max(b));
                if b < lo || a > hi {
                    continue;
                }
                if (x - y).abs() > 0.7 * r.t && b - a < 0.05 {
                    caps.push((a + b) / 2.0);
                } else if d.cross(v).abs() < 0.03 * len && WINDOW.contains(&(b - a)) {
                    found.push((a, b, (x + y) / 2.0, role, l.tag.src));
                }
            }
        }
        Carrier::Arc { c, r: rad, a0 } => {
            for a in &s.arcs {
                if !work.take(1) {
                    return;
                }
                let role = s.role(a.tag);
                if !matches!(role, LayerRole::Window | LayerRole::Door | LayerRole::Unknown) || a.c.dist(c) > 0.03 || (a.r - rad).abs() > half + 0.05
                {
                    continue;
                }
                let m = super::carrier::wrap(a.start + a.sweep / 2.0 - a0) * rad;
                let h = a.sweep * rad / 2.0;
                if WINDOW.contains(&(2.0 * h)) {
                    found.push((m - h, m + h, rad - a.r, role, a.tag.src));
                }
            }
        }
    }
    // Without layers to go by, gap by gap: what is drawn within one, whatever else runs through.
    glazed(r, &found, &caps, half, work, out);
    let mut group = |keep: &dyn Fn(&(f64, f64, f64, LayerRole, u32)) -> bool, test: &dyn Fn(f64, f64, &[f64]) -> Option<(OpeningKind, bool)>| {
        let mut list: Vec<(f64, f64, f64, LayerRole, u32)> = found.iter().copied().filter(|f| keep(f)).collect();
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut at = 0usize;
        while let Some(f) = list.get(at).copied() {
            let (s0, mut s1) = (f.0, f.1);
            let mut offs = vec![f.2];
            let mut src = vec![f.4];
            at += 1;
            while let Some(g) = list.get(at).copied().filter(|g| g.0 <= s1 + 0.02) {
                s1 = s1.max(g.1);
                offs.push(g.2);
                src.push(g.4);
                at += 1;
            }
            offs.sort_by(f64::total_cmp);
            offs.dedup_by(|a, b| (*a - *b).abs() < 0.004);
            if let Some((kind, firm)) = test(s0, s1, &offs).filter(|_| WINDOW.contains(&(s1 - s0))) {
                src.sort_unstable();
                src.dedup();
                let spot = Spot { a: r.c.at(s0), b: r.c.at(s1), hinge: None, swing: None };
                out.push(Hint { kind, spots: vec![spot], firm, sill: None, head: None, mark: String::new(), src, doubt: None });
            }
        }
    };
    let strict = |f: &(f64, f64, f64, LayerRole, u32)| f.2.abs() <= half + 0.012;
    let in_gap = |a: f64, b: f64| r.gaps().any(|(g, h)| (g - a).abs() < 0.08 && (h - b).abs() < 0.08);
    group(&|f| f.3 == LayerRole::Window && strict(f), &|_, _, _| Some((OpeningKind::Window, true)));
    // Lines on a door layer: panels inside the wall slide, lines along its faces mark a passage.
    group(&|f| f.3 == LayerRole::Door && f.2.abs() < half - 0.006, &|_, _, _| Some((OpeningKind::SlidingDoor, true)));
    group(&|f| f.3 == LayerRole::Door && strict(f), &|a, b, _| in_gap(a, b).then_some((OpeningKind::Hole, false)));
    // Lines that fill a gap, or lines inside a wall between two jambs.
    let capped = |a: f64, b: f64| caps.iter().any(|c| (c - a).abs() < 0.03) && caps.iter().any(|c| (c - b).abs() < 0.03);
    // What runs on over more jambs is the faces of the wall together with its windows.
    let on = |a: f64, b: f64| caps.iter().any(|c| *c > a + 0.05 && *c < b - 0.05);
    group(&|f| f.3 == LayerRole::Unknown && strict(f), &|a, b, o| {
        let inner = o.iter().any(|x| x.abs() < half - 0.006);
        (in_gap(a, b) || capped(a, b) && !on(a, b)).then_some(if inner { (OpeningKind::Window, true) } else { (OpeningKind::Hole, false) })
    });
    group(&|f| f.3 == LayerRole::Wall && f.2.abs() < half - 0.012, &|a, b, _| {
        (b - a <= 6.0 && (capped(a, b) || in_gap(a, b))).then_some((OpeningKind::Window, true))
    });
}

/// Windows drawn as loose lines on no telling layer: lines inside the wall that fill a gap in it,
/// or fill what lies between two lines across it. A line that runs on past the gap (an axis, a
/// floor board, a dimension) is none of them.
fn glazed(r: &Run, found: &[(f64, f64, f64, LayerRole, u32)], caps: &[f64], half: f64, work: &mut Work, out: &mut Vec<Hint>) {
    /// Least share of an opening that its glass and frames fill.
    const FULL: f64 = 0.75;
    let inner: Vec<&(f64, f64, f64, LayerRole, u32)> =
        found.iter().filter(|f| f.3 == LayerRole::Unknown && f.2.abs() < half - 0.006).take(4_000).collect();
    if inner.is_empty() {
        return;
    }
    // How much of `a`-`b` the lines that lie in it fill, and which they are.
    let filled = |a: f64, b: f64, over: f64| -> (f64, Vec<u32>) {
        let mut spans: Vec<(f64, f64, u32)> = inner.iter().filter(|f| f.0 > a - over && f.1 < b + over).map(|f| (f.0, f.1, f.4)).collect();
        spans.sort_by(|x, y| x.0.total_cmp(&y.0));
        let (mut at, mut sum) = (a, 0.0);
        for (x, y, _) in &spans {
            let (x, y) = (x.max(at), y.min(b));
            if y > x {
                sum += y - x;
                at = y;
            }
        }
        let mut src: Vec<u32> = spans.into_iter().map(|s| s.2).collect();
        src.sort_unstable();
        src.dedup();
        (sum / (b - a).max(1e-9), src)
    };
    let mut window = |a: f64, b: f64, src: Vec<u32>| {
        if WINDOW.contains(&(b - a)) {
            let spot = Spot { a: r.c.at(a), b: r.c.at(b), hinge: None, swing: None };
            out.push(Hint {
                kind: OpeningKind::Window,
                spots: vec![spot],
                firm: true,
                sill: None,
                head: None,
                mark: String::new(),
                src,
                doubt: None,
            });
        }
    };
    for (a, b) in r.gaps() {
        if !work.take(1 + inner.len() as u64) {
            return;
        }
        let (full, src) = filled(a, b, 0.08);
        if full >= FULL {
            window(a, b, src);
        }
    }
    // Between two lines across a wall that is drawn through; panes beside each other are one
    // window.
    let mut at: Vec<f64> = caps.to_vec();
    at.sort_by(f64::total_cmp);
    at.dedup_by(|b, a| *b - *a < 0.02);
    let solid = |a: f64, b: f64| r.pieces.iter().any(|p| a > p.s0 - 0.03 && b < p.s1 + 0.03);
    let mut open: Option<(f64, f64, Vec<u32>)> = None;
    for (a, b) in at.iter().copied().zip(at.iter().copied().skip(1)) {
        if !work.take(1 + inner.len() as u64) {
            return;
        }
        let (full, src) = if solid(a, b) { filled(a, b, 0.03) } else { (0.0, Vec::new()) };
        if full >= FULL {
            match &mut open {
                Some(o) => {
                    o.1 = b;
                    o.2.extend(src);
                }
                None => open = Some((a, b, src)),
            }
        } else if let Some((a, b, src)) = open.take() {
            window(a, b, src);
        }
    }
    if let Some((a, b, src)) = open {
        window(a, b, src);
    }
}

/// Marks written on the plan with their sizes from the schedules.
#[derive(Debug, Default)]
pub(super) struct Schedule {
    /// Column titles and cells, by mark. A mark may be in several tables, such as a short one
    /// beside the plan and a full one on its own sheet.
    rows: BTreeMap<String, Vec<(Vec<String>, Vec<String>)>>,
}

impl Schedule {
    /// Read the tables of the sheet: `Table` objects, and texts set out in rows.
    pub fn read(s: &Sheet) -> Schedule {
        let mut rows: BTreeMap<String, Vec<(Vec<String>, Vec<String>)>> = BTreeMap::new();
        let mut add = |table: &[Vec<String>]| {
            let mut head: Vec<String> = Vec::new();
            for r in table {
                let first = r.iter().find(|c| !c.trim().is_empty());
                match first {
                    Some(c) if words::is_mark(c) => {
                        let of = rows.entry(c.trim().to_uppercase()).or_default();
                        if of.len() < 8 {
                            of.push((head.clone(), r.clone()));
                        }
                    }
                    Some(_) if r.iter().any(|c| column(c).is_some()) => head.clone_from(r),
                    _ => {}
                }
            }
        };
        for t in &s.tables {
            add(t);
        }
        // Texts on one line, left to right.
        let mut lines: BTreeMap<i64, Vec<(f64, &str, f64)>> = BTreeMap::new();
        for t in s.texts.iter().filter(|t| t.h > 0.0 && t.value.len() < 80).take(20_000) {
            lines.entry((t.p.y / 0.05).round() as i64).or_default().push((t.p.x, t.value.as_str(), t.h));
        }
        let mut table: Vec<Vec<String>> = Vec::new();
        for (_, mut l) in lines.into_iter().rev() {
            l.sort_by(|a, b| a.0.total_cmp(&b.0));
            // A row is one table's: a wide space starts another one.
            let mut row: Vec<String> = Vec::new();
            let mut at = f64::NEG_INFINITY;
            for (x, v, h) in l {
                if x - at > 40.0 * h && !row.is_empty() {
                    table.push(std::mem::take(&mut row));
                }
                at = x;
                row.push(v.to_string());
            }
            table.push(row);
        }
        table.retain(|r| {
            r.len() >= 3
                || r.len() == 2 && r.get(1).is_some_and(|c| c.to_lowercase().contains(['x', '×']) && c.contains(|c: char| c.is_ascii_digit()))
        });
        add(&table);
        Schedule { rows }
    }

    /// Width, height and sill of a mark. `measured` is the width on the plan.
    fn size(&self, mark: &str, measured: f64, door: bool) -> Option<(Option<f64>, Option<f64>, Option<f64>)> {
        let all = self.rows.get(&mark.trim().to_uppercase())?;
        let found: Vec<_> = all.iter().filter_map(|(head, row)| Schedule::row(head, row, measured, door)).collect();
        // The one that also gives the height says most.
        found.iter().find(|x| x.1.is_some()).or(found.first()).copied()
    }

    /// What a window is by the words in its row: "Fixed, three panels", "Corrediza".
    fn says(&self, mark: &str) -> Option<OpeningKind> {
        self.rows.get(&mark.trim().to_uppercase())?.iter().flat_map(|(_, row)| row.iter().skip(1)).find_map(|c| words::window_kind(c))
    }

    fn row(head: &[String], row: &[String], measured: f64, door: bool) -> Option<(Option<f64>, Option<f64>, Option<f64>)> {
        let number = |c: &str| -> Option<f64> { words::length(c) };
        let of = |k: Column| head.iter().zip(row).find(|(h, _)| column(h) == Some(k)).and_then(|(_, c)| number(c));
        let whole = row.iter().skip(1).map(|c| words::opening_size(c, measured, door)).find(|x| x.1.is_some());
        let close = |v: f64| (v - measured).abs() < 0.12 * measured + 0.03;
        let unit = |v: f64| [1.0, 0.001, 0.01, 0.0254, 0.3048].into_iter().find(|u| close(v * u));
        let w = of(Column::Width);
        let u = w.and_then(unit);
        let scale = |v: f64, lo: f64, hi: f64| match u {
            Some(u) => Some(v * u).filter(|x| (lo..=hi).contains(x)),
            None => [1.0, 0.001, 0.01, 0.0254].into_iter().map(|u| v * u).find(|x| (lo..=hi).contains(x)),
        };
        let h = of(Column::Height).and_then(|v| scale(v, 0.25, 4.5));
        let sill = of(Column::Sill).and_then(|v| if v == 0.0 { Some(0.0) } else { scale(v, 0.02, 2.6) });
        let (ww, wh) = whole.unwrap_or((None, None));
        let width = w.zip(u).map(|(w, u)| w * u).or(ww);
        (width.is_some() || h.is_some() || wh.is_some() || sill.is_some()).then_some((width, h.or(wh), sill))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Width,
    Height,
    Sill,
}

fn column(head: &str) -> Option<Column> {
    let w = words::words(head);
    let any = |k: &[&str]| w.iter().any(|x| k.contains(&x.as_str()));
    if any(&["sill", "antepecho", "peitoril", "allege", "brustung", "bruestung", "davanzale", "alfeizar"]) {
        Some(Column::Sill)
    } else if any(&["height", "alto", "altura", "hohe", "hoehe", "hauteur", "altezza", "h"]) {
        Some(Column::Height)
    } else if any(&["width", "ancho", "breite", "largeur", "largura", "larghezza", "w", "b"]) {
        Some(Column::Width)
    } else {
        None
    }
}

/// Give the openings the marks written beside them.
pub(super) fn marks(s: &Sheet, walls: &mut [Wall], work: &mut Work) {
    // (Circuits, pipes and columns have marks of their own.)
    let of_openings = |t: Tag| {
        matches!(
            s.role(t),
            LayerRole::Annotation | LayerRole::Unknown | LayerRole::Wall | LayerRole::Door | LayerRole::Window | LayerRole::Site | LayerRole::Pattern
        )
    };
    let tags: Vec<(Vec2, &str)> = s.texts.iter().filter(|t| of_openings(t.tag) && words::is_mark(&t.value)).map(|t| (t.p, t.value.trim())).collect();
    let mut pairs: Vec<(f64, usize, usize, usize)> = Vec::new();
    for (i, w) in walls.iter().enumerate() {
        for (k, o) in w.opens.iter().enumerate().filter(|(_, o)| o.mark.is_empty() && o.gap.is_none()) {
            let door = is_door(o.kind);
            for (j, (p, t)) in tags.iter().enumerate() {
                if !work.take(1) {
                    return;
                }
                let first = t.chars().next().map(|c| c.to_ascii_uppercase()).unwrap_or(' ');
                // Any other letter only counts where nothing better is near.
                let (fits, more) = match first {
                    'D' | 'P' | 'T' => (door, 0.0),
                    'W' | 'V' | 'F' | 'J' => (!door || matches!(o.kind, OpeningKind::GlassSlider), 0.0),
                    _ => (true, 1.0),
                };
                let s = w.c.param(*p);
                let away = (o.s0 - s).max(s - o.s1).max(0.0) + w.c.side(*p).abs();
                if fits && away < 1.2 {
                    pairs.push((more + away + 0.2 * (s - (o.s0 + o.s1) / 2.0).abs(), i, k, j));
                }
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2, a.3).cmp(&(b.1, b.2, b.3))));
    let mut used = BTreeSet::new();
    for (_, i, k, j) in pairs {
        if let Some(o) = walls.get_mut(i).and_then(|w| w.opens.get_mut(k))
            && o.mark.is_empty()
            && let Some((_, t)) = tags.get(j)
            && used.insert(j)
        {
            o.mark = (*t).to_string();
        }
    }
}

pub(super) fn is_door(k: OpeningKind) -> bool {
    matches!(k, OpeningKind::Door | OpeningKind::DoubleDoor | OpeningKind::SlidingDoor | OpeningKind::GlassSlider | OpeningKind::GarageDoor)
}

/// What is known about an opening's surroundings.
pub(super) struct Around {
    pub rooms: (Option<RoomKind>, Option<RoomKind>),
    /// It is in an outer wall.
    pub outside: bool,
    /// A terrace, deck or balcony lies in front of it.
    pub terrace: bool,
    /// A worktop, bath or bed stands against the wall under it.
    pub blocked: bool,
    pub worktop: bool,
}

/// Settle an opening's kind and its height: from its own block, its mark in a schedule, or the
/// defaults for the place it is in. Returns whether the heights are defaults.
pub(super) fn settle(o: &mut Open, a: &Around, sizes: &OpeningSizes, schedule: &Schedule, height: f64) -> bool {
    // To the millimetre, so that a limit is met in every unit.
    let w = ((o.s1 - o.s0) * 1000.0).round() / 1000.0;
    let wet = [a.rooms.0, a.rooms.1].into_iter().flatten().any(RoomKind::wet);
    let garage = a.rooms.0 == Some(RoomKind::Garage) || a.rooms.1 == Some(RoomKind::Garage);
    if a.outside && garage && w >= 2.1 && matches!(o.kind, OpeningKind::Hole | OpeningKind::SlidingDoor | OpeningKind::Door | OpeningKind::DoubleDoor)
    {
        o.kind = OpeningKind::GarageDoor;
    }
    if o.kind == OpeningKind::SlidingDoor && a.outside {
        o.kind = OpeningKind::GlassSlider;
    }
    let listed = if o.mark.is_empty() { None } else { schedule.size(&o.mark, w, is_door(o.kind)) };
    let from = listed.unwrap_or((None, None, None));
    let said = if o.kind == OpeningKind::Window && !o.mark.is_empty() { schedule.says(&o.mark) } else { None };
    if said == Some(OpeningKind::GlassSlider) {
        o.kind = OpeningKind::GlassSlider;
    } else if o.kind == OpeningKind::Window && said.is_none() {
        let low = o.sill.or(from.2).map(|s| s < 0.1);
        let tall = o.head.or(from.1).is_some_and(|h| h >= 1.95);
        if low == Some(true) && w >= 1.2 || low.is_none() && !a.blocked && w >= 1.5 && a.outside && (a.terrace || tall) {
            o.kind = OpeningKind::GlassSlider;
            if low.is_none() && !tall {
                o.doubt = o.doubt.or(Some("drawn like a window, but it opens onto the terrace and nothing stands in front of it"));
            }
        }
    }
    let size: OpeningSize = match o.kind {
        OpeningKind::Hole => {
            if w > LINTEL {
                OpeningSize { sill: 0.0, head: height }
            } else {
                sizes.passage
            }
        }
        OpeningKind::Door | OpeningKind::DoubleDoor => sizes.door,
        OpeningKind::SlidingDoor => sizes.sliding_door,
        OpeningKind::GlassSlider => sizes.glass_slider,
        OpeningKind::GarageDoor => sizes.garage_door,
        _ if wet && w <= 1.3 => sizes.high_window,
        _ if a.worktop => sizes.kitchen_window,
        _ if w >= 3.0 => sizes.picture_window,
        _ => sizes.window,
    };
    if o.kind == OpeningKind::Window {
        o.kind = if let Some(k) = said {
            k
        } else if wet && w <= 1.3 {
            OpeningKind::AwningWindow
        } else if w >= 3.0 {
            OpeningKind::FixedWindow
        } else if w >= 1.4 {
            OpeningKind::SlidingWindow
        } else {
            OpeningKind::Window
        };
    }
    // A schedule's and a name's height is that of the opening, not of its head.
    let tall = o.head.or(from.1);
    let default = tall.is_none();
    let (sill, head) = if is_door(o.kind) || o.kind == OpeningKind::Hole {
        (o.sill.or(from.2).filter(|s| *s < 0.5).unwrap_or(size.sill), tall)
    } else {
        // A window's head stays at the usual height when only its own height is known.
        (o.sill.or(from.2).unwrap_or_else(|| tall.map_or(size.sill, |t| (size.head - t).max(0.0))), tall)
    };
    let top = head.map_or(size.head.max(sill + 0.2), |h| sill + h).min(height);
    let sill = sill.min(top - 0.1).max(0.0);
    o.sill = Some(sill);
    o.head = Some(top);
    default
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_leaf_tells_the_hinge_and_the_side() {
        // Hinge at the origin, closed along +X, open along +Y.
        let arcs = [(Vec2::ZERO, 0.9, 0.0, std::f64::consts::FRAC_PI_2, 0)];
        let s = swings(&arcs, &[(Vec2::new(0.0, 0.0), Vec2::new(0.0, 0.9), 1)]);
        assert!(s[0].leaf && s[0].jamb.near(Vec2::new(0.9, 0.0), 1e-9) && s[0].open.near(Vec2::new(0.0, 0.9), 1e-9));
        let h = swing_hint(&s[0], true);
        assert!(h.spots[0].swing.unwrap().near(Vec2::new(0.0, 1.0), 1e-9));
        // Without a leaf both ways are possible.
        assert_eq!(swing_hint(&swings(&arcs, &[])[0], false).spots.len(), 2);
    }

    #[test]
    fn schedules_give_sizes_by_mark() {
        let t = |r: &[&str]| r.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let s = Sheet {
            tables: vec![vec![t(&["MARK", "WIDTH", "HEIGHT", "SILL"]), t(&["W1", "1500", "1200", "900"]), t(&["D1", "3'-0\" x 7'-0\"", "", ""])]],
            ..Sheet::default()
        };
        let k = Schedule::read(&s);
        assert_eq!(k.size("w1", 1.5, false), Some((Some(1.5), Some(1.2), Some(0.9))));
        let d = k.size("D1", 0.91, true).unwrap();
        assert!((d.1.unwrap() - 2.1336).abs() < 1e-6);
        // A short table without heights does not hide the full one.
        let s = Sheet {
            tables: vec![
                vec![t(&["MARK", "ROOM"]), t(&["W2", "Living, 4400"])],
                vec![t(&["MARK", "SIZE", "TYPE"]), t(&["W2", "14'-5\" x 7'-6 1/2\"", "Fixed, three panels"])],
            ],
            ..Sheet::default()
        };
        let k = Schedule::read(&s);
        assert!((k.size("W2", 4.4, false).unwrap().1.unwrap() - 2.2987).abs() < 1e-3);
        assert_eq!(k.says("W2"), Some(OpeningKind::FixedWindow));
    }
}
