//! Upright solids made of plan cells that share their sides, each with its own holes in height:
//! a wall with its openings. Closed by construction, without combining solids.

use std::collections::HashMap;

use bidcad_geom::{Vec2, Vec3};
use bidcad_mesh::TriMesh;

use super::Res;

/// Where a side of a cell faces. The order is that of the part numbers of the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left = 0,
    Right = 1,
    /// Ends, reveals, top and bottom.
    Core = 2,
}

/// A piece of the plan, counter-clockwise; every point says where the side after it faces.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cell {
    pub ring: Vec<(Vec2, Side)>,
    /// Heights where there is nothing, from and to.
    pub void: Vec<(f64, f64)>,
}

/// Points closer than this (metres) are one.
const SAME: f64 = 2e-7;
/// Most triangles one wall may take.
const MAX_FACES: usize = 1_000_000;

/// Points of the plan without duplicates.
#[derive(Default)]
struct Pool {
    points: Vec<Vec2>,
    grid: HashMap<(i64, i64), Vec<u32>>,
}

impl Pool {
    fn add(&mut self, p: Vec2) -> u32 {
        let cell = |v: f64| (v / (SAME * 4.0)).floor() as i64;
        for x in cell(p.x - SAME)..=cell(p.x + SAME) {
            for y in cell(p.y - SAME)..=cell(p.y + SAME) {
                for i in self.grid.get(&(x, y)).into_iter().flatten() {
                    if self.points.get(*i as usize).is_some_and(|q| q.dist(p) <= SAME) {
                        return *i;
                    }
                }
            }
        }
        let i = self.points.len() as u32;
        self.points.push(p);
        self.grid.entry((cell(p.x), cell(p.y))).or_default().push(i);
        i
    }
}

struct Column {
    ring: Vec<(u32, Side)>,
    tris: Vec<[u32; 3]>,
    solid: Vec<bool>,
}

/// Triangles of a simple counter-clockwise polygon given by point numbers; `None` when it crosses
/// itself or runs the wrong way.
fn fill(ring: &[u32], at: impl Fn(u32) -> Vec2) -> Option<Vec<[u32; 3]>> {
    let turn = |a: u32, b: u32, c: u32| (at(b) - at(a)).cross(at(c) - at(b));
    let size = ring.iter().map(|i| at(*i).dist(at(*ring.first().unwrap_or(&0)))).fold(0.0, f64::max);
    let eps = size * SAME;
    let mut left: Vec<u32> = ring.to_vec();
    let mut out = Vec::with_capacity(left.len().saturating_sub(2));
    while left.len() > 3 {
        let n = left.len();
        let get = |i: usize| left.get(i % n).copied().unwrap_or(0);
        // The ear with the widest smallest angle keeps triangles in shape.
        let mut best: Option<(f64, usize)> = None;
        for i in 0..n {
            let (a, b, c) = (get(i), get(i + 1), get(i + 2));
            let area = turn(a, b, c);
            if area <= eps && !(area.abs() <= eps && (at(b) - at(a)).dot(at(c) - at(b)) > 0.0) {
                continue;
            }
            let inside = (i + 3..i + n).map(get).any(|p| {
                let q = at(p);
                let s = |a: u32, b: u32| (at(b) - at(a)).cross(q - at(a));
                s(a, b) > eps && s(b, c) > eps && s(c, a) > eps
            });
            // The rest must keep turning the right way where the ear is cut off.
            if inside {
                continue;
            }
            let longest = at(a).dist(at(b)).max(at(b).dist(at(c))).max(at(c).dist(at(a)));
            let quality = area / (longest * longest);
            // A quad is cut along the diagonal that leaves two good triangles.
            let other = if n == 4 { turn(get(i + 2), get(i + 3), get(i)) / (longest * longest) } else { quality };
            let q = quality.min(other);
            if best.is_none_or(|(b, _)| q > b) {
                best = Some((q, i));
            }
        }
        let (_, i) = best?;
        out.push([get(i), get(i + 1), get(i + 2)]);
        left.remove((i + 1) % n);
    }
    let [a, b, c] = left.as_slice() else { return None };
    out.push([*a, *b, *c]);
    let total: f64 = out.iter().map(|[a, b, c]| turn(*a, *b, *c)).sum();
    let absolute: f64 = out.iter().map(|[a, b, c]| turn(*a, *b, *c).abs()).sum();
    (total > 0.0 && absolute - total <= eps * 8.0).then_some(out)
}

/// The solid over all cells from height 0 to `height`, with the numbers of [`Side`] as parts.
/// `Err` when the cells do not fit together.
pub(crate) fn raise(cells: &[Cell], height: f64) -> Res<TriMesh> {
    let mut levels: Vec<f64> = vec![0.0, height];
    levels.extend(cells.iter().flat_map(|c| &c.void).flat_map(|(a, b)| [a.clamp(0.0, height), b.clamp(0.0, height)]));
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    if let Some(top) = levels.last_mut() {
        *top = height;
    }
    let bands: Vec<(f64, f64)> = levels.windows(2).filter_map(|w| Some((*w.first()?, *w.get(1)?))).collect();
    if bands.is_empty() || bands.len().saturating_mul(cells.len()) > MAX_FACES {
        return Err("The wall has too many different openings.".into());
    }
    let mut pool = Pool::default();
    let mut columns: Vec<Column> = Vec::with_capacity(cells.len());
    for c in cells {
        let mut ring: Vec<(u32, Side)> = Vec::with_capacity(c.ring.len());
        for (p, side) in &c.ring {
            let i = pool.add(*p);
            match ring.last_mut() {
                // A side without length takes the name of the one that follows.
                Some(last) if last.0 == i => last.1 = *side,
                _ => ring.push((i, *side)),
            }
        }
        while ring.len() > 1 && ring.first().map(|r| r.0) == ring.last().map(|r| r.0) {
            ring.pop();
        }
        if ring.len() < 3 {
            continue;
        }
        let numbers: Vec<u32> = ring.iter().map(|r| r.0).collect();
        let tris = fill(&numbers, |i| pool.points.get(i as usize).copied().unwrap_or_default()).ok_or("The parts of the wall overlap.")?;
        let solid = bands.iter().map(|(a, b)| a.midpoint(*b)).map(|z| !c.void.iter().any(|(a, b)| *a < z && z < *b)).collect();
        columns.push(Column { ring, tris, solid });
    }
    let mut across: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    for (i, c) in columns.iter().enumerate() {
        for (k, (a, _)) in c.ring.iter().enumerate() {
            let b = c.ring.get((k + 1) % c.ring.len()).map_or(*a, |r| r.0);
            across.entry(key(*a, b)).or_default().push(i as u32);
        }
    }
    if across.values().any(|v| v.len() > 2) {
        return Err("The parts of the wall overlap.".into());
    }
    let mut out = TriMesh::default();
    let mut index: HashMap<(u32, u32), u32> = HashMap::new();
    let mut corner = |out: &mut TriMesh, p: u32, level: usize| {
        *index.entry((p, level as u32)).or_insert_with(|| {
            let q = pool.points.get(p as usize).copied().unwrap_or_default();
            out.points.push(Vec3::new(q.x, q.y, levels.get(level).copied().unwrap_or(0.0)));
            out.points.len() as u32 - 1
        })
    };
    let solid = |c: Option<&Column>, b: Option<usize>| b.is_some_and(|b| c.is_some_and(|c| c.solid.get(b).copied().unwrap_or(false)));
    for (i, c) in columns.iter().enumerate() {
        for b in 0..bands.len() {
            if !solid(Some(c), Some(b)) {
                continue;
            }
            for (k, (p, side)) in c.ring.iter().enumerate() {
                let q = c.ring.get((k + 1) % c.ring.len()).map_or(*p, |r| r.0);
                let other = across.get(&key(*p, q)).and_then(|v| v.iter().find(|j| **j != i as u32));
                if solid(other.and_then(|j| columns.get(*j as usize)), Some(b)) {
                    continue;
                }
                let v = [corner(&mut out, *p, b), corner(&mut out, q, b), corner(&mut out, q, b + 1), corner(&mut out, *p, b + 1)];
                out.tris.extend([[v[0], v[1], v[2]], [v[0], v[2], v[3]]]);
                out.part.extend([*side as u16; 2]);
            }
            let (above, below) = (solid(Some(c), Some(b + 1)), solid(Some(c), b.checked_sub(1)));
            for [p, q, r] in &c.tris {
                if !above {
                    let t = [*p, *q, *r].map(|i| corner(&mut out, i, b + 1));
                    out.tris.push(t);
                    out.part.push(Side::Core as u16);
                }
                if !below {
                    let t = [*p, *r, *q].map(|i| corner(&mut out, i, b));
                    out.tris.push(t);
                    out.part.push(Side::Core as u16);
                }
            }
        }
        if out.tris.len() > MAX_FACES {
            return Err("The wall has too many different openings.".into());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(p: [(f64, f64); 4], void: Vec<(f64, f64)>) -> Cell {
        let sides = [Side::Right, Side::Core, Side::Left, Side::Core];
        Cell { ring: p.iter().zip(sides).map(|((x, y), s)| (Vec2::new(*x, *y), s)).collect(), void }
    }

    #[test]
    fn a_hole_is_cut_out_of_a_row_of_cells() {
        let cells = [
            quad([(0., 0.), (1., 0.), (1., 0.2), (0., 0.2)], vec![]),
            quad([(1., 0.), (2., 0.), (2., 0.2), (1., 0.2)], vec![(1.0, 2.0)]),
            quad([(2., 0.), (3., 0.), (3., 0.2), (2., 0.2)], vec![]),
        ];
        let m = raise(&cells, 3.0).unwrap();
        assert!(m.check().is_manifold());
        assert!((m.volume() - (9.0 - 1.0) * 0.2).abs() < 1e-12);
        assert!((m.only_part(0).area() - 8.0).abs() < 1e-12 && (m.only_part(1).area() - 8.0).abs() < 1e-12);
    }

    #[test]
    fn crossed_cells_are_refused() {
        assert!(raise(&[quad([(0., 0.), (1., 0.), (0., 0.2), (1., 0.2)], vec![])], 1.0).is_err());
        assert!(raise(&[quad([(0., 0.), (0., 1.), (1., 1.), (1., 0.)], vec![])], 1.0).is_err());
    }

    #[test]
    fn a_ring_with_a_notch_is_filled() {
        let p = [(0., 0.), (4., 0.), (4., 2.), (3., 1.), (0., 2.)].map(|(x, y)| Vec2::new(x, y));
        let t = fill(&[0, 1, 2, 3, 4], |i| p[i as usize]).unwrap();
        assert_eq!(t.len(), 3);
        let flat = [(0., 0.), (2., 0.), (4., 0.), (4., 2.), (0., 2.)].map(|(x, y)| Vec2::new(x, y));
        assert_eq!(fill(&[0, 1, 2, 3, 4], |i| flat[i as usize]).unwrap().len(), 3);
    }
}
