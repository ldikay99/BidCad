//! A bounding volume hierarchy over boxes, built in halves with the surface area heuristic and
//! then folded so that every node has up to four children, whose boxes are tested together.

use crate::math::{V3, v3};

/// In a padded [`Bvh::order`]: nothing.
pub const GAP: u32 = u32::MAX;
const BINS: usize = 16;
/// Below this depth boxes are split in halves, so the tree never gets deeper than the walk's stack.
const SAH_DEPTH: usize = 32;
/// Three waiting children for each of the at most 58 levels.
const STACK: usize = 176;

/// Nodes still to visit, reused by the many walks of a path.
pub struct Stack([(u32, f32); STACK]);

impl Stack {
    #[inline]
    pub fn new() -> Stack {
        Stack([(0, 0.0); STACK])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub lo: V3,
    pub hi: V3,
}

impl Aabb {
    pub const EMPTY: Aabb =
        Aabb { lo: v3(f32::INFINITY, f32::INFINITY, f32::INFINITY), hi: v3(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY) };

    pub fn add(&mut self, p: V3) {
        self.lo = self.lo.min(p);
        self.hi = self.hi.max(p);
    }
    pub fn join(&mut self, o: &Aabb) {
        self.lo = self.lo.min(o.lo);
        self.hi = self.hi.max(o.hi);
    }
    pub fn is_empty(&self) -> bool {
        self.lo.x > self.hi.x || self.lo.y > self.hi.y || self.lo.z > self.hi.z
    }
    fn half_area(&self) -> f32 {
        if self.is_empty() {
            return 0.0;
        }
        let d = self.hi - self.lo;
        d.x * d.y + d.y * d.z + d.z * d.x
    }
    pub fn center(&self) -> V3 {
        (self.lo + self.hi) * 0.5
    }
}

/// Two children: a node index when `count` is 0, else the first item of a leaf.
#[derive(Clone, Copy, Debug)]
struct Node {
    lo: [V3; 2],
    hi: [V3; 2],
    child: [u32; 2],
    count: [u32; 2],
}

/// Up to four children, by axis so that a processor can test them at once.
#[derive(Clone, Copy, Debug)]
struct Wide {
    /// Per axis: the lower sides, then the upper sides.
    sides: [[[f32; 4]; 2]; 3],
    child: [u32; 4],
    count: [u32; 4],
}

#[derive(Clone, Debug)]
pub struct Bvh {
    nodes: Vec<Wide>,
    /// The items in leaf order.
    pub order: Vec<u32>,
}

struct Task {
    lo: usize,
    hi: usize,
    depth: usize,
    /// Where the finished child goes.
    parent: usize,
    side: usize,
}

impl Bvh {
    /// `leaf` is the most boxes one leaf may hold.
    pub fn build(boxes: &[Aabb], leaf: usize) -> Bvh {
        let n = boxes.len().min(u32::MAX as usize - 1);
        let mut order: Vec<u32> = (0..n as u32).collect();
        let centers: Vec<V3> = boxes.iter().map(Aabb::center).collect();
        let empty = Node { lo: [Aabb::EMPTY.lo; 2], hi: [Aabb::EMPTY.hi; 2], child: [0; 2], count: [0; 2] };
        // The first node holds the whole tree as its only child.
        let mut nodes = vec![empty];
        let mut tasks = Vec::new();
        if n > 0 {
            tasks.push(Task { lo: 0, hi: n, depth: 0, parent: 0, side: 0 });
        }
        while let Some(t) = tasks.pop() {
            let (mut bx, mut cb) = (Aabb::EMPTY, Aabb::EMPTY);
            for &i in &order[t.lo..t.hi] {
                bx.join(&boxes[i as usize]);
                cb.add(centers[i as usize]);
            }
            let count = t.hi - t.lo;
            let split = if count <= 1 { None } else { split(boxes, &centers, &mut order[t.lo..t.hi], &bx, &cb, t.depth, leaf.max(1)) };
            let here = nodes.len();
            let p = &mut nodes[t.parent];
            (p.lo[t.side], p.hi[t.side]) = (bx.lo, bx.hi);
            match split {
                Some(k) => {
                    (p.child[t.side], p.count[t.side]) = (here as u32, 0);
                    nodes.push(empty);
                    tasks.push(Task { lo: t.lo + k, hi: t.hi, depth: t.depth + 1, parent: here, side: 1 });
                    tasks.push(Task { lo: t.lo, hi: t.lo + k, depth: t.depth + 1, parent: here, side: 0 });
                }
                None => (p.child[t.side], p.count[t.side]) = (t.lo as u32, count as u32),
            }
        }
        Bvh { nodes: fold(&nodes), order }
    }

    /// Let every leaf begin at a multiple of four, filling up with [`GAP`].
    pub fn padded(mut self) -> Bvh {
        let mut order = Vec::with_capacity(self.order.len() * 2);
        for n in &mut self.nodes {
            for (child, count) in n.child.iter_mut().zip(n.count) {
                if count > 0 {
                    let from = *child as usize;
                    *child = order.len() as u32;
                    order.extend(self.order.iter().skip(from).take(count as usize));
                    order.resize(order.len().next_multiple_of(4), GAP);
                }
            }
        }
        self.order = order;
        self
    }

    /// Visit the leaves the ray may touch before `tmax`, nearest first. `leaf` gets a range of
    /// `order`, may shorten `tmax`, and returns true to stop.
    #[inline]
    pub fn walk(&self, stack: &mut Stack, o: V3, d: V3, tmax: &mut f32, mut leaf: impl FnMut(usize, usize, &mut f32) -> bool) -> bool {
        let ray = Ray::new(o, d);
        let stack = &mut stack.0;
        let mut sp = 0;
        let mut at = 0usize;
        loop {
            let n = &self.nodes[at];
            let near = n.enter(&ray, *tmax);
            // The boxes that are hit, nearest first.
            let mut hits = [(0f32, 0usize); 4];
            let mut found = 0;
            for (i, t) in near.into_iter().enumerate() {
                if t < f32::INFINITY {
                    let mut k = found;
                    while k > 0 && hits[k - 1].0 > t {
                        hits[k] = hits[k - 1];
                        k -= 1;
                    }
                    hits[k] = (t, i);
                    found += 1;
                }
            }
            let first = sp;
            for (t, i) in &hits[..found] {
                if *t > *tmax {
                    break;
                }
                let (child, count) = (n.child[*i], n.count[*i]);
                if count > 0 {
                    if leaf(child as usize, child as usize + count as usize, tmax) {
                        return true;
                    }
                } else if sp < STACK && child != 0 {
                    // (Never back to the root: a ray that is not a number hits absent children too.)
                    stack[sp] = (child, *t);
                    sp += 1;
                }
            }
            // The nearest goes on top.
            if sp > first + 1 {
                stack[first..sp].reverse();
            }
            loop {
                if sp == 0 {
                    return false;
                }
                sp -= 1;
                if stack[sp].1 <= *tmax {
                    at = stack[sp].0 as usize;
                    break;
                }
            }
        }
    }

    /// Like [`Bvh::walk`] in no particular order, for rays that only ask whether something is in
    /// the way.
    #[inline]
    pub fn any(&self, stack: &mut Stack, o: V3, d: V3, tmax: f32, mut leaf: impl FnMut(usize, usize) -> bool) -> bool {
        let ray = Ray::new(o, d);
        let stack = &mut stack.0;
        let mut sp = 0;
        let mut at = 0usize;
        loop {
            let n = &self.nodes[at];
            let near = n.enter(&ray, tmax);
            for (i, near) in near.into_iter().enumerate() {
                if near < f32::INFINITY {
                    let (child, count) = (n.child[i], n.count[i]);
                    if count > 0 {
                        if leaf(child as usize, child as usize + count as usize) {
                            return true;
                        }
                    } else if sp < STACK && child != 0 {
                        stack[sp].0 = child;
                        sp += 1;
                    }
                }
            }
            if sp == 0 {
                return false;
            }
            sp -= 1;
            at = stack[sp].0 as usize;
        }
    }
}

/// A ray made ready for boxes.
struct Ray {
    o: [f32; 3],
    inv: [f32; 3],
    /// Per axis: which side of a box is entered first.
    first: [usize; 3],
}

impl Ray {
    #[inline(always)]
    fn new(o: V3, d: V3) -> Ray {
        let inv: [f32; 3] = d.map(|x| 1.0 / if x.abs() < 1e-20 { 1e-20f32.copysign(x) } else { x }).into();
        Ray { o: o.into(), inv, first: inv.map(|x| usize::from(x < 0.0)) }
    }
}

const NOTHING: Wide = Wide { sides: [[[f32::INFINITY; 4]; 2]; 3], child: [0; 4], count: [0; 4] };

impl Wide {
    /// Where the ray enters each box, infinity where it does not.
    #[inline(always)]
    fn enter(&self, r: &Ray, tmax: f32) -> [f32; 4] {
        let (mut near, mut far) = ([0f32; 4], [tmax; 4]);
        for a in 0..3 {
            let (o, inv, first) = (r.o[a], r.inv[a], r.first[a] & 1);
            let (x, y) = (&self.sides[a][first], &self.sides[a][first ^ 1]);
            for i in 0..4 {
                let (x, y) = ((x[i] - o) * inv, (y[i] - o) * inv);
                near[i] = if x > near[i] { x } else { near[i] };
                far[i] = if y < far[i] { y } else { far[i] };
            }
        }
        // Slightly wider, so rounding never loses a flat box. An absent child is infinitely far.
        std::array::from_fn(|i| if near[i] <= far[i] * 1.000_000_5 { near[i] } else { f32::INFINITY })
    }
}

/// Turn the tree of pairs into one of fours: each node takes over the children of its largest
/// children.
fn fold(pairs: &[Node]) -> Vec<Wide> {
    let kids = |i: u32| -> [Option<(V3, V3, u32, u32)>; 2] {
        let n = pairs.get(i as usize);
        // The first node is nobody's child: 0 without items marks an absent side.
        [0, 1].map(|k| n.map(|n| (n.lo[k], n.hi[k], n.child[k], n.count[k])).filter(|c| c.2 != 0 || c.3 != 0))
    };
    let mut out = vec![NOTHING];
    // A pair to fold and where it goes. The first node only wraps the root.
    let mut todo = vec![(u32::from(pairs.len() > 1), 0usize)];
    while let Some((pair, at)) = todo.pop() {
        let mut have: Vec<_> = kids(pair).into_iter().flatten().collect();
        while have.len() < 4 {
            let area = |c: &(V3, V3, u32, u32)| Aabb { lo: c.0, hi: c.1 }.half_area();
            let open = (0..have.len()).filter(|i| have[*i].3 == 0).max_by(|a, b| area(&have[*a]).total_cmp(&area(&have[*b])));
            let Some(i) = open else { break };
            let c = have.swap_remove(i);
            have.extend(kids(c.2).into_iter().flatten());
        }
        let mut w = NOTHING;
        for (i, (lo, hi, child, count)) in have.into_iter().take(4).enumerate() {
            for (a, (l, h)) in <[f32; 3]>::from(lo).into_iter().zip(<[f32; 3]>::from(hi)).enumerate() {
                (w.sides[a][0][i], w.sides[a][1][i]) = (l, h);
            }
            (w.child[i], w.count[i]) = (child, count);
            if count == 0 {
                w.child[i] = out.len() as u32;
                todo.push((child, out.len()));
                out.push(NOTHING);
            }
        }
        out[at] = w;
    }
    out
}

/// Order `items` into two groups and return the size of the first, or `None` for a leaf.
fn split(boxes: &[Aabb], centers: &[V3], items: &mut [u32], bx: &Aabb, cb: &Aabb, depth: usize, leaf: usize) -> Option<usize> {
    let n = items.len();
    let size = cb.hi - cb.lo;
    let axis = if size.x >= size.y && size.x >= size.z {
        0
    } else if size.y >= size.z {
        1
    } else {
        2
    };
    let halves = |items: &mut [u32]| {
        let key = |i: &u32| centers[*i as usize].axis(axis);
        items.select_nth_unstable_by(n / 2, |a, b| key(a).total_cmp(&key(b)).then(a.cmp(b)));
        Some(n / 2)
    };
    if size.max_part() <= 0.0 || depth >= SAH_DEPTH {
        return if n <= leaf { None } else { halves(items) };
    }
    let mut best = (f32::INFINITY, 0usize, 0usize);
    for a in 0..3 {
        let (lo, ext) = (cb.lo.axis(a), size.axis(a));
        if ext <= 0.0 {
            continue;
        }
        let k = BINS as f32 / ext * 0.999_99;
        let mut bin = [(Aabb::EMPTY, 0u32); BINS];
        for &i in items.iter() {
            let b = &mut bin[(((centers[i as usize].axis(a) - lo) * k) as usize).min(BINS - 1)];
            b.0.join(&boxes[i as usize]);
            b.1 += 1;
        }
        let mut right = [0f32; BINS];
        let (mut acc, mut count) = (Aabb::EMPTY, 0);
        for i in (1..BINS).rev() {
            acc.join(&bin[i].0);
            count += bin[i].1;
            right[i] = if count == 0 { f32::INFINITY } else { acc.half_area() * count as f32 };
        }
        let (mut acc, mut count) = (Aabb::EMPTY, 0);
        for i in 0..BINS - 1 {
            acc.join(&bin[i].0);
            count += bin[i].1;
            let cost = acc.half_area() * count as f32 + right[i + 1];
            if count > 0 && cost < best.0 {
                best = (cost, a, i);
            }
        }
    }
    let area = bx.half_area().max(1e-30);
    if n <= leaf && best.0 / area + 1.2 >= n as f32 {
        return None;
    }
    if best.0 == f32::INFINITY {
        return if n <= leaf { None } else { halves(items) };
    }
    let (_, a, at) = best;
    let (lo, k) = (cb.lo.axis(a), BINS as f32 / size.axis(a) * 0.999_99);
    let mut mid = 0;
    for i in 0..n {
        if (((centers[items[i] as usize].axis(a) - lo) * k) as usize).min(BINS - 1) <= at {
            items.swap(i, mid);
            mid += 1;
        }
    }
    if mid == 0 || mid == n { halves(items) } else { Some(mid) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_finds_every_box_the_ray_touches() {
        let mut h = 1u32;
        let mut r = || {
            h = crate::sampler::mix(h.wrapping_add(77));
            (h >> 8) as f32 / 16_777_216.0
        };
        let boxes: Vec<Aabb> = (0..500)
            .map(|i| {
                // Some identical, some flat.
                let c = if i % 5 == 0 { v3(1.0, 1.0, 1.0) } else { v3(r() * 10.0, r() * 10.0, r() * 10.0) };
                Aabb { lo: c, hi: c + v3(r(), r(), if i % 3 == 0 { 0.0 } else { r() }) }
            })
            .collect();
        let bvh = Bvh::build(&boxes, 4);
        let mut sorted = bvh.order.clone();
        sorted.sort_unstable();
        assert!(sorted.iter().copied().eq(0..500));
        for _ in 0..200 {
            let (o, d) = (v3(r() * 12.0 - 1.0, r() * 12.0 - 1.0, -2.0), v3(r() - 0.5, 0.0, 1.0));
            let mut seen = std::collections::BTreeSet::new();
            bvh.walk(&mut Stack::new(), o, d, &mut 1e9, |a, b, _| {
                seen.extend(bvh.order[a..b].iter().copied());
                false
            });
            for (i, b) in boxes.iter().enumerate() {
                // Through the middle of the box's face at the height of its centre.
                let p = o + d * (b.center().z - o.z);
                let inside = p.x > b.lo.x && p.x < b.hi.x && p.y > b.lo.y && p.y < b.hi.y;
                assert!(!inside || seen.contains(&(i as u32)));
            }
        }
        let nowhere = V3::splat(f32::NAN);
        for (o, d) in [(nowhere, v3(0.0, 0.0, 1.0)), (V3::ZERO, nowhere), (V3::splat(f32::INFINITY), V3::ONE)] {
            let mut far = f32::INFINITY;
            bvh.walk(&mut Stack::new(), o, d, &mut far, |_, _, _| false);
        }
        assert!(!Bvh::build(&[], 4).walk(&mut Stack::new(), V3::ZERO, v3(0.0, 0.0, 1.0), &mut 1.0, |_, _, _| true));
    }
}
