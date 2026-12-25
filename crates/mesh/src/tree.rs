//! A box tree over any set of boxes: overlap pairs and ray traversal.

use bidcad_geom::Vec3;

use crate::util::{Aabb, At, NONE};

const LEAF: usize = 4;

#[derive(Clone, Copy, Debug, Default)]
struct Node {
    bounds: Aabb,
    /// First item of a leaf, or the first child of an inner node.
    first: u32,
    /// Second child of an inner node.
    second: u32,
    /// Number of items; 0 for an inner node.
    count: u32,
    /// The tag shared by everything below, or `NONE`.
    tag: u32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Tree {
    nodes: Vec<Node>,
    items: Vec<u32>,
}

/// Nodes a ray has still to look at and where it comes into them. Every node halves its items, so a tree of all numbers
/// a `u32` has is 32 deep, and no more nodes than that wait: they need no memory of their own for each ray.
struct Waiting {
    nodes: [(u32, f64); 40],
    count: usize,
}

impl Default for Waiting {
    fn default() -> Waiting {
        Waiting { nodes: [(0, 0.0); 40], count: 0 }
    }
}

impl Waiting {
    fn push(&mut self, n: (u32, f64)) {
        if let Some(q) = self.nodes.get_mut(self.count) {
            *q = n;
            self.count += 1;
        }
    }

    fn pop(&mut self) -> Option<(u32, f64)> {
        self.count = self.count.checked_sub(1)?;
        self.nodes.get(self.count).copied()
    }
}

fn axis(v: Vec3, k: u32) -> f64 {
    match k {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

impl Tree {
    /// `tag(i)` groups items; [`Tree::pairs`] skips pairs inside a group.
    pub fn new(boxes: &[Aabb], tag: impl Fn(u32) -> u32) -> Tree {
        let mut items: Vec<u32> = (0..boxes.len() as u32).filter(|i| !boxes.at(*i).is_empty()).collect();
        let mut nodes = Vec::with_capacity(items.len() / 2 + 1);
        if items.is_empty() {
            return Tree::default();
        }
        nodes.push(Node::default());
        let mut stack = vec![(0u32, 0usize, items.len())];
        while let Some((n, start, end)) = stack.pop() {
            let Some(slice) = items.get_mut(start..end) else { continue };
            let mut bounds = Aabb::default();
            let mut centers = Aabb::default();
            let mut shared = slice.first().map_or(NONE, |i| tag(*i));
            for i in slice.iter() {
                let b = boxes.at(*i);
                bounds.join(&b);
                centers.add(b.lo + b.hi);
                if tag(*i) != shared {
                    shared = NONE;
                }
            }
            if slice.len() <= LEAF {
                nodes.put(n, Node { bounds, first: start as u32, second: 0, count: slice.len() as u32, tag: shared });
                continue;
            }
            let d = centers.hi - centers.lo;
            let k = if d.x >= d.y && d.x >= d.z {
                0
            } else if d.y >= d.z {
                1
            } else {
                2
            };
            let half = slice.len() / 2;
            let key = |i: &u32| {
                let b = boxes.at(*i);
                axis(b.lo, k) + axis(b.hi, k)
            };
            slice.select_nth_unstable_by(half, |a, b| key(a).total_cmp(&key(b)).then(a.cmp(b)));
            let l = nodes.len() as u32;
            nodes.extend([Node::default(); 2]);
            nodes.put(n, Node { bounds, first: l, second: l + 1, count: 0, tag: shared });
            stack.push((l + 1, start + half, end));
            stack.push((l, start, start + half));
        }
        Tree { nodes, items }
    }

    fn leaf(&self, n: &Node) -> &[u32] {
        self.items.get(n.first as usize..(n.first + n.count) as usize).unwrap_or_default()
    }

    /// Every pair of overlapping boxes with different tags. `f` returns `false` to stop.
    pub fn pairs(&self, boxes: &[Aabb], tag: impl Fn(u32) -> u32, mut f: impl FnMut(u32, u32) -> bool) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![(0u32, 0u32)];
        while let Some((a, b)) = stack.pop() {
            let (na, nb) = (self.nodes.at(a), self.nodes.at(b));
            if na.tag != NONE && na.tag == nb.tag || !na.bounds.touches(&nb.bounds) {
                continue;
            }
            if a == b {
                if na.count > 0 {
                    let items = self.leaf(&na);
                    for (k, i) in items.iter().enumerate() {
                        for j in items.iter().skip(k + 1) {
                            if tag(*i) != tag(*j) && boxes.at(*i).touches(&boxes.at(*j)) && !f((*i).min(*j), (*i).max(*j)) {
                                return;
                            }
                        }
                    }
                } else {
                    stack.extend([(na.first, na.first), (na.second, na.second), (na.first, na.second)]);
                }
            } else if na.count > 0 && nb.count > 0 {
                for i in self.leaf(&na) {
                    for j in self.leaf(&nb) {
                        if tag(*i) != tag(*j) && boxes.at(*i).touches(&boxes.at(*j)) && !f((*i).min(*j), (*i).max(*j)) {
                            return;
                        }
                    }
                }
            } else if nb.count > 0 || na.count == 0 && na.bounds.diagonal() >= nb.bounds.diagonal() {
                stack.extend([(na.first, b), (na.second, b)]);
            } else {
                stack.extend([(a, nb.first), (a, nb.second)]);
            }
        }
    }

    /// Visits the items whose box meets the ray from `o` along `d` before distance `limit`.
    /// `f(item)` returns the new limit, negative to stop.
    pub fn ray(&self, o: Vec3, d: Vec3, mut limit: f64, mut f: impl FnMut(u32) -> f64) {
        let inv = Vec3::new(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let enter = |b: &Aabb, limit: f64| -> Option<f64> {
            let mut t0 = 0.0f64;
            let mut t1 = limit;
            for (lo, hi, o, i) in [(b.lo.x, b.hi.x, o.x, inv.x), (b.lo.y, b.hi.y, o.y, inv.y), (b.lo.z, b.hi.z, o.z, inv.z)] {
                if i.is_infinite() {
                    // Parallel to these faces: inside of both, or never.
                    if o < lo || o > hi {
                        return None;
                    }
                    continue;
                }
                let (a, c) = ((lo - o) * i, (hi - o) * i);
                t0 = t0.max(a.min(c));
                t1 = t1.min(a.max(c) * (1.0 + 4e-16));
            }
            (t0 <= t1).then_some(t0)
        };
        let Some(root) = self.nodes.first() else { return };
        if enter(&root.bounds, limit).is_none() {
            return;
        }
        let mut stack = Waiting::default();
        stack.push((0, 0.0));
        while let Some((n, t)) = stack.pop() {
            if t > limit {
                continue;
            }
            let node = self.nodes.at(n);
            if node.count > 0 {
                for i in self.leaf(&node) {
                    limit = f(*i);
                    if limit < 0.0 {
                        return;
                    }
                }
                continue;
            }
            let a = enter(&self.nodes.at(node.first).bounds, limit);
            let b = enter(&self.nodes.at(node.second).bounds, limit);
            match (a, b) {
                (Some(x), Some(y)) if x <= y => {
                    stack.push((node.second, y));
                    stack.push((node.first, x));
                }
                (Some(x), Some(y)) => {
                    stack.push((node.first, x));
                    stack.push((node.second, y));
                }
                (Some(x), None) => stack.push((node.first, x)),
                (None, Some(y)) => stack.push((node.second, y)),
                (None, None) => {}
            }
        }
    }
}
