//! How the camera of a tour moves, what is in its way, and the ready-made tours.

use bidcad_doc::*;
use bidcad_geom::Vec3;
use bidcad_scene::tour::{self, Motion, Orbit, Pose, RoomTour, Sample, Solids};
use bidcad_scene::{BuildOptions, Scene, build};

use crate::help::*;

pub fn stop(p: (f64, f64, f64), t: (f64, f64, f64), seconds: f64) -> TourStop3d {
    TourStop3d { position: Vec3::new(p.0, p.1, p.2), target: Vec3::new(t.0, t.1, t.2), seconds, ..Default::default() }
}

/// Largest change of speed from one step to the next, of the eye (m/s) and of the look (rad/s).
pub fn jerk(m: &Motion) -> (f64, f64) {
    let h = 1e-3;
    let n = (m.duration() / h) as usize;
    let p: Vec<Pose> = (0..=n).map(|i| m.at(i as f64 * h)).collect();
    let mut worst = (0.0f64, 0.0f64);
    for w in p.windows(3) {
        let v = |a: &Pose, b: &Pose| (b.eye - a.eye) * (1.0 / h);
        let turn = |a: &Pose, b: &Pose| (b.forward() - a.forward()) * (1.0 / h);
        worst.0 = worst.0.max((v(&w[1], &w[2]) - v(&w[0], &w[1])).len());
        worst.1 = worst.1.max((turn(&w[1], &w[2]) - turn(&w[0], &w[1])).len());
    }
    worst
}

/// A house of three rooms in a row, a door in each wall between them and one to the outside.
pub fn house(open: f64) -> Drawing {
    let mut d = metres();
    let door = |offset: f64| Opening3d { kind: OpeningKind::Door, offset, width: 0.9, height: 2.1, open, ..Default::default() };
    let mut wall = |a: (f64, f64), b: (f64, f64), openings: Vec<Opening3d>| {
        let shape = Shape3d::Wall { path: line(&[a, b]), closed: false, thickness: 0.15, height: 2.7, side: WallSide::Center, openings };
        put(&mut d, Model3d::new("Wall", Category3d::Wall, shape));
    };
    wall((0.0, 0.0), (12.0, 0.0), vec![door(1.5)]);
    wall((12.0, 0.0), (12.0, 4.0), vec![]);
    wall((12.0, 4.0), (0.0, 4.0), vec![]);
    wall((0.0, 4.0), (0.0, 0.0), vec![]);
    wall((4.0, 0.0), (4.0, 4.0), vec![door(2.6)]);
    wall((8.0, 0.0), (8.0, 4.0), vec![door(0.5)]);
    for (i, name) in ["Hall", "Kitchen", "Bedroom"].iter().enumerate() {
        let x = i as f64 * 4.0;
        let mut m = Model3d::new(
            *name,
            Category3d::Floor,
            Shape3d::Slab { profile: profile(&[(x, 0.0), (x + 4.0, 0.0), (x + 4.0, 4.0), (x, 4.0)]), thickness: 0.2 },
        );
        m.info.insert("room".into(), (*name).into());
        put(&mut d, m);
    }
    let block = |size: (f64, f64, f64), x: f64, y: f64| Model3d {
        placement: at(x, y, 0.0),
        ..Model3d::new("Table", Category3d::Furniture, Shape3d::Box { size: Vec3::new(size.0, size.1, size.2) })
    };
    put(&mut d, block((1.4, 0.9, 0.75), 5.4, 1.4));
    put(&mut d, block((1.6, 2.0, 0.5), 9.3, 1.9));
    d
}

pub fn made(d: &Drawing) -> Scene {
    build(d, &BuildOptions::default())
}

#[test]
fn speed_never_jumps_and_the_camera_rests_at_both_ends_and_at_pauses() {
    let mut stops = vec![
        stop((0.0, 0.0, 1.6), (5.0, 0.0, 1.6), 2.0),
        stop((3.0, 1.0, 1.6), (3.0, 6.0, 1.0), 5.0),
        stop((3.5, 4.0, 1.7), (0.0, 4.0, 1.0), 1.0),
        stop((9.0, 4.0, 3.0), (9.0, 0.0, 0.0), 3.0),
        stop((9.0, -4.0, 3.0), (9.0, 0.0, 0.0), 3.0),
    ];
    stops[2].pause = 1.5;
    stops[3].lens = 50.0;
    for closed in [false, true] {
        let m = Motion::new(&stops, closed).unwrap();
        assert!((m.duration() - if closed { 15.5 } else { 12.5 }).abs() < 1e-9);
        // A step takes a millisecond: speed changes by what an acceleration gives in it.
        let (v, w) = jerk(&m);
        assert!(v < 0.05 && w < 0.05, "closed {closed}: {v} {w}");
        let t = m.arrivals();
        for (s, t) in stops.iter().zip(&t) {
            let p = m.at(*t);
            assert!((p.eye - s.position).len() < 1e-9 && (p.target() - s.target).len() < 1e-6, "{p:?} {s:?}");
        }
        let speed = |t: f64| (m.at(t + 1e-4).eye - m.at(t - 1e-4).eye).len() / 2e-4;
        assert!(speed(1e-4) < 0.01 && speed(m.duration() - 1e-4) < 0.01);
        assert!((0..15).all(|i| speed(t[2] + 0.01 + f64::from(i) * 0.1) < 1e-9 || i > 13));
    }
}

#[test]
fn a_look_at_one_point_stays_on_it_and_never_whips_round() {
    let c = (0.0, 0.0, 1.0);
    let list: Vec<TourStop3d> = (0..5)
        .map(|i| {
            let a = f64::from(i) * 1.1;
            stop((4.0 * a.cos(), 4.0 * a.sin(), 1.5), c, 2.0)
        })
        .collect();
    let m = Motion::new(&list, false).unwrap();
    for i in 0..=80 {
        let p = m.at(f64::from(i) * 0.1);
        assert!((p.target() - Vec3::new(0.0, 0.0, 1.0)).len() < 1e-6);
    }
    // Targets on both sides of the eye: it turns, and never faster than about the way needs.
    let m = Motion::new(&[stop((0.0, 0.0, 1.6), (0.0, 1.0, 1.6), 4.0), stop((0.0, 1.0, 1.6), (0.1, 0.0, 1.6), 1.0)], false).unwrap();
    let most = (0..400).map(|i| (m.at(f64::from(i + 1) * 0.01).forward() - m.at(f64::from(i) * 0.01).forward()).len() / 0.01).fold(0.0, f64::max);
    assert!(most < 1.3, "{most}");
}

#[test]
fn frames_are_seconds_times_rate() {
    let m = Motion::new(&[stop((0.0, 0.0, 1.6), (5.0, 0.0, 1.6), 6.0), stop((3.0, 0.0, 1.6), (8.0, 0.0, 1.6), 1.0)], false).unwrap();
    assert_eq!([24.0, 30.0, 60.0].map(|f| m.frames(f)), [144, 180, 360]);
}

#[test]
fn the_whole_circle_of_a_top_view_is_harmless() {
    let mut list = vec![stop((0.0, 0.0, 9.0), (0.0, 0.0, 0.0), 2.0), stop((1.0, 0.0, 9.0), (1.0, 0.0, 0.0), 2.0)];
    let m = Motion::new(&list, true).unwrap();
    assert!((0..40).all(|i| m.at(f64::from(i) * 0.1).forward().z < -0.999));
    list[1].position.x = f64::NAN;
    assert_eq!(Motion::new(&list, true).unwrap().stretches(), 0);
    list[0].lens = f64::INFINITY;
    assert!(Motion::new(&list, true).is_none() && Motion::new(&[], false).is_none());
    // Damaged numbers of any kind give a camera all the same.
    let odd = TourStop3d {
        position: Vec3::new(1e300, -1e300, 0.0),
        target: Vec3::ZERO,
        lens: -1.0,
        seconds: f64::NAN,
        pause: -5.0,
        flow: 9.0,
        ..Default::default()
    };
    let m = Motion::new(&[odd.clone(), TourStop3d::default(), odd], true).unwrap();
    for t in [f64::NAN, -1.0, 0.0, 0.5, 1e300] {
        let p = m.at(t);
        assert!(p.fov.is_finite() && p.azimuth.is_finite() && p.elevation.is_finite());
    }
}

#[test]
fn a_stretch_through_a_wall_is_named_and_one_through_a_door_is_not() {
    let d = house(1.0);
    let scene = made(&d);
    let solids = Solids::new(&d, &scene, None);
    let through = |a: (f64, f64, f64), b: (f64, f64, f64)| {
        let m = Motion::new(&[stop(a, (100.0, a.1, 1.6), 3.0), stop(b, (100.0, b.1, 1.6), 3.0)], false).unwrap();
        tour::crossings(&m, &solids)
    };
    let hit = through((2.0, 1.0, 1.6), (6.0, 1.0, 1.6));
    assert_eq!(hit.len(), 1);
    assert_eq!((hit[0].category, hit[0].stretch), (Some(Category3d::Wall), 0));
    assert!((hit[0].at.x - 4.0).abs() < 0.2, "{hit:?}");
    // The door of the kitchen is at y 3.05.
    assert_eq!(through((2.0, 3.0, 1.6), (6.0, 3.0, 1.6)), []);
    // Through the table, and through the floor to the ground.
    assert_eq!(through((6.0, 1.0, 0.4), (6.0, 3.0, 0.4)).first().and_then(|c| c.category), Some(Category3d::Furniture));
    assert_eq!(through((2.0, 2.0, 1.6), (2.0, 2.0, -3.0)).first().and_then(|c| c.category), Some(Category3d::Floor));
    // Beginning inside the bed.
    assert!(!through((10.0, 2.5, 0.3), (10.0, 2.6, 0.3)).is_empty());
}

#[test]
fn the_tour_of_the_rooms_goes_through_the_doors_and_nothing_else() {
    for open in [0.0, 1.0] {
        let d = house(open);
        let scene = made(&d);
        let solids = Solids::new(&d, &scene, None);
        let rooms = tour::rooms(&d);
        assert_eq!(rooms.len(), 3);
        let made = tour::rooms_in_order(&scene, &solids, &rooms, &RoomTour::default()).unwrap();
        let names: Vec<&str> = made.visits.iter().map(|v| v.0.as_str()).collect();
        assert_eq!(names, ["Hall", "Kitchen", "Bedroom"]);
        assert!(made.left_out.is_empty());
        let m = Motion::new(&made.stops, false).unwrap();
        assert_eq!(tour::crossings(&m, &solids), []);
        // At eye height all the way, inside, and through both doors in between.
        for i in 0..(m.duration() * 10.0) as usize {
            let e = m.at(i as f64 / 10.0).eye;
            assert!((e.z - 1.6).abs() < 0.05 && (0.1..11.9).contains(&e.x) && (0.1..3.9).contains(&e.y), "{e:?}");
        }
        let doors: Vec<usize> = tour::doors_passed(&m, &solids).into_iter().map(|d| d.1).collect();
        assert_eq!(doors.len(), 2);
        assert_eq!(doors.iter().filter(|d| solids.doors[**d].shut()).count(), if open < 0.5 { 2 } else { 0 });
        let (v, w) = jerk(&m);
        assert!(v < 0.05 && w < 0.05, "{v} {w}");
        // Few enough to change by hand, and not a rush.
        assert!((5..60).contains(&made.stops.len()), "{}", made.stops.len());
        let fast = (0..(m.duration() * 20.0) as usize)
            .map(|i| (m.at((i + 1) as f64 / 20.0).eye - m.at(i as f64 / 20.0).eye).len() * 20.0)
            .fold(0.0, f64::max);
        assert!(fast < 1.8, "{fast}");
    }
}

#[test]
fn rooms_are_visited_in_the_order_asked_for_and_closed_ones_are_left_out() {
    let mut d = house(1.0);
    let mut m = Model3d::new(
        "Attic",
        Category3d::Floor,
        Shape3d::Slab { profile: profile(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]), thickness: 0.2 },
    );
    m.placement = at(0.0, 0.0, 3.0);
    put(&mut d, m);
    let scene = made(&d);
    let solids = Solids::new(&d, &scene, None);
    let rooms = tour::rooms(&d);
    let made = tour::rooms_in_order(&scene, &solids, &rooms, &RoomTour::default()).unwrap();
    assert_eq!(made.left_out.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Attic"]);
    let of = |n: &str| rooms.iter().find(|r| r.name == n).unwrap().handle;
    let o = RoomTour { order: vec![of("Bedroom"), of("Hall")], ..RoomTour::default() };
    let made = tour::rooms_in_order(&scene, &solids, &rooms, &o).unwrap();
    assert_eq!(made.visits.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Bedroom", "Hall"]);
    assert!(tour::rooms_in_order(&scene, &solids, &[], &RoomTour::default()).is_err());
}

#[test]
fn stairs_lead_to_the_rooms_upstairs() {
    let mut d = metres();
    for (z, hole) in [(0.0, false), (2.7, true)] {
        let mut p = profile(&[(0.0, 0.0), (8.0, 0.0), (8.0, 6.0), (0.0, 6.0)]);
        if hole {
            p.holes.push(line(&[(1.0, 0.6), (2.2, 0.6), (2.2, 4.6), (1.0, 4.6)]));
        }
        let mut m = Model3d::new(if hole { "Bedroom" } else { "Living" }, Category3d::Floor, Shape3d::Slab { profile: p, thickness: 0.2 });
        m.placement = at(0.0, 0.0, z);
        put(&mut d, m);
    }
    let stair = Shape3d::Stair { kind: StairKind::Straight, width: 1.0, height: 2.7, run: 3.9, steps: 15, railing: false };
    put(&mut d, Model3d { placement: at(1.1, 0.7, 0.0), ..Model3d::new("Stair", Category3d::Stair, stair) });
    let scene = made(&d);
    let solids = Solids::new(&d, &scene, None);
    let made = tour::rooms_in_order(&scene, &solids, &tour::rooms(&d), &RoomTour::default()).unwrap();
    assert_eq!(made.visits.len(), 2, "{:?}", made.left_out);
    let m = Motion::new(&made.stops, false).unwrap();
    assert_eq!(tour::crossings(&m, &solids), []);
    let top = (0..(m.duration() * 10.0) as usize).map(|i| m.at(i as f64 / 10.0).eye.z).fold(0.0, f64::max);
    assert!((top - 4.3).abs() < 0.1, "{top}");
}

#[test]
fn a_way_between_two_places_goes_through_the_door_or_round_the_house() {
    let d = house(1.0);
    let scene = made(&d);
    let solids = Solids::new(&d, &scene, None);
    let pose = |x: f64, y: f64, z: f64| Pose { eye: Vec3::new(x, y, z), azimuth: 0.0, elevation: 0.0, distance: 3.0, fov: 1.2, ..Pose::default() };
    let clear = |a: Pose, b: Pose| {
        let (leg, stops) = tour::route(&scene, &solids, a, b, None).unwrap();
        let m = Motion::new(&stops, false).unwrap();
        assert_eq!(tour::crossings(&m, &solids), [], "{leg:?} {:?} {:?}", a.eye, b.eye);
        assert!((stops[0].position - a.eye).len() < 2e-3 && (stops.last().unwrap().position - b.eye).len() < 2e-3);
        leg
    };
    assert_eq!(clear(pose(2.0, 1.0, 1.6), pose(6.0, 1.0, 1.6)), tour::Leg::OnFoot);
    assert_eq!(clear(pose(6.0, -5.0, 2.4), pose(6.0, 9.0, 2.4)), tour::Leg::Around);
    // From the air into a room.
    clear(pose(-10.0, -10.0, 8.0), pose(10.0, 1.2, 1.6));
    clear(pose(10.0, 1.2, 1.6), pose(-10.0, -10.0, 8.0));
    // Inside the wall there is none.
    assert!(tour::route(&scene, &solids, pose(2.0, 2.0, 1.6), pose(2.0, 2.0, -2.0), None).is_none());
}

#[test]
fn the_orbit_looks_at_the_building_from_outside() {
    let d = house(0.0);
    let scene = made(&d);
    let solids = Solids::new(&d, &scene, None);
    let o = Orbit { around: tour::building(&scene).unwrap(), lens: 28.0, seconds: 24.0, radius: None, height: None, from: 0.0, clockwise: false };
    let (stops, clear) = tour::orbit(&o, &solids);
    assert!(clear);
    let m = Motion::new(&stops, true).unwrap();
    let mut far = (f64::INFINITY, 0.0f64);
    for i in 0..240 {
        let p = m.at(f64::from(i) * m.duration() / 240.0);
        let r = (p.eye - stops[0].target).xy().len();
        far = (far.0.min(r), far.1.max(r));
        assert!((p.target() - stops[0].target).len() < 1e-6);
    }
    assert!(far.0 > 8.0 && far.1 / far.0 < 1.03, "{far:?}");
}

#[test]
fn a_recording_becomes_a_few_stops_close_to_it() {
    // Ten seconds of a walk round a corner at 60 moments a second, then two of standing still.
    let walk = |t: f64| {
        let s = t.min(10.0);
        let p = if s < 5.0 { (s, 0.0) } else { (5.0, s - 5.0) };
        Pose {
            eye: Vec3::new(p.0, p.1, 1.6),
            azimuth: std::f64::consts::FRAC_PI_2 * (1.0 - ((s - 4.0) / 2.0).clamp(0.0, 1.0)),
            elevation: 0.0,
            distance: 2.0,
            fov: 1.2,
            ..Pose::default()
        }
    };
    let list: Vec<Sample> = (0..=720).map(|i| f64::from(i) / 60.0).map(|time| Sample { time: 100.0 + time, pose: walk(time) }).collect();
    let stops = tour::simplify(&list, tour::Close::RECORDED, 100, &|_| Vec::new());
    assert!((3..12).contains(&stops.len()), "{}", stops.len());
    let m = Motion::new(&stops, false).unwrap();
    assert!((m.duration() - 12.0).abs() < 0.1);
    for i in 0..=120 {
        let t = f64::from(i) / 10.0;
        assert!((m.at(t).eye - walk(t).eye).len() < 0.15, "{t}");
    }
    assert!(stops.last().unwrap().pause > 1.0 || stops.len() > 3);
    // A hand that stops for a blink makes no pause.
    let shaky: Vec<Sample> = (0..=240)
        .map(|i| f64::from(i) / 60.0)
        .map(|time| Sample { time, pose: walk(if time < 2.0 { time } else { (time - 0.1).max(2.0) }) })
        .collect();
    let stops = tour::simplify(&shaky, tour::Close { off: 0.005, ..tour::Close::RECORDED }, 100, &|_| Vec::new());
    assert!(stops.iter().all(|s| s.pause == 0.0 || s.pause >= 0.2), "{stops:?}");
    let whole = Motion::new(&stops, false).unwrap().duration();
    assert!((whole - 4.0).abs() < 1e-6, "{whole} {:?}", stops.iter().map(|s| (s.position.x, s.seconds, s.pause)).collect::<Vec<_>>());
    // Nonsense is left out.
    let odd = [Sample { time: f64::NAN, pose: walk(0.0) }, list[0], list[0], Sample { time: 99.0, pose: walk(1.0) }];
    assert_eq!(tour::simplify(&odd, tour::Close::RECORDED, 100, &|_| Vec::new()).len(), 1);
}

#[test]
fn cameras_in_corners_high_up_and_beside_doors_are_joined_without_touching_anything() {
    let d = house(1.0);
    let scene = made(&d);
    let solids = Solids::new(&d, &scene, None);
    let pose =
        |x: f64, y: f64, z: f64, azimuth: f64| Pose { eye: Vec3::new(x, y, z), azimuth, elevation: 0.1, distance: 3.0, fov: 1.2, ..Pose::default() };
    // From the garden, over the roof, to a corner 5 cm from two walls, to beside a door.
    let cameras =
        [pose(-6.0, -6.0, 1.5, 0.8), pose(20.0, 14.0, 6.0, -2.4), pose(0.13, 0.13, 1.2, 0.8), pose(4.4, 2.6, 1.5, -1.6), pose(11.0, 3.6, 1.6, 3.0)];
    let (stops, blocked) = tour::through(&scene, &solids, &cameras, None);
    assert!(blocked.is_empty(), "{blocked:?} {stops:?}");
    let m = Motion::new(&stops, false).unwrap();
    assert_eq!(tour::crossings(&m, &solids), []);
    // It comes to rest at every camera, exactly where it is.
    for c in &cameras[1..] {
        let s = stops.iter().find(|s| (s.position - c.eye).len() < 2e-3).unwrap_or_else(|| panic!("{:?}", c.eye));
        assert!(s.pause >= 0.6, "{s:?}");
    }
}

#[test]
fn a_door_is_not_opened_in_front_of_a_camera() {
    let d = house(0.0);
    let scene = made(&d);
    let solids = Solids::new(&d, &scene, None);
    let door = &solids.doors[0];
    let (along, across, half) = (door.along.to3(0.0), door.along.perp().to3(0.0), door.width / 2.0);
    assert_eq!(door.opening(&[door.at + across * 2.0, door.at + along * (half + 1.0)]), 1.0);
    for side in [1.0, -1.0] {
        let part = door.opening(&[door.at + along * (half * side) + across * 0.5]);
        assert!((0.75..0.9).contains(&part), "{part}");
        // In front of the leaf it is not in the way.
        assert_eq!(door.opening(&[door.at + along * ((half - 0.12) * side) + across * 0.3]), 1.0);
    }
}

#[test]
fn the_lens_of_a_camera_opens_as_its_f_number_says() {
    let pose = |blur: f64, focus: f64| Pose { fov: 2.0 * (18.0f64 / 50.0).atan(), blur, focus, distance: 3.0, ..Pose::default() }.camera("");
    // A lens of 50 mm at f/2 is open 25 mm wide.
    let c = pose(2.0, 0.0);
    assert!((c.opening - 0.0125).abs() < 1e-9 && c.focus == 3.0, "{c:?}");
    assert_eq!(pose(2.0, 1.5).focus, 1.5);
    assert_eq!(pose(0.0, 0.0).opening, 0.0);
    assert_eq!(pose(f64::NAN, 0.0).opening, 0.0);
}

#[test]
fn what_is_wrong_with_the_picture_of_a_shot_is_told_where_it_is_worst() {
    use tour::FaultKind as K;
    let d = house(0.0);
    let scene = made(&d);
    let solids = Solids::new(&d, &scene, None);
    let cut = |s: TourStop3d| TourStop3d { cut: true, ..s };
    let of = |stops: &[TourStop3d]| {
        let m = Motion::new(stops, false).unwrap();
        tour::review(&m, &solids, &tour::rooms(&d)).into_iter().map(|f| (f.shot, f.kind, f.time)).collect::<Vec<_>>()
    };
    // The house from outside, slowly.
    let good = [stop((-6.0, -8.0, 1.6), (6.0, 2.0, 1.4), 4.0), stop((-3.0, -9.0, 1.6), (6.0, 2.0, 1.4), 4.0)];
    assert_eq!(of(&good), []);
    // Then a bare wall of the hall, a table against the lens, the sky, and along the street in no time.
    let all = [
        good[0].clone(),
        good[1].clone(),
        cut(stop((2.0, 2.0, 1.6), (0.0, 2.0, 1.5), 4.0)),
        stop((2.1, 2.0, 1.6), (0.0, 2.0, 1.5), 4.0),
        cut(stop((6.1, 1.2, 0.5), (6.1, 1.8, 0.5), 3.0)),
        stop((6.2, 1.2, 0.5), (6.2, 1.8, 0.5), 3.0),
        cut(stop((-6.0, -8.0, 1.6), (-6.0, -7.0, 9.0), 3.0)),
        stop((-6.1, -8.0, 1.6), (-6.1, -7.0, 9.0), 3.0),
        cut(stop((0.0, -10.0, 1.6), (6.0, 2.0, 1.4), 0.6)),
        stop((20.0, -10.0, 1.6), (6.0, 2.0, 1.4), 3.0),
    ];
    let found = of(&all);
    let kinds: Vec<_> = found.iter().map(|f| (f.0, f.1)).collect();
    for want in [(1, K::FacesWall), (2, K::TooClose), (3, K::Nothing), (4, K::TooFast), (4, K::TurnsFast)] {
        assert!(kinds.contains(&want), "{want:?} in {kinds:?}");
    }
    assert!(kinds.iter().all(|k| k.0 > 0), "{kinds:?}");
    let spans = Motion::new(&all, false).unwrap().shots();
    assert!(found.iter().all(|f| spans[f.0].from <= f.2 && f.2 <= spans[f.0].to), "{found:?}");
}

#[test]
fn a_still_camera_does_not_turn_too_fast_at_the_end_of_a_shot_of_any_length() {
    let d = house(0.0);
    let solids = Solids::new(&d, &made(&d), None);
    for k in 1..60 {
        let from = |long: f64| stop((-6.0, -8.0, 1.6), (6.0, 2.0, 1.4), long);
        let m = Motion::new(&[from(3.0 + 0.35 * f64::from(k)), from(1.0), TourStop3d { cut: true, ..from(2.0) }], false).unwrap();
        assert_eq!(tour::review(&m, &solids, &[]), [], "{k}");
    }
}

#[test]
fn a_camera_under_a_roof_is_too_fast_sooner_than_one_in_the_open() {
    let run = [stop((8.6, 3.4, 1.6), (12.0, 2.0, 1.0), 0.8), stop((11.0, 3.4, 1.6), (14.4, 2.0, 1.0), 0.8)];
    let fast = |d: &Drawing| {
        let solids = Solids::new(d, &made(d), None);
        let m = Motion::new(&run, false).unwrap();
        tour::review(&m, &solids, &tour::rooms(d)).iter().any(|f| f.kind == tour::FaultKind::TooFast)
    };
    let mut d = house(0.0);
    assert!(!fast(&d), "open above");
    let shape = Shape3d::Slab { profile: profile(&[(0.0, 0.0), (12.0, 0.0), (12.0, 4.0), (0.0, 4.0)]), thickness: 0.2 };
    put(&mut d, Model3d { placement: at(0.0, 0.0, 2.7), ..Model3d::new("Roof", Category3d::Roof, shape) });
    assert!(fast(&d), "roofed");
}

#[test]
fn a_shot_of_grass_and_the_wall_of_the_plot_is_told() {
    let mut d = house(0.0);
    let shape = Shape3d::Box { size: Vec3::new(40.0, 0.2, 2.0) };
    put(&mut d, Model3d { placement: at(-14.0, 14.0, 0.0), ..Model3d::new("Plot wall", Category3d::Site, shape) });
    let of = |to: (f64, f64, f64)| {
        let solids = Solids::new(&d, &made(&d), None);
        let m = Motion::new(&[stop((6.0, 6.0, 1.6), to, 4.0), stop((6.4, 6.0, 1.6), to, 4.0)], false).unwrap();
        tour::review(&m, &solids, &tour::rooms(&d)).iter().map(|f| f.kind).collect::<Vec<_>>()
    };
    assert_eq!(of((6.2, 14.0, 1.4)), [tour::FaultKind::Empty]);
    // From farther off the house itself is worth it.
    assert!(!of((6.2, 4.0, 1.4)).contains(&tour::FaultKind::Empty));
}

#[test]
fn a_part_of_an_open_room_is_what_stands_there() {
    let mut d = metres();
    let mut floor = Model3d::new(
        "Floor",
        Category3d::Floor,
        Shape3d::Slab { profile: profile(&[(0.0, 0.0), (9.0, 0.0), (9.0, 5.0), (0.0, 5.0)]), thickness: 0.2 },
    );
    floor.info.insert("room".into(), "LIVING, DINING AND KITCHEN".into());
    put(&mut d, floor);
    let mut thing = |id: &str, x: f64, y: f64| {
        let shape = Shape3d::Component { id: id.into(), params: Default::default() };
        put(&mut d, Model3d { placement: at(x, y, 0.0), ..Model3d::new(id, Category3d::Furniture, shape) })
    };
    let (sofa, island) = (thing("sofa.corner", 2.0, 2.0), thing("kitchen.island", 7.0, 2.0));
    thing("sofa.outdoor", 2.0, 9.0);
    thing("refrigerator", 8.5, 4.5);
    let rooms = tour::rooms(&d);
    let of = |word: &str| tour::part_of_room(&d, &rooms[0], word);
    assert_eq!((of("Kitchen"), of("cocina"), of("living"), of("Sala")), (vec![island], vec![island], vec![sofa], vec![sofa]));
    // Nothing to dine at; all of it; no word for a room.
    for word in ["dining", "LIVING, DINING AND KITCHEN", "", "sesame"] {
        assert_eq!(of(word), [], "{word}");
    }
    assert_eq!(tour::room_for(&rooms, "Comedor", &[]).map(|r| r.handle), Some(rooms[0].handle));
    assert!(tour::room_for(&rooms, "garage", &[]).is_none() && tour::room_for(&rooms, "cocina", &[rooms[0].handle]).is_none());
}
