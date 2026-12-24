//! Which view the things of a sheet belong to. A sheet is divided as a person does it: along the lines that part it,
//! then along the empty bands between its drawings. All that stands in an area is of the caption in it.

use bidcad_geom::{Bounds2, Vec2};

/// Points: an empty band is at least this wide.
const BAND: f64 = 4.0;
/// Points: a line that parts the sheet ends this near to its content or beyond.
const END: f64 = 14.0;
/// Points: texts stand this far outside of the lines of their view.
const ROUND: f64 = 24.0;
/// Captions of one sheet: with more it is not divided.
const MOST: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Thing {
    /// Lines and areas that touch.
    Group,
    Word,
    /// A caption, by its number.
    Name(usize),
}

/// The caption of every thing, `None` for what stands in an area without one.
pub(super) fn divide(things: &[(Bounds2, Thing)], parting: &[(Vec2, Vec2)], size: Vec2) -> Vec<Option<usize>> {
    let mut of = vec![None; things.len()];
    let names = things.iter().filter(|t| matches!(t.1, Thing::Name(_))).count();
    let mut open: Vec<Vec<usize>> = vec![(0..things.len()).collect()];
    // Every cut leaves less: one for each line and each caption at most.
    let mut cuts = if names <= MOST { names + parting.len() } else { 0 };
    while let Some(set) = open.pop() {
        let set: Vec<(usize, Bounds2, Thing)> = set.iter().filter_map(|i| things.get(*i).map(|t| (*i, t.0, t.1))).collect();
        let mut named = set.iter().filter_map(|t| if let Thing::Name(n) = t.2 { Some(n) } else { None });
        let Some(first) = named.next() else { continue };
        let alone = named.next().is_none();
        let parts = if cuts == 0 { None } else { along_a_line(&set, parting).or_else(|| if alone { None } else { along_a_band(&set) }) };
        if let Some((a, b)) = parts {
            cuts -= 1;
            open.extend([a, b]);
        } else if alone {
            for t in &set {
                if let Some(o) = of.get_mut(t.0) {
                    *o = Some(first);
                }
            }
        } else {
            by_distance(&set, &mut of, size);
        }
    }
    of
}

type Set = [(usize, Bounds2, Thing)];

fn halves(set: &Set, first: impl Fn(&Bounds2) -> bool) -> Option<(Vec<usize>, Vec<usize>)> {
    let (a, b): (Vec<_>, Vec<_>) = set.iter().partition(|t| first(&t.1));
    let numbers = |v: Vec<&(usize, Bounds2, Thing)>| v.iter().map(|t| t.0).collect::<Vec<_>>();
    (!a.is_empty() && !b.is_empty()).then(|| (numbers(a), numbers(b)))
}

/// Along a line that goes over all of the area.
fn along_a_line(set: &Set, parting: &[(Vec2, Vec2)]) -> Option<(Vec<usize>, Vec<usize>)> {
    let all = set.iter().fold(Bounds2::EMPTY, |b, t| b.union(&t.1));
    parting.iter().find_map(|(a, b)| {
        let l = Bounds2::from_points([*a, *b]);
        if l.height() < l.width() {
            let over = l.min.x < all.min.x + END && l.max.x > all.max.x - END;
            over.then(|| halves(set, |t| t.center().y < a.y)).flatten()
        } else {
            let over = l.min.y < all.min.y + END && l.max.y > all.max.y - END;
            over.then(|| halves(set, |t| t.center().x < a.x)).flatten()
        }
    })
}

/// Along the widest empty band with a drawing and a caption on both sides.
fn along_a_band(set: &Set) -> Option<(Vec<usize>, Vec<usize>)> {
    // Rows first. A caption stands under its drawing: it is the lowest thing over the band.
    if let Some(y) = band(set, |b| (b.min.y, b.max.y), true) {
        return halves(set, |t| t.center().y < y);
    }
    let x = band(set, |b| (b.min.x, b.max.x), false)?;
    halves(set, |t| t.center().x < x)
}

fn band(set: &Set, reach: impl Fn(&Bounds2) -> (f64, f64), rows: bool) -> Option<f64> {
    let mut l: Vec<(f64, f64, Thing)> = set.iter().map(|t| (reach(&t.1), t.2)).map(|((a, b), t)| (a, b, t)).collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    let count = |l: &[(f64, f64, Thing)]| {
        l.iter().fold((0, 0), |(n, g), t| match t.2 {
            Thing::Name(_) => (n + 1, g),
            Thing::Group => (n, g + 1),
            Thing::Word => (n, g),
        })
    };
    let all = count(&l);
    // The height and place of the next caption, from here on.
    let mut next = vec![None; l.len()];
    let mut last = None;
    for (n, t) in next.iter_mut().zip(&l).rev() {
        if matches!(t.2, Thing::Name(_)) {
            last = Some((t.0, t.1 - t.0));
        }
        *n = last;
    }
    let mut best: Option<(f64, f64)> = None;
    let mut end = f64::NEG_INFINITY;
    let mut before = (0, 0);
    for (t, next) in l.iter().zip(&next) {
        let both = before.0 > 0 && before.1 > 0 && before.0 < all.0 && before.1 < all.1;
        let under = !rows || next.is_some_and(|(at, high)| at - t.0 < (1.5 * high).max(ROUND));
        if both && under && t.0 - end > best.map_or(BAND, |b| b.0) {
            best = Some((t.0 - end, 0.5 * (t.0 + end)));
        }
        end = end.max(t.1);
        match t.2 {
            Thing::Name(_) => before.0 += 1,
            Thing::Group => before.1 += 1,
            Thing::Word => {}
        }
    }
    best.map(|b| b.1)
}

/// Drawings with nothing between them: each thing goes to the caption that it is over.
fn by_distance(set: &Set, of: &mut [Option<usize>], size: Vec2) {
    let names: Vec<(usize, Bounds2)> = set.iter().filter_map(|t| if let Thing::Name(n) = t.2 { Some((n, t.1)) } else { None }).collect();
    let mut groups: Vec<(usize, Bounds2)> = set.iter().filter(|t| t.2 == Thing::Group).map(|t| (t.0, t.1)).collect();
    let area = |b: &Bounds2| b.width() * b.height();
    groups.sort_by(|a, b| area(&b.1).total_cmp(&area(&a.1)));
    let mut larger: Vec<(Bounds2, Option<usize>)> = Vec::new();
    for (i, b) in groups {
        let mut own = nearest(&names, &b);
        // A loose thing in the middle of a drawing is of that drawing, unless its own caption stands in there too.
        let around = larger.iter().rev().find(|(l, _)| l.contains_box(&b));
        if let Some((l, o)) = around
            && !own.and_then(|o| names.iter().find(|n| n.0 == o)).is_some_and(|n| n.1.intersects(l))
        {
            own = *o;
        }
        // What goes over all of the sheet is around everything; and a few large ones are enough.
        if larger.len() < 512 && !(b.width() > 0.8 * size.x && b.height() > 0.8 * size.y) {
            larger.push((b, own));
        }
        if let Some(o) = of.get_mut(i) {
            *o = own;
        }
    }
    for (i, b, t) in set {
        let own = match t {
            Thing::Group => continue,
            Thing::Name(n) => Some(*n),
            // The smallest drawing around it.
            Thing::Word => larger.iter().rev().find(|(l, _)| l.expand(ROUND).contains(b.center())).map_or_else(|| nearest(&names, b), |l| l.1),
        };
        if let Some(o) = of.get_mut(*i) {
            *o = own;
        }
    }
}

/// The caption that a thing is over; one beside or above it counts less.
fn nearest(names: &[(usize, Bounds2)], b: &Bounds2) -> Option<usize> {
    let cost = |at: &Bounds2| {
        // The caption is as a rule under the left part of its view.
        let beside = (b.min.x - at.max.x).max(at.min.x - b.max.x).max(0.0) + 0.05 * (at.center().x - b.center().x).abs();
        let below = b.min.y - at.max.y;
        let away = if below > -0.25 * b.height() - 6.0 { below.max(0.0) } else { 3.0 * (at.min.y - b.max.y).max(0.0) + 0.5 * b.height() };
        away + 1.6 * beside
    };
    names.iter().min_by(|p, q| cost(&p.1).total_cmp(&cost(&q.1))).map(|n| n.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, w: f64, h: f64) -> Bounds2 {
        Bounds2::new(Vec2::new(x, y), Vec2::new(x + w, y + h))
    }
    const SIZE: Vec2 = Vec2::new(2592.0, 1728.0);

    /// A row of two over the captions 1 and 2, and a wide drawing over them with the caption 0. In each are loose things.
    #[test]
    fn rows_then_columns() {
        use Thing::{Group, Name, Word};
        let things = [
            (at(200.0, 1000.0, 1500.0, 400.0), Group),
            (at(1720.0, 1300.0, 80.0, 10.0), Word),
            (at(200.0, 950.0, 200.0, 30.0), Name(0)),
            (at(1500.0, 1100.0, 50.0, 60.0), Group),
            // The left one: a wall, a window nearer to the caption of the right one, and a letter.
            (at(200.0, 400.0, 850.0, 300.0), Group),
            (at(900.0, 500.0, 90.0, 90.0), Group),
            (at(980.0, 620.0, 10.0, 10.0), Word),
            (at(300.0, 340.0, 200.0, 30.0), Name(1)),
            // The right one begins left of its caption.
            (at(1065.0, 400.0, 800.0, 300.0), Group),
            (at(1120.0, 340.0, 200.0, 30.0), Name(2)),
        ];
        let of: Vec<_> = divide(&things, &[], SIZE).into_iter().flatten().collect();
        assert_eq!(of, [0, 0, 0, 0, 1, 1, 1, 1, 2, 2]);
    }

    /// Notes stand far beside their drawing, with a line between the two views; and an area has no caption.
    #[test]
    fn a_line_counts_more_than_a_band() {
        use Thing::{Group, Name, Word};
        let things = [
            (at(100.0, 400.0, 200.0, 300.0), Group),
            (at(600.0, 500.0, 190.0, 10.0), Word),
            (at(100.0, 300.0, 150.0, 30.0), Name(0)),
            (at(820.0, 400.0, 200.0, 300.0), Group),
            (at(820.0, 300.0, 150.0, 30.0), Name(1)),
            (at(820.0, 100.0, 50.0, 50.0), Group),
        ];
        let lines = [(Vec2::new(800.0, 205.0), Vec2::new(800.0, 1000.0)), (Vec2::new(40.0, 200.0), Vec2::new(2000.0, 200.0))];
        assert_eq!(divide(&things, &lines, SIZE), [Some(0), Some(0), Some(0), Some(1), Some(1), None]);
        assert_eq!(divide(&things, &[], SIZE).get(1), Some(&Some(1)), "only the line tells it");
    }
}
