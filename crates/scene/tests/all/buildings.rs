//! Buildings by rule: closed walls with their windows, whatever the outline.

use std::collections::BTreeSet;

use bidcad_doc::{Bands3d, Building3d, Front3d, Ground3d, Model3d, Profile3d, Shape3d, Tier3d};
use bidcad_geom::{PolyVertex, Vec2};
use bidcad_mesh::TriMesh;
use bidcad_scene::{BuildOptions, Scene, build, building_plan, solid};

use crate::help::{metres, model, put};

fn outline(v: &[[f64; 3]]) -> Vec<PolyVertex> {
    v.iter().map(|[x, y, b]| PolyVertex::with_bulge(Vec2::new(*x, *y), *b)).collect()
}
/// A building in metres, bare: only walls, windows and roof.
fn bare(o: &[[f64; 3]], floors: u32) -> Building3d {
    Building3d {
        profile: Profile3d { outer: outline(o), holes: Vec::new() },
        tiers: vec![Tier3d { floors, ..Tier3d::default() }],
        ground: Ground3d::Same,
        bands: Bands3d::None,
        parapet: 0.0,
        plant: false,
        bay: 3.0,
        ..Building3d::default()
    }
}
fn object(b: &Building3d) -> Model3d {
    model(Shape3d::Building { rule: Box::new(b.clone()) })
}
fn mesh(b: &Building3d) -> Result<TriMesh, String> {
    solid(&metres(), &object(b))
}
fn scene(b: &Building3d) -> Scene {
    let mut d = metres();
    put(&mut d, object(b));
    build(&d, &BuildOptions::default())
}
/// Triangles of a part of a building with this name or one that begins with it and a point.
fn count(b: &Building3d, part: &str) -> usize {
    let s = scene(b);
    assert_eq!((s.nodes.len(), s.problems.len()), (1, 0), "{:?}", s.problems);
    s.meshes[s.nodes[0].mesh as usize].parts.iter().filter(|p| p.name.split('.').next() == Some(part)).map(|p| p.count as usize / 3).sum()
}

const BLOCK: [[f64; 3]; 4] = [[0.0, 0.0, 0.0], [24.0, 0.0, 0.0], [24.0, 15.0, 0.0], [0.0, 15.0, 0.0]];
/// An L with a round corner outside and a round one inside.
const BENT: [[f64; 3]; 8] = [
    [0.0, 0.0, 0.0],
    [20.0, 0.0, 0.414],
    [28.0, 8.0, 0.0],
    [28.0, 12.0, 0.0],
    [16.0, 12.0, -0.414],
    [12.0, 16.0, 0.0],
    [12.0, 30.0, 0.0],
    [0.0, 30.0, 0.0],
];

#[test]
fn every_wall_is_closed_and_as_big_as_its_outline() {
    for front in [Front3d::Windows, Front3d::Ribbon, Front3d::Curtain, Front3d::Grid] {
        let b = Building3d { front, ..bare(&BLOCK, 6) };
        let m = mesh(&b).unwrap();
        assert!(m.check().is_closed(), "{front:?}");
        let full = 24.0 * 15.0 * (4.5 + 5.0 * 3.4);
        // The windows stand back, the bars are little.
        assert!(m.volume() < full * 1.01 && m.volume() > full * 0.92, "{front:?}: {} of {full}", m.volume());
        let (lo, hi) = m.bounds().unwrap();
        assert!(lo.z.abs() < 1e-9 && (hi.z - 21.5).abs() < 1e-9);
        let bent = mesh(&Building3d { front, ..bare(&BENT, 6) }).unwrap();
        assert!(bent.check().is_closed(), "{front:?}");
    }
}

#[test]
fn windows_follow_the_bays_and_the_seed_lights_them() {
    let b = bare(&BLOCK, 6);
    // 24 and 15 m in bays of 3 m, six storeys, a pane of two triangles each.
    let all = count(&b, "glass");
    assert!((2 * 6 * 2 * (7 + 4)..=2 * 6 * 2 * (8 + 5)).contains(&all), "{all}");
    let half = Building3d { lit: 0.5, ..b.clone() };
    let lit = count(&half, "lit");
    assert_eq!(lit + count(&half, "glass"), all);
    assert!((all / 4..all * 3 / 4).contains(&lit), "{lit} of {all}");
    assert_eq!(count(&Building3d { lit: 1.0, ..b.clone() }, "glass"), 0);
    // The same seed lights the same windows, another one others.
    assert_eq!(mesh(&half), mesh(&half));
    assert_ne!(mesh(&half), mesh(&Building3d { seed: 2.0, ..half.clone() }));
    // Lamps at home, warm and dim.
    let s = scene(&half);
    let kinds: Vec<&str> = s.meshes[0].parts.iter().map(|p| p.name.as_str()).filter(|n| n.starts_with("lit")).collect();
    assert_eq!(kinds, ["lit", "lit.dim"]);
    // A front against a neighbour has none.
    let blind = Building3d { blind: vec![Vec2::new(12.0, 16.0)], ..b.clone() };
    assert!((count(&blind, "glass") as f64) < all as f64 * 0.8);
    let own = Building3d { window_width: 2.0, window_height: 2.2, sill: 0.4, ..b };
    let area = |b: &Building3d| mesh(b).unwrap().only_part(1).area();
    let n = count(&own, "glass") / 2;
    assert!((area(&own) - n as f64 * 4.4).abs() < 1e-6, "{} for {n}", area(&own));
}

/// Cornices, boards and the bars of a curtain wall end at the neighbour and do not go into it.
#[test]
fn nothing_hangs_on_a_wall_against_a_neighbour() {
    for front in [Front3d::Windows, Front3d::Ribbon, Front3d::Curtain, Front3d::Grid] {
        for bands in [Bands3d::Tiers, Bands3d::Floors] {
            let open = Building3d { front, bands, ground: Ground3d::Shops, names: " | ".into(), awnings: 0.0, ..bare(&BLOCK, 6) };
            let blind = Building3d { blind: vec![Vec2::new(12.0, 16.0)], ..open.clone() };
            let (a, b) = (mesh(&open).unwrap(), mesh(&blind).unwrap());
            let ((_, free), (lo, hi)) = (a.bounds().unwrap(), b.bounds().unwrap());
            assert!(free.y > 15.2 && hi.y < 15.0 + 1e-6, "{front:?} {bands:?}: {} and {}", free.y, hi.y);
            // The other three sides keep theirs, up to the corner.
            assert!(lo.y < -0.2 && lo.x < -0.2 && hi.x > 24.2, "{front:?} {bands:?}: {lo:?} {hi:?}");
            assert!(b.points.iter().any(|p| p.x < -0.2 && p.y > 14.9), "{front:?} {bands:?}");
            assert!(b.check().is_closed(), "{front:?} {bands:?}");
        }
    }
}

#[test]
fn every_window_says_which_room_is_behind_it() {
    let room = f64::from(bidcad_doc::ROOM);
    for (front, simple) in [(Front3d::Windows, false), (Front3d::Curtain, false), (Front3d::Grid, true)] {
        let bent = Profile3d { outer: outline(&BENT), holes: Vec::new() };
        let b = Building3d { profile: bent, front, simple, lit: 0.4, ground: Ground3d::Shops, ..bare(&BLOCK, 5) };
        let s = scene(&b);
        let m = &s.meshes[s.nodes[0].mesh as usize];
        let (mut squares, mut uses, mut bays) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        let panes = |n: &str| n.starts_with("lit") || n == "glass" || n == "shops";
        for p in m.parts.iter().filter(|p| panes(&p.name)) {
            let shop = p.name.ends_with("shops");
            for t in m.indices[p.start as usize..(p.start + p.count) as usize].chunks(3) {
                let uv = |i: &u32| m.uvs[*i as usize].map(|v| f64::from(v) / room);
                let of = uv(&t[0]).map(f64::floor);
                let [x, y] = of.map(|v| v as i32);
                let coded = (0..256).contains(&x) && (bidcad_doc::ROOM_CODED..bidcad_doc::ROOM_CODED + 256).contains(&y);
                assert!(coded, "{x}, {y}");
                assert_eq!(y & 3 == 3, shop, "shops are on the ground floor: {x}, {y} of {}", p.name);
                for i in t {
                    assert_eq!(uv(i).map(f64::floor), of, "a window lies in one square");
                    // As high in the square as over the floor of the storey.
                    let (z, up) = (f64::from(m.positions[*i as usize][2]), uv(i)[1] - of[1]);
                    let high = if shop { b.ground_height } else { b.floor_height };
                    let over = if shop { z } else { (z - b.ground_height) % high };
                    let off = (over / high - up).abs();
                    assert!(off < 2e-3 || off > 0.998, "{front:?}: {z} is {up} up in its square of {high}");
                }
                squares.insert((x, y));
                if !shop {
                    uses.insert(y & 3);
                    bays.insert(x & 7);
                }
            }
        }
        assert_eq!(uses.len(), 1, "{front:?}: a tier has one use, not {uses:?}");
        // Rooms with one window and with two; offices have some with three.
        let most = if front == Front3d::Curtain { 6 } else { 3 };
        assert!(squares.len() > 50 && bays == (0..most).collect(), "{front:?}: {} rooms and {bays:?}", squares.len());
        // Windows of one room are lit together, so a room has one kind of glass.
        assert!(s.materials.iter().filter(|m| !m.layers.is_empty()).count() >= 3);
    }
}

#[test]
fn tiers_shops_bands_and_what_stands_on_the_roof() {
    let full = Building3d {
        tiers: vec![
            Tier3d { floors: 4, ..Tier3d::default() },
            Tier3d { floors: 5, inset: 3.0, front: Some(Front3d::Curtain), ..Tier3d::default() },
            Tier3d { floors: 1, outline: Some(outline(&[[5.0, 7.0, 1.0], [19.0, 7.0, 1.0]])), ..Tier3d::default() },
        ],
        ground: Ground3d::Shops,
        bands: Bands3d::Floors,
        parapet: 1.0,
        plant: true,
        lit: 0.3,
        awnings: 0.5,
        ..bare(&BLOCK, 1)
    };
    let s = scene(&full);
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    let names: Vec<&str> = s.meshes[s.nodes[0].mesh as usize].parts.iter().map(|p| p.name.as_str()).collect();
    for part in ["wall", "glass", "lit", "frames", "shops", "fascia", "signs", "awnings", "bands", "parapet", "roof", "plant"] {
        assert_eq!(names.iter().filter(|n| **n == part).count(), 1, "{part} in {names:?}");
    }
    assert!(mesh(&full).unwrap().check().is_closed());
    // A tank of water stands on a wide roof; the small round one above has room for the head of the stair only.
    assert_eq!(count(&full, "tanks"), 0);
    assert!(count(&Building3d { plant: true, ..bare(&BLOCK, 3) }, "tanks") > 0);
    let plan = building_plan(&full, 1.0).unwrap();
    assert_eq!(plan.len(), 3);
    assert!(plan[2].len() > 20, "the last tier is round");
    // The bent outline splits when it stands back far enough, and each piece goes on.
    let split =
        Building3d { tiers: vec![Tier3d { floors: 2, ..Tier3d::default() }, Tier3d { floors: 2, inset: 4.5, ..Tier3d::default() }], ..full.clone() };
    let ring = Building3d { profile: Profile3d { outer: outline(&BENT), holes: Vec::new() }, ..split };
    assert!(mesh(&ring).unwrap().check().is_closed());
}

#[test]
fn every_little_thing_is_a_solid_of_its_own() {
    // Awnings, signs, blocks under the cornice, the tank: each part closed and the right way out.
    let b = Building3d { ground: Ground3d::Shops, bands: Bands3d::Tiers, parapet: 1.0, plant: true, awnings: 1.0, bay: 0.0, ..bare(&BENT, 5) };
    let m = mesh(&b).unwrap();
    for part in 5..17 {
        let one = m.only_part(part);
        // Glass, shops and roof are faces of the walls; the others stand alone. Letters have dark sides.
        if ![5, 6, 8, 9, 14].contains(&part) && !one.is_empty() {
            assert!(one.check().is_closed() && one.volume() > 0.0, "part {part}: {}", one.volume());
        }
    }
    let mut signs = m.clone();
    signs.part.iter_mut().for_each(|p| *p = if [5, 8, 9, 18].contains(p) { 99 } else { *p });
    let signs = signs.only_part(99);
    assert!(signs.check().is_closed() && signs.volume() > 0.0);
    // An awning is a cloth of 5 cm that hangs 1.3 m before the shop.
    let cloth: f64 = [10, 11].iter().map(|p| m.only_part(*p).volume()).sum();
    assert!(cloth > 0.0);
}

#[test]
fn shops_have_their_names_over_them() {
    let b = |seed: u32| Building3d { ground: Ground3d::Shops, bay: 0.0, seed: seed.into(), ..bare(&BLOCK, 5) };
    let names = |b: &Building3d| {
        let m = mesh(b).unwrap();
        // The faces of letters look away from the wall, or along it on the small signs across the pavement.
        let one = m.only_part(18);
        (one.tris.len(), one.bounds())
    };
    let all: Vec<_> = (1..7).map(|s| names(&b(s))).collect();
    assert!(all.iter().all(|(n, _)| *n < 6_000));
    assert!(all.iter().filter(|(n, _)| *n > 40).count() > 3, "most rows of shops have white letters");
    for (lo, hi) in all.iter().filter_map(|(_, b)| *b) {
        assert!(lo.z > 2.2 && hi.z < 4.6, "over the heads and under the storeys: {} to {}", lo.z, hi.z);
        assert!(lo.x > -1.1 && hi.x < 25.1 && lo.y > -1.1 && hi.y < 16.1, "before the wall");
    }
    assert_eq!(names(&b(3)), names(&b(3)), "the same seed gives the same names");
    assert_eq!(names(&Building3d { simple: true, ..b(3) }).0, 0);
    // Names of one's own, a shop without a sign, letters no font has, and nothing at all.
    for own in ["A | B | | \u{1F98A}", "|||||||||||||||||||||||||||||||||||", " ", "\u{0}|\n|x", "\u{200B}|\u{FEFF}|\u{E000}"] {
        assert!(mesh(&Building3d { names: own.into(), ..b(3) }).is_ok(), "{own:?}");
    }
    let none = Building3d { names: "|".repeat(200), ..b(3) };
    assert_eq!(mesh(&none).unwrap().only_part(18).tris.len(), 0);
    assert_eq!(names(&Building3d { ground: Ground3d::Blind, ..b(3) }).0, 0);
}

#[test]
fn old_houses_have_sills_coolers_and_fire_escapes() {
    let b = |age: f64, floors: u32| Building3d { ground: Ground3d::Shops, bands: Bands3d::Tiers, bay: 0.0, age, seed: 3.0, ..bare(&BLOCK, floors) };
    let volume = |b: &Building3d, part: u16| {
        let one = mesh(b).unwrap().only_part(part);
        assert!(one.is_empty() || one.check().is_closed(), "part {part}");
        one.volume()
    };
    assert_eq!((volume(&b(0.0, 6), 19), volume(&b(0.0, 6), 20)), (0.0, 0.0), "a new house has neither");
    assert!(volume(&b(0.4, 6), 19) + volume(&Building3d { seed: 4.0, ..b(0.4, 6) }, 19) > 0.0);
    assert_eq!(volume(&b(0.4, 6), 20), 0.0);
    let old = b(1.0, 6);
    assert!(volume(&old, 20) > 0.0);
    // They hang free: over the heads, and at most a metre before the wall.
    let (lo, hi) = mesh(&old).unwrap().only_part(20).bounds().unwrap();
    assert!(lo.z > 2.3 && hi.z < 4.5 + 5.0 * 3.4 && lo.x > -1.0 && hi.x < 25.0 && lo.y > -1.0 && hi.y < 16.0, "{lo:?} {hi:?}");
    // Towers and buildings far away have none.
    assert_eq!(volume(&b(1.0, 14), 20), 0.0);
    assert_eq!(volume(&Building3d { simple: true, ..old.clone() }, 20), 0.0);
    for age in [f64::NAN, f64::INFINITY, -3.0, 9.0] {
        assert!(mesh(&b(age, 4)).is_ok());
    }
    assert!(mesh(&old).unwrap().tris.len() < 40_000);
}

#[test]
fn far_away_a_building_is_light() {
    let full = Building3d { ground: Ground3d::Shops, bands: Bands3d::Tiers, parapet: 1.0, plant: true, lit: 0.3, bay: 0.0, ..bare(&BLOCK, 12) };
    let all = |b: &Building3d| mesh(b).unwrap().tris.len();
    for front in [Front3d::Windows, Front3d::Ribbon, Front3d::Curtain, Front3d::Grid] {
        let near = Building3d { front, ..full.clone() };
        let far = Building3d { simple: true, ..near.clone() };
        let (n, f) = (all(&near), all(&far));
        assert!(n < 25_000 && f < 3_500 && f < n, "{front:?}: {n} and {f}");
        // A curtain wall has little to leave out: it is flat, and light when near too.
        assert!(front == Front3d::Curtain || f * 2 < n, "{front:?}: {n} and {f}");
        assert!(mesh(&far).unwrap().check().is_closed());
        // As many windows with light, near and far. Without shops: their doors are faces of their own when near.
        let lit = |b: &Building3d| count(&Building3d { ground: Ground3d::Same, ..b.clone() }, "lit");
        assert!(lit(&near) > 0);
        assert_eq!(lit(&near), lit(&far), "{front:?}");
    }
}

#[test]
fn courtyards_have_windows_too() {
    let hole = outline(&[[8.0, 5.0, 0.0], [16.0, 5.0, 0.0], [16.0, 10.0, 0.0], [8.0, 10.0, 0.0]]);
    let b = bare(&BLOCK, 3);
    let with = Building3d { profile: Profile3d { holes: vec![hole], ..b.profile.clone() }, ..b.clone() };
    assert!(count(&with, "glass") > count(&b, "glass"));
    let m = mesh(&with).unwrap();
    assert!(m.check().is_closed() && m.volume() < mesh(&b).unwrap().volume());
}

#[test]
fn outlines_no_building_can_have() {
    let b = bare(&BLOCK, 3);
    // Set back until nothing is left; no storeys; too many; a line; one that crosses itself is put in order or refused.
    let gone =
        Building3d { tiers: vec![Tier3d { floors: 2, ..Tier3d::default() }, Tier3d { floors: 1, inset: 9.0, ..Tier3d::default() }], ..b.clone() };
    assert!(mesh(&gone).unwrap_err().contains("tier 2"));
    for floors in [0, 100_000, u32::MAX] {
        assert!(mesh(&bare(&BLOCK, floors)).is_err());
    }
    assert!(mesh(&bare(&[[0.0, 0.0, 0.0], [9.0, 0.0, 0.0]], 3)).is_err());
    let eight = mesh(&bare(&[[0.0, 0.0, 0.0], [20.0, 20.0, 0.0], [20.0, 0.0, 0.0], [0.0, 20.0, 0.0]], 3));
    assert!(eight.is_err() || eight.unwrap().check().is_closed());
    assert!(
        mesh(&Building3d { bay: 0.41, ..bare(&[[0.0, 0.0, 0.0], [900.0, 0.0, 0.0], [900.0, 900.0, 0.0], [0.0, 900.0, 0.0]], 390) })
            .unwrap_err()
            .contains("windows")
    );
    for v in [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e-300, 1e300] {
        for change in 0..12 {
            let mut b = Building3d { lit: 0.5, ..b.clone() };
            match change {
                0 => b.floor_height = v,
                1 => b.ground_height = v,
                2 => b.bay = v,
                3 => b.window_width = v,
                4 => b.window_height = v,
                5 => b.sill = v,
                6 => b.parapet = v,
                7 => b.lit = v,
                8 => b.seed = v,
                9 => b.tiers[0].inset = v,
                10 => (b.awnings, b.ground) = (v, Ground3d::Shops),
                _ => b.blind = vec![Vec2::new(v, v)],
            }
            if let Ok(m) = mesh(&b) {
                assert!(m.check().is_closed() && m.volume() > 0.0, "{change} {v}");
            }
        }
    }
}

#[test]
fn odd_outlines_never_cross_themselves() {
    // Outlines in polar form with bends: concave, thin, with needles.
    for seed in 0..24u32 {
        let r = |i: u32| {
            let x = (seed * 7919 + i * 104_729 + 13).wrapping_mul(2_654_435_761);
            f64::from(x >> 8) / f64::from(u32::MAX >> 8)
        };
        let n = 4 + seed % 6;
        let v: Vec<[f64; 3]> = (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / f64::from(n);
                let l = 6.0 + r(i) * 18.0;
                [a.cos() * l, a.sin() * l, if r(i + 50) > 0.6 { r(i + 90) * 0.8 - 0.3 } else { 0.0 }]
            })
            .collect();
        for front in [Front3d::Windows, Front3d::Curtain, Front3d::Grid] {
            let b = Building3d {
                front,
                bands: Bands3d::Floors,
                parapet: 1.0,
                ground: Ground3d::Shops,
                plant: true,
                tiers: vec![Tier3d { floors: 2, ..Tier3d::default() }, Tier3d { floors: 1, inset: 1.5 + r(200) * 2.0, ..Tier3d::default() }],
                ..bare(&v, 1)
            };
            match mesh(&b) {
                Ok(m) => assert!(m.check().is_closed() && m.volume() > 0.0, "{seed} {front:?}"),
                Err(e) => assert!(e.contains("tier 2") || e.contains("outline"), "{seed}: {e}"),
            }
        }
    }
}
