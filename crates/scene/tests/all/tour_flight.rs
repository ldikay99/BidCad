//! A flight in one take: where it goes, how fast it goes and turns, and that it touches nothing.

use bidcad_doc::*;
use bidcad_geom::Vec3;
use bidcad_scene::tour::{self, Flight, FlightStyle, Flown, Motion, Place, Solids};

use crate::help::*;
use crate::tour::{house, made};

/// The three rooms in a row, with a glass sliding door from the last one to the garden and
/// lamps and a tree in the way.
fn garden_house(open: f64) -> Drawing {
    let mut d = house(open);
    let back = d
        .model
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Model3d(m) => match &m.shape {
                Shape3d::Wall { path, .. } if path.first().is_some_and(|v| v.p.x == 12.0 && v.p.y == 4.0) => Some(e.handle),
                _ => None,
            },
            _ => None,
        })
        .unwrap();
    d.modify_entity(back, |e| {
        if let EntityKind::Model3d(m) = &mut e.kind
            && let Shape3d::Wall { openings, .. } = &mut m.shape
        {
            openings.push(Opening3d { kind: OpeningKind::GlassSlider, offset: 0.6, width: 2.6, height: 2.2, open, ..Default::default() });
        }
    })
    .unwrap();
    let mut block = |name: &str, category, size: (f64, f64, f64), x: f64, y: f64, z: f64| {
        let m = Model3d::new(name, category, Shape3d::Box { size: Vec3::new(size.0, size.1, size.2) });
        put(&mut d, Model3d { placement: at(x, y, z), ..m })
    };
    // A lamp that hangs into the way over the table, a tree on one side of the way in.
    block("Lamp", Category3d::Lighting, (0.3, 0.3, 0.3), 5.9, 2.9, 1.45);
    block("Tree", Category3d::Vegetation, (1.5, 1.5, 6.0), 6.0, -8.0, 0.0);
    d
}

fn fly(d: &Drawing, o: &Flight) -> std::result::Result<(Flown, Motion, Solids), String> {
    let scene = made(d);
    let solids = Solids::new(d, &scene, None);
    let f = tour::flight(&scene, &solids, &tour::rooms(d), o)?;
    let m = Motion::new(&f.stops, false).unwrap();
    Ok((f, m, solids))
}

fn named(d: &Drawing, name: &str) -> Place {
    Place::Room(tour::rooms(d).iter().find(|r| r.name == name).unwrap().handle)
}

/// Fastest move (m/s) and turn (degrees a second), farthest lean (degrees).
fn haste(m: &Motion) -> (f64, f64, f64) {
    let n = (m.duration() / 0.02) as usize;
    (1..n).fold((0.0f64, 0.0f64, 0.0f64), |w, i| {
        let (a, b) = (m.at(i as f64 * 0.02), m.at((i + 1) as f64 * 0.02));
        let turn = a.forward().dot(b.forward()).clamp(-1.0, 1.0).acos().to_degrees() / 0.02;
        (w.0.max((b.eye - a.eye).len() / 0.02), w.1.max(turn), w.2.max(a.roll.to_degrees().abs()))
    })
}

#[test]
fn a_flight_comes_in_from_outside_and_ends_looking_back_at_the_house() {
    let d = garden_house(0.0);
    let (f, m, solids) = fly(&d, &Flight { seconds: 15.0, ..Flight::default() }).unwrap();
    assert!((m.duration() - 15.0).abs() < 0.05 && f.out, "{} s", m.duration());
    assert!(f.stops.iter().all(|s| !s.cut), "one take");
    assert_eq!(tour::crossings(&m, &solids), []);
    // In by the door of the hall, out by the glass one, both of them shut and both noticed.
    let passed: Vec<OpeningKind> = tour::doors_passed(&m, &solids).iter().map(|(_, i)| solids.doors[*i].kind).collect();
    assert_eq!((passed.first(), passed.last(), passed.len()), (Some(&OpeningKind::Door), Some(&OpeningKind::GlassSlider), 4), "{passed:?}");
    assert_eq!(f.rooms.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Hall", "Kitchen", "Bedroom"]);
    let (first, last) = (m.at(0.0), m.at(15.0));
    assert!(first.eye.y < -6.0 && first.eye.z > 3.0, "it begins high outside: {first:?}");
    assert!(last.eye.y > 7.0 && last.eye.z > 2.0, "it ends high in the garden: {last:?}");
    // Both looks meet the house.
    assert!(first.forward().y > 0.5 && last.forward().y < -0.3, "{:?} {:?}", first.forward(), last.forward());
    let (inside, outside) = f.indoors.unwrap();
    assert!(inside > 2.0 && outside > inside + 2.0 && outside < 13.0);
    let (_, turn, lean) = haste(&m);
    assert!(turn < 60.0 && lean == 0.0, "{turn} degrees a second, {lean} degrees from level");
    let (_, m, _) = fly(&d, &Flight { seconds: 15.0, lean: 5.0, ..Flight::default() }).unwrap();
    assert!((0.5..5.1).contains(&haste(&m).2), "it leans when it may");
}

#[test]
fn a_calm_flight_is_even_and_through_the_middle_of_the_doors() {
    let d = garden_house(1.0);
    let calm = fly(&d, &Flight { seconds: 15.0, ..Flight::default() }).unwrap().0.calm;
    assert!((8.0..40.0).contains(&calm), "{calm}");
    let (f, m, solids) = fly(&d, &Flight { seconds: calm, ..Flight::default() }).unwrap();
    assert_eq!(tour::crossings(&m, &solids), []);
    let (fast, turn, _) = haste(&m);
    assert!(fast < 5.2 && turn < 40.0, "{fast} m/s, {turn} degrees a second");
    let (from, to) = f.indoors.unwrap();
    let n = 200;
    let eyes: Vec<Vec3> = (0..=n).map(|i| m.at(from + (to - from) * f64::from(i) / f64::from(n)).eye).collect();
    for w in eyes.windows(2) {
        for door in solids.doors.iter().filter(|x| x.passed(w[0], w[1])) {
            let off = (w[0].xy() - door.at.xy()).dot(door.along).abs();
            assert!(off < (door.width / 2.0 - 0.3).max(0.12), "{off} m from the middle of {:?}", door.kind);
        }
        assert!((1.2..1.8).contains(&w[0].z), "{} m high", w[0].z);
    }
}

#[test]
fn a_flight_goes_where_it_is_told() {
    let d = garden_house(1.0);
    let o = Flight { from: Some(named(&d, "Kitchen")), to: Some(named(&d, "Hall")), seconds: 6.0, ..Flight::default() };
    let (f, m, _) = fly(&d, &o).unwrap();
    assert_eq!((f.rooms.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), f.out), (vec!["Kitchen", "Hall"], false));
    assert!(m.at(0.0).eye.x > 4.0 && m.at(6.0).eye.x < 4.0);
    // At the height of the eyes and level.
    let o = Flight { style: FlightStyle::Walk, seconds: 20.0, ..Flight::default() };
    let (_, m, solids) = fly(&d, &o).unwrap();
    assert!((0..40).all(|i| (m.at(f64::from(i) * 0.5).eye.z - 1.6).abs() < 0.15 && m.at(f64::from(i) * 0.5).roll == 0.0));
    assert_eq!(tour::crossings(&m, &solids), []);
    // It turns round in the garden and ends with a look at the house.
    let last = m.at(20.0);
    assert!(last.eye.y > 5.0 && last.forward().y < -0.3, "{last:?}");
    // From a point outside to a point outside.
    let (a, b) = (Vec3::new(2.0, -9.0, 5.0), Vec3::new(9.0, 12.0, 4.0));
    let (_, m, _) = fly(&d, &Flight { from: Some(Place::At(a)), to: Some(Place::At(b)), seconds: 15.0, ..Flight::default() }).unwrap();
    assert!((m.at(0.0).eye - a).len() < 0.05 && (m.at(15.0).eye - b).len() < 0.05);
    let (_, m, _) = fly(
        &d,
        &Flight { from: Some(Place::Outside), through: vec![named(&d, "Hall")], to: Some(named(&d, "Hall")), seconds: 5.0, ..Flight::default() },
    )
    .unwrap();
    assert!(m.at(5.0).eye.x < 4.0);
}

#[test]
fn a_flight_that_cannot_be_says_why() {
    let none = |d: &Drawing, o: &Flight| fly(d, o).map(|_| ()).unwrap_err();
    assert!(none(&metres(), &Flight::default()).contains("no rooms"));
    let d = house(0.0);
    let back = Flight { to: Some(Place::Outside), seconds: 15.0, ..Flight::default() };
    assert!(none(&d, &back).contains("No other door"));
    // Without another way out it ends inside.
    assert!(!fly(&d, &Flight { seconds: 10.0, ..Flight::default() }).unwrap().0.out);
    // Odd numbers are no trouble.
    for v in [f64::NAN, f64::INFINITY, -1.0, 1e300] {
        let o = Flight { seconds: v, height: Some(v), lens: Some(v), lean: v, through: vec![Place::At(Vec3::new(v, v, v))], ..Flight::default() };
        let _ = fly(&d, &o);
        let _ = fly(&d, &Flight { seconds: v, from: Some(Place::At(Vec3::new(v, 0.0, 1.0))), ..Flight::default() });
    }
}

#[test]
fn a_glass_sliding_door_is_a_door_where_it_opens() {
    let d = garden_house(0.0);
    let solids = Solids::new(&d, &made(&d), None);
    let g = solids.doors.iter().find(|x| x.kind == OpeningKind::GlassSlider).unwrap();
    assert!(g.shut() && g.width < 1.35, "one of its two panes moves: {} m", g.width);
    let (a, b) = (Vec3::new(g.at.x, 3.0, 1.5), Vec3::new(g.at.x, 5.0, 1.5));
    assert!(g.passed(a, b) && solids.between(a, b).is_none(), "somebody opens it");
    // The other pane stays.
    let x = if g.at.x > 10.1 { 9.5 } else { 10.8 };
    assert!(solids.between(Vec3::new(x, 3.0, 1.5), Vec3::new(x, 5.0, 1.5)).is_some());
    // The free part is the one that is free when it is drawn open.
    let open = garden_house(1.0);
    let solids = Solids::as_drawn(&open, &made(&open));
    assert!(solids.between(a, b).is_none());
    assert!(solids.between(a + Vec3::new(g.width * 0.4, 0.0, 0.0), b + Vec3::new(g.width * 0.4, 0.0, 0.0)).is_none());
    assert!(solids.between(a - Vec3::new(g.width * 0.4, 0.0, 0.0), b - Vec3::new(g.width * 0.4, 0.0, 0.0)).is_none());
}

/// Points along the foot and the top of the back of the garden house, in a picture: across and up, -1 to 1.
fn back_in_picture(m: &Motion, time: f64) -> Vec<(f64, f64)> {
    let q = m.at(time);
    let (f, r) = (q.forward(), q.right());
    let (u, wide) = (r.cross(f), (q.fov / 2.0).tan());
    let points = [0.0, 6.0, 12.0].into_iter().flat_map(|x| [Vec3::new(x, 4.0, 0.1), Vec3::new(x, 4.0, 2.7)]);
    points
        .map(|p| {
            let v = p - q.eye;
            let deep = v.dot(f);
            assert!(deep > 0.0, "the house is behind the camera");
            (v.dot(r) / deep / wide, v.dot(u) / deep / wide * 16.0 / 9.0)
        })
        .collect()
}

#[test]
fn the_look_back_goes_over_what_is_worth_seeing_and_ends_with_all_of_the_house() {
    for side in [-1.0, 1.0] {
        let mut d = garden_house(1.0);
        let mut block = |name: &str, category, size: (f64, f64, f64), x: f64, y: f64, z: f64| {
            let m = Model3d::new(name, category, Shape3d::Box { size: Vec3::new(size.0, size.1, size.2) });
            put(&mut d, Model3d { placement: at(x, y, z), ..m })
        };
        // Walls around a lawn, and all that there is in it on one side of the way out.
        let x = 9.5 + side * 5.0;
        block("Garden wall", Category3d::Site, (40.0, 0.2, 1.8), -10.0, 18.0, 0.0);
        block("Garden wall", Category3d::Site, (0.2, 14.0, 1.8), -10.0, 4.0, 0.0);
        block("Garden wall", Category3d::Site, (0.2, 14.0, 1.8), 30.0, 4.0, 0.0);
        block("Pool", Category3d::Site, (5.0, 6.0, 1.5), x - 2.5, 8.0, -1.6);
        block("Table", Category3d::Furniture, (2.0, 1.5, 0.8), x - 1.0, 5.2, 0.0);
        block("Tree", Category3d::Vegetation, (2.5, 2.5, 5.0), x + side * 5.0, 9.0, 0.0);
        let (f, m, solids) = fly(&d, &Flight { seconds: 18.0, ..Flight::default() }).unwrap();
        assert_eq!(tour::crossings(&m, &solids), []);
        // Half way round it looks to the side with the pool.
        let leaves = f.indoors.unwrap().1;
        let sideways =
            (0..400).map(|i| leaves + (m.duration() - leaves) * f64::from(i) / 400.0).map(|t| m.at(t).forward()).find(|v| v.y < 0.2).unwrap();
        assert!(sideways.x * side > 0.5, "side {side}: it turns over {sideways:?}");
        // No more than about a second of lawn, wall and sky.
        assert!(f.bare.iter().all(|b| b.1 - b.0 <= 1.0), "side {side}: {:?}", f.bare);
        let ends = back_in_picture(&m, m.duration());
        assert!(ends.iter().all(|p| p.0.abs() < 1.0 && p.1.abs() < 1.0), "side {side}: {ends:?}");
        assert!(haste(&m).1 < 48.0, "{:?}", haste(&m));
    }
}
