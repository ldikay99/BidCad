use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::LightKind;
use bidcad_geom::Vec3;

use super::build::{Args, draft, space};
use super::kit::Span;
use super::*;
use crate::library;
use crate::moving::{MoverKind, Tie};

/// Parts of open surfaces.
const LEAVES: [&str; 3] = ["leaves", "leaves.dark", "leaves.dry"];
const CEILING: [&str; 9] = [
    "lamp.downlight",
    "lamp.pendant",
    "lamp.chandelier",
    "lamp.linear",
    "lamp.ceiling",
    "diffuser.supply",
    "grille.return",
    "fan.exhaust",
    "smoke.alarm",
];

fn params(list: &[(&str, f64)]) -> BTreeMap<String, f64> {
    list.iter().map(|(n, v)| ((*n).to_string(), *v)).collect()
}

/// The defaults of a component with its sizes multiplied.
fn sized(c: &Component, by: [f64; 3]) -> BTreeMap<String, f64> {
    params(&["w", "d", "h"].iter().zip(by).map(|(n, k)| (*n, c.default(n).unwrap() * k)).collect::<Vec<_>>())
}

fn make(id: &str, list: &[(&str, f64)]) -> Built {
    build(id, &params(list)).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn span(points: impl Iterator<Item = Vec3>) -> [Span; 3] {
    points.fold([[f64::MAX, f64::MIN]; 3], |b, p| {
        let p = [p.x, p.y, p.z];
        std::array::from_fn(|a| [b[a][0].min(p[a]), b[a][1].max(p[a])])
    })
}

fn bounds(b: &Built) -> [Span; 3] {
    span(b.parts.iter().flat_map(|p| p.mesh.points.iter().copied()))
}

/// Bounds of the parts whose names start with `name`.
fn part(b: &Built, name: &str) -> [Span; 3] {
    let found: Vec<Vec3> = b.parts.iter().filter(|p| p.name.starts_with(name)).flat_map(|p| p.mesh.points.iter().copied()).collect();
    assert!(!found.is_empty(), "no part {name} among {:?}", b.parts.iter().map(|p| p.name).collect::<Vec<_>>());
    span(found.into_iter())
}

fn middle(s: Span) -> f64 {
    (s[0] + s[1]) * 0.5
}

fn triangles(b: &Built) -> usize {
    b.parts.iter().map(|p| p.mesh.tris.len()).sum()
}

/// What has to hold for every object of any size.
fn sound(what: &str, b: &Built, space: [Span; 3]) {
    assert!(!b.parts.is_empty(), "{what} is empty");
    let mut names = BTreeSet::new();
    for p in &b.parts {
        assert!(names.insert((p.name, p.piece)), "{what} has two parts {}", p.name);
        assert!(p.piece.is_none_or(|i| i < b.pieces.len()), "{what}: {} belongs to no piece", p.name);
        assert!(p.name.chars().all(|c| c.is_ascii_lowercase() || c == '.'), "{what}: {}", p.name);
        assert!(library::builtin(p.material).is_some(), "{what}: no material {}", p.material);
        assert!(p.mesh.points.iter().all(|p| p.is_finite()), "{what}: {} is not finite", p.name);
        p.mesh.validate().unwrap_or_else(|e| panic!("{what}: {}: {e}", p.name));
        if !LEAVES.contains(&p.name) {
            let c = p.mesh.check();
            assert!(c.is_closed(), "{what}: {} is not closed: {c:?}", p.name);
            assert!(p.mesh.volume() > 0.0, "{what}: {} is inside out", p.name);
        }
    }
    for (a, (s, b)) in space.iter().zip(bounds(b)).enumerate() {
        assert!(b[0] >= s[0] - 1e-6 && b[1] <= s[1] + 1e-6, "{what}: {} reaches {b:?}, not within {s:?}", ["x", "y", "z"][a]);
    }
    for p in &b.pieces {
        assert!(!p.steps.is_empty() && p.steps.iter().all(|s| (s.mover as usize) < b.movers.len()), "{what}: {p:?}");
        assert!(p.place.m.iter().flatten().all(|x| x.is_finite()), "{what}: {p:?}");
    }
    assert!(b.movers.iter().all(|m| (0.0..=1.0).contains(&m.share)), "{what}: {:?}", b.movers);
    for l in &b.lights {
        assert!(l.transform.m.iter().flatten().all(|x| x.is_finite()) && l.power > 0.0 && l.size.iter().all(|s| *s > 0.0), "{what}: {l:?}");
    }
}

#[test]
fn ids_are_unique_and_every_component_has_a_size() {
    let mut seen = BTreeSet::new();
    for c in catalogue() {
        assert!(seen.insert(c.id), "{} is listed twice", c.id);
        assert!(["w", "d", "h"].iter().all(|p| c.default(p).is_some_and(|v| v > 0.0)), "{} lacks a size", c.id);
    }
    assert_eq!(find("chair.dining").map(|c| c.name), Some("Dining chair"));
}

#[test]
fn every_component_is_sound_at_its_usual_size() {
    let (mut total, mut wrong) = (0, Vec::new());
    let mut need = |ok: bool, what: String| {
        if !ok {
            wrong.push(what);
        }
    };
    for c in catalogue() {
        let b = make(c.id, &[]);
        let a = Args::read(c, &BTreeMap::new()).unwrap();
        let s = space(c.id, &a);
        sound(c.id, &b, s);
        // Little had to be squeezed into the size asked for: the feet of slanting legs, handles.
        if c.group != "vegetation" && c.id != "plant.indoor" {
            let raw = draft(c, &a).bounds().unwrap();
            for (axis, (s, r)) in s.iter().zip(raw).enumerate() {
                let most = (0.04 * (s[1] - s[0])).clamp(0.003, 0.03);
                need(r[0] >= s[0] - most && r[1] <= s[1] + most, format!("{}: axis {axis} is drawn from {r:?}, meant for {s:?}", c.id));
            }
        }
        // The size asked for is the size it has.
        let got = bounds(&b);
        for (axis, (size, got)) in [a.w, a.d, a.h].into_iter().zip(got).enumerate() {
            need(got[1] - got[0] > size * 0.85, format!("{}: {} of {size} along axis {axis}", c.id, got[1] - got[0]));
        }
        // On the floor, or up at the ceiling.
        let (low, high) = (got[2][0], got[2][1]);
        if CEILING.contains(&c.id) {
            need(high.abs() < 1e-3 && low < 0.0, format!("{} hangs from {high}", c.id));
        } else if matches!(c.id, "kitchen.sink" | "cooktop.gas" | "cooktop.electric") {
            need(low < 0.0 && high > 0.0, format!("{} is not let in: {low} to {high}", c.id));
        } else if c.id == "vanity" {
            need(low > 0.2, format!("{} does not hang free: {low}", c.id));
        } else if c.id != "pool" {
            // The hem of a curtain is just off the floor.
            need((-1e-3..0.0121).contains(&low), format!("{} stands at {low}", c.id));
        }
        let most = match c.id {
            "car" | "car.taxi" => 20_000,
            "car.van" | "bus.city" => 12_000,
            "cabinet.display" => 14_000,
            "sofa" | "sofa.corner" | "sofa.outdoor" | "bed.double" | "bed.single" | "hedge" | "bookcase" => 15_000,
            "tree" | "tree.conifer" | "tree.palm" => 40_000,
            "set.dining" | "set.outdoor" | "table.meeting" => 6_000 * 9,
            _ if c.category == Category3d::Appliance => 5_000,
            _ => 6_000,
        };
        need(triangles(&b) <= most, format!("{} has {} triangles", c.id, triangles(&b)));
        total += triangles(&b);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(total < 500_000, "{total} triangles");
}

#[test]
fn components_adapt_to_every_size() {
    let sizes =
        [[0.25; 3], [0.5; 3], [2.0; 3], [6.0, 0.25, 1.0], [0.25, 6.0, 0.25], [1.0, 0.25, 6.0], [0.25, 1.0, 6.0], [6.0, 6.0, 0.25], [1.4, 1.2, 1.1]];
    for c in catalogue() {
        for by in sizes {
            let p = sized(c, by);
            let b = build(c.id, &p).unwrap_or_else(|e| panic!("{} x {by:?}: {e}", c.id));
            sound(&format!("{} x {by:?}", c.id), &b, space(c.id, &Args::read(c, &p).unwrap()));
        }
    }
}

#[test]
fn components_take_any_mixture_of_parameters() {
    let mut rng = super::kit::Rng::new(11.0);
    for c in catalogue() {
        for _ in 0..8 {
            let mut p = BTreeMap::new();
            for (name, default) in c.params {
                let v = match *name {
                    "w" | "d" | "h" => default * rng.f(0.25f64.ln(), 6f64.ln()).exp().clamp(0.25, 6.0),
                    "chaise" => default * rng.f(0.25, 3.0),
                    "sink_x" => p["w"] * rng.f(-0.5, 0.5),
                    "mirror_h" | "frame" => rng.f(0.0, 1.0),
                    "seats" => rng.f(0.0, 41.0).floor().min(super::dining::most_seats(p["w"], p["d"]) as f64),
                    "basins" => rng.f(0.0, 7.0).floor().min(6.0),
                    "power" => rng.f(0.0, 200.0),
                    "seed" => rng.f(-1e6, 1e6),
                    name => rng.f(0.0, c.choices(name).len().max(2) as f64).floor(),
                };
                p.insert((*name).to_string(), v);
            }
            let b = build(c.id, &p).unwrap_or_else(|e| panic!("{} {p:?}: {e}", c.id));
            sound(&format!("{} {p:?}", c.id), &b, space(c.id, &Args::read(c, &p).unwrap()));
        }
    }
}

#[test]
fn components_adapt_by_adding_modules() {
    let solids =
        |id: &str, name: &str, list: &[(&str, f64)]| make(id, list).parts.iter().filter(|p| p.name == name).map(|p| p.mesh.tris.len()).sum::<usize>();
    for (id, name) in [
        ("wardrobe", "doors"),
        ("cabinet.base", "doors"),
        ("cabinet.wall", "handles"),
        ("sofa", "seat"),
        ("shelf.steel", "shelves"),
        ("pergola", "beams"),
        ("sofa.outdoor", "seat"),
    ] {
        let w = find(id).unwrap().default("w").unwrap();
        let (usual, wide) = (solids(id, name, &[]), solids(id, name, &[("w", w * 3.0)]));
        if id == "shelf.steel" {
            assert!(solids(id, name, &[("h", 5.0)]) > usual, "{id}");
        } else {
            assert!(wide >= usual * 2, "{id}: {usual} triangles of {name}, {wide} at three times the width");
        }
    }
    let seats = |id: &str, n: f64| triangles(&make(id, &[("seats", n)]));
    for id in ["set.dining", "set.outdoor", "table.meeting"] {
        let bare = seats(id, 0.0);
        let chair = seats(id, 1.0) - bare;
        assert!(chair > 0 && seats(id, 6.0) == bare + 6 * chair, "{id}");
    }
    let two = make("vanity", &[("w", 1.6), ("basins", 2.0)]);
    assert!(triangles(&two) > triangles(&make("vanity", &[("w", 1.6), ("basins", 1.0)])));
    let long = part(&make("sofa.corner", &[("chaise", 2.4)]), "seat");
    let short = part(&make("sofa.corner", &[("chaise", 1.4)]), "seat");
    assert!(long[1][1] > short[1][1] + 0.9, "{long:?} {short:?}");
    for id in ["cabinet.base", "kitchen.island"] {
        assert!(make(id, &[("sink", 1.0)]).parts.iter().any(|p| p.name == "tap"), "{id}");
        assert!(make(id, &[]).parts.iter().all(|p| p.name != "tap"), "{id}");
    }
}

/// What the plan recogniser relies on.
#[test]
fn components_keep_the_conventions_of_plans() {
    // The chaise is on the -X side, or on the other with `mirror`.
    let ahead = |list: &[(&str, f64)]| {
        let b = make("sofa.corner", list);
        let x: Vec<f64> = b.parts.iter().filter(|p| p.name == "seat").flat_map(|p| &p.mesh.points).filter(|p| p.y > 1.2).map(|p| p.x).collect();
        (x.iter().copied().fold(f64::MAX, f64::min), x.iter().copied().fold(f64::MIN, f64::max))
    };
    let (usual, mirrored) = (ahead(&[]), ahead(&[("mirror", 1.0)]));
    assert!(usual.1 < 0.0 && mirrored.0 > 0.0, "{usual:?} {mirrored:?}");
    assert_eq!(bounds(&make("sofa.corner", &[("mirror", 1.0), ("chaise", 2.0)]))[1][1], 2.0);
    // Tables have the size asked for, chairs stand around them.
    for id in ["set.dining", "set.outdoor", "table.meeting"] {
        for (w, d) in [(0.9, 1.8), (2.2, 1.0)] {
            let b = make(id, &[("w", w), ("d", d), ("seats", 6.0)]);
            let top = part(&b, "top");
            assert!((top[0][1] - top[0][0] - w).abs() < 1e-6 && (top[1][1] - top[1][0] - d).abs() < 1e-6, "{id}: {top:?}");
            let all = bounds(&b);
            assert!(all[0][0] >= -w * 0.5 - 0.65 && all[1][0] >= -0.65 && all[1][1] <= d + 0.65, "{id}: {all:?}");
        }
    }
    // Sink and cooktops: rim and grates on the worktop, bowls and bodies under it.
    let sink = make("kitchen.sink", &[]);
    let (basin, tap) = (part(&sink, "basin")[2], part(&sink, "tap")[2]);
    assert!((basin[0] + 0.198).abs() < 5e-3 && basin[1] > 0.0 && basin[1] < 0.005 && tap[0] >= 0.0, "{basin:?} {tap:?}");
    for id in ["cooktop.gas", "cooktop.electric"] {
        let body = part(&make(id, &[]), "body")[2];
        assert!(body[0] < 0.0 && body[1] > 0.0, "{id}: {body:?}");
    }
    assert!(part(&make("cooktop.gas", &[]), "grate")[2][0] > 0.0);
    // The sink of a cabinet is where it is asked for, and within the cabinet.
    for (x, at) in [(-0.7, -0.7), (0.4, 0.4), (1.2, 0.8)] {
        let b = make("cabinet.base", &[("sink", 1.0), ("sink_x", x)]);
        assert!((middle(part(&b, "basin")[0]) - at).abs() < 1e-6, "{x}: {:?}", part(&b, "basin"));
    }
    // The working side of an island is its front.
    let island = make("kitchen.island", &[]);
    assert!(part(&island, "doors")[1][0] > 0.9 && part(&island, "handles")[1][0] > 0.9);
}

/// The door of a shower turns out into the room, or slides within the shower's own size.
#[test]
fn a_shower_door_turns_or_slides() {
    for (w, d) in [(0.8, 0.8), (1.0, 0.97), (1.5, 0.85)] {
        // Parts are given where they are when it is closed: moved here as far as they go.
        let at = |doors: f64, share: f64, name: &str| {
            let b = make("shower", &[("w", w), ("d", d), ("doors", doors), ("open", share)]);
            let points = b.parts.iter().filter(|p| p.name.starts_with(name)).flat_map(|p| {
                let by = p.piece.map(|i| &b.pieces[i]).map(|piece| {
                    let to = crate::moving::chain(&piece.steps, &vec![share; b.movers.len()]);
                    piece.place.mul(&to).mul(&crate::build::mat::inverse(&piece.place).unwrap())
                });
                p.mesh.points.iter().map(move |q| by.as_ref().map_or(*q, |m| m.apply(*q))).collect::<Vec<_>>()
            });
            span(points)
        };
        let (shut, open) = (at(1.0, 0.0, ""), at(1.0, 1.0, ""));
        for a in 0..2 {
            assert!((shut[a][0] - open[a][0]).abs() < 0.02 && (shut[a][1] - open[a][1]).abs() < 0.02, "{shut:?} {open:?}");
        }
        assert!(at(0.0, 1.0, "")[1][1] > d + 0.3, "{:?}", at(0.0, 1.0, ""));
        // Shut, its handle is at the free edge; open, nothing of it is left on the way in.
        let (shut, open) = (at(1.0, 0.0, "handles")[0], at(1.0, 1.0, "handles")[0]);
        assert!(shut[0] > 0.2 * w && open[1] < 0.02, "{shut:?} {open:?}");
    }
}

/// Parts that belong at the back or at the front, and those that belong at the top.
#[test]
fn components_face_forward() {
    let back = [
        ("bed.double", "headboard"),
        ("bed.single", "headboard"),
        ("sofa", "back"),
        ("sofa.corner", "back"),
        ("chair.dining", "back"),
        ("stool.bar", "back"),
        ("chair.office", "back"),
        ("tv.unit", "screen"),
        ("fireplace", "firebox"),
        ("basin", "tap"),
        ("vanity", "tap"),
        ("bidet", "tap"),
        ("vanity", "mirror"),
        ("kitchen.sink", "tap"),
        ("sink.laundry", "tap"),
        ("cabinet.base", "tap"),
        ("shower", "tap"),
        ("bathtub.builtin", "tap"),
        ("sofa.outdoor", "back"),
        ("bench.outdoor", "back"),
        ("bin", "wheels"),
        ("car", "lamps.rear"),
        ("car.taxi", "lamps.rear"),
        ("car.van", "lamps.rear"),
        ("bus.city", "lamps.rear"),
        ("bench.street", "back"),
        ("signal.traffic", "pole"),
        ("signal.pedestrian", "pole"),
        ("bicycle", "lamps.rear"),
        ("bicycle", "saddle"),
    ];
    let front = [
        ("nightstand", "handles"),
        ("wardrobe", "handles"),
        ("wardrobe", "doors"),
        ("dresser", "handles"),
        ("sideboard", "doors"),
        ("piano", "keys"),
        ("desk", "handles"),
        ("filing.cabinet", "handles"),
        ("cabinet.base", "handles"),
        ("cabinet.wall", "handles"),
        ("cabinet.tall", "handles"),
        ("kitchen.island", "handles"),
        ("oven", "handles"),
        ("range", "handles"),
        ("refrigerator", "handles"),
        ("dishwasher", "handles"),
        ("microwave", "doors"),
        ("cooktop.gas", "knobs"),
        ("range", "knobs"),
        ("vanity", "doors"),
        ("washer", "doors"),
        ("dryer", "doors"),
        ("washer", "knobs"),
        ("sink.laundry", "handles"),
        ("water.heater", "glass"),
        ("water.heater.tank", "controls"),
        ("furnace", "handles"),
        ("condenser", "fan"),
        ("panel.electrical", "handles"),
        ("meter.gas", "panel"),
        ("meter.electric", "glass"),
        ("receptacle", "body"),
        ("switch", "body"),
        ("lamp.wall", "shade"),
        ("lamp.wall.outdoor", "bulb"),
        ("lamp.street", "bulb"),
        ("lamp.street.tall", "bulb"),
        ("car.taxi", "lamps"),
        ("car.van", "lamps"),
        ("bus.city", "lamps"),
        ("bus.city", "display"),
        ("signal.traffic", "light.red"),
        ("signal.pedestrian", "light.green"),
        ("food.cart", "board"),
        ("kiosk", "counter"),
        ("person.phone", "phone"),
        ("grill", "knobs"),
        ("grill", "doors"),
        ("painting", "art.sun"),
        ("picture", "picture"),
        ("bin", "lid"),
        ("mirror", "mirror"),
        ("screen", "screen"),
        ("car", "metal"),
        ("car", "plate"),
        ("bicycle", "lamps"),
    ];
    let list = |id: &str| if matches!(id, "cabinet.base") { vec![("sink", 1.0)] } else { vec![] };
    let mut wrong = Vec::new();
    for (list_of, sign) in [(&back[..], -1.0), (&front[..], 1.0)] {
        for (id, name) in list_of {
            let b = make(id, &list(id));
            let exact: Vec<Vec3> = b.parts.iter().filter(|p| p.name == *name).flat_map(|p| p.mesh.points.iter().copied()).collect();
            assert!(!exact.is_empty(), "{id} has no {name}: {:?}", b.parts.iter().map(|p| p.name).collect::<Vec<_>>());
            // The two number plates of a car belong to both ends.
            if (*id, *name) == ("car", "plate") {
                continue;
            }
            let (p, whole) = (span(exact.into_iter()), bounds(&b)[1]);
            if sign * (middle(p[1]) - middle(whole)) <= 0.0 {
                wrong.push(format!("{id}: {name} is at y {:?} of {whole:?}", p[1]));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // The head of a sun lounger is raised at the back.
    let b = make("lounger", &[]);
    let top = b.parts.iter().flat_map(|p| &p.mesh.points).copied().reduce(|a, b| if b.z > a.z { b } else { a }).unwrap();
    assert!(top.y < 0.5, "{top:?}");
    // The toilet's cistern is behind its seat.
    let toilet = make("toilet", &[]);
    let high = span(toilet.parts.iter().flat_map(|p| p.mesh.points.iter().copied()).filter(|p| p.z > 0.6));
    assert!(high[1][1] < 0.35, "{high:?}");
    // A person's shoes point forward.
    let shoes = part(&make("person", &[]), "shoes");
    let head = part(&make("person", &[]), "hair");
    assert!(middle(shoes[1]) > middle(head[1]), "{shoes:?} {head:?}");
}

#[test]
fn component_chairs_look_at_their_table() {
    // The backs of the chairs are what is farthest from the table.
    for id in ["set.dining", "set.outdoor", "table.meeting"] {
        let (b, bare) = (make(id, &[]), make(id, &[("seats", 0.0)]));
        let (all, table) = (bounds(&b), bounds(&bare));
        let c = find(id).unwrap();
        let (hw, d) = (c.default("w").unwrap() * 0.5, c.default("d").unwrap());
        assert!(table[0][1] <= hw + 1e-6 && all[0][1] > hw + 0.1, "{id}: {all:?}");
        // Whatever is higher than the table top stands outside the table: backs of chairs.
        let h = c.default("h").unwrap();
        for p in b.parts.iter().flat_map(|p| &p.mesh.points).filter(|p| p.z > h + 0.02) {
            assert!(p.x.abs() > hw || p.y < 0.0 || p.y > d, "{id}: {p:?} is over the table");
        }
    }
}

#[test]
fn hostile_component_parameters_give_plain_errors() {
    let e = build("no.such.thing", &BTreeMap::new()).unwrap_err();
    assert_eq!(e, "There is no component named \"no.such.thing\".");
    for c in catalogue() {
        for (name, _) in c.params {
            let mut bad = vec![-1e300, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300];
            if *name == "sink_x" {
                bad.push(1.3);
            } else if *name == "mirror_h" {
                bad.extend([-1.0, -1e-9, 1.01, 1e6]);
            } else if *name == "white" {
                bad.extend([-0.1, 1.1, 1e6]);
            } else if (c.id, *name) == ("picture", "frame") {
                // None at all is a frame of 0.
                bad.extend([-1.0, -1e-9, 1.01, 1e6]);
            } else if Component::is_length(name) {
                bad.extend([0.0, -1.0, 1e-9, 1e6, f64::MIN_POSITIVE]);
            } else if !matches!(*name, "power" | "seed") {
                bad.extend([-1.0, 0.5, 1e6]);
            }
            for v in bad {
                let e = build(c.id, &params(&[(name, v)])).expect_err(&format!("{} {name} = {v}", c.id));
                assert!(e.starts_with(c.name) && e.ends_with('.'), "{e}");
            }
        }
        let e = build(c.id, &params(&[("colour", 1.0)])).unwrap_err();
        assert!(e.contains("no parameter \"colour\"") && e.contains("w, d, h"), "{e}");
    }
    let e = build("sofa", &params(&[("w", 0.0)])).unwrap_err();
    assert_eq!(e, "Sofa: the width must be between 0.55 and 13.2 m, not 0.");
    let e = build("set.dining", &params(&[("w", 0.8), ("d", 0.8), ("seats", 12.0)])).unwrap_err();
    assert!(e.contains("room for"), "{e}");
    // A washstand may do without a mirror.
    let mirrors = |high: f64| make("vanity", &[("mirror_h", high)]).parts.iter().filter(|p| p.name == "mirror").count();
    assert!(mirrors(0.0) == 0 && mirrors(0.4) == 1 && mirrors(1.0) == 1);
    // A lamp may be switched off; any seed is good.
    assert!(make("lamp.floor", &[("power", 0.0)]).lights.is_empty());
    for seed in [0.0, -7.5, 1e12, 0.1] {
        make("tree", &[("seed", seed)]);
    }
}

#[test]
fn components_are_the_same_every_time() {
    for c in catalogue() {
        assert_eq!(make(c.id, &[]), make(c.id, &[]), "{}", c.id);
    }
    for id in ["tree", "tree.conifer", "tree.palm", "shrub", "hedge", "grass.tuft"] {
        assert_ne!(make(id, &[("seed", 1.0)]), make(id, &[("seed", 2.0)]), "{id}");
        assert_eq!(make(id, &[("seed", 2.0)]), make(id, &[("seed", 2.0)]), "{id}");
    }
}

/// Whether a ray from `o` along `d` meets the triangle.
fn hits(o: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> bool {
    let (e, f) = (b - a, c - a);
    let p = d.cross(f);
    let det = e.dot(p);
    if det.abs() < 1e-14 {
        return false;
    }
    let s = o - a;
    let u = s.dot(p) / det;
    let q = s.cross(e);
    let v = d.dot(q) / det;
    u >= 0.0 && v >= 0.0 && u + v <= 1.0 && f.dot(q) / det > 1e-9
}

#[test]
fn component_lamps_give_their_power_and_are_not_in_their_own_way() {
    for c in catalogue() {
        let b = make(c.id, &[]);
        let Some(power) = c.default("power") else {
            // Those with a lamp of their own beside what they are for.
            let own = ["nightstand", "hood", "fireplace", "cabinet.display"];
            assert!(b.lights.is_empty() || own.contains(&c.id), "{} shines", c.id);
            continue;
        };
        assert!(b.parts.iter().any(|p| matches!(p.material, "lamp.warm" | "lamp.neutral")), "{} does not glow", c.id);
        for p in [power, 55.0] {
            let sum: f64 = make(c.id, &[("power", p)]).lights.iter().map(|l| l.power).sum();
            assert!((sum - p).abs() < 1e-9, "{}: {sum} W", c.id);
        }
        // Glowing parts let light through, glass does as well; everything else is in the way.
        let walls: Vec<[Vec3; 3]> = b
            .parts
            .iter()
            .filter(|p| library::builtin(p.material).is_some_and(|m| m.emission_strength == 0.0 && m.transmission == 0.0))
            .flat_map(|p| p.mesh.tris.iter().map(|t| t.map(|i| p.mesh.points[i as usize])))
            .collect();
        for l in &b.lights {
            let o = l.transform.apply(Vec3::ZERO);
            let (mut free, mut all) = (0, 0);
            for i in 0..400 {
                let (z, a) = (1.0 - (f64::from(i) + 0.5) / 200.0, f64::from(i) * 2.399_963);
                let r = (1.0 - z * z).sqrt();
                let inside = match l.kind {
                    LightKind::Point => true,
                    LightKind::Spot => -z > (l.angle * 0.5).cos(),
                    _ => z < -0.05,
                };
                if inside {
                    all += 1;
                    let d = l.transform.apply(Vec3::new(r * a.cos(), r * a.sin(), z)) - o;
                    free += usize::from(!walls.iter().any(|t| hits(o, d, *t)));
                }
            }
            let least = match (c.id, l.kind) {
                ("lamp.pendant", _) => 0.3,
                (_, LightKind::Point) => 0.6,
                // Its own mast.
                ("lamp.street" | "lamp.street.tall", _) => 0.97,
                _ => 0.99,
            };
            assert!(free as f64 >= least * all as f64, "{}: {free} of {all} directions are free", c.id);
        }
    }
}

/// Exported files move the surfaces of furniture by up to a millimetre and a half.
#[test]
fn the_layers_of_a_rug_do_not_fight() {
    let b = make("rug", &[("w", 3.0), ("d", 3.0)]);
    let top = |name: &str| part(&b, name)[2][1];
    assert!(top("field") - top("border") > 0.003 && top("stripes") - top("field") > 0.0015, "{} {} {}", top("border"), top("field"), top("stripes"));
}

/// The piece of a fence beside a gate is short, the one along a street long.
#[test]
fn fences_have_any_length_and_low_ones_upright_bars() {
    for (w, h) in [(0.3, 1.2), (0.58, 1.8), (30.0, 1.2), (110.0, 1.8)] {
        let b = make("fence", &[("w", w), ("h", h)]);
        let [x, _, z] = bounds(&b);
        assert!((x[1] - x[0] - w).abs() < 0.02 && (z[1] - h).abs() < 0.02, "{w} x {h}: {x:?} {z:?}");
        assert_eq!(b.parts.iter().any(|p| p.name == "bars"), h < 1.45);
    }
}

#[test]
fn cabinets_come_in_narrow_modules() {
    for id in ["cabinet.base", "cabinet.wall", "cabinet.tall"] {
        for w in [0.1, 0.3, 0.55, 3.5] {
            let b = make(id, &[("w", w)]);
            let x = b.parts.iter().flat_map(|p| &p.mesh.points).map(|p| p.x.abs()).fold(0.0, f64::max);
            assert!(!b.parts.is_empty() && x <= w * 0.5 + 1e-6 && x > w * 0.4, "{id} {w}: {x}");
        }
        assert!(build(id, &std::iter::once(("w".to_string(), 0.05)).collect()).is_err());
    }
}

#[test]
fn lamps_are_as_white_as_asked() {
    for c in catalogue().iter().filter(|c| c.default("white").is_some()) {
        let blue = |w: f64| make(c.id, &[("white", w)]).lights.iter().map(|l| l.color[2]).fold(0.0, f32::max);
        assert!(blue(0.0) < blue(0.4) && blue(0.4) < blue(1.0), "{}", c.id);
        assert!(make(c.id, &[("white", 1.0)]).parts.iter().any(|p| p.material == "lamp.neutral"), "{}", c.id);
    }
    assert!(build("lamp.wall", &std::iter::once(("white".to_string(), 1.5)).collect()).is_err());
}

/// People at rest are in many drawings: no option may change them.
#[test]
fn a_person_without_options_is_the_one_it_always_was() {
    let b = make("person", &[]);
    let parts: Vec<(&str, usize)> = b.parts.iter().map(|p| (p.name, p.mesh.tris.len())).collect();
    assert_eq!(
        parts,
        [
            ("jumper", 1332),
            ("skin", 1380),
            ("trousers", 784),
            ("soles", 376),
            ("shoes", 568),
            ("eyes", 112),
            ("irises", 88),
            ("hair", 540),
            ("lips", 72)
        ]
    );
    let litres: Vec<f64> = b.parts.iter().map(|p| (p.mesh.volume() * 1e6).round() / 1e3).collect();
    assert_eq!(litres, [40.617, 5.073, 26.778, 0.841, 2.447, 0.003, 0.001, 3.338, 0.001]);
}

/// Eyes, irises and lips lie on the skin of the face, neither under it nor before it.
#[test]
fn people_have_a_face() {
    for (build, hair) in [(0, 0), (1, 1), (2, 2), (0, 3)] {
        let b = make("person", &[("build", f64::from(build)), ("hair", f64::from(hair))]);
        let points = |name: &str| b.parts.iter().filter(|p| p.name == name).flat_map(|p| p.mesh.points.iter().copied()).collect::<Vec<Vec3>>();
        let skin = b.parts.iter().find(|p| p.name == "skin").unwrap();
        // How far the skin reaches forward at a place, by the triangles over it.
        let face = |x: f64, z: f64| {
            let over = skin.mesh.tris.iter().filter_map(|t| {
                let [a, b, c] = t.map(|i| skin.mesh.points[i as usize]);
                let area = (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x);
                let u = ((b.x - x) * (c.z - z) - (b.z - z) * (c.x - x)) / area;
                let w = ((c.x - x) * (a.z - z) - (c.z - z) * (a.x - x)) / area;
                (area.abs() > 1e-12 && u >= 0.0 && w >= 0.0 && u + w <= 1.0).then_some(a.y * u + b.y * w + c.y * (1.0 - u - w))
            });
            over.fold(f64::MIN, f64::max)
        };
        let mut before = 0.0;
        for name in ["lips", "eyes", "irises"] {
            let p = points(name);
            let ahead = p.iter().map(|p| p.y - face(p.x, p.z)).fold(f64::MIN, f64::max);
            assert!((0.001..0.007).contains(&ahead), "{name}: {ahead} before the skin");
            assert!(name != "irises" || ahead > before, "the irises are inside the eyes");
            before = ahead;
            // As much to one side as to the other.
            assert!(p.iter().map(|p| p.x).sum::<f64>().abs() < 1e-9 * p.len() as f64, "{name}");
        }
        let (eyes, lips) = (part(&b, "eyes")[2], part(&b, "lips")[2]);
        assert!(lips[1] < eyes[0] - 0.05 && eyes[1] < bounds(&b)[2][1] - 0.08, "{lips:?} {eyes:?}");
    }
}

const PEOPLE: [&str; 6] = ["person", "person.walking", "person.sitting", "person.phone", "person.talking", "person.child"];

/// Every person with every option: `f` sees the options and what they make.
fn each_person(mut f: impl FnMut(&str, &BTreeMap<String, f64>, &Built)) {
    for id in PEOPLE {
        let c = find(id).unwrap();
        for i in 0..24u32 {
            let options = c.params.iter().filter(|(n, _)| !Component::is_length(n)).enumerate();
            let p = options.map(|(k, (n, _))| ((*n).to_string(), f64::from((i + i / (k as u32 + 2)) % c.choices(n).len().max(2) as u32))).collect();
            f(id, &p, &build(id, &p).unwrap());
        }
    }
}

#[test]
fn people_stand_on_their_feet_and_cost_little() {
    each_person(|id, p, b| {
        assert!(triangles(b) <= 6_420, "{id} {p:?}: {} triangles", triangles(b));
        let soles = part(b, "soles");
        assert!(soles[2][0].abs() < 2e-3, "{id} {p:?}: the soles are at {:?}", soles[2]);
        // The whole height is used, whatever they wear.
        let (h, top) = (find(id).unwrap().default("h").unwrap(), bounds(b)[2][1]);
        assert!(top > h * 0.97, "{id} {p:?}: {top} of {h}");
    });
    // In a pose, half the triangles go to the joints: a plain one is lighter than one at rest.
    for id in PEOPLE.iter().filter(|id| id.starts_with("person.")) {
        assert!(triangles(&make(id, &[])) < 5_260 || *id == "person.child", "{id}: {}", triangles(&make(id, &[])));
    }
}

/// Seven and a half heads: from the chin to the crown, for a grown person.
#[test]
fn people_have_human_proportions() {
    for id in ["person", "person.walking"] {
        for build in 0..3 {
            let b = make(id, &[("build", f64::from(build))]);
            let top = bounds(&b)[2][1];
            // The chin is the lowest point of the face ahead of the neck.
            let hair = part(&b, "hair");
            let ahead = hair[1][1] - 0.03;
            let skin = b.parts.iter().find(|p| p.name == "skin").unwrap();
            let chin = skin.mesh.points.iter().filter(|p| p.z > top * 0.8 && p.y > ahead && p.x.abs() < 0.03).map(|p| p.z).fold(f64::MAX, f64::min);
            let heads = find(id).unwrap().default("h").unwrap() / (top - chin);
            assert!((6.8..8.2).contains(&heads), "{id}, build {build}: {heads} heads high");
        }
    }
}

#[test]
fn who_sits_fits_a_dining_chair() {
    let (chair, person) = (make("chair.dining", &[]), make("person.sitting", &[]));
    let seat = seat("chair.dining", &BTreeMap::new()).unwrap();
    assert!((seat - SITS.0).abs() < 0.04, "{seat}");
    // The thighs press the cushion in, the shins are in front of it and the back before the backrest.
    let trousers: Vec<Vec3> = person.parts.iter().filter(|p| p.name == "trousers").flat_map(|p| p.mesh.points.iter().copied()).collect();
    let thighs = trousers.iter().filter(|p| (0.2..0.45).contains(&p.y)).map(|p| p.z).fold(f64::MAX, f64::min);
    assert!((0.0..0.06).contains(&(seat - thighs)), "{thighs} on {seat}");
    let shins = trousers.iter().filter(|p| p.z < 0.38).map(|p| p.y).fold(f64::MAX, f64::min);
    assert!(shins > part(&chair, "seat")[1][1] - 0.02, "{shins}");
    assert!(part(&person, "jumper")[1][0] > part(&chair, "back")[1][0] + 0.03);
    // A bag is on the lap, not in the back of the chair.
    for bag in [1.0, 2.0] {
        let bag = part(&make("person.sitting", &[("bag", bag)]), "bag");
        assert!(bag[1][0] > 0.2 && bag[2][0] > seat + 0.1, "{bag:?}");
    }
    assert!(super::seat("stool.bar", &BTreeMap::new()).unwrap() > 0.55);
    assert!(super::seat("table.dining", &BTreeMap::new()).is_none() && super::seat("no", &BTreeMap::new()).is_none());
}

#[test]
fn choices_have_a_word_for_every_value() {
    for c in catalogue() {
        for (name, default) in c.params {
            let words = c.choices(name);
            if words.is_empty() {
                continue;
            }
            assert!((*default as usize) < words.len(), "{} {name}", c.id);
            for (i, w) in words.iter().enumerate() {
                assert_eq!(c.choice(name, &w.to_uppercase()), Some(i as f64), "{} {name} {w}", c.id);
                build(c.id, &params(&[(name, i as f64)])).unwrap();
            }
            assert!(build(c.id, &params(&[(name, words.len() as f64)])).is_err() && c.choice(name, "purple").is_none());
        }
    }
    let e = build("person", &params(&[("hair", 4.0)])).unwrap_err();
    assert_eq!(e, "Person, standing: hair is one of 0 (short), 1 (long), 2 (tied), 3 (cap), not 4.");
    let e = build("signal.pedestrian", &params(&[("light", 0.5)])).unwrap_err();
    assert_eq!(e, "Pedestrian signal: light is one of 0 (off), 1 (stop), 2 (walk), not 0.5.");
}

#[test]
fn signals_light_one_lamp_and_vehicles_both_ends() {
    let glows = |b: &Built| -> Vec<&str> {
        b.parts.iter().filter(|p| library::builtin(p.material).unwrap().emission_strength > 0.0).map(|p| p.name).collect()
    };
    for (id, lit) in [("signal.traffic", &["light.red", "light.amber", "light.green"][..]), ("signal.pedestrian", &["light.red", "light.green"])] {
        assert!(glows(&make(id, &[("light", 0.0)])).is_empty(), "{id}");
        for (i, name) in lit.iter().enumerate() {
            assert_eq!(glows(&make(id, &[("light", i as f64 + 1.0)])), [*name], "{id}");
        }
    }
    for id in ["car", "car.taxi", "car.van", "bus.city"] {
        let (off, on) = (make(id, &[]), make(id, &[("lights", 1.0)]));
        assert!(off.lights.is_empty() && on.lights.len() == 2, "{id}");
        assert!(["lamps", "lamps.rear"].iter().all(|n| glows(&on).contains(n) && !glows(&off).contains(n)), "{id}: {:?}", glows(&on));
        // The beams start in front of the bodywork and go ahead and a little down.
        let front = bounds(&on)[1][1];
        for l in &on.lights {
            let (o, to) = (l.transform.apply(Vec3::ZERO), l.transform.apply(-Vec3::Z));
            assert!((to - o).y > 0.9 && (to - o).z < 0.0 && o.y > front * 0.93, "{id}: {o:?} to {to:?}");
        }
        assert_eq!(triangles(&off), triangles(&on), "{id}");
    }
}

/// However a vehicle is stretched, its wheels are round and stand on the road under its arches.
#[test]
fn wheels_stay_round() {
    for id in ["car", "car.taxi", "car.van", "bus.city"] {
        for by in [[1.0; 3], [1.2, 1.3, 0.9], [0.9, 0.7, 1.3]] {
            let b = build(id, &sized(find(id).unwrap(), by)).unwrap();
            let tyres: Vec<Vec3> = b.parts.iter().filter(|p| p.name == "tyres").flat_map(|p| p.mesh.points.iter().copied()).collect();
            let middle = bounds(&b)[1][1] * 0.5;
            let back = span(tyres.iter().copied().filter(|p| p.y < middle));
            let (long, high) = (back[1][1] - back[1][0], back[2][1] - back[2][0]);
            assert!((long - high).abs() < 0.01 * high && back[2][0].abs() < 0.01, "{id} x {by:?}: {back:?}");
        }
    }
}

/// People that differ in size or are mirrored are one figure standing differently.
#[test]
fn people_of_every_size_are_one_figure() {
    each_person(|id, p, _| {
        let c = find(id).unwrap();
        let mut own = p.clone();
        for (n, by) in [("w", 1.1), ("d", 0.95), ("h", 1.07)] {
            own.insert(n.into(), c.default(n).unwrap() * by);
        }
        let (same, by) = alike(id, &own).unwrap();
        assert!(same.keys().all(|n| !matches!(n.as_str(), "w" | "d" | "h" | "mirror")), "{same:?}");
        assert!(alike(id, &same).is_none());
        let (own, usual) = (build(id, &own).unwrap(), build(id, &same).unwrap());
        assert_eq!(own.parts.len(), usual.parts.len(), "{id} {p:?}");
        for (a, b) in own.parts.iter().zip(&usual.parts) {
            assert_eq!((a.name, a.material, a.mesh.points.len(), a.mesh.tris.len()), (b.name, b.material, b.mesh.points.len(), b.mesh.tris.len()));
            let apart = a.mesh.points.iter().zip(&b.mesh.points).map(|(a, b)| (*a - by.apply(*b)).len()).fold(0.0, f64::max);
            assert!(apart < 1e-6, "{id} {p:?}: {} is {apart} m off", a.name);
        }
    });
    // Whatever cannot be built, or is made differently for another size, stays as it is.
    assert!(alike("person", &params(&[("h", 90.0)])).is_none() && alike("person", &params(&[("legs", 3.0)])).is_none());
    assert!(alike("bookcase", &params(&[("h", 1.5)])).is_none() && alike("sofa.corner", &params(&[("mirror", 1.0)])).is_none());
}

/// With everything open that can be, or `share` of it.
fn opened(c: &Component, share: f64, mut p: BTreeMap<String, f64>) -> Built {
    p.extend(params(&[("open", share), ("on", share)]));
    build(c.id, &p).unwrap_or_else(|e| panic!("{} open {share}: {e}", c.id))
}

#[test]
fn what_opens_says_so_and_is_sound_inside() {
    let mut most = (0, "");
    for c in catalogue() {
        let closed = make(c.id, &[]);
        assert_eq!(c.opens(), !closed.movers.is_empty(), "{}: {:?}", c.id, closed.movers);
        if !c.opens() {
            assert!(closed.pieces.is_empty(), "{}", c.id);
            assert!(build(c.id, &params(&[("open", 1.0)])).is_err(), "{} does not open", c.id);
            continue;
        }
        let a = Args::read(c, &BTreeMap::new()).unwrap();
        for share in [0.0, 0.5, 1.0] {
            // Parts are given where they are when it is closed.
            let b = opened(c, share, BTreeMap::new());
            sound(&format!("{} open {share}", c.id), &b, space(c.id, &a));
            let names = |b: &Built| b.movers.iter().map(|m| (m.name, m.kind, m.of, m.tie)).collect::<Vec<_>>();
            assert_eq!(names(&b), names(&closed), "{}: what opens is always the same", c.id);
            // Each of them moves something. Only what is behind a closed door, like the racks of a
            // dishwasher, is made with the inside.
            for (i, m) in b.movers.iter().enumerate().filter(|(_, m)| !m.kind.is_switch()) {
                let moves = b.pieces.iter().any(|p| p.steps.iter().any(|s| s.mover as usize == i));
                assert!(moves || (share == 0.0 && matches!(m.tie, Tie::Inside(_))), "{} open {share}: nothing moves with the {}", c.id, m.name);
            }
            most = most.max((triangles(&b), c.id));
        }
        for by in [[0.25; 3], [0.5; 3], [2.0; 3], [6.0, 0.25, 1.0], [0.25, 6.0, 0.25], [1.0, 0.25, 6.0], [6.0, 6.0, 0.25]] {
            let p = sized(c, by);
            let s = space(c.id, &Args::read(c, &p).unwrap());
            sound(&format!("{} x {by:?} open", c.id), &opened(c, 1.0, p), s);
        }
    }
    assert!(most.0 < 40_000, "{most:?}");
}

/// The inside is drawn in between: what comes after it has to go on in the material of before. (The
/// cistern of a toilet was once made of water.)
#[test]
fn opening_changes_no_material() {
    let of = |b: &Built, name: &str| span(b.parts.iter().filter(|p| p.name == name).flat_map(|p| p.mesh.points.iter().copied()));
    let (mut seen, mut gone) = (0, Vec::new());
    for c in catalogue().iter().filter(|c| c.opens()) {
        let closed = opened(c, 0.0, BTreeMap::new());
        let open = opened(c, 1.0, BTreeMap::new());
        let names: BTreeSet<&str> = closed.parts.iter().filter(|p| !p.mesh.points.is_empty()).map(|p| p.name).collect();
        for name in names {
            // The dark ground behind the fronts of a vanity goes: the drawers come out through it.
            if (c.id, name) == ("vanity", "gaps") {
                continue;
            }
            // Both are given where they are when closed.
            let (a, b) = (of(&closed, name), of(&open, name));
            if a.into_iter().zip(b).any(|(a, b)| b[0] > a[0] + 0.03 || b[1] < a[1] - 0.03) {
                gone.push(format!("{}: the {name} is {a:?} closed and {b:?} open", c.id));
            }
            seen += 1;
        }
    }
    assert!(gone.is_empty(), "{gone:#?}");
    assert!(seen > 100, "{seen}");
}

#[test]
fn closed_curtains_meet_from_the_rod_to_the_floor() {
    for list in [vec![], vec![("w", 1.0)], vec![("w", 4.0), ("h", 2.9)], vec![("w", 7.0), ("h", 2.9)]] {
        let mut p = params(&list);
        p.insert("open".into(), 0.0);
        let b = build("curtain", &p).unwrap();
        let cloth: Vec<Vec3> = b
            .parts
            .iter()
            .filter(|p| p.name == "curtain")
            .flat_map(|p| {
                let piece = &b.pieces[p.piece.unwrap()];
                let to = crate::moving::chain(&piece.steps, &[0.0]);
                p.mesh.points.iter().map(move |p| piece.place.mul(&to).mul(&crate::build::mat::inverse(&piece.place).unwrap()).apply(*p))
            })
            .collect();
        let [_, _, z] = span(cloth.iter().copied());
        for t in [0.0, 1.0] {
            let height = z[0] + (z[1] - z[0]) * t;
            let near =
                |side: f64| cloth.iter().filter(|p| (p.z - height).abs() < 0.03 && p.x * side > 0.0).map(|p| p.x.abs()).fold(f64::MAX, f64::min);
            let (left, right) = (near(-1.0), near(1.0));
            assert!(left + right < 0.012 && left.min(right) > 0.0, "{list:?} at {height}: {left} and {right} from the middle");
        }
    }
}

#[test]
fn what_nobody_touched_is_as_it_always_was() {
    let mut at_rest = 0;
    for c in catalogue().iter().filter(|c| c.opens()) {
        let b = make(c.id, &[]);
        for m in &b.movers {
            assert_eq!(m.share, m.kind.usual(), "{}: {}", c.id, m.name);
        }
        // Nothing is made that nobody sees.
        assert!(b.movers.iter().all(|m| m.ready == (m.kind == MoverKind::Curtain) || c.id == "cabinet.display"), "{}: {:?}", c.id, b.movers);
        at_rest += b.movers.len();
        // Named shares give the same as one for all, and the usual ones are not written down.
        for share in [0.0, 0.3, 1.0] {
            let wanted = vec![share; b.movers.len()];
            let to = crate::moving::allowed(&b.movers, &wanted);
            let mut p = BTreeMap::new();
            keep(&mut p, &b.movers, &to);
            let now: Vec<f64> = movers(c.id, &p).iter().map(|m| m.share).collect();
            assert_eq!(now, to, "{}: {p:?}", c.id);
        }
        let mut p = params(&[("open", 0.4), ("open2", 0.1), ("on", 0.0), ("inside", 1.0), ("w", 1.0)]);
        keep(&mut p, &b.movers, &b.movers.iter().map(|m| m.kind.usual()).collect::<Vec<_>>());
        assert_eq!(p, params(&[("w", 1.0)]), "{}", c.id);
    }
    assert!(at_rest > 60, "{at_rest}");
}

#[test]
fn furniture_refuses_shares_that_are_none() {
    for (name, v) in [
        ("open", 1.5),
        ("open", -0.5),
        ("open", f64::NAN),
        ("on", 2.0),
        ("open1", f64::INFINITY),
        ("open0", 0.5),
        ("open01", 0.5),
        ("open401", 1.0),
        ("open+1", 1.0),
        ("opened", 1.0),
    ] {
        assert!(build("cabinet.base", &params(&[(name, v)])).is_err(), "{name} {v}");
    }
    // A number of a part that is not there is as good as none: a cabinet can lose a door.
    assert!(build("cabinet.wall", &params(&[("open399", 1.0)])).is_ok());
}

#[test]
fn lamps_and_screens_are_switched() {
    for c in catalogue().iter().filter(|c| c.id.starts_with("lamp.")) {
        let power = |on: f64| build(c.id, &params(&[("on", on)])).unwrap().lights.iter().map(|l| l.power).sum::<f64>();
        let usual: f64 = make(c.id, &[]).lights.iter().map(|l| l.power).sum();
        assert_eq!(power(1.0), usual, "{}", c.id);
        assert!((power(0.5) / usual - 0.5).abs() < 1e-9 && power(0.0) == 0.0, "{}", c.id);
        let glows = |b: &Built| {
            b.parts.iter().any(|p| library::builtin(p.material).is_some_and(|m| m.emission_strength > 0.0 && m.emission.iter().any(|v| *v > 0.0)))
        };
        assert!(glows(&make(c.id, &[])) && !glows(&build(c.id, &params(&[("on", 0.0)])).unwrap()), "{}", c.id);
    }
    for id in ["tv.unit", "screen"] {
        assert!(make(id, &[]).lights.is_empty(), "{id}");
        assert!(!make(id, &[("on", 1.0)]).lights.is_empty(), "{id}");
    }
    for id in ["cabinet.display", "nightstand"] {
        assert!(!make(id, &[]).lights.is_empty() && make(id, &[("on", 0.0)]).lights.is_empty(), "{id}");
    }
    // The light of a fridge goes on with its door.
    assert!(make("refrigerator", &[]).lights.is_empty());
    assert!(!make("refrigerator", &[("open1", 0.5)]).lights.is_empty());
}
