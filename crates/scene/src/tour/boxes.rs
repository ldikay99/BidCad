//! A tree of boxes: which of many bodies a ray may meet, without asking all of them.

use bidcad_geom::Vec3;

type Box3 = (Vec3, Vec3);

/// Boxes in one leaf.
const LEAF: usize = 4;

#[derive(Clone, Debug)]
struct Node {
    bounds: Box3,
    /// A leaf holds `items[at..at + count]`; the children of another node (count 0) are `at` and `at + 1`.
    at: usize,
    count: usize,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Boxes {
    nodes: Vec<Node>,
    items: Vec<usize>,
}

fn join(a: Box3, b: Box3) -> Box3 {
    (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
}

/// Whether two boxes meet.
pub(super) fn meet(a: Box3, b: Box3) -> bool {
    a.0.x <= b.1.x && b.0.x <= a.1.x && a.0.y <= b.1.y && b.0.y <= a.1.y && a.0.z <= b.1.z && b.0.z <= a.1.z
}

/// Nodes a ray has still to look at and where it comes into them. Every node halves its boxes, so there are never more of
/// them than a number has bits, and a ray needs no memory of its own.
struct Waiting {
    nodes: [(usize, f64); usize::BITS as usize + 1],
    count: usize,
}

impl Waiting {
    fn push(&mut self, n: Option<(usize, f64)>) {
        if let (Some(n), Some(q)) = (n, self.nodes.get_mut(self.count)) {
            *q = n;
            self.count += 1;
        }
    }

    fn pop(&mut self) -> Option<(usize, f64)> {
        self.count = self.count.checked_sub(1)?;
        self.nodes.get(self.count).copied()
    }
}

/// A ray and what it was divided by.
#[derive(Clone, Copy)]
struct Ray {
    at: Vec3,
    by: Vec3,
}

impl Ray {
    /// Where it comes into a box, when that is before `limit`.
    fn enters(&self, (lo, hi): Box3, limit: f64) -> Option<f64> {
        let (mut near, mut far) = (0.0f64, limit);
        for (o, i, lo, hi) in [(self.at.x, self.by.x, lo.x, hi.x), (self.at.y, self.by.y, lo.y, hi.y), (self.at.z, self.by.z, lo.z, hi.z)] {
            let (p, q) = ((lo - 1e-6 - o) * i, (hi + 1e-6 - o) * i);
            (near, far) = (near.max(p.min(q)), far.min(p.max(q)));
        }
        (near <= far).then_some(near)
    }
}

impl Boxes {
    pub(super) fn new(boxes: &[Box3]) -> Boxes {
        let mut items: Vec<usize> = (0..boxes.len()).collect();
        let mut nodes: Vec<Node> = Vec::new();
        let mut stack: Vec<(usize, usize, usize)> = Vec::new();
        let of = |i: &usize| boxes.get(*i).copied();
        let node = |items: &[usize]| {
            let b = items.iter().filter_map(of).reduce(join).unwrap_or((Vec3::ZERO, Vec3::ZERO));
            Node { bounds: b, at: 0, count: 0 }
        };
        if !items.is_empty() {
            nodes.push(node(&items));
            stack.push((0, 0, items.len()));
        }
        while let Some((n, from, to)) = stack.pop() {
            let Some(slice) = items.get_mut(from..to) else { continue };
            if slice.len() <= LEAF {
                if let Some(k) = nodes.get_mut(n) {
                    (k.at, k.count) = (from, slice.len());
                }
                continue;
            }
            let middles = slice.iter().filter_map(of).map(|b| (b.0 + b.1) * 0.5).map(|m| (m, m)).reduce(join);
            let d = middles.map_or(Vec3::ZERO, |m| m.1 - m.0);
            let key = |i: &usize| {
                let m = of(i).map_or(Vec3::ZERO, |b| b.0 + b.1);
                if d.x >= d.y && d.x >= d.z {
                    m.x
                } else if d.y >= d.z {
                    m.y
                } else {
                    m.z
                }
            };
            let half = slice.len() / 2;
            slice.select_nth_unstable_by(half, |a, b| key(a).total_cmp(&key(b)).then(a.cmp(b)));
            let (left, right) = slice.split_at(half);
            let (left, right) = (node(left), node(right));
            let at = nodes.len();
            nodes.extend([left, right]);
            if let Some(k) = nodes.get_mut(n) {
                k.at = at;
            }
            stack.push((at, from, from + half));
            stack.push((at + 1, from + half, to));
        }
        Boxes { nodes, items }
    }

    /// The items whose boxes meet this one, in their order.
    pub(super) fn near(&self, (lo, hi): Box3) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![0];
        while let Some(n) = stack.pop() {
            let Some(k) = self.nodes.get(n).filter(|k| meet((lo, hi), k.bounds)) else { continue };
            if k.count > 0 {
                out.extend(self.items.iter().skip(k.at).take(k.count));
            } else {
                stack.extend([k.at, k.at + 1]);
            }
        }
        out.sort_unstable();
        out
    }

    /// Asks `hit` for every item the ray may meet, the near ones first; `hit` gets how far one still
    /// looks and says how far one looks from then on.
    pub(super) fn ray(&self, at: Vec3, dir: Vec3, reach: f64, mut hit: impl FnMut(usize, f64) -> f64) {
        // Divided by nothing is infinite, which is right here.
        let ray = Ray { at, by: Vec3::new(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z) };
        let mut limit = reach;
        let mut stack = Waiting { nodes: [(0, 0.0); usize::BITS as usize + 1], count: 0 };
        let enters = |n: usize, limit: f64| self.nodes.get(n).and_then(|k| ray.enters(k.bounds, limit)).map(|t| (n, t));
        stack.push(enters(0, limit));
        while let Some((n, near)) = stack.pop() {
            let Some(k) = self.nodes.get(n).filter(|_| near <= limit) else { continue };
            if k.count > 0 {
                for i in self.items.iter().skip(k.at).take(k.count) {
                    limit = hit(*i, limit);
                }
                continue;
            }
            let (a, b) = (enters(k.at, limit), enters(k.at + 1, limit));
            let (far, next) = if matches!((a, b), (Some(a), Some(b)) if a.1 <= b.1) { (b, a) } else { (a, b) };
            stack.push(far);
            stack.push(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_asks_for_all_it_meets_and_for_few_others() {
        let boxes: Vec<Box3> = (0..400)
            .map(|i| {
                let lo = Vec3::new(f64::from(i % 20) * 3.0, f64::from(i / 20) * 3.0, 0.0);
                (lo, lo + Vec3::new(1.0, 1.0, 1.0))
            })
            .collect();
        let tree = Boxes::new(&boxes);
        for (at, dir) in [((-5.0, 0.5, 0.5), (1.0, 0.0, 0.0)), ((30.0, 30.0, 9.0), (0.1, -0.2, -0.97)), ((61.0, 70.0, 0.4), (-0.7, -0.71, 0.0))] {
            let (at, dir) = (Vec3::new(at.0, at.1, at.2), Vec3::new(dir.0, dir.1, dir.2));
            let ray = Ray { at, by: Vec3::new(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z) };
            let mut asked = Vec::new();
            tree.ray(at, dir, 1e3, |i, l| {
                asked.push(i);
                l
            });
            asked.sort_unstable();
            let all: Vec<usize> = (0..boxes.len()).filter(|i| ray.enters(boxes[*i], 1e3).is_some()).collect();
            assert!(all.iter().all(|i| asked.binary_search(i).is_ok()), "{all:?} {asked:?}");
            assert!(asked.len() <= all.len() * LEAF + 40, "{}", asked.len());
        }
        let part = (Vec3::new(3.5, 0.0, 0.0), Vec3::new(9.5, 4.0, 1.0));
        let near: Vec<usize> = tree.near(part).into_iter().filter(|i| meet(part, boxes[*i])).collect();
        assert_eq!(near, (0..boxes.len()).filter(|i| meet(part, boxes[*i])).collect::<Vec<_>>());
        assert!(tree.near(part).len() < 40 && Boxes::new(&[]).near(part).is_empty());
        // Nothing, and values that are no numbers.
        Boxes::new(&[]).ray(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), 1.0, |_, _| panic!());
        let bad = Vec3::new(f64::NAN, f64::INFINITY, 0.0);
        Boxes::new(&[(bad, bad); 9]).ray(bad, bad, f64::NAN, |_, l| l);
        assert!(tree.near((bad, bad)).is_empty());
    }
}
