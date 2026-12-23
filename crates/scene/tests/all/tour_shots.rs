//! Cuts, time curves, leaning, focus and tracks of an animation.

use bidcad_doc::*;
use bidcad_geom::Vec3;
use bidcad_scene::tour::{self, Motion, Pose, Solids, Tracks};

use crate::tour::{house, jerk, made, stop};

fn with(s: TourStop3d, f: impl FnOnce(&mut TourStop3d)) -> TourStop3d {
    let mut s = s;
    f(&mut s);
    s
}

/// Speed of the eye by the places it is at.
fn speed(m: &Motion, t: f64) -> f64 {
    (m.at(t + 1e-4).eye - m.at(t - 1e-4).eye).len() / 2e-4
}

fn row(n: usize) -> Vec<TourStop3d> {
    (0..n).map(|i| stop((i as f64 * 2.0, (i % 2) as f64, 1.6), (i as f64 * 2.0 + 1.0, 9.0, 1.2), 2.0)).collect()
}

#[test]
fn a_cut_takes_no_time_and_no_speed_goes_over_it() {
    let mut list = row(5);
    list[2].cut = true;
    let m = Motion::new(&list, false).unwrap();
    assert_eq!(m.arrivals(), [0.0, 2.0, 2.0, 4.0, 6.0]);
    assert_eq!((m.duration(), m.frames(30.0), m.jumps()), (6.0, 180, vec![2.0]));
    // The end of a shot is looked at in that shot.
    let (_, end) = m.stretch(0).unwrap();
    assert!((m.at(end).eye - list[1].position).len() < 1e-6 && (m.at(2.0).eye - list[2].position).len() < 1e-9);
    // The moment of the cut belongs to the new shot, all before it to the old one.
    assert!((m.at(2.0).eye - list[2].position).len() < 1e-9);
    assert!((m.at(2.0 - 1e-6).eye - list[1].position).len() < 1e-4);
    assert!(speed(&m, 2.0 - 2e-3) < 0.02 && speed(&m, 2.0 + 2e-3) < 0.02 && speed(&m, 1.0) > 0.5);
    // Each shot moves as it would alone.
    let (a, b) = (Motion::new(&list[..2], false).unwrap(), Motion::new(&list[2..], false).unwrap());
    for i in 0..20 {
        let t = f64::from(i) * 0.1;
        assert!((m.at(t).eye - a.at(t).eye).len() < 1e-9 && (m.at(2.0 + t).eye - b.at(t).eye).len() < 1e-9);
    }
    let shots = m.shots();
    assert_eq!(shots.iter().map(|s| (s.first, s.last, s.from, s.to)).collect::<Vec<_>>(), [(0, 1, 0.0, 2.0), (2, 4, 2.0, 6.0)]);
    assert_eq!(m.lines(8).iter().map(|l| l.first().unwrap().1).collect::<Vec<_>>(), [list[0].position, list[2].position]);
    assert_eq!((m.stretch(1), m.stretch(2)), (None, Some((2.0, 4.0))));
    assert_eq!(m.speed(1.0) > 0.5, m.speed(2.0) < 0.01);
}

#[test]
fn a_still_shot_lasts_as_long_as_it_waits_and_a_closed_tour_may_begin_with_a_cut() {
    let list = vec![
        with(row(1).remove(0), |s| (s.cut, s.pause) = (true, 3.0)),
        with(stop((9.0, 9.0, 2.0), (0.0, 0.0, 1.0), 2.0), |s| s.cut = true),
        stop((9.0, 5.0, 2.0), (0.0, 0.0, 1.0), 2.0),
    ];
    let m = Motion::new(&list, true).unwrap();
    assert_eq!((m.duration(), m.arrivals()), (5.0, vec![0.0, 3.0, 5.0]));
    assert_eq!(m.shots().len(), 2);
    assert!((m.at(2.999).eye - list[0].position).len() < 1e-9 && speed(&m, 1.0) < 1e-9);
    // At its very end it still shows the last shot; again from the beginning it is the first.
    assert!((m.at(5.0).eye - list[2].position).len() < 1e-9);
    assert_eq!(m.lines(4).len(), 2);
    // Without the cut it goes back.
    let m = Motion::new(&[TourStop3d { cut: false, ..list[0].clone() }, list[1].clone(), list[2].clone()], true).unwrap();
    assert_eq!(m.duration(), 7.0);
    assert!((m.at(7.0).eye - list[0].position).len() < 1e-9);
}

#[test]
fn a_time_curve_says_how_fast_and_not_where() {
    let list = [stop((0.0, 0.0, 1.6), (0.0, 9.0, 1.6), 4.0), stop((8.0, 0.0, 1.6), (8.0, 9.0, 1.6), 1.0)];
    let go = |e: Ease3d| Motion::new(&[TourStop3d { ease: Some(e), ..list[0].clone() }, list[1].clone()], false).unwrap();
    let linear = go(Ease3d::LINEAR);
    assert!((1..40).all(|i| (linear.at(f64::from(i) * 0.1).eye.x - f64::from(i) * 0.2).abs() < 1e-6));
    let slow = go(Ease3d::IN);
    assert!(speed(&slow, 0.05) < 0.3 && speed(&slow, 3.9) > 2.5 && slow.at(2.0).eye.x < 4.0);
    let soft = go(Ease3d::IN_OUT);
    assert!(speed(&soft, 0.02) < 0.2 && speed(&soft, 3.98) < 0.2 && (soft.at(2.0).eye.x - 4.0).abs() < 1e-6);
    // It may go too far and come back.
    let over = go(Ease3d::Curve([0.3, 0.0, 0.4, 1.8]));
    assert!((0..40).any(|i| over.at(f64::from(i) * 0.1).eye.x > 8.1) && (over.at(4.0).eye.x - 8.0).abs() < 1e-9);
    // Held, it stays and then is there.
    let held = go(Ease3d::Hold);
    assert_eq!((held.at(3.999).eye, held.at(4.0).eye, held.jumps()), (list[0].position, list[1].position, vec![]));
    assert_eq!((held.stretch(0), held.duration()), (None, 4.0));
}

#[test]
fn smooth_stretches_take_over_the_speed_of_a_curve_beside_them() {
    let mut list = row(4);
    for e in [Ease3d::LINEAR, Ease3d::IN, Ease3d::OUT, Ease3d::IN_OUT, Ease3d::Curve([0.0, 1.0, 0.5, 0.2])] {
        list[1].ease = Some(e);
        let m = Motion::new(&list, false).unwrap();
        // At its ends: where it begins and where it is over.
        for t in [2.0, 4.0] {
            let (a, b) = (speed(&m, t - 2e-3), speed(&m, t + 2e-3));
            // Nothing smooth can follow what begins at once.
            let limit = if e == Ease3d::Curve([0.0, 1.0, 0.5, 0.2]) { f64::INFINITY } else { 0.12 };
            assert!((a - b).abs() < limit, "{e:?} at {t}: {a} {b}");
        }
    }
    // Two linear stretches at one pace do not slow down between them.
    let mut list: Vec<TourStop3d> = (0..3).map(|i| stop((f64::from(i) * 3.0, 0.0, 1.6), (f64::from(i) * 3.0, 9.0, 1.6), 3.0)).collect();
    list.iter_mut().for_each(|s| s.ease = Some(Ease3d::LINEAR));
    let m = Motion::new(&list, false).unwrap();
    assert!((1..60).all(|i| (speed(&m, f64::from(i) * 0.1) - 1.0).abs() < 1e-3));
    let (v, _) = jerk(&Motion::new(&row(6), false).unwrap());
    assert!(v < 0.05);
}

#[test]
fn roll_focus_and_blur_change_with_the_camera() {
    let list = vec![
        with(row(1).remove(0), |s| (s.roll, s.focus, s.blur) = (-20.0, 2.0, 2.0)),
        with(stop((4.0, 0.0, 1.6), (4.0, 8.0, 1.6), 2.0), |s| (s.roll, s.focus, s.blur) = (20.0, 0.0, 0.0)),
    ];
    let m = Motion::new(&list, false).unwrap();
    let (a, half, b) = (m.at(0.0), m.at(1.0), m.at(2.0));
    assert!((a.roll.to_degrees() + 20.0).abs() < 1e-9 && half.roll.abs() < 1e-9 && (b.roll.to_degrees() - 20.0).abs() < 1e-9);
    assert!((a.focus - 2.0).abs() < 1e-9 && (half.focus - 4.0).abs() < 1e-6 && (b.sharp() - 8.0).abs() < 1e-6);
    // The opening is what changes evenly: half open between f/2 and all sharp.
    assert!((a.blur - 2.0).abs() < 1e-9 && (half.blur - 4.0).abs() < 1e-6 && b.blur == 0.0);
    // Leaning to the right, the top of the camera goes to the right.
    let t = b.transform();
    assert!((t.m[0][1] - 20f64.to_radians().sin()).abs() < 1e-9 && (t.m[2][1] - 20f64.to_radians().cos()).abs() < 1e-9);
    let det = Vec3::new(t.m[0][0], t.m[1][0], t.m[2][0]).cross(Vec3::new(t.m[0][1], t.m[1][1], t.m[2][1]));
    assert!((det - Vec3::new(t.m[0][2], t.m[1][2], t.m[2][2])).len() < 1e-9);
    // Without them nothing is there.
    let p: Pose = Motion::new(&row(2), false).unwrap().at(0.7);
    assert_eq!((p.roll, p.focus, p.blur), (0.0, 0.0, 0.0));
}

#[test]
fn no_number_breaks_it() {
    let bad = [f64::NAN, f64::INFINITY, -1e308, 1e308, 0.0, -1.0];
    for (i, a) in bad.iter().enumerate() {
        let b = bad[(i + 1) % bad.len()];
        let odd = TourStop3d {
            seconds: *a,
            pause: b,
            flow: *a,
            roll: b,
            focus: *a,
            blur: b,
            cut: i % 2 == 0,
            ease: Some(Ease3d::Curve([*a, b, *a, b])),
            ..row(1).remove(0)
        };
        for e in [odd.ease, Some(Ease3d::Hold), Some(Ease3d::Curve([1.0, -1.0, 0.0, 2.0])), Some(Ease3d::Curve([0.0, 2.0, 1.0, -1.0]))] {
            let one = TourStop3d { ease: e, ..odd.clone() };
            for closed in [false, true] {
                let far = stop((1e150, -1e150, 3.0), (0.0, 0.0, 0.0), 1.0);
                let m = Motion::new(&[one.clone(), row(2).remove(1), one.clone(), far, one.clone()], closed).unwrap();
                for t in [f64::NAN, -1.0, 0.0, 0.01, 1.0, 1e9, m.duration()] {
                    let p = m.at(t);
                    assert!([p.azimuth, p.elevation, p.fov, p.roll, p.focus, p.blur, p.distance].iter().all(|v| v.is_finite()), "{p:?}");
                    assert!(p.eye.is_finite() && m.speed(t).is_finite());
                }
                assert!(m.shots().iter().all(|s| s.first <= s.last && s.from <= s.to));
                let _ = (m.line(9), m.frames(*a));
            }
        }
    }
}

#[test]
fn what_a_camera_stands_in_is_found_in_every_shot() {
    let d = house(1.0);
    let scene = made(&d);
    let solids = Solids::new(&d, &scene, None);
    let shot = |x: f64| with(stop((x, 1.0, 1.6), (x + 1.0, 1.2, 1.6), 1.0), |s| (s.cut, s.pause) = (true, 2.0));
    // Through walls from one shot to the next is no crossing; in a wall is one.
    let m = Motion::new(&[shot(2.0), shot(6.0), shot(4.0)], false).unwrap();
    let c = tour::crossings(&m, &solids);
    assert_eq!(c.iter().map(|c| (c.stretch, c.still, c.category)).collect::<Vec<_>>(), [(2, true, Some(Category3d::Wall))]);
}

fn track(channel: &str, keys: &[(f64, f64, Option<Ease3d>)]) -> Track3d {
    let keys = keys.iter().map(|(time, value, ease)| TrackKey3d { time: *time, value: *value, ease: *ease, ..Default::default() }).collect();
    Track3d { channel: channel.into(), keys, ..Default::default() }
}

#[test]
fn tracks_change_the_light_and_leave_alone_what_they_do_not_name() {
    let t = Tracks::new(&[
        track("exposure", &[(4.0, 2.0, None), (1.0, 0.0, None), (6.0, 2.0, None)]),
        track("sunAltitude", &[(0.0, 40.0, Some(Ease3d::LINEAR)), (10.0, -10.0, None)]),
        track("colour", &[(0.0, 1.0, None)]),
    ]);
    let at = |s: f64| t.value("exposure", s).unwrap();
    assert_eq!((at(-5.0), at(1.0), at(4.0), at(99.0)), (0.0, 0.0, 2.0, 2.0));
    assert!((0..60).all(|i| (0.0..=2.0).contains(&at(f64::from(i) * 0.1))) && at(2.0) < at(3.0));
    let l = t.at(5.0);
    assert!((l.sun_altitude.unwrap().to_degrees() - 15.0).abs() < 1e-9 && l.sun_azimuth.is_none() && l.sun());
    assert_eq!(t.value("colour", 0.0), None);
    let mut s = Scene3d { sun_azimuth: 1.0, ..Scene3d::default() };
    l.put(&mut s);
    assert_eq!((s.sun_azimuth, s.exposure), (1.0, 2.0));
    // Numbers of every kind.
    let bad = Tracks::new(&[track("sunAzimuth", &[(f64::NAN, 1.0, None), (1.0, 1e300, None), (1.0, -1e300, None), (2.0, f64::INFINITY, None)])]);
    assert!([f64::NAN, 0.0, 1.0, 1.5].iter().all(|s| bad.value("sunAzimuth", *s).unwrap().is_finite()));
}
