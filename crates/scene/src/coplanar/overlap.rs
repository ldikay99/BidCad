//! What two flat pieces share, seen along their normal.

use bidcad_geom::{Vec2, Vec3};

use super::{Flat, LEAST, Placing, corner};

/// Most pairs of triangles that are cut against each other for one area.
const CUTS: usize = 400_000;
/// Places told of what two pieces share.
const SPOTS: usize = 6;

pub struct Shared {
    /// The middles of its largest parts, the largest first.
    pub spots: Vec<Vec3>,
    pub area: f64,
}

/// `None` when they only touch. Without `whole` it stops as soon as there is enough to tell.
pub fn of((a, pa): (&Flat, &Placing), (b, pb): (&Flat, &Placing), normal: Vec3, whole: bool) -> Option<Shared> {
    let side = if normal.x.abs() < 0.7 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    let u = normal.cross(side).normalized();
    let v = normal.cross(u);
    // Seen from a place nearby, so that nothing is lost in large numbers.
    let from = pa.m.apply(a.middle);
    let flat = |p: Vec3| Vec2::new((p - from).dot(u), (p - from).dot(v));
    let box_of = |f: &Flat, p: &Placing| {
        let c = (0..8).map(|i| flat(p.m.apply(corner(f.lo, f.hi, i))));
        c.fold((Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(lo, hi), q| {
            (Vec2::new(lo.x.min(q.x), lo.y.min(q.y)), Vec2::new(hi.x.max(q.x), hi.y.max(q.y)))
        })
    };
    let ((alo, ahi), (blo, bhi)) = (box_of(a, pa), box_of(b, pb));
    let (lo, hi) = (Vec2::new(alo.x.max(blo.x), alo.y.max(blo.y)), Vec2::new(ahi.x.min(bhi.x), ahi.y.min(bhi.y)));
    if hi.x <= lo.x || hi.y <= lo.y || (hi.x - lo.x) * (hi.y - lo.y) < LEAST {
        return None;
    }
    let within = |f: &Flat, p: &Placing| -> Vec<[Vec2; 3]> {
        let all = f.corners.iter().map(|t| t.map(|c| flat(p.m.apply(c))));
        all.filter(|t| meets(&span(t), &(lo, hi))).collect()
    };
    let (ta, tb) = (within(a, pa), within(b, pb));
    let (mut area, mut best, mut cuts) = (0.0, Vec::<(f64, Vec2)>::new(), 0usize);
    'all: for s in &ta {
        let box_ = span(s);
        for t in &tb {
            if !meets(&box_, &span(t)) {
                continue;
            }
            let (n, middle) = cut(s, t);
            area += n;
            if n > best.last().filter(|_| best.len() == SPOTS).map_or(0.0, |b| b.0) {
                best.truncate(SPOTS - 1);
                best.insert(best.partition_point(|b| b.0 >= n), (n, middle));
            }
            cuts += 1;
            if !whole && area >= LEAST || cuts > CUTS {
                break 'all;
            }
        }
    }
    // Slivers at an edge tell nothing.
    let large = best.iter().take_while(|b| b.0 >= LEAST).count().max(1);
    best.truncate(large);
    (area >= LEAST).then(|| Shared { spots: best.iter().map(|(_, p)| from + u * p.x + v * p.y).collect(), area })
}

type Span = (Vec2, Vec2);

fn span(t: &[Vec2; 3]) -> Span {
    let [a, b, c] = t;
    (Vec2::new(a.x.min(b.x).min(c.x), a.y.min(b.y).min(c.y)), Vec2::new(a.x.max(b.x).max(c.x), a.y.max(b.y).max(c.y)))
}

fn meets(a: &Span, b: &Span) -> bool {
    a.0.x < b.1.x && b.0.x < a.1.x && a.0.y < b.1.y && b.0.y < a.1.y
}

/// Area and middle of what two triangles share.
fn cut(s: &[Vec2; 3], t: &[Vec2; 3]) -> (f64, Vec2) {
    let turn = |a: Vec2, b: Vec2, c: Vec2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let sign = turn(t[0], t[1], t[2]).signum();
    let mut left: Vec<Vec2> = s.to_vec();
    for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
        let mut next = Vec::with_capacity(left.len() + 1);
        for (i, &p) in left.iter().enumerate() {
            let q = left.get((i + 1) % left.len()).copied().unwrap_or(p);
            let (d, e) = (turn(a, b, p) * sign, turn(a, b, q) * sign);
            if d >= 0.0 {
                next.push(p);
            }
            if d * e < 0.0 {
                next.push(p + (q - p) * (d / (d - e)));
            }
        }
        left = next;
        if left.len() < 3 {
            return (0.0, Vec2::ZERO);
        }
    }
    let Some(&o) = left.first() else { return (0.0, Vec2::ZERO) };
    let area: f64 = left.windows(2).map(|w| if let [p, q] = w { turn(o, *p, *q) / 2.0 } else { 0.0 }).sum();
    let middle = left.iter().fold(Vec2::ZERO, |m, p| m + *p) * (1.0 / left.len() as f64);
    (area.abs(), middle)
}
