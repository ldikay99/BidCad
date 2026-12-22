//! What a drawing at a scale can show of the lines of a model: details smaller than the pen are
//! left out, and an object that is there many times is drawn once, as a block.

use std::collections::{BTreeMap, HashMap};

use bidcad_geom::{Vec2, Vec3};
use bidcad_scene::Scene;
use bidcad_scene::hidden_line::{LineKind, ViewLine, ViewSpec};

/// Smallest detail of a drawing, metres of paper.
pub(super) const FINE: f64 = 0.0003;
/// A block of fewer lines than this saves nothing.
const FEW: usize = 12;
/// Farthest apart that the ends of the same line are in two pictures of one object, metres.
const SAME: f64 = 0.0005;

/// An object drawn several times: the lines of one, about its own origin, and where each is.
pub(super) struct Repeat {
    pub name: String,
    pub lines: Vec<ViewLine>,
    /// Where the origin goes, and how far it is turned.
    pub places: Vec<(Vec2, f64)>,
}

/// The lines of a view, metres.
#[derive(Default)]
pub(super) struct Plain {
    pub lines: Vec<ViewLine>,
    pub repeats: Vec<Repeat>,
}

impl Plain {
    /// How many objects it takes.
    pub fn count(&self) -> usize {
        self.repeats.iter().fold(self.lines.len(), |n, r| n.saturating_add(r.lines.len()).saturating_add(r.places.len()))
    }
}

/// How an object lies in the view: its origin, and its axes as the view sees them.
#[derive(Clone, Copy)]
struct Lie {
    at: Vec2,
    axes: [Vec3; 3],
}

impl Lie {
    /// The turn about the line of sight that takes `self` to `other`, when one does.
    fn turn_to(&self, other: &Lie) -> Option<f64> {
        let (a, b) = self.axes.iter().zip(&other.axes).map(|(a, b)| (a.xy(), b.xy())).find(|(a, _)| a.len() > 1e-3)?;
        let turn = b.angle() - a.angle();
        self.axes.iter().zip(&other.axes).all(|(a, b)| (a.xy().rotate(turn) - b.xy()).len() < 1e-5 && (a.z - b.z).abs() < 1e-5).then_some(turn)
    }
}

/// The drawing of the lines of a view in which `fine` is the smallest detail, metres. The lines are
/// mirrored already when the view is.
pub(super) fn plain(scene: &Scene, view: &ViewSpec, mirrored: bool, lines: Vec<ViewLine>, fine: f64) -> Plain {
    let mut out = Plain::default();
    let mut nodes: BTreeMap<u32, Vec<ViewLine>> = BTreeMap::new();
    for l in lines {
        nodes.entry(l.node).or_default().push(l);
    }
    // The objects with the same mesh, by the picture that they give.
    let mut kinds: BTreeMap<u32, Vec<(Lie, Vec<ViewLine>, Vec<(Vec2, f64)>)>> = BTreeMap::new();
    let mut names: HashMap<u32, &str> = HashMap::new();
    for (i, lines) in nodes {
        let node = scene.nodes.get(i as usize);
        let Some((node, lie)) = node.and_then(|n| Some((n, lie(view, mirrored, &n.transform)?))).filter(|_| lines.len() >= FEW) else {
            simplify(&lines, fine, &mut out.lines);
            continue;
        };
        names.entry(node.mesh).or_insert(&node.name);
        let of = kinds.entry(node.mesh).or_default();
        let local = |turn: f64| -> Vec<ViewLine> {
            let to = |p: Vec2| (p - lie.at).rotate(-turn);
            lines.iter().map(|l| ViewLine { a: to(l.a), b: to(l.b), ..*l }).collect()
        };
        // Every picture is a search through its lines: an object that is half hidden in many ways
        // is not worth more than a few.
        let known = of.iter_mut().take(20).find_map(|(first, picture, places)| {
            let turn = first.turn_to(&lie)?;
            (picture.len() == lines.len() && same(picture, &local(turn))).then_some((places, turn))
        });
        match known {
            Some((places, turn)) => places.push((lie.at, turn)),
            None => of.push((lie, local(0.0), vec![(lie.at, 0.0)])),
        }
    }
    for (mesh, pictures) in kinds {
        for (_, lines, places) in pictures {
            let mut less = Vec::new();
            simplify(&lines, fine, &mut less);
            if places.len() > 1 && less.len() >= FEW {
                out.repeats.push(Repeat { name: names.get(&mesh).copied().unwrap_or_default().to_owned(), lines: less, places });
            } else {
                for (at, turn) in places {
                    out.lines.extend(less.iter().map(|l| ViewLine { a: l.a.rotate(turn) + at, b: l.b.rotate(turn) + at, ..*l }));
                }
            }
        }
    }
    out
}

fn lie(view: &ViewSpec, mirrored: bool, m: &bidcad_geom::Mat4) -> Option<Lie> {
    let (mut x, y, z) = view.axes()?;
    let origin = m.apply(Vec3::ZERO);
    if mirrored {
        x = -x;
    }
    let see = |v: Vec3| Vec3::new(x.dot(v), y.dot(v), z.dot(v));
    let at = see(origin - view.origin).xy();
    let axes = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Z].map(|a| see(m.apply(a) - origin));
    (at.is_finite() && axes.iter().all(|a| a.is_finite())).then_some(Lie { at, axes })
}

/// Whether two pictures have the same lines, in any order.
fn same(a: &[ViewLine], b: &[ViewLine]) -> bool {
    let cell = |p: Vec2| ((p.x / (4.0 * SAME)).floor() as i64, (p.y / (4.0 * SAME)).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<&ViewLine>> = HashMap::with_capacity(a.len());
    for l in a {
        grid.entry(cell(l.a.lerp(l.b, 0.5))).or_default().push(l);
    }
    let near = |p: Vec2, q: Vec2| p.dist(q) < SAME;
    b.iter().all(|l| {
        let (x, y) = cell(l.a.lerp(l.b, 0.5));
        (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j))).any(|(i, j)| {
            let Some(list) = grid.get_mut(&(x.saturating_add(i), y.saturating_add(j))) else { return false };
            let found = list.iter().position(|m| m.kind == l.kind && ((near(m.a, l.a) && near(m.b, l.b)) || (near(m.a, l.b) && near(m.b, l.a))));
            found.map(|at| list.swap_remove(at)).is_some()
        })
    })
}

/// Leave out what is smaller than `fine`: whole details, and the small steps of a long curve. The
/// ends of every line that stays are where they were, so that nothing long moves.
fn simplify(lines: &[ViewLine], fine: f64, out: &mut Vec<ViewLine>) {
    if fine <= 0.0 {
        out.extend_from_slice(lines);
        return;
    }
    let mut kinds: BTreeMap<LineKind, Vec<&ViewLine>> = BTreeMap::new();
    for l in lines {
        kinds.entry(l.kind).or_default().push(l);
    }
    for (_, lines) in kinds {
        let Some(sample) = lines.first().copied() else { continue };
        let mut small: Vec<Vec<Vec2>> = Vec::new();
        for chain in chains(lines.iter().map(|l| (l.a, l.b))) {
            if extent(&chain) < fine {
                small.push(chain);
                continue;
            }
            // A long line stays as it is; the small steps between two of them become fewer.
            let mut rest = chain.as_slice();
            while let [first, second, ..] = rest {
                let steps = rest.windows(2).take_while(|w| matches!(w, [a, b] if a.dist(*b) < fine)).count();
                if steps == 0 {
                    out.push(ViewLine { a: *first, b: *second, ..*sample });
                } else {
                    let thin = thin(rest.get(..=steps).unwrap_or(rest), fine / 6.0);
                    out.extend(thin.windows(2).filter_map(|w| Some(ViewLine { a: *w.first()?, b: *w.get(1)?, ..*sample })));
                }
                rest = rest.get(steps.max(1)..).unwrap_or_default();
            }
        }
        // Small pieces that hang together over a longer way are one line with many branches: its
        // points come together, and what is left between them is drawn.
        for (points, links) in together(&small) {
            if extent(&points) < fine {
                continue;
            }
            let (kept, to) = gather(&points, fine);
            let mut pairs: Vec<(usize, usize)> = links
                .iter()
                .filter_map(|(a, b)| {
                    let (a, b) = (*to.get(*a)?, *to.get(*b)?);
                    (a != b).then_some((a.min(b), a.max(b)))
                })
                .collect();
            pairs.sort_unstable();
            pairs.dedup();
            out.extend(pairs.iter().filter_map(|(a, b)| Some(ViewLine { a: *kept.get(*a)?, b: *kept.get(*b)?, ..*sample })));
        }
    }
}

fn extent(points: &[Vec2]) -> f64 {
    let b = bidcad_geom::Bounds2::from_points(points.iter().copied());
    if b.is_empty() { 0.0 } else { b.width().hypot(b.height()) }
}

/// The points of a line that is nowhere farther than `tolerance` from the one given. The ends stay.
fn thin(points: &[Vec2], tolerance: f64) -> Vec<Vec2> {
    let mut keep = vec![false; points.len()];
    let mut spans = vec![(0, points.len().saturating_sub(1))];
    while let Some((first, last)) = spans.pop() {
        let (Some(a), Some(b)) = (points.get(first).copied(), points.get(last).copied()) else { continue };
        for i in [first, last] {
            if let Some(k) = keep.get_mut(i) {
                *k = true;
            }
        }
        let far = points.iter().enumerate().take(last).skip(first + 1).map(|(i, p)| (i, bidcad_geom::Line::new(a, b).dist(*p)));
        if let Some((i, d)) = far.max_by(|x, y| x.1.total_cmp(&y.1))
            && d > tolerance
        {
            spans.push((first, i));
            spans.push((i, last));
        }
    }
    points.iter().zip(keep).filter_map(|(p, k)| k.then_some(*p)).collect()
}

/// Points at least `apart` from each other, and which of them stands for each of `points`.
fn gather(points: &[Vec2], apart: f64) -> (Vec<Vec2>, Vec<usize>) {
    let mut kept: Vec<Vec2> = Vec::new();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let to = points
        .iter()
        .map(|p| {
            let (x, y) = ((p.x / apart).floor() as i64, (p.y / apart).floor() as i64);
            let near = (-1..=1)
                .flat_map(|i| (-1..=1).map(move |j| (x.saturating_add(i), y.saturating_add(j))))
                .filter_map(|c| grid.get(&c))
                .flatten()
                .copied()
                .find(|q| kept.get(*q).is_some_and(|q| q.dist(*p) < apart));
            near.unwrap_or_else(|| {
                let id = kept.len();
                kept.push(*p);
                grid.entry((x, y)).or_default().push(id);
                id
            })
        })
        .collect();
    (kept, to)
}

/// Points that are the same, by a hundredth of a millimetre.
fn key(p: Vec2) -> (i64, i64) {
    ((p.x * 1e5).round() as i64, (p.y * 1e5).round() as i64)
}

/// The lines joined end to end wherever exactly two meet.
fn chains(lines: impl Iterator<Item = (Vec2, Vec2)>) -> Vec<Vec<Vec2>> {
    let lines: Vec<(Vec2, Vec2)> = lines.collect();
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::with_capacity(lines.len());
    for (i, (a, b)) in lines.iter().enumerate() {
        at.entry(key(*a)).or_default().push(i);
        at.entry(key(*b)).or_default().push(i);
    }
    let mut used = vec![false; lines.len()];
    let mut out = Vec::new();
    for (i, (a, b)) in lines.iter().enumerate() {
        if std::mem::replace(used.get_mut(i).unwrap_or(&mut true), true) {
            continue;
        }
        let mut walk = |from: Vec2| {
            let mut points = vec![from];
            let mut end = from;
            while let Some([p, q]) = at.get(&key(end)).map(Vec::as_slice) {
                let Some(next) = [*p, *q].into_iter().find(|n| used.get(*n) == Some(&false)) else { break };
                let Some((a, b)) = lines.get(next) else { break };
                if let Some(u) = used.get_mut(next) {
                    *u = true;
                }
                end = if key(*a) == key(end) { *b } else { *a };
                points.push(end);
            }
            points
        };
        let ahead = walk(*b);
        let mut chain = walk(*a);
        chain.reverse();
        chain.extend(ahead);
        out.push(chain);
    }
    out
}

/// Points, and the pairs of them that a line joins.
type Net = (Vec<Vec2>, Vec<(usize, usize)>);

/// The chains that touch each other, as nets.
fn together(chains: &[Vec<Vec2>]) -> Vec<Net> {
    let mut ids: HashMap<(i64, i64), usize> = HashMap::new();
    let mut points: Vec<Vec2> = Vec::new();
    let mut links: Vec<(usize, usize)> = Vec::new();
    // Which points hang together: every point refers to another of its net, the first to itself.
    let mut up: Vec<usize> = Vec::new();
    fn top(up: &mut [usize], mut i: usize) -> usize {
        while let Some(j) = up.get(i).copied().filter(|j| *j != i) {
            let next = up.get(j).copied().unwrap_or(j);
            if let Some(u) = up.get_mut(i) {
                *u = next;
            }
            i = next;
        }
        i
    }
    for c in chains {
        let mut last = None;
        for p in c {
            let id = *ids.entry(key(*p)).or_insert_with(|| {
                points.push(*p);
                up.push(up.len());
                points.len() - 1
            });
            if let Some(l) = last.replace(id) {
                links.push((l, id));
                let (a, b) = (top(&mut up, l), top(&mut up, id));
                if let Some(u) = up.get_mut(a.max(b)) {
                    *u = a.min(b);
                }
            }
        }
    }
    let mut nets: BTreeMap<usize, Net> = BTreeMap::new();
    let mut place = vec![0; points.len()];
    for (i, p) in points.iter().enumerate() {
        let net = nets.entry(top(&mut up, i)).or_default();
        if let Some(at) = place.get_mut(i) {
            *at = net.0.len();
        }
        net.0.push(*p);
    }
    for (a, b) in links {
        if let (Some(net), Some(i), Some(j)) = (nets.get_mut(&top(&mut up, a)), place.get(a), place.get(b)) {
            net.1.push((*i, *j));
        }
    }
    nets.into_values().collect()
}

#[cfg(test)]
mod tests {
    use bidcad_doc::{Category3d, Handle};

    use super::*;

    fn line(a: (f64, f64), b: (f64, f64)) -> ViewLine {
        ViewLine {
            a: Vec2::new(a.0, a.1),
            b: Vec2::new(b.0, b.1),
            kind: LineKind::Visible,
            node: 0,
            handle: Handle(1),
            category: Category3d::Generic,
        }
    }
    fn less(lines: &[ViewLine], fine: f64) -> Vec<ViewLine> {
        let mut out = Vec::new();
        simplify(lines, fine, &mut out);
        out
    }

    #[test]
    fn small_details_go_and_long_lines_stay_where_they_are() {
        let screw = [line((1.0, 1.0), (1.004, 1.0)), line((1.004, 1.0), (1.002, 1.004)), line((1.002, 1.004), (1.0, 1.0))];
        let wall = line((0.0, 0.0), (5.0, 0.0));
        assert_eq!(less(&[&screw[..], &[wall]].concat(), 0.015), vec![wall]);
        // Two lines a centimetre apart are both there, exactly.
        let pair = [wall, line((0.0, 0.01), (5.0, 0.01))];
        assert_eq!(less(&pair, 0.015), pair);
        assert_eq!(less(&screw, 0.0), screw);
    }

    #[test]
    fn a_curve_of_small_steps_stays_whole() {
        let at = |i: usize| {
            let a = bidcad_geom::TAU * i as f64 / 200.0;
            (0.1 * a.cos(), 0.1 * a.sin())
        };
        let ring: Vec<ViewLine> = (0..200).map(|i| line(at(i), at((i + 1) % 200))).collect();
        let few = less(&ring, 0.015);
        assert!(few.len() > 8 && few.len() < 40, "{}", few.len());
        assert_eq!(chains(few.iter().map(|l| (l.a, l.b))).len(), 1, "no gaps");
        // A comb: every step has a branch.
        let comb: Vec<ViewLine> = (0..100)
            .flat_map(|i| {
                let x = f64::from(i) * 0.005;
                [line((x, 0.0), (x + 0.005, 0.0)), line((x, 0.0), (x, 0.004))]
            })
            .collect();
        let few = less(&comb, 0.015);
        let b = bidcad_geom::Bounds2::from_points(few.iter().flat_map(|l| [l.a, l.b]));
        assert!(few.len() < 50 && b.width() > 0.48, "{} {b:?}", few.len());
        assert_eq!(together(&chains(few.iter().map(|l| (l.a, l.b)))).len(), 1, "no gaps");
    }

    #[test]
    fn pictures_are_the_same_in_any_order_and_direction() {
        let a = [line((0.0, 0.0), (1.0, 0.0)), line((1.0, 0.0), (1.0, 1.0))];
        let b = [line((1.0, 1.0), (1.0, 0.0001)), line((0.0, 0.0), (1.0, 0.0))];
        assert!(same(&a, &b));
        assert!(!same(&a, &[a[0], a[0]]));
        assert!(!same(&a, &[a[0], line((1.0, 0.0), (1.0, 1.01))]));
    }
}
