//! The brightness follows the eye: into a room and out of it, gently, and the same place is always the same picture.

use std::cell::Cell;

use super::*;

thread_local!(static NOW: Cell<f64> = const { Cell::new(0.0) });

const OUTSIDE: Vec3 = Vec3 { x: 7.0, y: -8.0, z: 0.0 };
const ROOM: Vec3 = Vec3 { x: 7.0, y: 3.0, z: 0.0 };

/// Standing in front of [`house`], one frame drawn.
fn before_the_house() -> View3d {
    let mut view = view_of(house(), 320.0, 200.0);
    view.set_options(Options3d { grid: false, ..view.options() });
    view.camera_mut().set_pose(Pose3d { azimuth: 0.0, elevation: 0.0, ..Pose3d::default() });
    view.camera_mut().stand(OUTSIDE);
    assert!(!frame(&mut view) && view.adapted == 0.0);
    view
}

/// One frame of nothing but the eye. True when it needs another one.
fn frame(view: &mut View3d) -> bool {
    let more = view.adapt();
    view.drawn_elsewhere();
    more
}

/// The brightness of every frame until it stays.
fn settle(view: &mut View3d) -> Vec<f32> {
    let mut all = vec![view.adapted];
    while frame(view) {
        all.push(view.adapted);
        assert!(all.len() < 500, "it never ends: {all:?}");
    }
    all.push(view.adapted);
    all
}

#[test]
fn view3d_an_eye_gets_used_to_a_room_and_to_the_garden() {
    let mut view = before_the_house();
    for (place, to) in [(ROOM, 1.0), (OUTSIDE, 0.0), (ROOM, 1.0)] {
        view.camera_mut().stand(place);
        let all = settle(&mut view);
        assert_eq!(all.last(), Some(&to));
        // Never at once, and always towards it.
        assert!(all.len() > 6 && all.windows(2).all(|w| (w[1] - w[0]).abs() < 0.2 && (to - w[1]).abs() <= (to - w[0]).abs()), "{all:?}");
    }
}

#[test]
fn view3d_the_eye_takes_its_time_however_many_frames_there_are() {
    let mut view = before_the_house();
    view.clock = || NOW.get();
    let mut took = Vec::new();
    for (ms, place) in [(8.0, ROOM), (40.0, OUTSIDE), (900.0, ROOM)] {
        // Nothing was drawn for a while.
        NOW.set(NOW.get() + 60_000.0);
        view.camera_mut().stand(place);
        let start = NOW.get();
        let first = view.adapted;
        assert!(frame(&mut view) && (view.adapted - first).abs() < 0.1, "it begins gently");
        loop {
            NOW.set(NOW.get() + ms);
            if !frame(&mut view) {
                break;
            }
        }
        took.push(NOW.get() - start);
    }
    assert!(took.iter().all(|t| (1500.0..=2800.0).contains(t)), "{took:?}");
}

#[test]
fn view3d_a_cut_of_a_tour_is_seen_at_once_and_the_eye_goes_on_after_it() {
    let mut view = before_the_house();
    view.camera_mut().stand(ROOM);
    view.adapt_by(1.0);
    assert!(!frame(&mut view) && view.adapted == 1.0);
    view.camera_mut().stand(OUTSIDE);
    assert_eq!(settle(&mut view).last(), Some(&0.0));
    // An image of a video takes one step, however often it is drawn.
    view.camera_mut().stand(ROOM);
    view.adapt_by(0.25);
    for _ in 0..5 {
        assert!(!frame(&mut view) && view.adapted == 0.25, "{}", view.adapted);
    }
}

#[test]
fn view3d_under_a_tree_one_is_in_the_garden() {
    let mut view = before_the_house();
    // In the middle of the round bush.
    view.camera_mut().set_pose(Pose3d { target: v(11.1, -0.4, 0.5), distance: 1.0, azimuth: 0.0, elevation: 0.0, ..Pose3d::default() });
    assert!(near(view.camera().eye(), v(11.1, -1.4, 0.5), 1e-9) && view.pick_ray(Ray { origin: view.camera().eye(), dir: Vec3::Z }).is_some());
    assert!(!frame(&mut view) && view.adapted == 0.0);
}

#[test]
fn view3d_a_white_room_is_white_however_one_came_in() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let (w, h) = (320u32, 200u32);
    let mut view = before_the_house();
    let (before, _) = gpu.shoot(&mut view, 1, w, h);
    view.camera_mut().stand(ROOM);
    let (walked, _) = gpu.shoot(&mut view, 1, w, h);
    keep("eye-in-a-room", &walked, w, h);
    let wall = pixel(&walked, w, view.camera().project(v(7.0, 5.8, 1.5)).unwrap().0);
    assert!(wall.iter().all(|c| (185..=245).contains(c)), "white plaster by day: {wall:?}");
    view.camera_mut().stand(OUTSIDE);
    let (after, _) = gpu.shoot(&mut view, 1, w, h);
    assert!(before == after, "the garden is what it was");
    let mut other = before_the_house();
    other.drawn = None;
    other.camera_mut().stand(ROOM);
    let (jumped, _) = gpu.shoot(&mut other, 1, w, h);
    assert!(walked == jumped, "the same place is the same picture");
}

#[test]
fn view3d_the_sun_does_not_shine_through_the_roof_of_a_view_without_shadows() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let (w, h) = (320u32, 200u32);
    let mut view = before_the_house();
    view.camera_mut().stand(ROOM);
    for azimuth in [0.0, 1.5, 3.0, 4.5] {
        let pose = view.camera().pose();
        view.camera_mut().set_pose(Pose3d { azimuth, ..pose });
        view.camera_mut().stand(ROOM);
        let [full, plain] = [true, false].map(|shadows| {
            let options = view.options();
            view.set_options(Options3d { shadows, ..options });
            let (px, _) = gpu.shoot(&mut view, 1, w, h);
            keep(&format!("roof-{azimuth}-{shadows}"), &px, w, h);
            px.iter().map(|c| f64::from(*c)).sum::<f64>() / px.len() as f64
        });
        println!("{azimuth}: {full:.0} with shadows, {plain:.0} without");
        assert!((plain - full).abs() < 12.0, "{azimuth}: {full} with shadows, {plain} without");
    }
}
