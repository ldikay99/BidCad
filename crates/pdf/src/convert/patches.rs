//! Areas that were painted in pieces: many programs cut an area in triangles before they write it, so that a
//! wall is two of them. Pieces with a whole edge in common are one area.

use std::collections::HashMap;

use bidcad_geom::Vec2;

use super::{Item, Kind, Look, STRIP, shapes};
use crate::plan::{Corner, Ring, Shape};

type Key = (i64, i64);

fn key(p: Vec2) -> Key {
    ((p.x * 500.0).round() as i64, (p.y * 500.0).round() as i64)
}

fn area(r: &Ring) -> f64 {
    r.iter().zip(r.iter().cycle().skip(1)).map(|(a, b)| a.0.cross(b.0)).sum::<f64>() / 2.0
}

/// A triangle or a four-sided piece with straight edges.
fn is_piece(r: &Ring) -> bool {
    (3..=4).contains(&r.len()) && r.iter().all(|c| c.1 == 0.0)
}

/// The corners, counterclockwise.
fn turned(r: &Ring) -> Vec<Vec2> {
    let mut p: Vec<Vec2> = r.iter().map(|c| c.0).collect();
    if area(r) < 0.0 {
        p.reverse();
    }
    p
}

/// Rings that belong together, by their edges. Only groups with a triangle in them count: four-sided pieces side
/// by side are the cells of something.
fn groups(rings: &[Ring]) -> Vec<Vec<usize>> {
    let mut of: Vec<usize> = (0..rings.len()).collect();
    fn root(of: &mut [usize], mut i: usize) -> usize {
        while let Some(up) = of.get(i).copied().filter(|u| *u != i) {
            let above = of.get(up).copied().unwrap_or(up);
            if let Some(o) = of.get_mut(i) {
                *o = above;
            }
            i = above;
        }
        i
    }
    let mut edges: HashMap<(Key, Key), usize> = HashMap::new();
    for (i, r) in rings.iter().enumerate() {
        let p = turned(r);
        for (a, b) in p.iter().zip(p.iter().cycle().skip(1)) {
            if let Some(j) = edges.get(&(key(*b), key(*a))) {
                let (x, y) = (root(&mut of, i), root(&mut of, *j));
                if let Some(o) = of.get_mut(x.max(y)) {
                    *o = x.min(y);
                }
            }
            edges.insert((key(*a), key(*b)), i);
        }
    }
    let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..rings.len() {
        out.entry(root(&mut of, i)).or_default().push(i);
    }
    let mut out: Vec<Vec<usize>> =
        out.into_values().filter(|g| g.len() > 1 && g.iter().filter_map(|i| rings.get(*i)).any(|r| r.len() == 3)).collect();
    out.sort();
    out
}

/// The edge around pieces: what no two of them share.
fn outline(pieces: &[&Ring]) -> Vec<Ring> {
    let mut edges: Vec<(Vec2, Vec2)> = Vec::new();
    let mut open: HashMap<(Key, Key), Vec<usize>> = HashMap::new();
    let mut gone: Vec<bool> = Vec::new();
    for r in pieces {
        let p = turned(r);
        for (a, b) in p.iter().zip(p.iter().cycle().skip(1)) {
            let (k, l) = (key(*a), key(*b));
            if k == l {
                continue;
            }
            if let Some(j) = open.get_mut(&(l, k)).and_then(Vec::pop) {
                if let Some(g) = gone.get_mut(j) {
                    *g = true;
                }
                continue;
            }
            open.entry((k, l)).or_default().push(edges.len());
            edges.push((*a, *b));
            gone.push(false);
        }
    }
    let mut from: HashMap<Key, Vec<usize>> = HashMap::new();
    for (i, (a, _)) in edges.iter().enumerate().filter(|(i, _)| gone.get(*i) == Some(&false)).rev() {
        from.entry(key(*a)).or_default().push(i);
    }
    let mut out = Vec::new();
    for i in 0..edges.len() {
        let mut ring: Ring = Vec::new();
        let mut at = i;
        while gone.get(at) == Some(&false) {
            let Some((a, b)) = edges.get(at).copied() else { break };
            if let Some(g) = gone.get_mut(at) {
                *g = true;
            }
            ring.push(Corner(a, 0.0));
            // Taken out as they are used: many pieces can meet in one corner.
            let here = from.get_mut(&key(b));
            let next = here.and_then(|l| std::iter::from_fn(|| l.pop()).find(|j| gone.get(*j) == Some(&false)));
            let Some(j) = next else { break };
            at = j;
        }
        let ring = shapes::straighten(ring, true);
        if ring.len() > 2 && area(&ring).abs() > 1e-6 {
            out.push(ring);
        }
    }
    out
}

/// The rings of one area without the cuts inside it.
pub(crate) fn whole(rings: Vec<Ring>) -> Vec<Ring> {
    let same = |r: &[Ring]| r.iter().all(|r| area(r) > 0.0) || r.iter().all(|r| area(r) < 0.0) || r.iter().all(|r| r.len() == 3);
    if rings.len() < 2 || !rings.iter().all(is_piece) || !same(&rings) {
        return rings;
    }
    let groups = groups(&rings);
    let mut used = vec![false; rings.len()];
    let mut out = Vec::new();
    for g in &groups {
        out.extend(outline(&g.iter().filter_map(|i| rings.get(*i)).collect::<Vec<_>>()));
        for i in g {
            if let Some(u) = used.get_mut(*i) {
                *u = true;
            }
        }
    }
    out.extend(rings.into_iter().zip(used).filter(|(_, u)| !u).map(|(r, _)| r));
    out
}

/// Joins areas of one color and layer that were painted one piece at a time.
pub(crate) fn join(items: Vec<Item>) -> Vec<Item> {
    let single = |i: &Item| match &i.shape {
        Shape::Fill(r) if i.kind == Kind::Fill && r.len() == 1 => r.first().filter(|r| is_piece(r)).cloned(),
        _ => None,
    };
    let mut pools: HashMap<(u16, Look), (Vec<usize>, Vec<Ring>)> = HashMap::new();
    for (n, i) in items.iter().enumerate() {
        if let Some(r) = single(i) {
            let p = pools.entry((i.layer, i.look)).or_default();
            p.0.push(n);
            p.1.push(r);
        }
    }
    let mut gone = vec![false; items.len()];
    let mut made: Vec<(usize, Item)> = Vec::new();
    for ((layer, look), (from, rings)) in pools {
        for g in groups(&rings) {
            let edge = outline(&g.iter().filter_map(|i| rings.get(*i)).collect::<Vec<_>>());
            let Some(first) = g.first().and_then(|i| from.get(*i)).copied().filter(|_| !edge.is_empty()) else { continue };
            for i in g.iter().filter_map(|i| from.get(*i)) {
                if let Some(u) = gone.get_mut(*i) {
                    *u = true;
                }
            }
            let strip =
                Some(&edge).filter(|e| e.len() == 1).and_then(|e| shapes::thin(e.first()?)).filter(|t| t.2 <= STRIP && t.0.dist(t.1) > 4.0 * t.2);
            made.push((
                first,
                match strip {
                    Some((a, b, wide)) => Item::new(Shape::Line(a, b), Kind::Line, Look { width: (wide * 1000.0).round() as u32, ..look }, layer),
                    None => Item::new(Shape::Fill(edge), Kind::Fill, look, layer),
                },
            ));
        }
    }
    if made.is_empty() {
        return items;
    }
    // In the place of their first piece: what is painted later is over it.
    let mut all: Vec<(usize, Item)> = items.into_iter().enumerate().zip(gone).filter(|(_, g)| !g).map(|(i, _)| i).chain(made).collect();
    all.sort_by_key(|i| i.0);
    all.into_iter().map(|i| i.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(p: &[(f64, f64)]) -> Ring {
        p.iter().map(|p| Corner(Vec2::new(p.0, p.1), 0.0)).collect()
    }

    #[test]
    fn two_triangles_are_a_wall_and_cells_stay() {
        let halves = vec![ring(&[(0.0, 0.0), (100.0, 0.0), (100.0, 8.0)]), ring(&[(0.0, 0.0), (0.0, 8.0), (100.0, 8.0)])];
        let one = whole(halves.clone());
        assert!(one.len() == 1 && one[0].len() == 4 && (area(&one[0]) - 800.0).abs() < 1e-9, "{one:?}");
        let cells = vec![ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (0.0, 8.0)]), ring(&[(10.0, 0.0), (20.0, 0.0), (20.0, 8.0), (10.0, 8.0)])];
        assert_eq!(whole(cells.clone()), cells);
        // Painted one at a time.
        let item = |r: &Ring| Item::new(Shape::Fill(vec![r.clone()]), Kind::Fill, Look::plain([0; 3], 0), 0);
        let i = join(halves.iter().chain(&cells).map(item).collect());
        assert_eq!(i.len(), 3);
        assert!(matches!(&i[0].shape, Shape::Fill(r) if r.len() == 1 && r[0].len() == 4), "{:?}", i[0]);
    }

    #[test]
    fn a_frame_of_triangles_has_a_hole() {
        let (o, i) = ([(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)], [(3.0, 3.0), (6.0, 3.0), (6.0, 6.0), (3.0, 6.0)]);
        let mut t = Vec::new();
        for k in 0..4 {
            let n = (k + 1) % 4;
            t.push(ring(&[o[k], o[n], i[n]]));
            t.push(ring(&[o[k], i[n], i[k]]));
        }
        let edge = whole(t);
        let mut areas: Vec<f64> = edge.iter().map(area).collect();
        areas.sort_by(f64::total_cmp);
        assert_eq!(areas, [-9.0, 81.0], "{edge:?}");
    }
}
