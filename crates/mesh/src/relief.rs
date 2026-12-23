//! Walls round an outline whose cells stand back: windows, shop fronts, niches, joints.

use bidcad_geom::{Vec2, Vec3};

use crate::cdt::fill;
use crate::planar::{Touch, touches};
use crate::util::{Aabb, At, FastMap, in_range2, invalid};
use crate::{MAX_OUTLINE_POINTS, MAX_TRIANGLES, MeshError, Result, TriMesh};

/// A cell of a [`relief`]: how far it lies behind the outline and which part it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    pub depth: f64,
    pub part: u16,
}

/// One loop of the outline and the depth of its cells, `depth[side * rows + row]`.
struct Ring<'a> {
    points: &'a [Vec2],
    /// Where a point goes for each unit of depth.
    inwards: Vec<Vec2>,
    cells: Vec<Cell>,
}

impl Ring<'_> {
    fn at(&self, i: usize, depth: f64) -> Vec2 {
        let n = self.points.len().max(1);
        let zero = Vec2::ZERO;
        *self.points.get(i % n).unwrap_or(&zero) + *self.inwards.get(i % n).unwrap_or(&zero) * depth
    }
    fn cell(&self, side: usize, row: usize, rows: usize) -> Cell {
        self.cells.get(side % self.points.len().max(1) * rows + row).copied().unwrap_or_default()
    }
}

/// A solid with upright walls round `loops` (the region lies to the left of each: an outer loop
/// runs counter-clockwise, a hole clockwise), from the lowest of the heights `rows` to the highest.
/// What stands between two neighbouring points of a loop and two neighbouring rows is a cell, and
/// `cell(loop, side, row)` says which. The steps round a deeper cell belong to the part of the one
/// before it. `caps` are the parts of the bottom and the top.
///
/// Points on a straight side are kept. Where cells would meet behind the wall (in a sharp corner,
/// a narrow neck) their columns stay flush with it, so no section of the solid crosses itself.
pub fn relief(loops: &[Vec<Vec2>], rows: &[f64], caps: [u16; 2], cell: impl Fn(usize, usize, usize) -> Cell) -> Result<TriMesh> {
    let count = loops.iter().fold(0usize, |n, l| n.saturating_add(l.len()));
    let n = rows.len().saturating_sub(1);
    if count > MAX_OUTLINE_POINTS || count.saturating_mul(n).saturating_mul(6) > MAX_TRIANGLES {
        return Err(MeshError::TooLarge);
    }
    if loops.is_empty() || loops.iter().any(|l| l.len() < 3) || !loops.iter().flatten().all(|p| in_range2(*p)) {
        return Err(invalid("the outline needs three points or more, all of them finite"));
    }
    if n == 0 || rows.windows(2).any(|w| w.first().zip(w.last()).is_none_or(|(a, b)| (b - a).is_nan() || b - a <= 0.0)) {
        return Err(invalid("the heights must go up"));
    }
    let mut rings: Vec<Ring> = loops.iter().enumerate().map(|(l, points)| ring(points, n, |i, r| cell(l, i, r))).collect();
    level(&mut rings, n)?;
    let mut m = Build { out: TriMesh::default(), ids: FastMap::default(), rings: &rings, rows };
    for (l, r) in rings.iter().enumerate() {
        for i in 0..r.points.len() {
            for row in 0..n {
                let (c, before, below) = (r.cell(i, row, n), r.cell(i + r.points.len() - 1, row, n), (row > 0).then(|| r.cell(i, row - 1, n)));
                let d = c.depth;
                m.quad([(l, i, row, d), (l, i + 1, row, d), (l, i + 1, row + 1, d), (l, i, row + 1, d)], c.part);
                let shallow = |a: Cell, b: Cell| if a.depth <= b.depth { a.part } else { b.part };
                if before.depth != d {
                    let b = before.depth;
                    m.quad([(l, i, row + 1, b), (l, i, row, b), (l, i, row, d), (l, i, row + 1, d)], shallow(before, c));
                }
                if let Some(b) = below.filter(|b| b.depth != d) {
                    m.quad([(l, i, row, b.depth), (l, i + 1, row, b.depth), (l, i + 1, row, d), (l, i, row, d)], shallow(b, c));
                }
            }
        }
    }
    m.cap(0, 0, caps.first().copied().unwrap_or(0), true)?;
    m.cap(n - 1, n, caps.last().copied().unwrap_or(0), false)?;
    let out = m.out;
    out.validate()?;
    Ok(out)
}

fn ring(points: &[Vec2], rows: usize, cell: impl Fn(usize, usize) -> Cell) -> Ring<'_> {
    let n = points.len();
    let side = |i: usize| points.get(i % n).zip(points.get((i + 1) % n)).map_or(Vec2::ZERO, |(a, b)| (*b - *a).normalized().perp());
    let inwards = (0..n)
        .map(|i| {
            let (a, b) = (side(i + n - 1), side(i));
            let open = 1.0 + a.dot(b);
            // Past a very sharp corner the point stays near.
            if open > 0.2 { (a + b) * (1.0 / open) } else { (a + b).normalized() }
        })
        .collect();
    let cells = (0..n)
        .flat_map(|i| (0..rows).map(move |r| (i, r)))
        .map(|(i, r)| {
            let c = cell(i, r);
            Cell { depth: if c.depth.is_finite() { c.depth.max(0.0) } else { 0.0 }, ..c }
        })
        .collect();
    Ring { points, inwards, cells }
}

/// The section of the solid at a row: points, and for every edge the ring and the side it is of.
fn section(rings: &[Ring], row: usize, rows: usize) -> (Vec<Vec2>, Vec<(u32, u32)>, Vec<(usize, usize)>) {
    let (mut points, mut edges, mut of) = (Vec::new(), Vec::new(), Vec::new());
    for (l, r) in rings.iter().enumerate() {
        let from = points.len() as u32;
        for i in 0..r.points.len() {
            let (before, d) = (r.cell(i + r.points.len() - 1, row, rows).depth, r.cell(i, row, rows).depth);
            points.push(r.at(i, before));
            if before != d {
                of.push((l, i));
                points.push(r.at(i, d));
            }
            of.push((l, i));
        }
        let n = points.len() as u32 - from;
        edges.extend((0..n).map(|i| (from + i, from + (i + 1) % n)));
    }
    (points, edges, of)
}

/// Makes the columns flush whose cells meet others behind the wall.
fn level(rings: &mut [Ring], rows: usize) -> Result<()> {
    // Rows alike have the same section: only different ones are looked at.
    let mut seen: FastMap<Vec<u64>, ()> = FastMap::default();
    let different: Vec<usize> = (0..rows)
        .filter(|row| {
            let key = rings.iter().flat_map(|r| (0..r.points.len()).map(|i| r.cell(i, *row, rows).depth.to_bits())).collect();
            seen.insert(key, ()).is_none()
        })
        .collect();
    for row in different {
        for round in 0.. {
            let (points, edges, of) = section(rings, row, rows);
            let tol = Aabb::of(points.iter().map(|p| Vec3::new(p.x, p.y, 0.0))).tolerance();
            let mut hit: Vec<u32> = Vec::new();
            touches(&|i| points.at(i), &edges, &vec![true; edges.len()], tol, |t| match t {
                // The point is one end of its edge and of the one before.
                Touch::On { s, v } => hit.extend([s, v, edges.iter().position(|e| e.1 == v).unwrap_or(0) as u32]),
                Touch::Cross { s, t, .. } => hit.extend([s, t]),
            });
            if hit.is_empty() {
                break;
            }
            let mut flat = false;
            for (l, side) in hit.iter().filter_map(|e| of.get(*e as usize)) {
                let Some(r) = rings.get_mut(*l) else { continue };
                let n = r.points.len();
                // A step stands between a side and the one before it.
                for i in [*side, (*side + n - 1) % n] {
                    for c in r.cells.iter_mut().skip(i * rows).take(rows).filter(|c| c.depth > 0.0) {
                        c.depth = 0.0;
                        flat = true;
                    }
                }
            }
            if !flat || round > 64 {
                return Err(invalid("the outline crosses or touches itself"));
            }
        }
    }
    Ok(())
}

/// Loop, point, row and depth of a corner.
type Corner = (usize, usize, usize, f64);

struct Build<'a> {
    out: TriMesh,
    ids: FastMap<(u32, u32, u32, u64), u32>,
    rings: &'a [Ring<'a>],
    rows: &'a [f64],
}

impl Build<'_> {
    fn id(&mut self, (l, i, row, depth): Corner) -> u32 {
        let Some(r) = self.rings.get(l) else { return 0 };
        let i = i % r.points.len().max(1);
        let next = self.out.points.len() as u32;
        let id = *self.ids.entry((l as u32, i as u32, row as u32, depth.to_bits())).or_insert(next);
        if id == next {
            let p = r.at(i, depth);
            self.out.points.push(Vec3::new(p.x, p.y, self.rows.get(row).copied().unwrap_or(0.0)));
        }
        id
    }

    fn quad(&mut self, corners: [Corner; 4], part: u16) {
        let [a, b, c, d] = corners.map(|c| self.id(c));
        self.out.push([a, b, c], part);
        self.out.push([a, c, d], part);
    }

    /// Closes the bottom or the top along the cells of `row`.
    fn cap(&mut self, row: usize, height: usize, part: u16, down: bool) -> Result<()> {
        let rows = self.rows.len() - 1;
        let (points, edges, _) = section(self.rings, row, rows);
        let mut ids = Vec::with_capacity(points.len());
        for (l, r) in self.rings.iter().enumerate() {
            for i in 0..r.points.len() {
                let (before, d) = (r.cell(i + r.points.len() - 1, row, rows).depth, r.cell(i, row, rows).depth);
                ids.push(self.id((l, i, height, before)));
                if before != d {
                    ids.push(self.id((l, i, height, d)));
                }
            }
        }
        for t in fill(&points, &edges).map_err(|_| invalid("the outline could not be filled"))? {
            let [a, b, c] = t.map(|i| ids.at(i));
            self.out.push(if down { [a, c, b] } else { [a, b, c] }, part);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }
    /// A loop with every side cut in thirds.
    fn thirds(l: &[(f64, f64)]) -> Vec<Vec2> {
        (0..l.len())
            .flat_map(|i| {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                (0..3).map(move |k| v(a.0, a.1).lerp(v(b.0, b.1), f64::from(k) / 3.0))
            })
            .collect()
    }
    /// The middle third of every side stands back between the heights 1 and 2.
    fn niches(depth: f64) -> impl Fn(usize, usize, usize) -> Cell {
        move |_, i, row| if i % 3 == 1 && row == 1 { Cell { depth, part: 7 } } else { Cell::default() }
    }

    #[test]
    fn windows_stand_back_in_a_closed_wall() {
        let square = thirds(&[(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (0.0, 6.0)]);
        let m = relief(std::slice::from_ref(&square), &[0.0, 1.0, 2.0, 3.0], [3, 4], niches(0.25)).unwrap();
        assert!(m.check().is_manifold(), "{:?}", m.check());
        assert!((m.volume() - (108.0 - 4.0 * 2.0 * 0.25)).abs() < 1e-9, "{}", m.volume());
        // Four panes of two square metres, the floor and the roof.
        let area = |p: u16| m.only_part(p).area();
        assert!((area(7) - 8.0).abs() < 1e-9 && (area(3) - 36.0).abs() < 1e-9 && (area(4) - 36.0).abs() < 1e-9);
        // A door: down to the ground.
        let door = relief(&[square], &[0.0, 1.0, 2.0, 3.0], [3, 4], |_, i, row| Cell { depth: if i == 1 && row < 2 { 0.25 } else { 0.0 }, part: 0 })
            .unwrap();
        assert!(door.check().is_manifold() && (door.volume() - 107.0).abs() < 1e-9);
    }

    #[test]
    fn courtyards_and_concave_corners() {
        let ell = thirds(&[(0.0, 0.0), (9.0, 0.0), (9.0, 3.0), (3.0, 3.0), (3.0, 9.0), (0.0, 9.0)]);
        let m = relief(&[ell], &[0.0, 1.0, 2.0, 3.0], [0, 0], niches(0.3)).unwrap();
        assert!(m.check().is_manifold());
        assert!((m.volume() - (135.0 - 0.3 * 12.0)).abs() < 1e-9, "{}", m.volume());
        let outer = thirds(&[(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)]);
        let court = thirds(&[(3.0, 3.0), (3.0, 6.0), (6.0, 6.0), (6.0, 3.0)]);
        let m = relief(&[outer, court], &[0.0, 1.0, 2.0, 3.0], [0, 0], niches(0.3)).unwrap();
        assert!(m.check().is_manifold());
        assert!((m.volume() - (72.0 * 3.0 - 0.3 * 16.0)).abs() < 1e-9, "{}", m.volume());
    }

    #[test]
    fn niches_that_would_meet_stay_flush() {
        // Half a metre thick: windows 0.3 deep on both sides cannot be.
        let slim = thirds(&[(0.0, 0.0), (9.0, 0.0), (9.0, 0.5), (0.0, 0.5)]);
        let m = relief(&[slim], &[0.0, 1.0, 2.0, 3.0], [0, 0], niches(0.3)).unwrap();
        assert!(m.check().is_manifold() && m.volume() > 9.0 && m.volume() <= 13.5 + 1e-9);
        assert!(m.only_part(7).area() > 6.0, "the glass is still there");
        // A sharp corner with cells up to its tip.
        let wedge = vec![v(0.0, 0.0), v(8.0, 0.0), v(0.0, 1.0)];
        let m = relief(&[wedge], &[0.0, 1.0, 2.0], [0, 0], |_, _, row| Cell { depth: f64::from(row == 1) * 0.4, part: 1 }).unwrap();
        assert!(m.check().is_closed() && m.volume() > 0.0);
    }

    #[test]
    fn hostile_reliefs() {
        let sq = vec![v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)];
        let none = |_: usize, _: usize, _: usize| Cell::default();
        assert!(relief(&[], &[0.0, 1.0], [0, 0], none).is_err());
        assert!(relief(&[vec![v(0.0, 0.0)]], &[0.0, 1.0], [0, 0], none).is_err());
        for rows in [vec![], vec![0.0], vec![1.0, 0.0], vec![0.0, f64::NAN], vec![0.0, 0.0]] {
            assert!(relief(std::slice::from_ref(&sq), &rows, [0, 0], none).is_err());
        }
        assert!(relief(&[vec![v(0.0, 0.0), v(f64::NAN, 0.0), v(1.0, 1.0)]], &[0.0, 1.0], [0, 0], none).is_err());
        // One that crosses itself is refused, whatever its cells are.
        let eight = vec![v(0.0, 0.0), v(2.0, 2.0), v(2.0, 0.0), v(0.0, 2.0)];
        assert!(relief(&[eight], &[0.0, 1.0], [0, 0], none).is_err());
        for d in [f64::NAN, f64::INFINITY, -1.0, 1e300, 0.49] {
            if let Ok(m) =
                relief(std::slice::from_ref(&sq), &[0.0, 1.0, 2.0, 3.0], [0, 0], |_, _, row| Cell { depth: if row == 1 { d } else { 0.0 }, part: 0 })
            {
                assert!(m.check().is_closed() && m.volume() > 0.0, "{d}");
            }
        }
        let many = vec![sq[0]; MAX_OUTLINE_POINTS + 1];
        assert!(relief(&[many], &[0.0, 1.0], [0, 0], none).is_err());
    }
}
