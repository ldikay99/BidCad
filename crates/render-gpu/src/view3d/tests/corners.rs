//! Contact darkening beside gaps, frames and boards: a surface is even along an edge, without dashes, and corners
//! are darker than the middle of a wall.

use super::*;

const W: u32 = 683;
const H: u32 = 384;

/// A closet of four doors with gaps of 3 mm in front of a wall, and a frame 15 mm thick beside it.
fn closet() -> View3d {
    let mut parts = vec![
        (v(-3.0, 3.6, 0.0), v(3.0, 3.8, 2.7), 0),
        (v(-3.0, -1.0, -0.2), v(3.0, 3.8, 0.0), 0),
        (v(-1.2, 3.02, 0.08), v(1.2, 3.6, 2.2), 0),
        (v(1.6, 3.585, 0.0), v(1.7, 3.6, 2.2), 0),
    ];
    parts.extend((0..4).map(|i| f64::from(i) * 0.6 - 1.2).map(|x| (v(x + 0.0015, 3.0, 0.1), v(x + 0.5985, 3.018, 2.18), 0)));
    let mut scene = scene_of(vec![boxes(&parts)], vec![node(0, 1, "0", Category3d::Furniture, Mat4::IDENTITY)]);
    scene.materials = vec![Material3d { color: [0.8; 3], roughness: 1.0, ..Material3d::default() }];
    let mut view = view_of(scene, f64::from(W), f64::from(H));
    view.set_options(Options3d { grid: false, shadows: false, ..view.options() });
    view
}

/// The least and the most of what shows along a line that goes up.
fn along(view: &View3d, px: &[u8], x: f64, y: f64) -> (i32, i32) {
    let all = (0..=600).map(|i| v(x, y, 0.5 + f64::from(i) * 0.002)).filter_map(|p| view.camera().project(p));
    let seen = all.map(|(q, _)| q).filter(|q| q[1] > 2.0 && q[1] < f64::from(H) - 2.0);
    seen.map(|q| pixel(px, W, q)[1]).fold((255, 0), |(lo, hi), c| (lo.min(c), hi.max(c)))
}

#[test]
fn view3d_surfaces_beside_gaps_and_frames_have_no_dashes() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let mut view = closet();
    for (k, (eye, azimuth, elevation)) in
        [(v(0.0, 0.4, 1.6), 0.02, -0.07), (v(0.3, 0.9, 1.5), 0.1, -0.12), (v(1.0, 1.4, 1.6), -0.25, -0.1), (v(0.0, 0.4, 1.6), 0.0, 0.4)]
            .into_iter()
            .enumerate()
    {
        let pose = Pose3d { azimuth, elevation, distance: 1.0, fov: 1.4, ..Pose3d::default() };
        view.camera_mut().set_pose(pose);
        let ahead = view.camera().basis().forward;
        view.camera_mut().set_pose(Pose3d { target: eye + ahead, ..pose });
        let (px, _) = gpu.shoot(&mut view, 1, W, H);
        keep(&format!("closet-{k}"), &px, W, H);
        let size = view.camera().pixel_size(3.0 - eye.y);
        // From two pixels beside an edge on: the edge itself is smoothed.
        for (at, y) in [(-0.6, 3.0), (0.0, 3.0), (0.6, 3.0), (1.6, 3.6)] {
            for off in [-9.0, -7.0, -5.0, -4.0, -3.0, -2.0, 2.0, 3.0, 4.0, 5.0, 7.0, 9.0] {
                if y > 3.5 && off > 0.0 {
                    continue;
                }
                let (lo, hi) = along(&view, &px, at + off * size, y);
                assert!(hi - lo <= 4, "picture {k}, {off} pixels beside {at}: {lo}..{hi}");
            }
        }
        // There is depth all the same: a wall is darker over the floor than higher up.
        if k == 3 {
            let [low, high] = [0.03, 1.2].map(|z| pixel(&px, W, view.camera().project(v(2.2, 3.6, z)).unwrap().0)[1]);
            println!("{low} over the floor, {high} higher up");
            assert!(low + 12 < high, "{low} over the floor, {high} higher up");
        }
    }
}
