//! The ground around the model: where it is open, and what it is made of.
//!
//! The ground is a level plane at `Scene3d::ground_level`. It must not run through a pool, a light
//! well, a sunken terrace or a basement, so [`openings`] finds the places where the model itself
//! goes below the ground and is open above, and every renderer leaves the plane out there.
//!
//! * **Basins.** A solid that the ground cuts in a ring and whose bottom is seen from above
//!   through that ring: a pool, a light well, a pit. The ring's inner outline is open. A garden
//!   wall is a ring without a bottom and opens nothing.
//! * **Sunken floors.** A flat floor or terrace that lies wholly below the ground.
//! * **Stairs** that go down below the ground: their footprint.
//!
//! Foundations and other solids that are buried stay buried.

use bidcad_doc::{Category3d, Material3d};
use bidcad_geom::{Vec2, Vec3, point_in_polygon, shoelace};
use bidcad_mesh::{Outline, Plane, TriMesh, section};

use crate::{Node, Scene, SceneMesh, library};

/// Every renderer draws the ground this much lower than asked, so that it does not fight with
/// slabs whose top is exactly at the ground level.
pub const GAP: f64 = 0.003;
/// Most openings of a scene, and corners of one.
pub const MAX_OPENINGS: usize = 256;
pub const MAX_CORNERS: usize = 256;

/// Thicker things below the ground are tanks and foundations, not floors.
const FLOOR: f64 = 0.6;
/// Openings smaller than this (square metres) are not worth a hole.
const SMALL: f64 = 0.02;
/// Objects with more triangles are terrain or imported models, not basins.
const MAX_TRIANGLES: usize = 100_000;
/// Points of an object closer than this are one.
const SAME: f64 = 1e-5;

fn level(scene: &Scene) -> f64 {
    let z = scene.settings.ground_level;
    (if z.is_finite() { z } else { 0.0 }) - GAP
}

/// The material of the ground: the scene's own of that name, one of the library, or grass.
pub fn material(scene: &Scene) -> Material3d {
    let name = scene.settings.ground_material.trim();
    let own = scene.materials.iter().find(|m| m.name.eq_ignore_ascii_case(name));
    own.cloned().or_else(|| library::builtin(name)).or_else(|| library::builtin("grass")).unwrap_or_default()
}

/// Where the ground is left out: closed outlines in metres, counter-clockwise, that do not
/// overlap. See the module's description for the rules.
pub fn openings(scene: &Scene) -> Vec<Vec<Vec2>> {
    if !scene.settings.ground {
        return Vec::new();
    }
    let z = level(scene);
    let mut found: Vec<Vec<Vec2>> = Vec::new();
    for n in &scene.nodes {
        if found.len() >= MAX_OPENINGS {
            break;
        }
        let Some(mesh) = usize::try_from(n.mesh).ok().and_then(|i| scene.meshes.get(i)) else { continue };
        let sunken = |low: f64, high: f64| high < z && high - low <= FLOOR;
        match n.category {
            Category3d::Stair => {
                let below: Vec<Vec2> = placed(n, mesh).filter(|p| p.z < z - 0.05).map(|p| p.xy()).collect();
                found.extend(Some(hull(below)).filter(|h| h.len() > 2));
            }
            Category3d::Floor | Category3d::Site | Category3d::Foundation | Category3d::Structure | Category3d::Generic => {
                if mesh.indices.len() / 3 > MAX_TRIANGLES {
                    continue;
                }
                let (low, high) = placed(n, mesh).fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.z), b.max(p.z)));
                if low < z && high >= z {
                    basin(n, mesh, z, &mut found);
                } else if matches!(n.category, Category3d::Floor | Category3d::Site) && sunken(low, high) {
                    let cut = solid(n, mesh).and_then(|m| section(&m, &Plane::horizontal((low + high) / 2.0)).ok());
                    found.extend(cut.into_iter().flatten().map(|s| s.outline.outer().to_vec()));
                }
            }
            _ => {}
        }
    }
    found.retain(|o| o.iter().all(|p| p.is_finite()) && shoelace(o).abs() >= SMALL);
    found.truncate(MAX_OPENINGS);
    let mut out = joined(found);
    out.iter_mut().for_each(|o| {
        thin_out(o);
        if shoelace(o) < 0.0 {
            o.reverse();
        }
    });
    out.retain(|o| o.len() > 2);
    out
}

/// The ground between two corners as counter-clockwise triangles, without the openings.
pub fn plate(openings: &[Vec<Vec2>], lo: Vec2, hi: Vec2) -> (Vec<Vec2>, Vec<[u32; 3]>) {
    let corners = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
    let inside = |o: &&Vec<Vec2>| o.iter().all(|p| p.x > lo.x && p.y > lo.y && p.x < hi.x && p.y < hi.y);
    let holes: Vec<Vec<Vec2>> = openings.iter().filter(inside).cloned().collect();
    let cut = Outline::from_loops(&corners, &holes).and_then(|o| o.triangulate());
    cut.unwrap_or_else(|_| (corners.to_vec(), vec![[0, 1, 2], [0, 2, 3]]))
}

fn placed<'a>(n: &'a Node, m: &'a SceneMesh) -> impl Iterator<Item = Vec3> + 'a {
    m.positions.iter().map(|[x, y, z]| n.transform.apply(Vec3::new(f64::from(*x), f64::from(*y), f64::from(*z))))
}

fn solid(n: &Node, m: &SceneMesh) -> Option<TriMesh> {
    let tris = m.indices.as_chunks::<3>().0.to_vec();
    let mut t = TriMesh::from_triangles(placed(n, m).collect(), tris, 0).ok()?;
    t.weld(SAME).ok()?;
    Some(t)
}

/// The rings the ground cuts out of an object that has a bottom below them.
fn basin(n: &Node, m: &SceneMesh, z: f64, out: &mut Vec<Vec<Vec2>>) {
    // Faces that look up from below the ground: without any there is nothing to see down there.
    let points: Vec<Vec3> = placed(n, m).collect();
    let corner = |i: u32| usize::try_from(i).ok().and_then(|i| points.get(i)).copied();
    let floor: Vec<[Vec3; 3]> = m
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|&[a, b, c]| Some([corner(a)?, corner(b)?, corner(c)?]))
        .filter(|[a, b, c]| (a.z + b.z + c.z) / 3.0 < z - 0.01 && (b.xy() - a.xy()).cross(c.xy() - a.xy()) > 1e-9)
        .collect();
    if floor.is_empty() {
        return;
    }
    let Some(cut) = solid(n, m).and_then(|s| section(&s, &Plane::horizontal(z)).ok()) else { return };
    let rings = cut.iter().flat_map(|s| s.outline.holes());
    out.extend(rings.filter(|h| floor.iter().any(|t| point_in_polygon(h, (t[0].xy() + t[1].xy() + t[2].xy()) / 3.0))).cloned());
}

/// Smallest convex outline around the points, counter-clockwise.
fn hull(mut p: Vec<Vec2>) -> Vec<Vec2> {
    p.retain(|p| p.is_finite());
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup();
    if p.len() < 3 {
        return Vec::new();
    }
    let half = |points: &mut dyn Iterator<Item = &Vec2>| {
        let mut h: Vec<Vec2> = Vec::new();
        for q in points {
            while let [.., a, b] = h.as_slice() {
                if (*b - *a).cross(*q - *b) > 1e-9 {
                    break;
                }
                h.pop();
            }
            h.push(*q);
        }
        h.pop();
        h
    };
    let mut lower = half(&mut p.iter());
    lower.extend(half(&mut p.iter().rev()));
    lower
}

/// Openings that overlap become one.
fn joined(found: Vec<Vec<Vec2>>) -> Vec<Vec<Vec2>> {
    if found.len() < 2 {
        return found;
    }
    let (mut lo, mut hi) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
    for p in found.iter().flatten() {
        (lo, hi) = (Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y)));
    }
    let (lo, hi) = (lo - Vec2::new(1.0, 1.0), hi + Vec2::new(1.0, 1.0));
    match Outline::from_loops(&[lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)], &found) {
        Ok(o) => o.holes().to_vec(),
        Err(_) => found,
    }
}

/// Fewer corners for outlines with very many (round pools need no more than a few dozen).
fn thin_out(o: &mut Vec<Vec2>) {
    let every = o.len().div_ceil(MAX_CORNERS).max(1);
    if every > 1 {
        let mut i = 0;
        o.retain(|_| {
            i += 1;
            (i - 1) % every == 0
        });
    }
}
