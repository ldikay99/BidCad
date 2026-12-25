//! The tree of boxes that rays walk through on the card.
//!
//! Built in halves with the surface area heuristic, then folded so that every node has up to four
//! children. A node is 64 bytes, one cache line of today's cards and processors: a corner, a scale
//! per axis, the children's boxes in 8 bits a side, and what the children are. Nothing in it is
//! special to a card, so the processor's tracer can walk the same bytes.

use crate::math::{V3, v3};

/// In a child: a leaf. The next three bits are its triangles less one, the rest the first of them.
pub const LEAF: u32 = 1 << 31;
/// In a child: a copy of something that has a tree of its own; the last 28 bits tell which.
pub const COPY: u32 = LEAF | 7 << 28;
/// A child that is not there.
pub const NONE: u32 = u32::MAX;
/// Most triangles of a leaf.
const LEAF_SIZE: usize = 4;
const BINS: usize = 16;
/// Levels of halves that no scene has.
const DEEP: u32 = 1 << 20;
/// Nodes that a walk on the card has room for: 64 lanes of these are the workgroup memory that every
/// card has.
pub const MOST_WAITING: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub lo: V3,
    pub hi: V3,
}

impl Aabb {
    pub const EMPTY: Aabb = Aabb { lo: v3(f32::MAX, f32::MAX, f32::MAX), hi: v3(f32::MIN, f32::MIN, f32::MIN) };

    pub fn add(&mut self, p: V3) {
        self.lo = self.lo.min(p);
        self.hi = self.hi.max(p);
    }
    pub fn join(&mut self, o: &Aabb) {
        self.lo = self.lo.min(o.lo);
        self.hi = self.hi.max(o.hi);
    }
    fn half_area(&self) -> f32 {
        let d = self.hi - self.lo;
        if d.x < 0.0 { 0.0 } else { d.x * d.y + d.y * d.z + d.z * d.x }
    }
}

/// Four rows: corner and scales | low x, y, z and high x | high y, z | children.
pub type Node = [u32; 16];

#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    /// The items in the order of the leaves.
    pub order: Vec<u32>,
    /// Most nodes that ever wait during a walk.
    pub waiting: u32,
}

/// A node of the first, binary tree: `count` items from `first`, or two children from `first`.
#[derive(Clone, Copy)]
struct Half {
    bounds: Aabb,
    first: u32,
    count: u32,
}

/// An item while the tree is built, small and flat: most of the time goes into reading these.
#[derive(Clone, Copy)]
struct Item {
    lo: [f32; 3],
    id: u32,
    hi: [f32; 3],
    /// What it costs a ray that enters its box, in triangles. More than one: it needs a leaf of its own.
    cost: u32,
}

/// Bounds without the checks for numbers that are none: all boxes are finite.
#[derive(Clone, Copy)]
struct Span {
    lo: [f32; 3],
    hi: [f32; 3],
}

impl Span {
    const EMPTY: Span = Span { lo: [f32::MAX; 3], hi: [f32::MIN; 3] };

    #[inline(always)]
    fn join(&mut self, lo: &[f32; 3], hi: &[f32; 3]) {
        for a in 0..3 {
            self.lo[a] = if lo[a] < self.lo[a] { lo[a] } else { self.lo[a] };
            self.hi[a] = if hi[a] > self.hi[a] { hi[a] } else { self.hi[a] };
        }
    }
    fn half_area(&self) -> f32 {
        let [x, y, z] = [0, 1, 2].map(|a| self.hi[a] - self.lo[a]);
        if x < 0.0 { 0.0 } else { x * y + y * z + z * x }
    }
}

/// What is known of a part of the items: its bounds, and those of the centres, all doubled for the
/// latter so that they need no division.
#[derive(Clone, Copy)]
struct Part {
    all: Span,
    centers: Span,
}

impl Part {
    const EMPTY: Part = Part { all: Span::EMPTY, centers: Span::EMPTY };

    #[inline(always)]
    fn add(&mut self, i: &Item) {
        let c = i.center();
        self.all.join(&i.lo, &i.hi);
        self.centers.join(&c, &c);
    }
    fn of(items: &[Item]) -> Part {
        let mut p = Part::EMPTY;
        items.iter().for_each(|i| p.add(i));
        p
    }
}

impl Item {
    #[inline(always)]
    fn center(&self) -> [f32; 3] {
        [self.lo[0] + self.hi[0], self.lo[1] + self.hi[1], self.lo[2] + self.hi[2]]
    }
}

impl Tree {
    /// `boxes` must be finite.
    pub fn build(boxes: &[Aabb]) -> Tree {
        Tree::of(boxes, &[], MOST_WAITING)
    }

    /// Those after `boxes` in number, `copies`, get leaves of their own and come with their cost; no more than
    /// `most` nodes shall wait.
    pub fn of(boxes: &[Aabb], copies: &[(Aabb, u32)], most: u32) -> Tree {
        // The deeper the tree, the more nodes may wait. Hardly any scene of one tree needs a second try.
        let mut t = if most < MOST_WAITING { Tree::default() } else { Tree::with(boxes, copies, DEEP, u32::MAX) };
        if t.nodes.is_empty() || t.waiting > most {
            // Two levels of halves make one of fours, of which three wait.
            t = Tree::with(boxes, copies, most.saturating_sub(1) / 3 * 2, most);
        }
        t
    }

    /// Boxes are parted where it is best as long as halving what is left keeps the tree of halves within
    /// `depth` levels.
    fn with(boxes: &[Aabb], copies: &[(Aabb, u32)], depth: u32, most: u32) -> Tree {
        let all = boxes.iter().map(|b| (b, 1)).chain(copies.iter().map(|(b, cost)| (b, (*cost).max(2))));
        let item = |(i, (b, cost)): (usize, (&Aabb, u32))| Item { lo: b.lo.into(), id: i as u32, hi: b.hi.into(), cost };
        let mut items: Vec<Item> = all.take((1 << 28) - 1).enumerate().map(item).collect();
        if items.is_empty() {
            // One node without children.
            return Tree { nodes: vec![pack(&[])], order: Vec::new(), waiting: 1 };
        }
        let mut halves = vec![Half { bounds: Aabb::EMPTY, first: 0, count: items.len() as u32 }];
        let mut todo = vec![(0usize, 0u32, Part::of(&items))];
        while let Some((at, level, known)) = todo.pop() {
            let Some(h) = halves.get(at).copied() else { continue };
            let (from, count) = (h.first as usize, h.count as usize);
            let Some(part) = items.get_mut(from..from + count) else { continue };
            // Levels that halving takes until every item is alone.
            let left = count.next_power_of_two().trailing_zeros();
            let split = split(part, &known, level + left < depth);
            let kids = halves.len();
            if let Some(h) = halves.get_mut(at) {
                h.bounds = Aabb { lo: known.all.lo.into(), hi: known.all.hi.into() };
                if split.is_some() {
                    (h.first, h.count) = (kids as u32, 0);
                }
            }
            if let Some((k, left, right)) = split {
                halves.push(Half { bounds: Aabb::EMPTY, first: from as u32, count: k as u32 });
                halves.push(Half { bounds: Aabb::EMPTY, first: (from + k) as u32, count: (count - k) as u32 });
                todo.push((kids + 1, level + 1, right));
                todo.push((kids, level + 1, left));
            }
        }
        let (nodes, waiting) = fold(&halves, most);
        Tree { nodes, order: items.iter().map(|i| i.id).collect(), waiting }
    }

    /// The box around all of it; `None` for a tree of nothing.
    pub fn bounds(&self) -> Option<Aabb> {
        children(self.nodes.first()?).map(|c| c.0).reduce(|mut a, b| {
            a.join(&b);
            a
        })
    }

    /// Walk to the items whose boxes the ray may touch before `tmax`, near ones first. `visit` gets
    /// a place in `order` and may shorten the ray.
    pub fn walk(&self, o: V3, d: V3, tmax: f32, mut visit: impl FnMut(usize, f32) -> f32) {
        self.walk_from(0, o, d, tmax, |leaf, mut tmax| {
            let first = (leaf & 0x0fff_ffff) as usize;
            for k in first..=first + (leaf >> 28 & 7) as usize {
                tmax = visit(k, tmax).min(tmax);
            }
            tmax
        });
    }

    /// The same from the node `root` on; `visit` gets whole leaves. Returns how far the ray came.
    pub fn walk_from(&self, root: u32, o: V3, d: V3, mut tmax: f32, mut visit: impl FnMut(u32, f32) -> f32) -> f32 {
        let inv = d.map(|x| 1.0 / if x.abs() < 1e-20 { 1e-20f32.copysign(x) } else { x });
        let mut stack = vec![(root, 0f32)];
        while let Some((at, near)) = stack.pop() {
            if near > tmax {
                continue;
            }
            if at & LEAF != 0 {
                tmax = visit(at, tmax).min(tmax);
                continue;
            }
            let Some(n) = self.nodes.get(at as usize) else { continue };
            let mut hits: Vec<(u32, f32)> = children(n)
                .filter_map(|(b, child)| {
                    let (a, z) = ((b.lo - o) * inv, (b.hi - o) * inv);
                    let near = a.min(z).max_part().max(0.0);
                    let far = a.max(z).min_part().min(tmax);
                    (near <= far * 1.000_001).then_some((child, near))
                })
                .collect();
            hits.sort_by(|a, b| b.1.total_cmp(&a.1));
            stack.extend(hits);
        }
        tmax
    }
}

/// The boxes of a node, as the kernels read them, with what is in them.
pub fn children(n: &Node) -> impl Iterator<Item = (Aabb, u32)> + '_ {
    let corner = v3(f32::from_bits(n[0]), f32::from_bits(n[1]), f32::from_bits(n[2]));
    let scale = [0, 8, 16].map(|s| f32::from_bits((n[3] >> s & 255) << 23));
    (0..4).filter_map(move |i| {
        let child = *n.get(12 + i)?;
        let side = |row: usize| (n.get(row).copied().unwrap_or(0) >> (8 * i) & 255) as f32;
        let at = |k: usize| corner + v3(side(k) * scale[0], side(k + 1) * scale[1], side(k + 2) * scale[2]);
        (child != NONE).then(|| (Aabb { lo: at(4), hi: at(7) }, child))
    })
}

pub fn pack(kids: &[(Aabb, u32)]) -> Node {
    let mut n: Node = [0; 16];
    let mut all = Aabb::EMPTY;
    kids.iter().for_each(|(b, _)| all.join(b));
    if kids.is_empty() {
        all = Aabb { lo: V3::ZERO, hi: V3::ZERO };
    }
    let corner: [f32; 3] = all.lo.into();
    let size: [f32; 3] = (all.hi - all.lo).into();
    let mut scale = [0f32; 3];
    for a in 0..3 {
        n[a] = corner[a].to_bits();
        // The smallest power of two with which 255 steps reach across, with room for rounding.
        let mut e = 1u32;
        while e < 250 && f32::from_bits(e << 23) * 254.0 < size[a] * 1.000_01 {
            e += 1;
        }
        // Steps smaller than the numbers themselves can tell apart are of no use.
        let fine = (corner[a].abs() + size[a]) * 1e-7;
        while e < 250 && f32::from_bits(e << 23) < fine {
            e += 1;
        }
        scale[a] = f32::from_bits(e << 23);
        n[3] |= e << (8 * a);
    }
    for i in 0..4 {
        let shift = 8 * i;
        if let Some((b, child)) = kids.get(i) {
            let (lo, hi): ([f32; 3], [f32; 3]) = (b.lo.into(), b.hi.into());
            for a in 0..3 {
                let (mut l, mut h) =
                    (((lo[a] - corner[a]) / scale[a]).floor().clamp(0.0, 255.0), ((hi[a] - corner[a]) / scale[a]).ceil().clamp(0.0, 255.0));
                // Rounding must not cut a box short.
                while l > 0.0 && corner[a] + l * scale[a] > lo[a] {
                    l -= 1.0;
                }
                while h < 255.0 && corner[a] + h * scale[a] < hi[a] {
                    h += 1.0;
                }
                n[4 + a] |= (l as u32) << shift;
                n[7 + a] |= (h as u32) << shift;
            }
            n[12 + i] = *child;
        } else {
            // Inside out: no ray enters it.
            for a in 0..3 {
                n[4 + a] |= 255 << shift;
            }
            n[12 + i] = NONE;
        }
    }
    n
}

/// Turn the tree of halves into one of fours: each node takes over the children of its largest
/// children, or of those that are too deep for what may wait. Returns how many do.
fn fold(halves: &[Half], most: u32) -> (Vec<Node>, u32) {
    let mut out = vec![pack(&[])];
    let Some(root) = halves.first().copied() else { return (out, 1) };
    // Nodes that wait at most below each half, when both levels under it are taken over.
    let mut levels = vec![0u32; halves.len()];
    for (i, h) in halves.iter().enumerate().rev().filter(|(_, h)| h.count == 0) {
        let below = [0, 1].map(|k| levels.get(h.first as usize + k).copied().unwrap_or(0));
        if let Some(l) = levels.get_mut(i) {
            *l = 1 + below[0].max(below[1]);
        }
    }
    let level = |h: &Half| match levels.get(h.first as usize..h.first as usize + 2) {
        Some([a, b]) if h.count == 0 => 1 + a.max(b),
        _ => 0,
    };
    let mut todo = vec![(root, 0usize, 1u32)];
    let mut waiting = 1;
    while let Some((from, at, wait)) = todo.pop() {
        let mut have: Vec<Half> = Vec::with_capacity(5);
        let kids = |h: &Half| [0, 1].map(|k| halves.get(h.first as usize + k).copied());
        if from.count == 0 {
            have.extend(kids(&from).into_iter().flatten());
        } else {
            have.push(from);
        }
        while have.len() < 4 {
            // Largest first, but before that whatever would let too many wait.
            let worth = |h: &Half| {
                let l = level(h);
                (if wait + 3 + 3 * l.div_ceil(2) > most { l } else { 0 }, h.bounds.half_area())
            };
            let inner = have.iter().enumerate().filter(|(_, h)| h.count == 0).map(|(i, h)| (i, worth(h)));
            let Some((i, _)) = inner.max_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))) else { break };
            let h = have.swap_remove(i);
            have.extend(kids(&h).into_iter().flatten());
        }
        let wait = wait + have.len().saturating_sub(1) as u32;
        waiting = waiting.max(wait);
        let mut packed: Vec<(Aabb, u32)> = Vec::with_capacity(4);
        for h in have {
            let child = if h.count > 0 {
                LEAF | (h.count - 1) << 28 | h.first
            } else {
                out.push(pack(&[]));
                out.len() as u32 - 1
            };
            packed.push((h.bounds, child));
            if h.count == 0 {
                todo.push((h, child as usize, wait));
            }
        }
        if let Some(n) = out.get_mut(at) {
            *n = pack(&packed);
        }
    }
    (out, waiting)
}

/// Where to part the items, which are sorted accordingly, and what is known of both sides.
fn split(items: &mut [Item], known: &Part, sah: bool) -> Option<(usize, Part, Part)> {
    let n = items.len();
    if n <= 1 {
        return None;
    }
    let Part { all, centers } = known;
    let size = [0, 1, 2].map(|a| centers.hi[a] - centers.lo[a]);
    let widest = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(0);
    let halves = |items: &mut [Item]| {
        items.select_nth_unstable_by(n / 2, |a, b| a.center()[widest].total_cmp(&b.center()[widest]).then(a.id.cmp(&b.id)));
        let (a, b) = items.split_at(n / 2);
        Some((n / 2, Part::of(a), Part::of(b)))
    };
    let leaf = n <= LEAF_SIZE && items.iter().all(|i| i.cost == 1);
    if size[widest] <= 0.0 || !sah {
        return if leaf { None } else { halves(items) };
    }
    // Most parts are small, and for those many bins are mostly empty ones.
    let count = match n {
        0..=8 => 4,
        9..=64 => 8,
        _ => BINS,
    };
    let (lo, k) = (centers.lo, size.map(|s| if s > 0.0 { count as f32 / s * 0.999_99 } else { 0.0 }));
    let bin = |c: &[f32; 3], a: usize| (((c[a] - lo[a]) * k[a]) as usize).min(count - 1);
    let mut bins = [[(Span::EMPTY, 0u32); BINS]; 3];
    for i in items.iter() {
        let c = i.center();
        for (a, bins) in bins.iter_mut().enumerate() {
            let b = &mut bins[bin(&c, a)];
            b.0.join(&i.lo, &i.hi);
            b.1 += i.cost;
        }
    }
    let mut best = (f32::INFINITY, 0usize, 0usize);
    for (a, bins) in bins.iter().enumerate().filter(|(a, _)| size[*a] > 0.0) {
        let mut right = [f32::INFINITY; BINS];
        let (mut acc, mut sum) = (Span::EMPTY, 0);
        for i in (1..count).rev() {
            acc.join(&bins[i].0.lo, &bins[i].0.hi);
            sum += bins[i].1;
            if sum > 0 {
                right[i] = acc.half_area() * sum as f32;
            }
        }
        let (mut acc, mut sum) = (Span::EMPTY, 0);
        for i in 0..count - 1 {
            acc.join(&bins[i].0.lo, &bins[i].0.hi);
            sum += bins[i].1;
            let cost = acc.half_area() * sum as f32 + right[i + 1];
            if sum > 0 && cost < best.0 {
                best = (cost, a, i);
            }
        }
    }
    let area = all.half_area().max(1e-30);
    if leaf && (best.0 / area + 1.0 >= n as f32 || best.0 == f32::INFINITY) {
        return None;
    }
    if best.0 == f32::INFINITY {
        return halves(items);
    }
    let (_, a, at) = best;
    let (mut mid, mut left, mut right) = (0, Part::EMPTY, Part::EMPTY);
    for i in 0..n {
        let item = items[i];
        if bin(&item.center(), a) <= at {
            left.add(&item);
            items.swap(i, mid);
            mid += 1;
        } else {
            right.add(&item);
        }
    }
    if mid == 0 || mid == n { halves(items) } else { Some((mid, left, right)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(seed: u32) -> impl FnMut() -> f32 {
        let mut h = seed;
        move || {
            h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (h >> 8) as f32 / (1u32 << 24) as f32
        }
    }

    fn boxes(count: usize, spread: f32, side: f32, r: &mut impl FnMut() -> f32) -> Vec<Aabb> {
        let mut point = |k: f32| v3(r() * k, r() * k, r() * k);
        (0..count)
            .map(|_| {
                let lo = point(spread);
                Aabb { lo, hi: lo + point(side) }
            })
            .collect()
    }

    fn touches(b: &Aabb, o: V3, d: V3) -> bool {
        let inv = d.map(|x| 1.0 / x);
        let (a, z) = ((b.lo - o) * inv, (b.hi - o) * inv);
        a.min(z).max_part().max(0.0) <= a.max(z).min_part()
    }

    #[test]
    fn a_walk_misses_nothing() {
        let mut r = numbers(5);
        for (count, spread, side) in [(1, 1.0, 1.0), (3, 10.0, 0.5), (700, 40.0, 3.0), (2000, 1e4, 0.01), (500, 0.0, 1e-3)] {
            let all = boxes(count, spread, side, &mut r);
            let t = Tree::build(&all);
            let mut order = t.order.clone();
            order.sort_unstable();
            assert_eq!(order, (0..count as u32).collect::<Vec<_>>());
            assert!(t.waiting <= MOST_WAITING, "{}", t.waiting);
            for _ in 0..200 {
                let o = v3(r() - 0.5, r() - 0.5, r() - 0.5) * (3.0 * (spread + side));
                let b = all[(r() * count as f32) as usize % count];
                let to = (b.lo + b.hi) * 0.5;
                let d = (to - o).unit_or(v3(0.6, 0.0, 0.8));
                let mut seen = vec![false; count];
                t.walk(o, d, f32::MAX, |k, tmax| {
                    seen[t.order[k] as usize] = true;
                    tmax
                });
                for (b, seen) in all.iter().zip(&seen) {
                    assert!(*seen || !touches(b, o, d), "{b:?} {o:?} {d:?}");
                }
            }
        }
    }

    #[test]
    fn boxes_of_nodes_hold_their_children() {
        let mut r = numbers(9);
        let all = boxes(900, 200.0, 5.0, &mut r);
        let t = Tree::build(&all);
        let mut todo = vec![(0u32, Aabb { lo: v3(-1e9, -1e9, -1e9), hi: v3(1e9, 1e9, 1e9) })];
        let mut leaves = 0;
        while let Some((at, _)) = todo.pop() {
            for (b, child) in children(&t.nodes[at as usize]) {
                if child & LEAF == 0 {
                    todo.push((child, b));
                    continue;
                }
                let first = child & 0x0fff_ffff;
                for k in first..=first + (child >> 28 & 7) {
                    let i = &all[t.order[k as usize] as usize];
                    assert!(b.lo.min(i.lo) == b.lo && b.hi.max(i.hi) == b.hi, "{b:?} {i:?}");
                    leaves += 1;
                }
            }
        }
        assert_eq!(leaves, 900);
        assert!(t.nodes.len() < 450);
    }

    #[test]
    fn deep_trees_fit_the_card() {
        // Each box a tenth of the last: the heuristic takes them off one by one.
        let mut all: Vec<Aabb> = (0..37).map(|i| Aabb { lo: V3::ZERO, hi: v3(1.0, 1.0, 1.0) * 10f32.powi(18 - i) }).collect();
        all.extend((0..60_000).map(|i| Aabb { lo: v3(i as f32, 0.0, 0.0) * 1e-3, hi: v3(i as f32 + 1.0, 1.0, 1.0) * 1e-3 }));
        assert!(Tree::build(&all).waiting <= MOST_WAITING);
        assert!(Tree::with(&all, &[], 0, MOST_WAITING).waiting <= MOST_WAITING);
        // With little room for those that wait, nothing is lost either.
        let (most, copies) = (31, [(all[3], 9), (all[50_000], 30)]);
        let t = Tree::of(&all, &copies, most);
        assert!(t.waiting <= most, "{}", t.waiting);
        let mut order = t.order.clone();
        order.sort_unstable();
        assert_eq!(order, (0..all.len() as u32 + 2).collect::<Vec<_>>());
        let alone = |k: u32| t.order.get(k as usize).is_some_and(|i| *i >= all.len() as u32);
        let leaves = t.nodes.iter().flat_map(|n| children(n).map(|c| c.1).collect::<Vec<_>>()).filter(|c| c & LEAF != 0);
        assert!(leaves.into_iter().all(|c| c >> 28 & 7 == 0 || (0..=c >> 28 & 7).all(|k| !alone((c & !COPY) + k))));
    }

    #[test]
    fn no_boxes_make_a_tree_without_hits() {
        let t = Tree::build(&[]);
        t.walk(V3::ZERO, v3(0.0, 0.0, 1.0), 1.0, |_, _| panic!("nothing is there"));
        assert_eq!(t.nodes.len(), 1);
    }
}
