//! Ready-made shots: how they frame, how they move, and that they keep away from everything.

use bidcad_doc::*;
use bidcad_geom::{Mat4, Vec3};
use bidcad_scene::tour::{self, About, CLEAR, Director, Motion, Pose, Shot, ShotKind, Solids};

use crate::help::*;
use crate::tour::{house, made};

/// Two rooms with furniture under a flat roof, doors open.
fn small_house() -> Drawing {
    let mut d = metres();
    let door = |offset: f64| Opening3d { kind: OpeningKind::Door, offset, width: 0.9, height: 2.1, open: 1.0, ..Default::default() };
    let window = |offset: f64| Opening3d { kind: OpeningKind::Window, offset, width: 1.6, height: 1.3, sill: 0.9, ..Default::default() };
    let mut wall = |a: (f64, f64), b: (f64, f64), openings: Vec<Opening3d>| {
        let shape = Shape3d::Wall { path: line(&[a, b]), closed: false, thickness: 0.15, height: 2.7, side: WallSide::Center, openings };
        put(&mut d, Model3d::new("Wall", Category3d::Wall, shape));
    };
    wall((0.0, 0.0), (10.0, 0.0), vec![door(0.6), window(3.0), window(7.5)]);
    wall((10.0, 0.0), (10.0, 5.0), vec![window(2.5)]);
    wall((10.0, 5.0), (0.0, 5.0), vec![window(2.0), window(7.0)]);
    wall((0.0, 5.0), (0.0, 0.0), vec![]);
    wall((6.0, 0.0), (6.0, 5.0), vec![door(3.6)]);
    let slab = |name: &str, category, z: f64, x0: f64, x1: f64, thickness: f64| {
        let mut m = Model3d::new(name, category, Shape3d::Slab { profile: profile(&[(x0, 0.0), (x1, 0.0), (x1, 5.0), (x0, 5.0)]), thickness });
        m.placement = at(0.0, 0.0, z);
        m
    };
    for (name, x0, x1) in [("Living room", 0.0, 6.0), ("Bedroom", 6.0, 10.0)] {
        let mut m = slab(name, Category3d::Floor, 0.0, x0, x1, 0.2);
        m.info.insert("room".into(), name.into());
        put(&mut d, m);
    }
    put(&mut d, slab("Roof", Category3d::Roof, 2.9, 0.0, 10.0, 0.2));
    let mut block = |name: &str, size: (f64, f64, f64), x: f64, y: f64| {
        let m = Model3d::new(name, Category3d::Furniture, Shape3d::Box { size: Vec3::new(size.0, size.1, size.2) });
        put(&mut d, Model3d { placement: at(x, y, 0.0), ..m })
    };
    block("Sofa", (2.2, 0.9, 0.8), 2.0, 3.6);
    block("Low table", (1.1, 0.6, 0.4), 2.6, 2.4);
    block("Armchair", (0.8, 0.8, 0.8), 4.4, 2.2);
    block("Bed", (1.6, 2.0, 0.5), 8.1, 2.4);
    block("Closet", (2.4, 0.6, 2.3), 6.2, 0.2);
    d
}

fn handle_of(d: &Drawing, name: &str) -> Handle {
    let is = |e: &&std::sync::Arc<Entity>| matches!(&e.kind, EntityKind::Model3d(m) if m.name == name);
    d.model.iter().find(is).unwrap().handle
}

fn with<R>(d: &Drawing, f: impl FnOnce(&Director) -> R) -> R {
    let (scene, rooms) = (made(d), tour::rooms(d));
    let solids = Solids::as_drawn(d, &scene);
    f(&Director::new(&scene, &solids, &rooms))
}

/// The rules every shot keeps, whatever it is of.
fn keeps_the_rules(d: &Drawing, s: &Shot, seconds: f64) {
    let scene = made(d);
    let solids = Solids::as_drawn(d, &scene);
    let m = Motion::new(&s.stops, false).unwrap();
    let what = format!("{} of {}", s.kind.name(), s.name);
    assert!((m.duration() - seconds).abs() < 0.01, "{what}: {} s", m.duration());
    let speed = |t: f64| (m.at(t + 1e-3).eye - m.at(t - 1e-3).eye).len() / 2e-3;
    assert!(speed(0.002) < 0.05 && speed(m.duration() - 0.002) < 0.05, "{what} starts and ends softly");
    let inside = m.at(0.0).eye.z < 2.7 && (0.0..10.0).contains(&m.at(0.0).eye.x) && (0.0..5.0).contains(&m.at(0.0).eye.y);
    for i in 0..=20 {
        let t = m.duration() * f64::from(i) / 20.0;
        let q = m.at(t);
        let lens = tour::lens_of(q.fov);
        assert!((23.9..50.1).contains(&lens), "{what}: {lens} mm");
        if inside {
            assert!((0.99..1.61).contains(&q.eye.z), "{what}: {} m high", q.eye.z);
            assert!(speed(t.clamp(0.002, m.duration() - 0.002)) < 0.9, "{what} is slow");
        }
        // Nothing near the lens, in the middle of the picture nor at its edges.
        for (x, y) in [(0.0, 0.0), (0.9, 0.0), (-0.9, 0.0), (0.0, 0.5), (0.0, -0.5)] {
            let free = solids.free(q.eye, ray(&q, x, y), 5.0);
            assert!(free > CLEAR * 0.95, "{what} at {t}: {free:?} m from the lens");
        }
    }
}

fn ray(q: &Pose, x: f64, y: f64) -> Vec3 {
    let (f, r) = (q.forward(), q.right());
    let t = (q.fov / 2.0).tan();
    (f + r * (x * t) + r.cross(f) * (y * t)).normalized()
}

/// Where a point is in the picture: -1 to 1 across its width.
fn across(q: &Pose, p: Vec3) -> f64 {
    let v = p - q.eye;
    v.dot(q.right()) / v.dot(q.forward()) / (q.fov / 2.0).tan()
}

#[test]
fn every_kind_of_shot_of_a_room_keeps_the_rules() {
    let d = small_house();
    let sofa = handle_of(&d, "Sofa");
    let room = handle_of(&d, "Living room");
    for (kind, _) in ShotKind::ALL {
        for about in [About::Room(room), About::Things(vec![sofa])] {
            let s = with(&d, |x| x.shot(kind, &about, kind.seconds())).unwrap_or_else(|e| panic!("{}: {e}", kind.name()));
            assert!(s.score > 0.0 && s.kind == kind);
            keeps_the_rules(&d, &s, kind.seconds());
            assert!(s.stops.len() > 1);
        }
    }
}

#[test]
fn the_subject_is_on_a_third_and_not_in_the_middle() {
    let d = small_house();
    let table = handle_of(&d, "Low table");
    let s = with(&d, |x| x.shot(ShotKind::PushIn, &About::Things(vec![table]), 4.0)).unwrap();
    let m = Motion::new(&s.stops, false).unwrap();
    let x = across(&m.at(4.0), Vec3::new(3.15, 2.7, 0.2)).abs();
    assert!((0.12..0.5).contains(&x), "{x}");
    // It goes towards it.
    let far = |t: f64| (m.at(t).eye - Vec3::new(3.15, 2.7, 0.2)).len();
    assert!(far(4.0) < far(0.0) - 0.2);
}

#[test]
fn what_the_view_shows_is_filmed_from_where_it_is() {
    let d = small_house();
    let eye = Vec3::new(1.0, 1.2, 1.4);
    let q = Pose { eye, azimuth: 0.7, elevation: 0.1, distance: 3.0, fov: tour::fov_of(28.0), ..Pose::default() };
    let s = with(&d, |x| x.shot(ShotKind::PushIn, &About::Seen(q), 4.0)).unwrap();
    let m = Motion::new(&s.stops, false).unwrap();
    assert!((m.at(0.0).eye - eye).len() < 1e-6 && (m.at(0.0).azimuth - 0.7).abs() < 1e-6);
}

#[test]
fn a_film_begins_and_ends_outside_and_changes_its_moves() {
    let d = small_house();
    let film = with(&d, |x| x.film()).unwrap();
    let kinds: Vec<&str> = film.iter().map(|s| s.kind.name()).collect();
    assert!((4..=10).contains(&film.len()), "{kinds:?}");
    assert!(film.first().unwrap().handle.is_none() && film.last().unwrap().handle.is_none(), "{kinds:?}");
    assert!(["Living room", "Bedroom"].iter().all(|r| film.iter().any(|s| s.name == *r)), "{film:?}");
    assert!(film.windows(2).all(|w| w[0].kind != w[1].kind), "{kinds:?}");
    for s in &film {
        keeps_the_rules(&d, s, s.kind.seconds());
    }
    let m = Motion::new(&tour::cut_together(&film), false).unwrap();
    assert_eq!(m.shots().len(), film.len());
    assert!((m.duration() - film.iter().map(|s| s.kind.seconds()).sum::<f64>()).abs() < 0.05);
    // Nothing is chance.
    let again = with(&d, |x| x.film()).unwrap();
    assert!(film.iter().zip(&again).all(|(a, b)| a.stops == b.stops && a.kind == b.kind));
}

#[test]
fn a_drawing_with_nothing_to_film_says_so() {
    let empty = metres();
    assert!(with(&empty, |x| x.film()).is_err());
    assert!(with(&empty, |x| x.shot(ShotKind::Slide, &About::Building, 4.0)).is_err());
    assert!(with(&empty, |x| x.shot(ShotKind::Slide, &About::Room(Handle(77)), 4.0)).is_err());
    assert!(with(&empty, |x| x.shot(ShotKind::Slide, &About::Things(vec![Handle(77)]), 4.0)).is_err());
    // Rooms without a roof and hardly any furniture: whatever comes is a film or a plain answer.
    let bare = house(1.0);
    if let Ok(f) = with(&bare, |x| x.film()) {
        assert!(!f.is_empty());
    }
    // Numbers from a damaged file.
    let mut odd = small_house();
    let m = Model3d::new("Odd", Category3d::Furniture, Shape3d::Box { size: Vec3::new(1.0, 1.0, 1.0) });
    put(&mut odd, Model3d { placement: Mat4::IDENTITY.mul(&at(9e5, -9e5, 0.0)), ..m });
    let _ = with(&odd, |x| x.film());
}
