//! Walls from wall pieces: collinear pieces become runs, runs become walls with openings, and
//! walls are joined at corners and T junctions.

use std::collections::BTreeSet;

use bidcad_doc::OpeningKind;
use bidcad_geom::{PolyVertex, Vec2};

use super::{
    Work,
    bands::Band,
    carrier::{Carrier, wrap},
    openings::{Hint, Spot},
    poly,
};

/// Pieces this far apart sideways can be one wall.
const SAME_LINE: f64 = 0.02;
/// Thicknesses this close are one thickness.
const SAME_THICKNESS: f64 = 0.015;
/// A wall end this far beyond where it should meet another wall still meets it.
const JOIN: f64 = 0.12;
/// A gap in a wall narrower than this is no way through: its face is broken there, for example
/// where a partition that is not drawn, or is said to be none, met it.
pub(super) const NARROWEST: f64 = 0.4;
/// Most walls made.
const MAX_WALLS: usize = 4_000;

#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub s0: f64,
    pub s1: f64,
    pub src: Vec<u32>,
}

/// Collinear pieces of one thickness.
#[derive(Clone, Debug)]
pub(super) struct Run {
    pub c: Carrier,
    pub t: f64,
    /// Ordered along the axis, apart from each other.
    pub pieces: Vec<Piece>,
}

impl Run {
    /// The gaps between its pieces.
    pub fn gaps(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.pieces.windows(2).filter_map(|w| Some((w.first()?.s1, w.get(1)?.s0)))
    }
}

/// An opening on a wall's axis.
#[derive(Clone, Debug)]
pub(super) struct Open {
    pub kind: OpeningKind,
    pub s0: f64,
    pub s1: f64,
    pub hinge: Option<Vec2>,
    /// The way the leaf opens.
    pub swing: Option<Vec2>,
    pub sill: Option<f64>,
    pub head: Option<f64>,
    pub mark: String,
    pub src: Vec<u32>,
    pub doubt: Option<&'static str>,
    /// A gap without a door that may or may not be a passage.
    pub gap: Option<GapId>,
}

/// A gap that may be a passage: between two pieces of a run, or between the end of a run's piece
/// and another wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct GapId {
    pub run: usize,
    pub piece: usize,
    /// 0 before the piece's end wall-ward, 1 after it, 2 up to the next piece.
    pub at: u8,
}

/// How a wall's end meets another wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum End {
    Free,
    /// Ends at the axis of `with` at `at` (own axis); `other` along that wall.
    Meets {
        with: usize,
        at: f64,
        other: f64,
    },
    /// Continues in line as another wall's end.
    Inline {
        with: usize,
        end: usize,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Wall {
    pub c: Carrier,
    pub t: f64,
    /// Ends as drawn.
    pub lo: f64,
    pub hi: f64,
    /// Ends of its axis in the graph of walls.
    pub axis: [f64; 2],
    /// Ends of the solid.
    pub solid: [f64; 2],
    pub ends: [End; 2],
    pub opens: Vec<Open>,
    pub src: Vec<u32>,
    pub run: usize,
    pub first_piece: usize,
    pub last_piece: usize,
}

/// Put wall pieces together into runs.
pub(super) fn runs(mut bands: Vec<Band>, work: &mut Work) -> Vec<Run> {
    bands.sort_by(|a, b| poly::even(b.len()).total_cmp(&poly::even(a.len())));
    clean(&mut bands, work);
    let mut out: Vec<Run> = Vec::new();
    for b in bands {
        let (p, q) = (b.c.at(b.s0), b.c.at(b.s1));
        let mut host = None;
        for (i, r) in out.iter().enumerate() {
            if !work.take(1) {
                break;
            }
            if (r.t - b.t).abs() <= SAME_THICKNESS && same_axis(&r.c, &b, p, q) {
                host = Some(i);
                break;
            }
        }
        match host.and_then(|i| out.get_mut(i)) {
            Some(r) => {
                let (x, y) = match (r.c, b.c) {
                    (Carrier::Arc { r: rad, .. }, Carrier::Arc { r: rb, .. }) => {
                        let m = r.c.param(b.mid());
                        (m - (b.len() / 2.0) * rad / rb, m + (b.len() / 2.0) * rad / rb)
                    }
                    _ => (r.c.param(p).min(r.c.param(q)), r.c.param(p).max(r.c.param(q))),
                };
                r.pieces.push(Piece { s0: x, s1: y, src: b.src });
            }
            None => {
                if out.len() >= MAX_WALLS {
                    work.short = true;
                    break;
                }
                out.push(Run { c: b.c, t: b.t, pieces: vec![Piece { s0: b.s0, s1: b.s1, src: b.src }] });
            }
        }
    }
    let mut split = Vec::new();
    for r in &mut out {
        r.pieces.sort_by(|a, b| a.s0.total_cmp(&b.s0));
        let mut merged: Vec<Piece> = Vec::new();
        for p in r.pieces.drain(..) {
            match merged.last_mut() {
                Some(l) if p.s0 <= l.s1 + 0.03 => {
                    l.s1 = l.s1.max(p.s1);
                    l.src.extend(p.src);
                }
                _ => merged.push(p),
            }
        }
        r.pieces = merged;
        // A round room is two half rings, so that no wall ends where it starts.
        if let (Carrier::Arc { c, r: rad, a0 }, [p]) = (r.c, r.pieces.as_slice())
            && p.s1 - p.s0 > 1.95 * std::f64::consts::PI * rad
        {
            let half = std::f64::consts::FRAC_PI_2 * rad;
            let mid = a0 + (p.s0 + p.s1) / 2.0 / rad;
            let src = p.src.clone();
            split.push(Run {
                c: Carrier::Arc { c, r: rad, a0: wrap(mid + std::f64::consts::PI) },
                t: r.t,
                pieces: vec![Piece { s0: -half, s1: half, src: src.clone() }],
            });
            r.c = Carrier::Arc { c, r: rad, a0: wrap(mid) };
            r.pieces = vec![Piece { s0: -half, s1: half, src }];
        }
    }
    out.extend(split);
    out
}

fn same_axis(c: &Carrier, b: &Band, p: Vec2, q: Vec2) -> bool {
    match (c, &b.c) {
        (Carrier::Line { d, .. }, Carrier::Line { d: e, .. }) => {
            d.cross(*e).abs() < 0.02 && c.side(p).abs() <= SAME_LINE && c.side(q).abs() <= SAME_LINE
        }
        (Carrier::Arc { c: a, r, .. }, Carrier::Arc { c: b, r: s, .. }) => a.dist(*b) < SAME_LINE && (r - s).abs() < SAME_LINE,
        _ => false,
    }
}

/// Drop pieces that are not walls: the jambs of two windows close together look like a short wall
/// across the real one, and stubs that line up with nothing are something else.
fn clean(bands: &mut Vec<Band>, work: &mut Work) {
    // Length of wall in line with each piece, itself included.
    let mut support: Vec<f64> = bands.iter().map(Band::len).collect();
    let short = |b: &Band| b.len() < 1.7 * b.t.max(0.1) + 0.25;
    for (i, b) in bands.iter().enumerate() {
        if !short(b) {
            continue;
        }
        let (p, q) = (b.c.at(b.s0), b.c.at(b.s1));
        for (j, o) in bands.iter().enumerate() {
            if !work.take(1) {
                return;
            }
            if i != j && (o.t - b.t).abs() <= SAME_THICKNESS && same_axis(&o.c, b, p, q) {
                let m = o.c.param(b.mid());
                let away = (o.s0 - m).max(m - o.s1).max(0.0);
                if away < 5.0
                    && let Some(s) = support.get_mut(i)
                {
                    *s += o.len();
                }
            }
        }
    }
    let mut keep = vec![true; bands.len()];
    for (i, b) in bands.iter().enumerate() {
        let mine = support.get(i).copied().unwrap_or(0.0);
        // Shorter than thick and alone.
        if b.len() < 0.95 * b.t && mine <= b.len() + 1e-9 {
            if let Some(k) = keep.get_mut(i) {
                *k = false;
            }
            continue;
        }
        if !short(b) {
            continue;
        }
        let m = b.mid();
        for (j, o) in bands.iter().enumerate() {
            if !work.take(1) {
                return;
            }
            if i == j || !keep.get(j).copied().unwrap_or(false) {
                continue;
            }
            let s = o.c.param(m);
            let across = o.c.tangent(s).cross(b.c.tangent((b.s0 + b.s1) / 2.0)).abs() > 0.3;
            let within = o.c.side(m).abs() < o.t / 2.0 + 0.01 && s > o.s0 - 0.01 && s < o.s1 + 0.01;
            // It does not stick out of the other wall.
            if across && within && b.len() <= o.t + 0.05 {
                let theirs = support.get(j).copied().unwrap_or(0.0);
                if theirs > mine || (theirs == mine && j < i) {
                    if let Some(k) = keep.get_mut(i) {
                        *k = false;
                    }
                    break;
                }
            }
        }
    }
    let mut it = keep.into_iter();
    bands.retain(|_| it.next().unwrap_or(false));
}

/// Where a hint lands on a run: score (higher is better), start and end along the axis.
fn land(r: &Run, a: Vec2, b: Vec2) -> Option<(f64, f64, f64)> {
    let m = a.mid(b);
    let w = a.dist(b);
    let s = r.c.param(m);
    let side = r.c.side(m).abs();
    if side > r.t / 2.0 + 0.16 || r.c.tangent(s).cross((b - a).normalized()).abs() > 0.17 {
        return None;
    }
    let (s0, s1) = (r.c.param(a).min(r.c.param(b)), r.c.param(a).max(r.c.param(b)));
    if s1 - s0 > 1.2 * w + 0.1 {
        return None;
    }
    let near = r.pieces.iter().any(|p| p.s0 < s1 + 0.35 && p.s1 > s0 - 0.35);
    if !near {
        return None;
    }
    let mut score = -side;
    for (g0, g1) in r.gaps() {
        let common = g1.min(s1) - g0.max(s0);
        if common > 0.3 * w {
            score += common / w;
            score -= ((g1 - g0) - w).abs().min(1.0) * 0.2;
        }
    }
    // Past the end of the last piece counts as a gap too: the door stands against another wall.
    let (first, last) = (r.pieces.first()?.s0, r.pieces.last()?.s1);
    if s1 <= first + 0.1 || s0 >= last - 0.1 {
        score += 0.6;
    }
    Some((score, s0, s1))
}

/// Openings per run from the hints; the hints no wall takes are returned by index.
pub(super) fn place(runs: &[Run], hints: &[Hint], work: &mut Work) -> (Vec<Vec<Open>>, Vec<usize>) {
    let mut out: Vec<Vec<Open>> = vec![Vec::new(); runs.len()];
    let mut lost = Vec::new();
    for (k, h) in hints.iter().enumerate() {
        let mut best: Option<(f64, usize, f64, f64, Spot)> = None;
        for (i, r) in runs.iter().enumerate() {
            if !work.take(2) {
                break;
            }
            for (alt, spot) in h.spots.iter().enumerate() {
                if let Some((score, s0, s1)) = land(r, spot.a, spot.b) {
                    let score = score - if alt == 0 { 0.0 } else { 0.05 };
                    if best.is_none_or(|x| score > x.0 + 1e-9) {
                        best = Some((score, i, s0, s1, *spot));
                    }
                }
            }
        }
        // Without a leaf or a gap an arc is just an arc.
        let Some((_, i, s0, s1, spot)) = best.filter(|b| h.firm || b.0 > 0.3) else {
            lost.push(k);
            continue;
        };
        let Some((r, list)) = runs.get(i).zip(out.get_mut(i)) else { continue };
        let w = s1 - s0;
        let (mut s0, mut s1) = (s0, s1);
        let gap = r.gaps().map(|(a, b)| (b.min(s1) - a.max(s0), a, b)).max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((common, a, b)) = gap
            && common > 0.45 * w.min(b - a)
        {
            if ((b - a) - w).abs() <= 0.22 || b - a < w {
                (s0, s1) = (a, b);
            } else {
                s0 = if (s0 - a).abs() < 0.13 { a } else { s0.max(a) };
                s1 = if (s1 - b).abs() < 0.13 { b } else { s1.min(b) };
            }
        }
        list.push(Open {
            kind: h.kind,
            s0,
            s1,
            hinge: spot.hinge,
            swing: spot.swing,
            sill: h.sill,
            head: h.head,
            mark: h.mark.clone(),
            src: h.src.clone(),
            doubt: h.doubt,
            gap: None,
        });
    }
    for list in &mut out {
        tidy(list);
    }
    (out, lost)
}

/// How sure a kind of opening is when two descriptions of one opening meet.
fn rank(k: OpeningKind) -> u8 {
    match k {
        OpeningKind::Door | OpeningKind::DoubleDoor | OpeningKind::GarageDoor => 3,
        OpeningKind::SlidingDoor | OpeningKind::GlassSlider => 2,
        OpeningKind::Hole => 0,
        _ => 1,
    }
}

/// One opening per hole: descriptions of the same opening merged, leaves that meet made double
/// doors, overlaps cut.
fn tidy(list: &mut Vec<Open>) {
    list.sort_by(|a, b| a.s0.total_cmp(&b.s0).then(a.s1.total_cmp(&b.s1)));
    let mut out: Vec<Open> = Vec::new();
    for o in list.drain(..) {
        if let Some(l) = out.last_mut() {
            let common = l.s1.min(o.s1) - l.s0.max(o.s0);
            let least = (l.s1 - l.s0).min(o.s1 - o.s0);
            let leaves = matches!((l.kind, o.kind), (OpeningKind::Door, OpeningKind::Door));
            let hinge_apart = l.hinge.zip(o.hinge).is_some_and(|(a, b)| a.dist(b) > 1.3 * least);
            let one_way = l.swing.zip(o.swing).is_some_and(|(a, b)| a.dot(b) > 0.0);
            let total = l.s1.max(o.s1) - l.s0.min(o.s0);
            // Two leaves closing against each other.
            if leaves && hinge_apart && one_way && (common.abs() < 0.12 || common > 0.8 * least) && (0.9..=2.8).contains(&total) {
                l.s1 = l.s1.max(o.s1);
                l.s0 = l.s0.min(o.s0);
                l.kind = OpeningKind::DoubleDoor;
                l.src.extend(o.src);
                l.hinge = None;
                l.head = l.head.or(o.head);
                continue;
            }
            if common > 0.5 * least {
                let better = rank(o.kind) > rank(l.kind);
                let (keep, give) = if better { (o, l.clone()) } else { (l.clone(), o) };
                let wide = give.s1 - give.s0 > keep.s1 - keep.s0 + 0.3 && rank(give.kind) == 1;
                let mut k = keep;
                if !wide {
                    k.s0 = k.s0.min(give.s0).max(k.s0 - 0.12);
                    k.s1 = k.s1.max(give.s1).min(k.s1 + 0.12);
                }
                k.sill = k.sill.or(give.sill);
                k.head = k.head.or(give.head);
                k.hinge = k.hinge.or(give.hinge);
                k.swing = k.swing.or(give.swing);
                if k.mark.is_empty() {
                    k.mark = give.mark;
                }
                k.src.extend(give.src);
                *l = k;
                continue;
            }
            if common > 0.0 {
                let mut o = o;
                o.s0 = l.s1;
                if o.s1 - o.s0 > 0.1 {
                    out.push(o);
                }
                continue;
            }
        }
        if o.s1 - o.s0 > 0.1 {
            out.push(o);
        }
    }
    *list = out;
}

/// Whether another run passes through the gap `g0..g1` of a run (a junction where both walls'
/// faces are broken).
fn crossed(runs: &[Run], i: usize, g0: f64, g1: f64, work: &mut Work) -> bool {
    let Some(r) = runs.get(i) else { return false };
    for (j, q) in runs.iter().enumerate() {
        if j == i || !work.take(1) {
            continue;
        }
        for (s, v) in r.c.cross(&q.c) {
            if s < g0 - 0.05 || s > g1 + 0.05 {
                continue;
            }
            let sin = r.c.tangent(s).cross(q.c.tangent(v)).abs();
            if sin > 0.17 && g1 - g0 <= q.t / sin + 0.08 && q.pieces.iter().any(|p| v > p.s0 - r.t - 0.15 && v < p.s1 + r.t + 0.15) {
                return true;
            }
        }
    }
    false
}

/// Walls from runs and openings. `close` lists the gaps to bridge as passages; `extend` how far a
/// piece's end goes to reach another wall across a gap. Returns the walls and the gaps that could
/// be bridged, with their widths.
pub(super) fn build(
    runs: &[Run],
    opens: &[Vec<Open>],
    close: &BTreeSet<GapId>,
    extend: &[(GapId, f64)],
    max_gap: f64,
    work: &mut Work,
) -> (Vec<Wall>, Vec<(GapId, f64)>) {
    let mut walls: Vec<Wall> = Vec::new();
    let mut gaps = Vec::new();
    let empty = Vec::new();
    for (i, r) in runs.iter().enumerate() {
        let list = opens.get(i).unwrap_or(&empty);
        let start = walls.len();
        for (k, p) in r.pieces.iter().enumerate() {
            let mut passage = None;
            let mut joined = false;
            if k > 0
                && walls.len() > start
                && let Some(w) = walls.last_mut()
            {
                let (g0, g1) = (w.hi, p.s0);
                // Everything of the gap that no opening covers.
                let mut bare = 0.0f64;
                let mut at = g0;
                let mut any = false;
                for o in list.iter().filter(|o| o.s1 > g0 + 1e-6 && o.s0 < g1 - 1e-6) {
                    bare = bare.max(o.s0 - at);
                    at = at.max(o.s1);
                    any = true;
                }
                bare = bare.max(g1 - at);
                let id = GapId { run: i, piece: k - 1, at: 2 };
                if (any && bare < 0.6) || crossed(runs, i, g0, g1, work) || (!any && g1 - g0 < NARROWEST) || g1 - g0 < 0.05 {
                    joined = true;
                } else if g1 - g0 <= max_gap && !any {
                    gaps.push((id, g1 - g0));
                    if close.contains(&id) {
                        joined = true;
                        passage = Some(passage_open(g0, g1, id));
                    }
                }
                if joined {
                    w.hi = p.s1;
                    w.src.extend(p.src.iter().copied());
                    w.last_piece = k;
                    w.opens.extend(passage);
                }
            }
            if !joined {
                walls.push(Wall {
                    c: r.c,
                    t: r.t,
                    lo: p.s0,
                    hi: p.s1,
                    axis: [p.s0, p.s1],
                    solid: [p.s0, p.s1],
                    ends: [End::Free; 2],
                    opens: Vec::new(),
                    src: p.src.clone(),
                    run: i,
                    first_piece: k,
                    last_piece: k,
                });
            }
        }
        // Give each opening to the wall it is in, growing the wall under it.
        for o in list {
            let m = (o.s0 + o.s1) / 2.0;
            let away = |w: &Wall| (w.lo - m).max(m - w.hi).max(0.0);
            let Some(w) = walls.get_mut(start..).into_iter().flatten().min_by(|a, b| away(a).total_cmp(&away(b))) else { continue };
            w.lo = w.lo.min(o.s0);
            w.hi = w.hi.max(o.s1);
            w.opens.push(o.clone());
        }
    }
    for (id, to) in extend {
        for w in walls.iter_mut().filter(|w| w.run == id.run) {
            if id.at == 1 && w.last_piece == id.piece && *to > w.hi {
                w.opens.push(passage_open(w.hi, *to, *id));
                w.hi = *to;
            } else if id.at == 0 && w.first_piece == id.piece && *to < w.lo {
                w.opens.push(passage_open(*to, w.lo, *id));
                w.lo = *to;
            }
        }
    }
    for w in &mut walls {
        w.opens.sort_by(|a, b| a.s0.total_cmp(&b.s0));
        w.src.sort_unstable();
        w.src.dedup();
        w.axis = [w.lo, w.hi];
        w.solid = w.axis;
    }
    joints(&mut walls, work);
    (walls, gaps)
}

fn passage_open(s0: f64, s1: f64, id: GapId) -> Open {
    Open {
        kind: OpeningKind::Hole,
        s0,
        s1,
        hinge: None,
        swing: None,
        sill: None,
        head: None,
        mark: String::new(),
        src: Vec::new(),
        doubt: None,
        gap: Some(id),
    }
}

/// Which of two walls passes through their corner.
fn through(a: &Wall, b: &Wall, i: usize, j: usize) -> bool {
    if (a.t - b.t).abs() > 0.005 {
        return a.t > b.t;
    }
    let (la, lb) = (a.hi - a.lo, b.hi - b.lo);
    if (la - lb).abs() > 0.01 { la > lb } else { i < j }
}

/// Let every wall end meet the wall it runs into.
fn joints(walls: &mut [Wall], work: &mut Work) {
    let n = walls.len();
    // (distance beyond the end, with, at, other, sine, cosine)
    let mut found: Vec<[Option<(f64, usize, f64, f64, f64)>; 2]> = vec![[None; 2]; n];
    for i in 0..n {
        for j in i + 1..n {
            if !work.take(1) {
                return;
            }
            let (Some(a), Some(b)) = (walls.get(i), walls.get(j)) else { continue };
            if a.run == b.run {
                continue;
            }
            for (sa, sb) in a.c.cross(&b.c) {
                let sin = a.c.tangent(sa).cross(b.c.tangent(sb)).abs();
                if sin < 0.17 {
                    continue;
                }
                let cot = (1.0 - sin * sin).max(0.0).sqrt() / sin;
                let reach = |w: &Wall, o: &Wall| 0.5 * o.t / sin + 0.5 * w.t * cot + JOIN;
                let on = |w: &Wall, o: &Wall, s: f64| s > w.lo - reach(w, o) && s < w.hi + reach(w, o);
                if !on(a, b, sa) || !on(b, a, sb) {
                    continue;
                }
                for (me, w, o, s, other, with) in [(i, a, b, sa, sb, j), (j, b, a, sb, sa, i)] {
                    for (e, (end, sign)) in [(w.lo, -1.0), (w.hi, 1.0)].into_iter().enumerate() {
                        let u = sign * (s - end);
                        if u < -(0.5 * o.t / sin + 0.06) || u > reach(w, o) {
                            continue;
                        }
                        if let Some(slot) = found.get_mut(me).and_then(|f| f.get_mut(e))
                            && slot.is_none_or(|x| u.abs() < x.0 - 1e-9)
                        {
                            *slot = Some((u.abs(), with, s, other, sin));
                        }
                    }
                }
            }
        }
    }
    // A piece as short as the wall it crosses has both ends at the one crossing. Only the nearer
    // end meets it, else the piece would have no length.
    for pair in &mut found {
        if let [Some(a), Some(b)] = pair
            && a.1 == b.1
            && (a.2 - b.2).abs() < 0.02
        {
            let far = usize::from(b.0 >= a.0);
            if let Some(slot) = pair.get_mut(far) {
                *slot = None;
            }
        }
    }
    // Ends that continue in line: a change of thickness, or a straight wall running into a curve.
    let end_point = |w: &Wall, e: usize| if e == 0 { w.c.at(w.lo) } else { w.c.at(w.hi) };
    let away = |w: &Wall, e: usize| if e == 0 { -w.c.tangent(w.lo) } else { w.c.tangent(w.hi) };
    let mut inline: Vec<[Option<(f64, usize, usize)>; 2]> = vec![[None; 2]; n];
    for i in 0..n {
        for j in i + 1..n {
            if !work.take(1) {
                return;
            }
            let (Some(a), Some(b)) = (walls.get(i), walls.get(j)) else { continue };
            for e in 0..2 {
                for f in 0..2 {
                    let d = end_point(b, f) - end_point(a, e);
                    let u = away(a, e);
                    let along = u.dot(d);
                    let lateral = u.cross(d).abs();
                    let dist = along.abs() + lateral;
                    if along.abs() < 0.07
                        && lateral < (a.t + b.t) / 2.0
                        && u.dot(away(b, f)) < -0.985
                        && let (Some(x), Some(y)) = (inline.get(i).and_then(|v| v.get(e)), inline.get(j).and_then(|v| v.get(f)))
                        && x.is_none_or(|x| dist < x.0)
                        && y.is_none_or(|y| dist < y.0)
                    {
                        for (w, k, o, l) in [(i, e, j, f), (j, f, i, e)] {
                            if let Some(s) = inline.get_mut(w).and_then(|v| v.get_mut(k)) {
                                *s = Some((dist, o, l));
                            }
                        }
                    }
                }
            }
        }
    }
    for (i, w) in walls.iter_mut().enumerate() {
        for e in 0..2 {
            let line = inline.get(i).and_then(|v| v.get(e)).copied().flatten();
            let meet = found.get(i).and_then(|v| v.get(e)).copied().flatten();
            let end = match (line, meet) {
                (Some((_, with, end)), None) => End::Inline { with, end },
                (_, Some((_, with, at, other, _))) => End::Meets { with, at, other },
                _ => End::Free,
            };
            if let Some(x) = w.ends.get_mut(e) {
                *x = end;
            }
        }
    }
    // One-sided pairs (the other end met a wall) are no pairs.
    for i in 0..n {
        for e in 0..2 {
            let Some(End::Inline { with, end }) = walls.get(i).and_then(|w| w.ends.get(e)).copied() else { continue };
            let back = walls.get(with).and_then(|w| w.ends.get(end)).copied();
            if back != Some(End::Inline { with: i, end: e })
                && let Some(x) = walls.get_mut(i).and_then(|w| w.ends.get_mut(e))
            {
                *x = End::Free;
            }
        }
    }
    // Axis ends reach every wall met at them.
    let ends: Vec<[End; 2]> = walls.iter().map(|w| w.ends).collect();
    for (i, pair) in ends.iter().enumerate() {
        for (e, end) in pair.iter().enumerate() {
            let End::Meets { with, at, other } = *end else { continue };
            if let Some(w) = walls.get_mut(i)
                && let Some(a) = w.axis.get_mut(e)
            {
                *a = if e == 0 { at.min(*a) } else { at.max(*a) };
                // The end was drawn past the axis of the other wall: to its far face.
                if (*a - at).abs() < 0.5 * w.t + 0.5 {
                    *a = at;
                }
            }
            if let Some(o) = walls.get_mut(with) {
                let half = 0.5 * (o.lo + o.hi);
                if other < o.lo + 0.3 && other < half {
                    o.axis[0] = o.axis[0].min(other);
                } else if other > o.hi - 0.3 && other > half {
                    o.axis[1] = o.axis[1].max(other);
                }
            }
        }
    }
    // Solids: one wall passes through a corner, everything else ends at the face it meets.
    let snap: Vec<Wall> = walls.iter().map(|w| Wall { opens: Vec::new(), src: Vec::new(), ..w.clone() }).collect();
    for (i, w) in walls.iter_mut().enumerate() {
        for e in 0..2 {
            let sign = if e == 0 { -1.0 } else { 1.0 };
            let v = match snap.get(i).and_then(|w| w.ends.get(e)).copied() {
                Some(End::Meets { with, at, other }) => {
                    let Some(o) = snap.get(with) else { continue };
                    let sin = w.c.tangent(at).cross(o.c.tangent(other)).abs().max(0.17);
                    let cot = (1.0 - sin * sin).max(0.0).sqrt() / sin;
                    let mutual = o.ends.iter().any(|x| matches!(x, End::Meets { with: k, .. } if *k == i));
                    let corner = mutual && !(other > o.lo + 0.5 * w.t / sin + 0.06 && other < o.hi - 0.5 * w.t / sin - 0.06);
                    if corner && snap.get(i).is_some_and(|me| through(me, o, i, with)) {
                        at + sign * 0.5 * o.t / sin
                    } else {
                        at - sign * (0.5 * o.t / sin - 0.5 * w.t * if cot < 0.02 { 0.0 } else { cot })
                    }
                }
                Some(End::Inline { with, end }) => {
                    let Some(o) = snap.get(with) else { continue };
                    let (p, q) = (end_point(w, e), end_point(o, end));
                    let own = if e == 0 { w.lo } else { w.hi };
                    own + sign * (q - p).dot(away(w, e)) / 2.0
                }
                _ => {
                    if e == 0 {
                        w.lo
                    } else {
                        w.hi
                    }
                }
            };
            if let (Some(s), Some(a)) = (w.solid.get_mut(e), w.axis.get_mut(e)) {
                *s = v;
                if matches!(snap.get(i).and_then(|w| w.ends.get(e)), Some(End::Inline { .. })) {
                    *a = v;
                }
            }
        }
        if w.solid[1] - w.solid[0] < 0.02 {
            // Nothing is left between the two walls it meets: keep it as drawn.
            w.solid = [w.lo, w.hi];
        }
    }
}

/// An opening on a path.
#[derive(Clone, Copy, Debug)]
pub(super) struct OnPath {
    /// Distances along the path.
    pub from: f64,
    pub to: f64,
    /// The wall and the opening of it.
    pub wall: usize,
    pub open: usize,
    /// The path runs against the wall's axis.
    pub back: bool,
}

/// A finished wall: one path with its thickness and openings.
#[derive(Clone, Debug)]
pub(super) struct Path {
    pub verts: Vec<PolyVertex>,
    pub closed: bool,
    pub t: f64,
    pub opens: Vec<OnPath>,
    pub walls: Vec<usize>,
}

/// Straight walls one by one; walls that meet at a corner that is not square, and curved walls
/// with what continues them, as one path with mitred corners.
pub(super) fn paths(walls: &[Wall]) -> Vec<Path> {
    let n = walls.len();
    let link = |i: usize, e: usize| -> Option<(usize, usize)> {
        let w = walls.get(i)?;
        let (o, f, square) = match w.ends.get(e)? {
            End::Free => return None,
            End::Inline { with, end } => (*with, *end, false),
            End::Meets { with, at, other } => {
                let o = walls.get(*with)?;
                let f = o.ends.iter().position(|x| matches!(x, End::Meets { with: k, other: back, .. } if *k == i && (back - at).abs() < 1e-6))?;
                (*with, f, o.c.tangent(*other).dot(w.c.tangent(*at)).abs() < 0.02)
            }
        };
        let q = walls.get(o)?;
        let curved = matches!(w.c, Carrier::Arc { .. }) || matches!(q.c, Carrier::Arc { .. });
        let inline = matches!(w.ends.get(e)?, End::Inline { .. });
        let (p0, p1) = (w.c.at(*w.axis.get(e)?), q.c.at(*q.axis.get(f)?));
        ((w.t - q.t).abs() <= SAME_THICKNESS && p0.dist(p1) < 0.03 && if inline { curved } else { !square }).then_some((o, f))
    };
    let mut done = vec![false; n];
    let mut out = Vec::new();
    for i in 0..n {
        if done.get(i).copied().unwrap_or(true) {
            continue;
        }
        // Walk back to the start of the chain, then forward.
        let (mut at, mut e) = (i, 0usize);
        let mut closed = false;
        for _ in 0..n {
            match link(at, e) {
                Some((o, f)) if o != i => (at, e) = (o, 1 - f),
                Some(_) => {
                    closed = true;
                    break;
                }
                None => break,
            }
        }
        if closed {
            (at, e) = (i, 0);
        }
        let mut path = Path { verts: Vec::new(), closed, t: 0.0, opens: Vec::new(), walls: Vec::new() };
        let mut length = 0.0;
        // `e` is the end the path enters a wall by.
        for _ in 0..=n {
            let Some(w) = walls.get(at) else { break };
            if done.get(at).copied().unwrap_or(true) {
                break;
            }
            if let Some(d) = done.get_mut(at) {
                *d = true;
            }
            let next = link(at, 1 - e);
            let bound = |k: usize, joined: bool| if joined { w.axis.get(k) } else { w.solid.get(k) }.copied().unwrap_or(0.0);
            let from = bound(e, closed || !path.verts.is_empty());
            let to = bound(1 - e, next.is_some());
            let bulge = w.c.bulge(from, to);
            // (Both ends at one joint: the wall adds nothing to the path.)
            if (to - from).abs() > 1e-6 {
                path.verts.push(PolyVertex::with_bulge(w.c.at(from), if bulge.abs() < 1e-12 { 0.0 } else { bulge }));
            }
            for (k, o) in w.opens.iter().enumerate() {
                let (a, b) = ((o.s0 - from).abs(), (o.s1 - from).abs());
                path.opens.push(OnPath { from: length + a.min(b), to: length + a.max(b), wall: at, open: k, back: from > to });
            }
            length += (to - from).abs();
            path.t = f64::max(path.t, w.t);
            path.walls.push(at);
            match next {
                Some((o, f)) if !done.get(o).copied().unwrap_or(true) => (at, e) = (o, f),
                Some(_) => break,
                None => {
                    path.verts.push(PolyVertex::new(w.c.at(to)));
                    break;
                }
            }
        }
        path.opens.sort_by(|a, b| a.from.total_cmp(&b.from));
        for o in &mut path.opens {
            o.from = o.from.clamp(0.0, length);
            o.to = o.to.clamp(0.0, length);
        }
        path.opens.retain(|o| o.to - o.from > 0.05);
        if length > 0.02 {
            out.push(path);
        }
    }
    out
}
