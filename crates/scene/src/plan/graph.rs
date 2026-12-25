//! The planar graph of wall axes: its faces are the rooms.

use std::collections::BTreeMap;

use bidcad_geom::{Bounds2, Vec2, point_in_polygon, shoelace};

use super::{Work, bands::connected, carrier::Carrier, poly, walls::Wall};

/// Axis ends this close are one node.
const NODE: f64 = 0.03;
/// Smallest face that can be a room, square metres.
const MIN_ROOM: f64 = 0.5;

#[derive(Clone, Debug, Default)]
pub(super) struct Face {
    /// Along the wall axes.
    pub axis: Vec<Vec2>,
    /// Between the wall faces.
    pub clear: Vec<Vec2>,
    /// Outlines of free-standing walls inside it.
    pub holes: Vec<Vec<Vec2>>,
    /// Clear area, holes taken off.
    pub area: f64,
    /// A point well inside.
    pub at: Vec2,
}

impl Face {
    pub fn contains(&self, p: Vec2) -> bool {
        point_in_polygon(&self.clear, p) && !self.holes.iter().any(|h| point_in_polygon(h, p))
    }
}

/// A place inside the outer walls whose own walls leave a gap.
#[derive(Clone, Debug, Default)]
pub(super) struct OpenRoom {
    pub poly: Vec<Vec2>,
    pub name: String,
    pub area: f64,
    /// Middle of the gap, and how wide it is.
    pub at: Vec2,
    pub gap: f64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Rooms {
    pub faces: Vec<Face>,
    /// Outer faces of the buildings.
    pub outlines: Vec<Vec<Vec2>>,
    /// What would be a room if its walls closed.
    pub open: Vec<OpenRoom>,
    /// Per wall: stretches with the room on the left and on the right.
    along: BTreeMap<usize, Vec<(f64, f64, Option<usize>, Option<usize>)>>,
}

impl Rooms {
    /// The rooms on the left and on the right of a wall at a place along it.
    pub fn beside(&self, wall: usize, s: f64) -> (Option<usize>, Option<usize>) {
        self.along
            .get(&wall)
            .into_iter()
            .flatten()
            .min_by(|a, b| (a.0 - s).max(s - a.1).total_cmp(&(b.0 - s).max(s - b.1)))
            .map_or((None, None), |x| (x.2, x.3))
    }
    /// The walls around a room.
    pub fn walls_of(&self, room: usize) -> Vec<usize> {
        self.along.iter().filter(|(_, l)| l.iter().any(|x| x.2 == Some(room) || x.3 == Some(room))).map(|(w, _)| *w).collect()
    }
    /// The room a point is in.
    pub fn at(&self, p: Vec2) -> Option<usize> {
        self.faces.iter().position(|f| f.contains(p))
    }
    /// Whether a point is under the roof: in a room or in a wall, or inside walls that do not close.
    pub fn indoors(&self, p: Vec2) -> bool {
        self.outlines.iter().any(|o| point_in_polygon(o, p)) || self.open.iter().any(|o| point_in_polygon(&o.poly, p))
    }
}

struct Edge {
    a: usize,
    b: usize,
    /// Wall and its parameters at `a` and `b`; `None` joins two axes at a change of thickness.
    wall: Option<(usize, f64, f64)>,
}

struct Nodes {
    points: Vec<Vec2>,
    cells: BTreeMap<(i64, i64), Vec<usize>>,
}

impl Nodes {
    fn get(&mut self, p: Vec2) -> usize {
        let c = ((p.x / 0.1).floor() as i64, (p.y / 0.1).floor() as i64);
        for i in -1..=1 {
            for j in -1..=1 {
                for k in self.cells.get(&(c.0.saturating_add(i), c.1.saturating_add(j))).into_iter().flatten() {
                    if self.points.get(*k).is_some_and(|q| q.dist(p) < NODE) {
                        return *k;
                    }
                }
            }
        }
        self.points.push(p);
        self.cells.entry(c).or_default().push(self.points.len() - 1);
        self.points.len() - 1
    }
}

/// One direction of an edge.
#[derive(Clone, Copy)]
struct Half<'a> {
    edge: &'a Edge,
    back: bool,
}

impl Half<'_> {
    fn from(&self) -> usize {
        if self.back { self.edge.b } else { self.edge.a }
    }
}

/// Find the rooms the walls enclose.
pub(super) fn rooms(walls: &[Wall], work: &mut Work) -> Rooms {
    let mut cuts: Vec<Vec<f64>> = walls.iter().map(|w| w.axis.to_vec()).collect();
    let boxes: Vec<Bounds2> = walls
        .iter()
        .map(|w| {
            let mut p = Vec::new();
            w.c.trace(w.axis[0], w.axis[1], &mut p);
            let mut b = Bounds2::from_points(p);
            b.min -= Vec2::new(0.1, 0.1);
            b.max += Vec2::new(0.1, 0.1);
            b
        })
        .collect();
    for (i, a) in walls.iter().enumerate() {
        for (j, b) in walls.iter().enumerate().skip(i + 1) {
            if !work.take(1) {
                break;
            }
            if !boxes.get(i).zip(boxes.get(j)).is_some_and(|(p, q)| p.intersects(q)) {
                continue;
            }
            for (s, t) in a.c.cross(&b.c) {
                let on = |w: &Wall, s: f64| s > w.axis[0] - NODE && s < w.axis[1] + NODE;
                if on(a, s) && on(b, t) {
                    if let Some(c) = cuts.get_mut(i) {
                        c.push(s);
                    }
                    if let Some(c) = cuts.get_mut(j) {
                        c.push(t);
                    }
                }
            }
        }
    }
    let mut nodes = Nodes { points: Vec::new(), cells: BTreeMap::new() };
    let mut edges: Vec<Edge> = Vec::new();
    let mut seen: std::collections::BTreeSet<(usize, usize, i64)> = std::collections::BTreeSet::new();
    for (i, w) in walls.iter().enumerate() {
        let Some(list) = cuts.get_mut(i) else { continue };
        for s in list.iter_mut() {
            *s = s.clamp(w.axis[0], w.axis[1]);
        }
        list.sort_by(f64::total_cmp);
        let mut last: Option<(f64, usize)> = None;
        for s in list.iter() {
            let n = nodes.get(w.c.at(*s));
            if let Some((s0, m)) = last {
                if m == n && s - s0 < 0.5 {
                    continue;
                }
                // Two walls drawn one on the other give one edge.
                let bend = (w.c.at((s0 + s) / 2.0).dist(w.c.at(s0).mid(w.c.at(*s))) / 0.01).round() as i64;
                if m != n && seen.insert((m.min(n), m.max(n), bend)) {
                    edges.push(Edge { a: m, b: n, wall: Some((i, s0, *s)) });
                }
            }
            last = Some((*s, n));
        }
        for (e, end) in w.ends.iter().enumerate() {
            if let super::walls::End::Inline { with, end: f } = end
                && *with > i
                && let Some(o) = walls.get(*with)
            {
                let (Some(p), Some(q)) = (w.axis.get(e), o.axis.get(*f)) else { continue };
                let (a, b) = (nodes.get(w.c.at(*p)), nodes.get(o.c.at(*q)));
                if a != b {
                    edges.push(Edge { a, b, wall: None });
                }
            }
        }
    }
    trace(walls, &nodes.points, &edges, work)
}

fn trace(walls: &[Wall], nodes: &[Vec2], edges: &[Edge], work: &mut Work) -> Rooms {
    let half = |h: usize| edges.get(h / 2).map(|edge| Half { edge, back: h % 2 == 1 });
    let point = |n: usize| nodes.get(n).copied().unwrap_or_default();
    // Outgoing half edges of each node, counter-clockwise.
    let mut out: Vec<Vec<(f64, usize)>> = vec![Vec::new(); nodes.len()];
    for h in 0..edges.len() * 2 {
        let Some(e) = half(h) else { continue };
        let dir = match e.edge.wall {
            Some((w, a, b)) => {
                let (from, to) = if e.back { (b, a) } else { (a, b) };
                let Some(w) = walls.get(w) else { continue };
                match w.c {
                    Carrier::Line { d, .. } => d * (to - from).signum(),
                    Carrier::Arc { .. } => w.c.at(from + (to - from).signum() * (to - from).abs().min(0.2) * 0.5) - w.c.at(from),
                }
            }
            None => point(if e.back { e.edge.a } else { e.edge.b }) - point(e.from()),
        };
        if let Some(o) = out.get_mut(e.from()) {
            o.push((dir.angle(), h));
        }
    }
    let mut next = vec![usize::MAX; edges.len() * 2];
    for o in &mut out {
        o.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (k, (_, h)) in o.iter().enumerate() {
            // Arriving along the twin of `h`, leave by the half edge clockwise of it.
            let to = o.get((k + o.len() - 1) % o.len());
            if let (Some(n), Some((_, t))) = (next.get_mut(h ^ 1), to) {
                *n = *t;
            }
        }
    }
    let groups = connected(nodes.len(), &edges.iter().map(|e| (e.a, e.b)).collect::<Vec<_>>());
    let mut part = vec![0usize; nodes.len()];
    for (g, list) in groups.iter().enumerate() {
        for n in list {
            if let Some(p) = part.get_mut(*n) {
                *p = g;
            }
        }
    }
    let mut owner: Vec<Option<usize>> = vec![None; edges.len() * 2];
    let mut done = vec![false; edges.len() * 2];
    let mut faces: Vec<(Face, usize)> = Vec::new();
    let mut outer: Vec<(Vec<Vec2>, usize, Vec2)> = Vec::new();
    for start in 0..edges.len() * 2 {
        if done.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut cycle = Vec::new();
        let mut h = start;
        while !done.get(h).copied().unwrap_or(true) {
            if let Some(d) = done.get_mut(h) {
                *d = true;
            }
            cycle.push(h);
            h = next.get(h).copied().unwrap_or(usize::MAX);
        }
        if !work.take(cycle.len() as u64) {
            break;
        }
        let axis = axis_polygon(walls, &cycle, &half, &point);
        let group = half(start).and_then(|e| part.get(e.from())).copied().unwrap_or(0);
        let clear = clear_polygon(walls, &cycle, &half, &point);
        if shoelace(&axis) > 1e-6 {
            let area = shoelace(&clear);
            if area < MIN_ROOM {
                continue;
            }
            for h in &cycle {
                if let Some(o) = owner.get_mut(*h) {
                    *o = Some(faces.len());
                }
            }
            faces.push((Face { axis, clear, holes: Vec::new(), area, at: Vec2::ZERO }, group));
        } else if clear.len() > 2 {
            outer.push((clear, group, half(start).map(|e| point(e.from())).unwrap_or_default()));
        }
    }
    let mut rooms = Rooms::default();
    for (ring, group, p) in outer {
        let host = faces
            .iter()
            .enumerate()
            .filter(|(_, (f, g))| *g != group && point_in_polygon(&f.axis, p))
            .min_by(|a, b| a.1.0.area.total_cmp(&b.1.0.area))
            .map(|(i, _)| i);
        if let Some((f, _)) = host.and_then(|i| faces.get_mut(i)) {
            f.area -= poly::area(&ring);
            f.holes.push(ring);
        } else if faces.iter().any(|(_, g)| *g == group) {
            // (A wall by itself encloses nothing.)
            rooms.outlines.push(ring);
        }
    }
    // Rows from the top, left to right, as the plan is read.
    let mut order: Vec<usize> = (0..faces.len()).collect();
    for (f, _) in &mut faces {
        f.at = poly::inside_point(&f.clear, &f.holes).unwrap_or_else(|| bidcad_geom::polygon_centroid(&f.clear).unwrap_or_default());
    }
    order.sort_by(|a, b| {
        let p = |i: &usize| faces.get(*i).map(|f| f.0.at).unwrap_or_default();
        let (a, b) = (p(a), p(b));
        ((-a.y / 1.5).round()).total_cmp(&(-b.y / 1.5).round()).then(a.x.total_cmp(&b.x))
    });
    let mut place = vec![0usize; faces.len()];
    for (k, i) in order.iter().enumerate() {
        if let Some(p) = place.get_mut(*i) {
            *p = k;
        }
    }
    let new = |h: usize| owner.get(h).copied().flatten().and_then(|i| place.get(i)).copied();
    for (i, e) in edges.iter().enumerate() {
        if let Some((w, a, b)) = e.wall {
            rooms.along.entry(w).or_default().push((a, b, new(i * 2), new(i * 2 + 1)));
        }
    }
    let mut taken: Vec<Option<Face>> = faces.into_iter().map(|f| Some(f.0)).collect();
    rooms.faces = order.iter().filter_map(|i| taken.get_mut(*i).and_then(Option::take)).collect();
    rooms.outlines.sort_by(|a, b| poly::area(b).total_cmp(&poly::area(a)));
    rooms
}

/// The face along the axes, without the walls that end inside it.
fn axis_polygon<'a>(walls: &[Wall], cycle: &[usize], half: &dyn Fn(usize) -> Option<Half<'a>>, point: &dyn Fn(usize) -> Vec2) -> Vec<Vec2> {
    let mut kept: Vec<usize> = Vec::new();
    for h in cycle {
        if kept.last() == Some(&(h ^ 1)) {
            kept.pop();
        } else {
            kept.push(*h);
        }
    }
    while kept.len() > 1 && kept.first().zip(kept.last()).is_some_and(|(a, b)| *a == b ^ 1) {
        kept.pop();
        kept.remove(0);
    }
    let mut p: Vec<Vec2> = Vec::new();
    for h in &kept {
        let Some(e) = half(*h) else { continue };
        p.push(point(e.from()));
        if let Some((w, a, b)) = e.edge.wall
            && let Some(w) = walls.get(w)
            && matches!(w.c, Carrier::Arc { .. })
        {
            let mut t = Vec::new();
            let (a, b) = if e.back { (b, a) } else { (a, b) };
            w.c.trace(a, b, &mut t);
            p.extend(t.iter().skip(1).take(t.len().saturating_sub(2)));
        }
    }
    p
}

/// The face between the wall surfaces: every axis moved to its wall's face, corners where the
/// moved axes meet.
fn clear_polygon<'a>(walls: &[Wall], cycle: &[usize], half: &dyn Fn(usize) -> Option<Half<'a>>, point: &dyn Fn(usize) -> Vec2) -> Vec<Vec2> {
    // The moved axis of a half edge, its offset, and a point on it for a point of the axis.
    let moved = |h: usize| -> Option<(Carrier, f64, Option<usize>)> {
        let e = half(h)?;
        match e.edge.wall {
            Some((w, _, _)) => {
                let wall = walls.get(w)?;
                let off = if e.back { -wall.t / 2.0 } else { wall.t / 2.0 };
                Some((wall.c.offset(off), off, Some(w)))
            }
            None => {
                let (a, b) = (point(e.edge.a), point(e.edge.b));
                Some((Carrier::Line { o: a, d: (b - a).normalized() }, 0.0, None))
            }
        }
    };
    let onto = |c: &Carrier, p: Vec2| c.at(c.param(p));
    let mut out: Vec<Vec2> = Vec::new();
    for (k, h) in cycle.iter().enumerate() {
        let before = cycle.get((k + cycle.len() - 1) % cycle.len()).copied().unwrap_or(*h);
        let (Some((c0, o0, w0)), Some((c1, o1, w1)), Some(e)) = (moved(before), moved(*h), half(*h)) else { continue };
        let n = point(e.from());
        if before == h ^ 1 {
            // Around the end of a wall.
            out.push(onto(&c0, n));
            out.push(onto(&c1, n));
        } else if w0 == w1 && w0.is_some() && (o0 - o1).abs() < 1e-9 {
            // Past a wall on the other side.
        } else {
            let corner = c0.cross(&c1).into_iter().map(|(s, _)| c0.at(s)).min_by(|a, b| a.dist(n).total_cmp(&b.dist(n)));
            match corner.filter(|c| c.dist(n) < 4.0 * (o0.abs() + o1.abs()) + 0.1) {
                Some(c) => out.push(c),
                None => {
                    let (a, b) = (onto(&c0, n), onto(&c1, n));
                    out.push(a);
                    if a.dist(b) > 1e-6 {
                        out.push(b);
                    }
                }
            }
        }
        if let Some((w, a, b)) = e.edge.wall
            && matches!(c1, Carrier::Arc { .. })
            && let Some(w) = walls.get(w)
        {
            let (a, b) = if e.back { (b, a) } else { (a, b) };
            let mut t = Vec::new();
            w.c.trace(a, b, &mut t);
            let near = |p: &Vec2| p.dist(w.c.at(a)) > w.t && p.dist(w.c.at(b)) > w.t;
            out.extend(t.iter().filter(|p| near(p)).map(|p| onto(&c1, *p)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{bands::Band, walls};
    use super::*;

    fn walls_of(list: &[[f64; 5]]) -> Vec<Wall> {
        let bands = list
            .iter()
            .map(|l| {
                let (a, b) = (Vec2::new(l[0], l[1]), Vec2::new(l[2], l[3]));
                Band { c: Carrier::Line { o: a, d: (b - a).normalized() }, s0: 0.0, s1: a.dist(b), t: l[4], src: vec![] }
            })
            .collect();
        let mut w = Work::new();
        let runs = walls::runs(bands, &mut w);
        walls::build(&runs, &vec![Vec::new(); runs.len()], &Default::default(), &[], 3.0, &mut w).0
    }

    #[test]
    fn two_rooms_with_a_partition() {
        let w = walls_of(&[
            [0.0, 0.0, 6.0, 0.0, 0.2],
            [6.0, 0.0, 6.0, 4.0, 0.2],
            [6.0, 4.0, 0.0, 4.0, 0.2],
            [0.0, 4.0, 0.0, 0.0, 0.2],
            [4.0, 0.1, 4.0, 3.9, 0.1],
        ]);
        let r = rooms(&w, &mut Work::new());
        assert_eq!(r.faces.len(), 2);
        assert!((r.faces[0].area - 3.85 * 3.8).abs() < 1e-9, "{}", r.faces[0].area);
        assert!((r.faces[1].area - 1.85 * 3.8).abs() < 1e-9);
        assert_eq!(r.outlines.len(), 1);
        assert!((poly::area(&r.outlines[0]) - 6.2 * 4.2).abs() < 1e-9);
    }

    #[test]
    fn a_free_standing_wall_and_a_stub_take_their_area_off() {
        let w = walls_of(&[
            [0.0, 0.0, 6.0, 0.0, 0.2],
            [6.0, 0.0, 6.0, 4.0, 0.2],
            [6.0, 4.0, 0.0, 4.0, 0.2],
            [0.0, 4.0, 0.0, 0.0, 0.2],
            [2.0, 2.0, 3.0, 2.0, 0.2],
            [4.0, 0.1, 4.0, 1.1, 0.1],
        ]);
        let r = rooms(&w, &mut Work::new());
        assert_eq!((r.faces.len(), r.faces[0].holes.len()), (1, 1));
        assert!((r.faces[0].area - (5.8 * 3.8 - 0.2 - 0.1)).abs() < 1e-9, "{}", r.faces[0].area);
    }
}
