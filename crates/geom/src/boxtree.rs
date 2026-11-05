//! A static R-tree of axis-aligned boxes, each tagged with a `u32`.
//!
//! The engine's spatial index keeps one per store chunk. The tree code lives here, behind
//! non-generic methods, so it is compiled once with this crate's optimisation settings rather
//! than once per caller (the browser build optimises the large command crates for size; the
//! queries behind picking and object snap stay on the speed-optimised side).
//!
//! The tree is bulk-loaded once and never mutated: the tree library's bulk loader produces
//! leaves at different depths, and its incremental insertion assumes a balanced tree. Callers
//! must only hand it finite boxes (the library sorts coordinates with `partial_cmp(..).unwrap()`).

use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, Envelope, RTree, RTreeObject};

type Item = GeomWithData<Rectangle<[f64; 2]>, u32>;

/// A bulk-loaded R-tree of boxes `(min corner, max corner, data)` and their union.
pub struct BoxTree {
    tree: RTree<Item>,
    env: Option<AABB<[f64; 2]>>,
}

impl BoxTree {
    /// Bulk-load the boxes. Every corner must be finite.
    pub fn bulk_load(items: Vec<([f64; 2], [f64; 2], u32)>) -> BoxTree {
        let items: Vec<Item> = items.into_iter().map(|(lo, hi, data)| GeomWithData::new(Rectangle::from_corners(lo, hi), data)).collect();
        let env = items.iter().map(|it| it.envelope()).reduce(|mut a, b| {
            a.merge(&b);
            a
        });
        BoxTree { tree: RTree::bulk_load(items), env }
    }

    /// The union of the boxes, as (min corner, max corner); `None` when there are none.
    pub fn envelope(&self) -> Option<([f64; 2], [f64; 2])> {
        self.env.map(|e| (e.lower(), e.upper()))
    }

    pub fn len(&self) -> usize {
        self.tree.size()
    }

    pub fn is_empty(&self) -> bool {
        self.tree.size() == 0
    }

    /// Append `offset + data` of every box touching the query box `lo..hi` (corners must be
    /// finite) to `out`, in the tree's order.
    pub fn query_into(&self, lo: [f64; 2], hi: [f64; 2], offset: u32, out: &mut Vec<u32>) {
        out.extend(self.tree.locate_in_envelope_intersecting(AABB::from_corners(lo, hi)).map(|it| offset.saturating_add(it.data)));
    }

    /// Call `f` with the data of every box touching the query box `lo..hi` (corners must be
    /// finite), in the tree's order.
    pub fn for_each_in(&self, lo: [f64; 2], hi: [f64; 2], f: &mut dyn FnMut(u32)) {
        for it in self.tree.locate_in_envelope_intersecting(AABB::from_corners(lo, hi)) {
            f(it.data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(t: &BoxTree, lo: [f64; 2], hi: [f64; 2]) -> Vec<u32> {
        let mut v = Vec::new();
        t.query_into(lo, hi, 0, &mut v);
        v.sort_unstable();
        v
    }

    #[test]
    fn empty_tree_has_no_envelope_and_no_hits() {
        let t = BoxTree::bulk_load(Vec::new());
        assert!(t.is_empty());
        assert_eq!(t.len(), 0);
        assert_eq!(t.envelope(), None);
        assert!(collect(&t, [-1e9, -1e9], [1e9, 1e9]).is_empty());
    }

    #[test]
    fn queries_find_exactly_the_touching_boxes() {
        let items: Vec<([f64; 2], [f64; 2], u32)> = (0..1000u32)
            .map(|i| {
                let x = f64::from(i % 40) * 3.0;
                let y = f64::from(i / 40) * 3.0;
                ([x, y], [x + 1.0, y + 1.0], i)
            })
            .collect();
        let t = BoxTree::bulk_load(items.clone());
        assert_eq!(t.len(), 1000);
        assert_eq!(t.envelope(), Some(([0.0, 0.0], [118.0, 73.0])));
        for (lo, hi) in [([0.5, 0.5], [0.6, 0.6]), ([2.0, 2.0], [2.5, 2.5]), ([10.0, 10.0], [40.0, 22.0]), ([-5.0, -5.0], [500.0, 500.0])] {
            let brute: Vec<u32> =
                items.iter().filter(|(a, b, _)| a[0] <= hi[0] && b[0] >= lo[0] && a[1] <= hi[1] && b[1] >= lo[1]).map(|(_, _, d)| *d).collect();
            assert_eq!(collect(&t, lo, hi), brute, "query {lo:?}..{hi:?}");
            let mut seen = Vec::new();
            t.for_each_in(lo, hi, &mut |d| seen.push(d));
            seen.sort_unstable();
            assert_eq!(seen, brute);
        }
    }

    #[test]
    fn offsets_saturate() {
        let t = BoxTree::bulk_load(vec![([0.0, 0.0], [1.0, 1.0], 7)]);
        let mut v = Vec::new();
        t.query_into([0.0, 0.0], [1.0, 1.0], 10, &mut v);
        t.query_into([0.0, 0.0], [1.0, 1.0], u32::MAX - 1, &mut v);
        assert_eq!(v, vec![17, u32::MAX]);
    }
}
