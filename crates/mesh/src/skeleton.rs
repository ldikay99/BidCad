//! Shrinking outlines with mitred corners.
//!
//! Every boundary edge moves inwards at unit speed and the corners travel along the angle
//! bisectors; edges vanish when they get to length zero and the front splits where a reentrant
//! corner runs into an edge. The paths of the corners divide the swept area into one face per
//! original edge (the straight skeleton of the outline when it runs to the end), which is what
//! tapered extrusions, hip roofs and offsets are made of. The simulation is event driven: exact
//! event times come from the linear motion, and only neighbours of an event are looked at again.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use bidcad_geom::Vec2;

use crate::util::{At, NONE, invalid};
use crate::{Result, cdt::fill};

/// Most points of an outline that can be shrunk (the work grows with reentrant corners x edges).
const MAX_POINTS: usize = 20_000;

/// Where the front was at a point of its history.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Node {
    pub p: Vec2,
    /// Distance the edges had moved.
    pub t: f64,
}

pub(crate) struct Front {
    /// The first nodes are the points of the loops, in order.
    pub nodes: Vec<Node>,
    /// Area swept by every original edge, as directed boundary edges with the area on the left.
    pub faces: Vec<Vec<(u32, u32)>>,
    /// Direction of every original edge.
    pub dirs: Vec<Vec2>,
    /// The front at the end, with the unswept region on the left; empty when nothing is left.
    pub top: Vec<(u32, u32)>,
    /// Distance at which the last piece vanished, if everything did.
    pub closed_at: Option<f64>,
}

#[derive(Clone, Copy, Default)]
struct Edge {
    dir: Vec2,
    normal: Vec2,
    /// `normal . p` on the edge at the start.
    c: f64,
}

#[derive(Clone, Copy, Default)]
struct Corner {
    p: Vec2,
    t: f64,
    v: Vec2,
    born: u32,
    /// Edges before and after it.
    e: u32,
    f: u32,
    prev: u32,
    next: u32,
    alive: bool,
    reentrant: bool,
    /// Between two edges that run back on each other: it moves on at once.
    folded: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Event {
    t: f64,
    /// Edges that vanish come before splits at the same time.
    split: bool,
    /// The corner that hits an edge (splits only).
    hit: u32,
    a: u32,
    b: u32,
}

impl Eq for Event {}
impl PartialOrd for Event {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Event {
    /// Reversed, so the heap gives the earliest event.
    fn cmp(&self, o: &Self) -> Ordering {
        o.t.total_cmp(&self.t).then(o.split.cmp(&self.split)).then(o.hit.cmp(&self.hit)).then(o.a.cmp(&self.a)).then(o.b.cmp(&self.b))
    }
}

struct Sim {
    edges: Vec<Edge>,
    corners: Vec<Corner>,
    nodes: Vec<Node>,
    faces: Vec<Vec<(u32, u32)>>,
    heap: BinaryHeap<Event>,
    folded: Vec<u32>,
    now: f64,
    end: f64,
    tol: f64,
    last: f64,
}

/// Moves the boundary by `distance` (may be infinite) into the region on its left.
pub(crate) fn shrink(loops: &[Vec<Vec2>], distance: f64, tol: f64) -> Result<Front> {
    let count: usize = loops.iter().map(Vec::len).sum();
    if count > MAX_POINTS {
        return Err(invalid(format!("the outline has more than {MAX_POINTS} points, too many to taper or offset")));
    }
    let mut s = Sim {
        edges: Vec::with_capacity(count),
        corners: Vec::with_capacity(count * 2),
        nodes: Vec::with_capacity(count * 2),
        faces: vec![Vec::new(); count],
        heap: BinaryHeap::new(),
        folded: Vec::new(),
        now: 0.0,
        end: distance,
        tol,
        last: 0.0,
    };
    for l in loops {
        let (from, n) = (s.corners.len() as u32, l.len() as u32);
        for (i, p) in l.iter().enumerate() {
            let i = i as u32;
            let (next, prev) = ((i + 1) % n, (i + n - 1) % n);
            let dir = (l.at(next) - *p) / (l.at(next) - *p).len();
            let normal = dir.perp();
            s.edges.push(Edge { dir, normal, c: normal.dot(*p) });
            s.nodes.push(Node { p: *p, t: 0.0 });
            s.corners.push(Corner {
                p: *p,
                born: from + i,
                e: from + prev,
                f: from + i,
                prev: from + prev,
                next: from + next,
                alive: true,
                ..Corner::default()
            });
            s.face(from + i, from + i, from + next);
        }
    }
    for i in 0..count as u32 {
        s.aim(i);
    }
    for i in 0..count as u32 {
        s.watch_edge(i);
        if s.corners.at(i).reentrant {
            s.watch_hits(i);
        }
    }
    let mut budget = 64 + count * 64;
    loop {
        while let Some(c) = s.folded.pop() {
            budget = budget.checked_sub(1).ok_or_else(tangled)?;
            s.unfold(c);
        }
        let Some(e) = s.heap.pop() else { break };
        if e.t > s.end + tol {
            break;
        }
        budget = budget.checked_sub(1).ok_or_else(tangled)?;
        let (a, b) = (s.corners.at(e.a), s.corners.at(e.b));
        if !a.alive || !b.alive || a.next != e.b {
            continue;
        }
        if e.split {
            if s.corners.at(e.hit).alive {
                s.now = e.t.max(s.now);
                s.split(e.hit, e.a, e.b);
            }
        } else {
            s.now = e.t.max(s.now);
            s.vanish(e.a);
        }
    }
    let mut top = Vec::new();
    let alive: Vec<u32> = (0..s.corners.len() as u32).filter(|i| s.corners.at(*i).alive).collect();
    if !alive.is_empty() {
        if !s.end.is_finite() {
            return Err(tangled());
        }
        s.now = s.end;
        let mut at = vec![NONE; s.corners.len()];
        for i in &alive {
            at.put(*i, s.finish_corner(*i));
        }
        for i in &alive {
            let c = s.corners.at(*i);
            let (a, b) = (at.at(*i), at.at(c.next));
            if a != b {
                top.push((a, b));
                s.face(c.f, b, a);
            }
        }
    }
    let closed_at = top.is_empty().then_some(s.last);
    Ok(Front { nodes: s.nodes, faces: s.faces, dirs: s.edges.iter().map(|e| e.dir).collect(), top, closed_at })
}

fn tangled() -> crate::MeshError {
    invalid("the outline is too tangled to taper or offset")
}

impl Sim {
    fn pos(&self, i: u32) -> Vec2 {
        self.pos_at(i, self.now)
    }

    fn pos_at(&self, i: u32, t: f64) -> Vec2 {
        let c = self.corners.at(i);
        c.p + c.v * (t - c.t)
    }

    /// Adds a boundary piece to a face; a piece that runs back over another cancels it.
    fn face(&mut self, e: u32, a: u32, b: u32) {
        if a == b {
            return;
        }
        if let Some(f) = self.faces.get_mut(e as usize) {
            match f.iter().position(|x| *x == (b, a)) {
                Some(i) => {
                    f.swap_remove(i);
                }
                None => f.push((a, b)),
            }
        }
    }

    fn node(&mut self, p: Vec2) -> u32 {
        // Nodes appear in order of time, so only the latest can be at the same place and height.
        for (i, n) in self.nodes.iter().enumerate().rev() {
            if self.now - n.t > self.tol {
                break;
            }
            if n.p.dist(p) <= self.tol * 4.0 {
                return i as u32;
            }
        }
        self.nodes.push(Node { p, t: self.now });
        self.nodes.len() as u32 - 1
    }

    /// Computes the motion of a corner from its two edges.
    fn aim(&mut self, i: u32) {
        let mut c = self.corners.at(i);
        let (e, f) = (self.edges.at(c.e), self.edges.at(c.f));
        let (dot, turn) = (e.dir.dot(f.dir), e.dir.cross(f.dir));
        c.folded = 1.0 + dot < 1e-10;
        c.reentrant = turn < -1e-12 && !c.folded;
        c.v = if c.folded { Vec2::ZERO } else { (e.normal + f.normal) / (1.0 + dot) };
        self.corners.put(i, c);
        if c.folded {
            self.folded.push(i);
        }
    }

    /// Schedules the moment the edge after corner `a` vanishes.
    fn watch_edge(&mut self, a: u32) {
        let c = self.corners.at(a);
        let b = c.next;
        let d = self.edges.at(c.f).dir;
        let len = d.dot(self.pos(b) - self.pos(a));
        let rate = d.dot(self.corners.at(b).v - c.v);
        // An edge without length whose ends move together is gone, too.
        let t = if len <= self.tol && rate <= 1e-9 {
            self.now
        } else if rate < -1e-14 {
            self.now + len.max(0.0) / -rate
        } else {
            return;
        };
        if t <= self.end + self.tol {
            self.heap.push(Event { t, split: false, hit: 0, a, b });
        }
    }

    /// Schedules the moment reentrant corner `h` runs into the edge between corners `a` and `b`.
    fn watch_hit(&mut self, h: u32, a: u32, b: u32) {
        if h == a || h == b {
            return;
        }
        let edge = self.edges.at(self.corners.at(a).f);
        let closing = 1.0 - edge.normal.dot(self.corners.at(h).v);
        let gap = edge.normal.dot(self.pos(h)) - (edge.c + self.now);
        if closing <= 1e-12 || gap < -self.tol {
            return;
        }
        let t = self.now + gap.max(0.0) / closing;
        if t > self.end + self.tol {
            return;
        }
        let (p, q, r) = (self.pos_at(h, t), self.pos_at(a, t), self.pos_at(b, t));
        let (x, len) = (edge.dir.dot(p - q), edge.dir.dot(r - q));
        let slack = self.tol * 4.0;
        if len >= -slack && x >= -slack && x <= len + slack {
            self.heap.push(Event { t, split: true, hit: h, a, b });
        }
    }

    fn watch_hits(&mut self, h: u32) {
        for a in 0..self.corners.len() as u32 {
            let c = self.corners.at(a);
            if c.alive {
                self.watch_hit(h, a, c.next);
            }
        }
    }

    /// Everything that can happen to a new corner and the edges on both sides of it.
    fn watch(&mut self, i: u32) {
        let c = self.corners.at(i);
        for a in [c.prev, i] {
            self.watch_edge(a);
            let b = self.corners.at(a).next;
            for h in 0..self.corners.len() as u32 {
                let r = self.corners.at(h);
                if r.alive && r.reentrant {
                    self.watch_hit(h, a, b);
                }
            }
        }
        if c.reentrant {
            self.watch_hits(i);
        }
    }

    /// Ends the path of a corner at its present place.
    fn finish_corner(&mut self, i: u32) -> u32 {
        let n = self.node(self.pos(i));
        self.end_at(i, n);
        n
    }

    fn end_at(&mut self, i: u32, n: u32) {
        let mut c = self.corners.at(i);
        self.face(c.e, c.born, n);
        self.face(c.f, n, c.born);
        c.alive = false;
        self.corners.put(i, c);
        self.last = self.now;
    }

    fn link(&mut self, a: u32, b: u32) {
        if let Some(c) = self.corners.get_mut(a as usize) {
            c.next = b;
        }
        if let Some(c) = self.corners.get_mut(b as usize) {
            c.prev = a;
        }
    }

    fn add(&mut self, n: u32, e: u32, f: u32) -> u32 {
        let p = self.nodes.at(n).p;
        self.corners.push(Corner { p, t: self.now, born: n, e, f, alive: true, ..Corner::default() });
        self.corners.len() as u32 - 1
    }

    /// Starts new corners, or closes a loop that has shrunk to a line.
    fn start(&mut self, new: &[u32]) {
        for i in new {
            let c = self.corners.at(*i);
            if !c.alive {
                continue;
            }
            if c.next == c.prev {
                self.close_line(*i, c.next);
            } else {
                self.aim(*i);
            }
        }
        for i in new {
            if self.corners.at(*i).alive {
                self.watch(*i);
            }
        }
    }

    /// The edge after corner `a` has shrunk to a point.
    fn vanish(&mut self, a: u32) {
        let (ca, b) = (self.corners.at(a), self.corners.at(a).next);
        let cb = self.corners.at(b);
        if cb.next == a {
            self.close_line(a, b);
            return;
        }
        let p = match (ca.folded, cb.folded) {
            (true, false) => self.pos(b),
            (false, true) => self.pos(a),
            _ => self.pos(a).lerp(self.pos(b), 0.5),
        };
        let n = self.node(p);
        self.end_at(a, n);
        self.end_at(b, n);
        let x = self.add(n, ca.e, cb.f);
        self.link(ca.prev, x);
        self.link(x, cb.next);
        self.start(&[x]);
    }

    /// A corner between two edges lying on each other: the shorter edge is used up at once.
    fn unfold(&mut self, i: u32) {
        let c = self.corners.at(i);
        if !c.alive {
            return;
        }
        if c.next == c.prev {
            self.close_line(i, c.next);
            return;
        }
        let p = self.pos(i);
        if p.dist(self.pos(c.prev)) <= p.dist(self.pos(c.next)) { self.vanish(c.prev) } else { self.vanish(i) }
    }

    /// A loop of two corners has no area left: its two edges meet in a ridge.
    fn close_line(&mut self, a: u32, b: u32) {
        let (e, f) = (self.corners.at(a).f, self.corners.at(b).f);
        let (na, nb) = (self.finish_corner(a), self.finish_corner(b));
        self.face(e, nb, na);
        self.face(f, na, nb);
    }

    /// Corner `h` has run into the edge between `a` and `b`.
    fn split(&mut self, h: u32, a: u32, b: u32) {
        let c = self.corners.at(h);
        let edge = self.corners.at(a).f;
        let n = self.finish_corner(h);
        let x = self.add(n, c.e, edge);
        let y = self.add(n, edge, c.f);
        // In a loop where the edge follows or precedes the corner's own neighbours the links
        // below overlap; setting them in this order gives both new loops.
        self.link(c.prev, x);
        self.link(y, c.next);
        self.link(x, b);
        self.link(a, y);
        self.start(&[x, y]);
    }
}

/// Triangulates the faces of a front. Triangles are counter-clockwise in the plan, as node
/// numbers. `slope` is the length on the face for every unit moved in the plan.
pub(crate) fn fill_faces(front: &Front, slope: f64) -> Result<Vec<[u32; 3]>> {
    let mut out = Vec::new();
    for (face, dir) in front.faces.iter().zip(&front.dirs) {
        if face.is_empty() {
            continue;
        }
        let mut ids: Vec<u32> = face.iter().flat_map(|(a, b)| [*a, *b]).collect();
        ids.sort_unstable();
        ids.dedup();
        let local = |i: u32| ids.binary_search(&i).map_or(NONE, |k| k as u32);
        let o = front.nodes.at(ids.at(0u32)).p;
        let points: Vec<Vec2> = ids
            .iter()
            .map(|i| {
                let n = front.nodes.at(*i);
                Vec2::new(dir.dot(n.p - o), n.t * slope)
            })
            .collect();
        let edges: Vec<(u32, u32)> = face.iter().map(|(a, b)| (local(*a), local(*b))).collect();
        let tris = fill(&points, &edges).map_err(|_| tangled())?;
        out.extend(tris.into_iter().map(|t| t.map(|i| ids.at(i))));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: f64, h: f64) -> Vec<Vec2> {
        vec![Vec2::ZERO, Vec2::new(w, 0.0), Vec2::new(w, h), Vec2::new(0.0, h)]
    }

    #[test]
    fn rectangle_ends_in_its_ridge() {
        let f = shrink(&[rect(6.0, 4.0)], f64::INFINITY, 1e-9).unwrap();
        assert!(f.top.is_empty());
        assert_eq!(f.closed_at, Some(2.0));
        assert_eq!(f.nodes.len(), 6, "four corners and the two ends of the ridge");
        assert_eq!(fill_faces(&f, 1.0).unwrap().len(), 6);
    }

    #[test]
    fn square_ends_in_one_apex() {
        let f = shrink(&[rect(4.0, 4.0)], f64::INFINITY, 1e-9).unwrap();
        assert_eq!(f.nodes.len(), 5);
        assert_eq!(fill_faces(&f, 1.0).unwrap().len(), 4);
    }

    #[test]
    fn a_corridor_between_two_rooms_vanishes_first() {
        // Two 4 x 4 rooms joined by a corridor 1 wide.
        let v = Vec2::new;
        let p = vec![
            v(0., 0.),
            v(4., 0.),
            v(4., 1.),
            v(8., 1.),
            v(8., 0.),
            v(12., 0.),
            v(12., 4.),
            v(8., 4.),
            v(8., 2.),
            v(4., 2.),
            v(4., 4.),
            v(0., 4.),
        ];
        let f = shrink(&[p], 1.0, 1e-9).unwrap();
        let points: Vec<Vec2> = f.nodes.iter().map(|n| n.p).collect();
        let loops = crate::cdt::trace_loops(&points, &f.top);
        assert_eq!(loops.len(), 2, "two rooms left");
        let area: f64 = f.top.iter().map(|(a, b)| points[*a as usize].cross(points[*b as usize]) / 2.0).sum();
        assert!((area - 8.0).abs() < 1e-9, "{area}");
    }

    /// Outlines of random cells of a grid: corridors, courtyards and many things that happen at
    /// the same moment. The faces and what is left on top always make up the whole area.
    #[test]
    fn grid_shapes_divide_into_faces() {
        let mut state = 0x9234_5678_9abc_def1u64;
        let mut next = |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) % n
        };
        for round in 0..1500 {
            let g = 2 + next(5) as i32;
            let cells: Vec<bool> = (0..g * g).map(|_| next(100) < 65).collect();
            let get = |x: i32, y: i32| (0..g).contains(&x) && (0..g).contains(&y) && cells[(y * g + x) as usize];
            let mut lines = [vec![0.0], vec![0.0]];
            for l in &mut lines {
                for i in 0..g as usize {
                    let step = if round % 2 == 0 { 1.0 } else { 1.0 + next(4) as f64 * 0.5 };
                    l.push(l[i] + step);
                }
            }
            let angle = if round % 3 == 0 { 0.0 } else { next(1000) as f64 * 0.01 };
            let id = |x: i32, y: i32| (y * (g + 1) + x) as u32;
            let points: Vec<Vec2> = (0..=g)
                .flat_map(|y| (0..=g).map(move |x| (x, y)))
                .map(|(x, y)| Vec2::new(lines[0][x as usize], lines[1][y as usize]).rotate(angle))
                .collect();
            let mut edges = vec![];
            for (x, y) in (0..g).flat_map(|y| (0..g).map(move |x| (x, y))).filter(|(x, y)| get(*x, *y)) {
                let c = [id(x, y), id(x + 1, y), id(x + 1, y + 1), id(x, y + 1)];
                for (k, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
                    if !get(x + dx, y + dy) {
                        edges.push((c[k], c[(k + 1) % 4]));
                    }
                }
            }
            let loops: Vec<Vec<Vec2>> =
                crate::cdt::trace_loops(&points, &edges).iter().map(|l| crate::outline::straighten(&points, l, 1e-9, &[])).collect();
            if loops.is_empty() {
                continue;
            }
            let whole: f64 = loops.iter().map(|l| bidcad_geom::shoelace(l)).sum();
            let end = if round % 2 == 0 { f64::INFINITY } else { 0.25 * (1 + next(6)) as f64 };
            let f = shrink(&loops, end, 1e-8).unwrap_or_else(|e| panic!("round {round}: {e}"));
            let p = |i: u32| f.nodes[i as usize].p;
            let mut area: f64 = f.top.iter().map(|(a, b)| p(*a).cross(p(*b)) / 2.0).sum();
            for [a, b, c] in fill_faces(&f, 1.2).unwrap_or_else(|e| panic!("round {round}: {e}")) {
                let t = (p(b) - p(a)).cross(p(c) - p(a)) / 2.0;
                assert!(t > -1e-9, "round {round}");
                area += t;
            }
            assert!((area - whole).abs() < 1e-6, "round {round}: {area} of {whole}");
        }
    }
}
