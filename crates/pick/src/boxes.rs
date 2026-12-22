//! The boxes of one store chunk, packed for queries: sorted into groups of eight neighbours, the
//! groups into groups of eight, and so on. A random large drawing has every chunk in reach of
//! every query, so what counts is how fast a chunk with nothing near says so: a few comparisons
//! over memory that lies together. Made once, never changed.

const GROUP: usize = 8;

/// Low x, low y, high x, high y.
type Corners = [f64; 4];

#[inline]
fn touches(a: &Corners, b: &Corners) -> bool {
    let ([ax, ay, aw, ah], [bx, by, bw, bh]) = (a, b);
    // Without short circuits: eight of these in a row are one run of comparisons.
    (ax <= bw) & (aw >= bx) & (ay <= bh) & (ah >= by)
}

fn union(boxes: &[Corners]) -> Corners {
    let none = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    boxes.iter().fold(none, |[x, y, w, h], [a, b, c, d]| [x.min(*a), y.min(*b), w.max(*c), h.max(*d)])
}

pub(crate) struct Boxes {
    /// The boxes in packed order, then each level of groups above them; the last has one group at
    /// most a group long.
    levels: Vec<Vec<Corners>>,
    /// What each box of the first level stands for.
    data: Vec<u32>,
    around: Option<Corners>,
}

impl Boxes {
    /// `(low corner, high corner, data)`, all finite.
    pub fn new(mut items: Vec<([f64; 2], [f64; 2], u32)>) -> Boxes {
        // Columns of about as many groups as there are columns, each sorted from bottom to top.
        let middle = |lo: f64, hi: f64| lo * 0.5 + hi * 0.5;
        let columns = (items.len().div_ceil(GROUP) as f64).sqrt().ceil().max(1.0) as usize;
        items.sort_unstable_by(|(al, ah, _), (bl, bh, _)| middle(al[0], ah[0]).total_cmp(&middle(bl[0], bh[0])));
        for column in items.chunks_mut(columns.saturating_mul(GROUP)) {
            column.sort_unstable_by(|(al, ah, _), (bl, bh, _)| middle(al[1], ah[1]).total_cmp(&middle(bl[1], bh[1])));
        }
        let data = items.iter().map(|(.., d)| *d).collect();
        let mut level: Vec<Corners> = items.iter().map(|([x, y], [w, h], _)| [*x, *y, *w, *h]).collect();
        let around = (!level.is_empty()).then(|| union(&level));
        let mut levels = Vec::new();
        while level.len() > GROUP {
            let above = level.chunks(GROUP).map(union).collect();
            levels.push(std::mem::replace(&mut level, above));
        }
        levels.push(level);
        Boxes { levels, data, around }
    }

    /// The box around all of them; `None` when there are none.
    pub fn envelope(&self) -> Option<([f64; 2], [f64; 2])> {
        self.around.map(|[x, y, w, h]| ([x, y], [w, h]))
    }

    /// Append `offset + data` of every box that touches `lo..hi`, edges included.
    pub fn query_into(&self, [x, y]: [f64; 2], [w, h]: [f64; 2], offset: u32, out: &mut Vec<u32>) {
        self.group(self.levels.len(), 0, &[x, y, w, h], offset, out);
    }

    /// The boxes of group `at` of the level below `above`.
    fn group(&self, above: usize, at: usize, b: &Corners, offset: u32, out: &mut Vec<u32>) {
        let Some(below) = above.checked_sub(1) else { return };
        let first = at.saturating_mul(GROUP);
        let Some(boxes) = self.levels.get(below).and_then(|l| l.get(first..)) else { return };
        for (i, _) in boxes.iter().take(GROUP).enumerate().filter(|(_, a)| touches(a, b)) {
            if below > 0 {
                self.group(below, first + i, b, offset, out);
            } else if let Some(d) = self.data.get(first + i) {
                out.push(offset.saturating_add(*d));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn one(n: usize) -> impl Strategy<Value = Vec<([f64; 2], [f64; 2])>> {
        // Whole numbers, so that edges meet.
        prop::collection::vec((-50i32..50, -50i32..50, 0i32..20, 0i32..20), 0..n)
            .prop_map(|v| v.into_iter().map(|(x, y, w, h)| ([x.into(), y.into()], [(x + w).into(), (y + h).into()])).collect())
    }

    proptest! {
        #[test]
        fn a_query_finds_exactly_what_touches(boxes in one(700), q in (-60i32..60, -60i32..60, 0i32..40, 0i32..40)) {
            let (lo, hi) = ([f64::from(q.0), f64::from(q.1)], [f64::from(q.0 + q.2), f64::from(q.1 + q.3)]);
            let all = Boxes::new(boxes.iter().enumerate().map(|(i, (a, b))| (*a, *b, i as u32)).collect());
            let mut found = Vec::new();
            all.query_into(lo, hi, 1000, &mut found);
            found.sort_unstable();
            let scan: Vec<u32> = (1000..)
                .zip(&boxes)
                .filter(|(_, (a, b))| a[0] <= hi[0] && b[0] >= lo[0] && a[1] <= hi[1] && b[1] >= lo[1])
                .map(|(i, _)| i)
                .collect();
            prop_assert_eq!(found, scan);
            prop_assert_eq!(all.envelope().is_none(), boxes.is_empty());
        }
    }
}
