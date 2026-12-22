//! Stable sorting for the short lists that commands put in order.
//!
//! The standard library makes a sort of several kilobytes for every element type and comparison;
//! one crate of commands had sixty of them. These go through one shared sort of positions and move
//! the elements after it. Long lists, and lists sorted while the cursor moves, use the standard
//! methods.

use std::cmp::Ordering;

pub(crate) trait Arrange<T> {
    /// As `sort_by`.
    fn arrange_by(&mut self, compare: impl Fn(&T, &T) -> Ordering);
    /// As `sort_by_key`.
    fn arrange_by_key<K: Ord>(&mut self, key: impl Fn(&T) -> K);
}

impl<T> Arrange<T> for [T] {
    fn arrange_by(&mut self, compare: impl Fn(&T, &T) -> Ordering) {
        let swaps = swaps(self.len(), &|a, b| match (self.get(a), self.get(b)) {
            (Some(a), Some(b)) => compare(a, b),
            _ => Ordering::Equal,
        });
        for (a, b) in swaps {
            self.swap(a, b);
        }
    }

    fn arrange_by_key<K: Ord>(&mut self, key: impl Fn(&T) -> K) {
        self.arrange_by(|a, b| key(a).cmp(&key(b)));
    }
}

/// The exchanges that put `n` elements in order.
#[inline(never)]
fn swaps(n: usize, compare: &dyn Fn(usize, usize) -> Ordering) -> Vec<(usize, usize)> {
    // The old position of what goes to each place.
    let mut from: Vec<usize> = (0..n).collect();
    from.sort_by(|a, b| compare(*a, *b));
    let mut out = Vec::new();
    for start in 0..n {
        let mut to = start;
        while let Some(old) = from.get_mut(to).map(|f| std::mem::replace(f, to)).filter(|old| *old != start && *old != to) {
            out.push((to, old));
            to = old;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn the_order_is_the_one_of_the_standard_sort(v in proptest::collection::vec((0u8..12, proptest::num::u16::ANY), 0..200)) {
            let (mut a, mut b) = (v.clone(), v);
            a.sort_by_key(|x| x.0);
            b.arrange_by(|x, y| x.0.cmp(&y.0));
            proptest::prop_assert_eq!(&a, &b);
            a.sort_by_key(|x| std::cmp::Reverse(x.1));
            b.arrange_by_key(|x| std::cmp::Reverse(x.1));
            proptest::prop_assert_eq!(a, b);
        }
    }
}
