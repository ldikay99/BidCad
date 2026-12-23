//! All pairs of boxes that touch.

use bidcad_geom::Vec3;

use super::{lower, upper};

type Bounds = (Vec3, Vec3);

const LEAF: usize = 8;

#[derive(Default)]
struct Part {
    b: Bounds,
    /// A leaf holds `order[at..at + count]`; the other ones (count 0) their halves at `at` and `at + 1`.
    at: u32,
    count: u32,
}

fn touch(a: &Bounds, b: &Bounds) -> bool {
    a.0.x <= b.1.x && b.0.x <= a.1.x && a.0.y <= b.1.y && b.0.y <= a.1.y && a.0.z <= b.1.z && b.0.z <= a.1.z
}

/// The search for them, in as many steps as there is time for.
#[derive(Default)]
pub struct Touching {
    boxes: Vec<Bounds>,
    order: Vec<u32>,
    parts: Vec<Part>,
    /// Parts to be made, with their run of `order`; then parts to be held against each other.
    halve: Vec<(usize, usize, usize)>,
    meet: Vec<(u32, u32)>,
}

impl Touching {
    pub fn new(boxes: Vec<Bounds>) -> Touching {
        let order: Vec<u32> = (0u32..).zip(&boxes).filter(|(_, b)| b.0.is_finite() && b.1.is_finite()).map(|(i, _)| i).collect();
        if order.is_empty() {
            return Touching::default();
        }
        Touching { halve: vec![(0, 0, order.len())], meet: vec![(0, 0)], parts: vec![Part::default()], boxes, order }
    }

    /// Tells `found` some of the pairs, by their numbers, each once and always in the same order. False
    /// when there are no more.
    pub fn step(&mut self, found: &mut impl FnMut(u32, u32)) -> bool {
        if let Some((part, from, to)) = self.halve.pop() {
            self.half(part, from, to);
            return true;
        }
        for _ in 0..64 {
            let Some((i, j)) = self.meet.pop() else { return false };
            self.hold(i, j, found);
        }
        true
    }

    fn half(&mut self, part: usize, from: usize, to: usize) {
        let boxes = &self.boxes;
        let of = |i: u32| boxes.get(i as usize).copied().unwrap_or_default();
        let Some(run) = self.order.get_mut(from..to) else { return };
        let join = |a: Bounds, b: Bounds| (lower(a.0, b.0), upper(a.1, b.1));
        let Some(b) = run.iter().map(|i| of(*i)).reduce(join) else { return };
        let (mut at, mut count) = (from, run.len());
        if run.len() > LEAF {
            // Halves by count, across the side along which the middles spread most.
            let middle = |i: &u32| {
                let b = of(*i);
                b.0 + b.1
            };
            let spread = run.iter().map(|i| (middle(i), middle(i))).reduce(join).map_or(Vec3::ZERO, |s| s.1 - s.0);
            let axis = |v: Vec3| {
                if spread.x >= spread.y && spread.x >= spread.z {
                    v.x
                } else if spread.y >= spread.z {
                    v.y
                } else {
                    v.z
                }
            };
            let half = run.len() / 2;
            run.select_nth_unstable_by(half, |a, b| axis(middle(a)).total_cmp(&axis(middle(b))).then(a.cmp(b)));
            (at, count) = (self.parts.len(), 0);
            for (f, t) in [(from, from + half), (from + half, to)] {
                self.halve.push((self.parts.len(), f, t));
                self.parts.push(Part::default());
            }
        }
        if let Some(p) = self.parts.get_mut(part) {
            *p = Part { b, at: at as u32, count: count as u32 };
        }
    }

    /// Two parts of the tree against each other, or one against itself.
    fn hold(&mut self, i: u32, j: u32, found: &mut impl FnMut(u32, u32)) {
        let (Some(a), Some(b)) = (self.parts.get(i as usize), self.parts.get(j as usize)) else { return };
        if i != j && !touch(&a.b, &b.b) {
            return;
        }
        let leaf = |p: &Part| self.order.get(p.at as usize..(p.at + p.count) as usize).unwrap_or(&[]);
        let of = |i: u32| self.boxes.get(i as usize).copied().unwrap_or_default();
        if i == j && a.count == 0 {
            self.meet.extend([(a.at, a.at), (a.at + 1, a.at + 1), (a.at, a.at + 1)]);
        } else if a.count > 0 && b.count > 0 {
            for (k, &p) in leaf(a).iter().enumerate() {
                let rest = if i == j { leaf(b).get(k + 1..).unwrap_or(&[]) } else { leaf(b) };
                let x = of(p);
                for &q in rest.iter().filter(|q| touch(&x, &of(**q))) {
                    found(p.min(q), p.max(q));
                }
            }
        } else if a.count == 0 && (b.count > 0 || (a.b.1 - a.b.0).len() >= (b.b.1 - b.b.0).len()) {
            // The larger one is opened.
            self.meet.extend([(a.at, j), (a.at + 1, j)]);
        } else {
            self.meet.extend([(i, b.at), (i, b.at + 1)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_two_boxes_that_touch_are_found_once() {
        let mut seed = 11u64;
        let mut r = |k: f64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as f64 / f64::from(1u32 << 31) * k
        };
        let mut boxes: Vec<Bounds> = (0..400)
            .map(|_| {
                let lo = Vec3::new(r(14.0), r(14.0), r(3.0));
                (lo, lo + Vec3::new(r(5.0), r(1.0), r(0.5)))
            })
            .collect();
        boxes.push((Vec3::new(f64::NAN, 0.0, 0.0), Vec3::ZERO));
        let mut got = Vec::new();
        let mut search = Touching::new(boxes.clone());
        while search.step(&mut |i, j| got.push((i, j))) {}
        got.sort_unstable();
        let want: Vec<(u32, u32)> =
            (0..400u32).flat_map(|i| (i + 1..400).map(move |j| (i, j))).filter(|(i, j)| touch(&boxes[*i as usize], &boxes[*j as usize])).collect();
        assert!(want.len() > 100);
        assert_eq!(got, want);
        assert!(!Touching::new(Vec::new()).step(&mut |_, _| panic!("nothing")));
    }
}
