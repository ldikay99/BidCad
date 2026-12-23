//! Regions of the plane from loops that may cross: letters, outlines moved by hand, plans drawn
//! in one go.

use bidcad_geom::{Vec2, Vec3, shoelace};

use crate::cdt::{Cdt, trace_loops};
use crate::outline::{group_loops, meetings, straighten};
use crate::planar::{Touch, touches};
use crate::util::{Aabb, At, FastMap, NONE, Pool, edge_key, in_range2, invalid};
use crate::{MAX_OUTLINE_POINTS, Outline, Result};

/// Undirected edges, each with how many more times the loops run from its smaller to its larger
/// point than back. An edge used as often in both directions separates nothing.
#[derive(Default)]
struct Edges {
    all: Vec<(u32, u32, i32)>,
    index: FastMap<(u32, u32), u32>,
}

impl Edges {
    fn add(&mut self, a: u32, b: u32, times: i32) -> Option<usize> {
        if a == b {
            return None;
        }
        let (key, times) = (edge_key(a, b), if a < b { times } else { -times });
        let new = self.all.len() as u32;
        let i = *self.index.entry(key).or_insert(new);
        if i == new {
            self.all.push((key.0, key.1, 0));
        }
        if let Some(e) = self.all.get_mut(i as usize) {
            e.2 += times;
        }
        Some(i as usize)
    }
}

impl Outline {
    /// The regions closed loops wind around, by the rule fonts are drawn with: a point is inside
    /// when the loops go around it more often in one direction than in the other. So loops that
    /// overlap are joined, one that runs the other way round inside another is a hole, and an
    /// outline that crosses itself gives the areas it encloses, none of which crosses itself.
    /// Largest first; none when the loops enclose nothing.
    pub fn regions(loops: &[Vec<Vec2>]) -> Result<Vec<Outline>> {
        if loops.iter().fold(0usize, |n, l| n.saturating_add(l.len())) > MAX_OUTLINE_POINTS {
            return Err(invalid(format!("the outline has more than {MAX_OUTLINE_POINTS} points")));
        }
        if !loops.iter().flatten().all(|p| in_range2(*p)) {
            return Err(invalid("the outline has points that are not finite or too far away"));
        }
        let flat = |p: Vec2| Vec3::new(p.x, p.y, 0.0);
        let tol = Aabb::of(loops.iter().flatten().map(|p| flat(*p))).tolerance();
        let mut pool = Pool::new(tol);
        let mut edges = Edges::default();
        for l in loops {
            let ids: Vec<u32> = l.iter().map(|p| pool.add(flat(*p))).collect();
            for (i, a) in ids.iter().enumerate() {
                edges.add(*a, ids.at((i + 1) % ids.len()), 1);
            }
        }
        split(&mut pool, &mut edges, tol)?;
        let points: Vec<Vec2> = pool.pts.iter().map(|p| p.xy()).collect();
        let alive: Vec<(u32, u32, i32)> = edges.all.iter().copied().filter(|e| e.2 != 0).collect();
        if alive.is_empty() {
            return Ok(Vec::new());
        }
        let broken = |_| invalid("the outline is too tangled to use");
        let mut cdt = Cdt::new(&points).map_err(broken)?;
        // How often the loops run along each piece, from its smaller to its larger point.
        let mut along: FastMap<(u32, u32), i32> = FastMap::default();
        let mut pieces = Vec::new();
        for (a, b, times) in &alive {
            pieces.clear();
            cdt.constrain(*a, *b, &mut pieces).map_err(broken)?;
            for (a, b) in &pieces {
                *along.entry(edge_key(*a, *b)).or_insert(0) += if a < b { *times } else { -*times };
            }
        }
        let (region, count) = cdt.regions();
        // (region, neighbour, a, b): the region is left of the edge from a to b.
        let mut borders: Vec<(u32, u32, u32, u32)> = Vec::new();
        cdt.each_fixed(|t, a, b, s| borders.push((region.at(t), region.at(s), a, b)));
        borders.sort_unstable();
        borders.dedup();
        let mut first = vec![NONE; count as usize];
        for (i, b) in borders.iter().enumerate().rev() {
            first.put(b.0, i as u32);
        }
        // How often the loops go around each region, starting from the outside.
        let mut turns: Vec<Option<i32>> = vec![None; count as usize];
        let mut stack = vec![(0u32, 0i32)];
        while let Some((r, n)) = stack.pop() {
            let Some(slot) = turns.get_mut(r as usize).filter(|t| t.is_none()) else { continue };
            *slot = Some(n);
            for b in borders.iter().skip(first.at(r) as usize).take_while(|b| b.0 == r) {
                let times = along.get(&edge_key(b.2, b.3)).copied().unwrap_or(0);
                // Left of the edge there is one turn more than right of it.
                stack.push((b.1, n - if b.2 < b.3 { times } else { -times }));
            }
        }
        let solid = |r: u32| turns.get(r as usize).copied().flatten().unwrap_or(0) != 0;
        let border: Vec<(u32, u32)> = borders.iter().filter(|b| solid(b.0) && !solid(b.1)).map(|b| (b.2, b.3)).collect();
        let loops = trace_loops(&points, &border);
        let meet = meetings(&loops, points.len());
        let mut out: Vec<Outline> = group_loops(&points, loops)
            .into_iter()
            .filter_map(|g| {
                let mut loops = g.iter().map(|l| straighten(&points, l, tol, &meet)).filter(|l| l.len() >= 3);
                let outer = loops.next().filter(|l| shoelace(l) > tol * tol)?;
                Some(Outline::from_clean(outer, loops.collect()))
            })
            .collect();
        out.sort_by(|a, b| b.area().total_cmp(&a.area()));
        Ok(out)
    }
}

/// Splits the edges where they touch or cross until they only meet at their ends.
fn split(pool: &mut Pool, edges: &mut Edges, tol: f64) -> Result<()> {
    let mut fresh = vec![true; edges.all.len()];
    // Splitting moves edges by less than the tolerance: a few rounds settle what that brings.
    for _ in 0..16 {
        let alive: Vec<u32> = (0..edges.all.len() as u32).filter(|i| edges.all.at(*i).2 != 0).collect();
        let segs: Vec<(u32, u32)> = alive.iter().map(|i| edges.all.at(*i)).map(|e| (e.0, e.1)).collect();
        let new: Vec<bool> = alive.iter().map(|i| fresh.at(*i)).collect();
        let (mut splits, mut crossings) = (Vec::new(), Vec::new());
        touches(&|i| pool.at(i).xy(), &segs, &new, tol, |t| match t {
            Touch::On { s, v } => splits.push((alive.at(s), v)),
            Touch::Cross { s, t, ks, .. } => crossings.push((alive.at(s), alive.at(t), ks)),
        });
        for (s, t, k) in crossings {
            let (a, b, _) = edges.all.at(s);
            let p = pool.at(a).xy().lerp(pool.at(b).xy(), k);
            let v = pool.add(Vec3::new(p.x, p.y, 0.0));
            splits.extend([(s, v), (t, v)]);
        }
        if pool.pts.len() > MAX_OUTLINE_POINTS * 4 {
            break;
        }
        if splits.is_empty() {
            return Ok(());
        }
        splits.sort_unstable();
        splits.dedup();
        fresh = vec![false; edges.all.len()];
        for run in splits.chunk_by(|x, y| x.0 == y.0) {
            let s = run.at(0u32).0;
            let (a, b, times) = edges.all.at(s);
            edges.index.remove(&(a, b));
            edges.all.put(s, (a, b, 0));
            let (from, d) = (pool.at(a).xy(), pool.at(b).xy() - pool.at(a).xy());
            let mut chain: Vec<u32> = run.iter().map(|x| x.1).collect();
            chain.sort_by(|x, y| (pool.at(*x).xy() - from).dot(d).total_cmp(&(pool.at(*y).xy() - from).dot(d)));
            chain.push(b);
            let mut last = a;
            for v in chain {
                if let Some(i) = edges.add(last, v, times) {
                    if fresh.len() <= i {
                        fresh.resize(i + 1, false);
                    }
                    fresh.put(i, true);
                }
                last = v;
            }
        }
    }
    Err(invalid("the outline is too tangled to use"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }
    fn square(x: f64, y: f64, s: f64) -> Vec<Vec2> {
        vec![v(x, y), v(x + s, y), v(x + s, y + s), v(x, y + s)]
    }
    fn back(mut l: Vec<Vec2>) -> Vec<Vec2> {
        l.reverse();
        l
    }
    fn areas(loops: &[Vec<Vec2>]) -> Vec<f64> {
        Outline::regions(loops).unwrap().iter().map(|o| (o.area() * 1e9).round() / 1e9).collect()
    }

    #[test]
    fn letters_wind_around_their_holes() {
        // Either way round, a counter that runs against its letter is a hole.
        assert_eq!(areas(&[square(0.0, 0.0, 4.0), back(square(1.0, 1.0, 2.0))]), [12.0]);
        assert_eq!(areas(&[back(square(0.0, 0.0, 4.0)), square(1.0, 1.0, 2.0)]), [12.0]);
        // One that runs with it is not.
        assert_eq!(areas(&[square(0.0, 0.0, 4.0), square(1.0, 1.0, 2.0)]), [16.0]);
        // Strokes that overlap are one shape, whose hole is where no stroke is.
        assert_eq!(areas(&[square(0.0, 0.0, 2.0), square(1.0, 1.0, 2.0)]), [7.0]);
        let bar = |x: f64, y: f64, w: f64, h: f64| vec![v(x, y), v(x + w, y), v(x + w, y + h), v(x, y + h)];
        let frame = Outline::regions(&[bar(0.0, 0.0, 5.0, 1.0), bar(4.0, 0.0, 1.0, 5.0), bar(0.0, 4.0, 5.0, 1.0), bar(0.0, 0.0, 1.0, 5.0)]).unwrap();
        assert_eq!((frame.len(), frame[0].holes().len(), frame[0].area()), (1, 1, 16.0));
        // Islands and the dot of an i are regions of their own, the largest first.
        assert_eq!(areas(&[square(9.0, 0.0, 1.0), square(0.0, 0.0, 4.0), back(square(1.0, 1.0, 2.0)), square(1.5, 1.5, 1.0)]), [12.0, 1.0, 1.0]);
    }

    #[test]
    fn crossed_outlines_give_the_areas_they_enclose() {
        // An eight.
        assert_eq!(areas(&[vec![v(0.0, 0.0), v(2.0, 2.0), v(2.0, 0.0), v(0.0, 2.0)]]), [1.0, 1.0]);
        // A five-pointed star keeps its middle.
        let star: Vec<Vec2> = (0..5).map(|i| Vec2::from_angle(f64::from(i) * 0.8 * std::f64::consts::PI)).collect();
        let o = Outline::regions(&[star]).unwrap();
        assert_eq!((o.len(), o[0].outer().len()), (1, 10));
        // Nothing, a line there and back, a point.
        assert!(areas(&[]).is_empty() && areas(&[vec![]]).is_empty() && areas(&[vec![v(1.0, 1.0); 5]]).is_empty());
        assert!(areas(&[vec![v(0.0, 0.0), v(5.0, 0.0)]]).is_empty());
    }

    #[test]
    fn a_tip_may_touch_the_middle_of_a_side() {
        // A hook whose tooth comes down on its lower arm: the outline goes twice through (4, 1),
        // once straight on, and both times the solid over it needs the point.
        let hook =
            [(0.0, 0.0), (6.0, 0.0), (6.0, 1.0), (1.0, 1.0), (1.0, 4.0), (3.0, 4.0), (4.0, 1.0), (5.0, 4.0), (6.0, 4.0), (6.0, 5.0), (0.0, 5.0)]
                .map(|(x, y)| v(x, y))
                .to_vec();
        let (outer, hole) = (square(0.0, 0.0, 4.0), vec![v(2.0, 0.0), v(1.0, 1.0), v(3.0, 1.0)]);
        for (loops, area) in [(vec![hook], 18.0), (vec![outer, hole], 15.0)] {
            for o in [Outline::from_loops(&loops[0], &loops[1..]).unwrap(), Outline::regions(&loops).unwrap().remove(0)] {
                let made = crate::extrude(&o, 1.0, 0.0);
                assert!(made.as_ref().is_ok_and(|m| m.check().is_closed() && (m.volume() - area).abs() < 1e-9), "{made:?} {o:?}");
            }
        }
    }

    #[test]
    fn regions_of_any_scribble_are_sound() {
        let mut seed = 7u64;
        let mut next = || {
            seed = seed.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (seed >> 33) as f64 / f64::from(1u32 << 31)
        };
        for n in [3, 4, 7, 20, 60] {
            for grid in [0.0, 1.0] {
                let l: Vec<Vec2> =
                    (0..n).map(|_| v(next() * 10.0, next() * 10.0)).map(|p| if grid > 0.0 { v(p.x.round(), p.y.round()) } else { p }).collect();
                for o in Outline::regions(&[l]).unwrap() {
                    // Clean by the measure of every other generator, and filled exactly.
                    let again = Outline::from_loops(o.outer(), o.holes()).unwrap();
                    assert!((again.area() - o.area()).abs() < 1e-9 * o.area().max(1.0));
                    crate::extrude(&o, 1.0, 0.0).unwrap();
                }
            }
        }
        assert!(Outline::regions(&[vec![v(f64::NAN, 0.0), v(1.0, 0.0), v(0.0, 1.0)]]).is_err());
        assert!(Outline::regions(&[vec![v(0.0, 0.0); MAX_OUTLINE_POINTS + 1]]).is_err());
    }
}
