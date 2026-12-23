//! Faces close together or in one plane keep their order while the camera moves.

use super::*;

/// Pictures are compared with the same ones for another rounding of depth.
const SHAKES: [f64; 5] = [1.0, 0.985, 0.97, 0.955, 0.94];

fn paint(color: [f32; 3]) -> Material3d {
    Material3d { color, roughness: 0.95, ..Material3d::default() }
}

/// A street 300 m long with a wall across its end, red, and a green one `gap` metres in front of a part of
/// it, all turned by `turn` around a place far from the origin; a slab under the eye and a post beside it.
fn street(gap: f64, turn: f64) -> (Scene, Mat4) {
    let whole = at(v(700.0, -420.0, 0.0), turn, v(1.0, 1.0, 1.0));
    let mut wall = SceneMesh::default();
    quad(&mut wall, [v(-40.0, 0.0, 0.0), v(40.0, 0.0, 0.0), v(40.0, 0.0, 50.0), v(-40.0, 0.0, 50.0)], v(0.0, -1.0, 0.0));
    let mut front = SceneMesh::default();
    quad(&mut front, [v(-31.0, 0.0, 6.0), v(3.0, 0.0, 6.0), v(3.0, 0.0, 41.0), v(-31.0, 0.0, 41.0)], v(0.0, -1.0, 0.0));
    for (m, material) in [(&mut wall, 0), (&mut front, 1)] {
        m.parts.push(MeshPart { count: 6, material, ..MeshPart::default() });
    }
    let slab = boxes(&[(v(-50.0, -10.0, -0.2), v(50.0, 320.0, 0.0), 2)]);
    let post = boxes(&[(v(1.4, 3.0, 0.0), v(1.5, 3.1, 4.0), 2)]);
    let far = |y: f64| whole.mul(&at(v(0.0, y, 0.0), 0.0, v(1.0, 1.0, 1.0)));
    let nodes = vec![
        node(1, 2, "a", Category3d::Decoration, far(300.0 - gap)),
        node(0, 1, "a", Category3d::Wall, far(300.0)),
        node(2, 3, "a", Category3d::Floor, whole),
        node(3, 4, "a", Category3d::Generic, whole),
    ];
    let materials = vec![paint([0.8, 0.1, 0.1]), paint([0.1, 0.7, 0.1]), paint([0.5, 0.5, 0.5])];
    (Scene { materials, ..scene_of(vec![wall, front, slab, post], nodes) }, whole)
}

fn bare(view: &mut View3d) {
    view.set_options(Options3d { grid: false, ground: false, shadows: false, contact_shading: false, ..view.options() });
}

/// Pixels of the front wall that show the one behind, over a walk of 24 pictures, and all pixels of it.
fn wrong_side(gpu: &Offscreen, gap: f64, turn: f64, change: impl Fn(&mut View3d)) -> (usize, usize) {
    let (w, h) = (640u32, 400u32);
    let (scene, whole) = street(gap, turn);
    let mut view = view_of(scene, f64::from(w), f64::from(h));
    bare(&mut view);
    change(&mut view);
    let (mut wrong, mut all) = (0, 0);
    for i in 0..24 {
        let k = f64::from(i);
        let eye = whole.apply(v(-0.9 + 0.071 * k, 0.113 * k, 1.6 + 0.009 * k));
        let azimuth = -turn + 0.0023 * k;
        let ahead = v(azimuth.sin(), azimuth.cos(), 0.0);
        let pose = Pose3d { target: eye + ahead * 10.0, distance: 10.0, azimuth, elevation: 0.0, fov: 0.5, parallel: false };
        view.camera_mut().set_pose(pose);
        let (px, _) = gpu.shoot(&mut view, 1, w, h);
        if i == 0 {
            keep("fight", &px, w, h);
        }
        let corner = |x: f64, z: f64| view.camera().project(whole.apply(v(x, 300.0, z))).unwrap().0;
        let (a, b) = (corner(-30.5, 40.5), corner(2.5, 6.5));
        for y in a[1].ceil().max(0.0) as u32..(b[1] as u32).min(h) {
            for x in a[0].ceil().max(0.0) as u32..(b[0] as u32).min(w) {
                let [r, g, _] = pixel(&px, w, [f64::from(x), f64::from(y)]);
                all += usize::from((r - g).abs() > 12);
                wrong += usize::from(r > g + 12);
            }
        }
    }
    (wrong, all)
}

/// 5 mm apart, 300 m away, as WebGL2 keeps depth.
#[test]
fn view3d_faces_close_together_stay_in_order_far_away() {
    let Some(gpu) = Offscreen::new() else { return };
    for turn in [0.0, 0.52] {
        let before = wrong_side(&gpu, 0.005, turn, |view| view.shake.1 = false);
        let (wrong, all) = wrong_side(&gpu, 0.005, turn, |_| {});
        println!("5 mm apart, turned {turn}: {wrong} of {all} pixels on the wrong side, {} with the near plane of the bounds", before.0);
        assert!(all > 100_000 && wrong * 1000 <= all, "{wrong} of {all}");
    }
}

/// Never more than how far the nearest thing in the picture is, in the house and outside of it.
#[test]
fn view3d_the_near_plane_is_in_front_of_all_that_shows() {
    let mut view = view_of(house(), 640.0, 400.0);
    let mut seed = 7u64;
    let mut shows = 0;
    for i in 0..120 {
        let mut r = |a: f64, b: f64| a + (b - a) * noise(&mut seed);
        let eye = if i % 2 == 0 { v(r(0.5, 8.5), r(0.5, 5.5), r(0.3, 2.5)) } else { v(r(-6.0, 15.0), r(-9.0, 14.0), r(0.3, 9.0)) };
        let (azimuth, elevation) = (r(-3.1, 3.1), r(-0.7, 0.7));
        let mut pose = Pose3d { azimuth, elevation, distance: 1.0, fov: r(0.4, 1.6), ..Pose3d::default() };
        view.camera_mut().set_pose(pose);
        pose.target = eye + view.camera().basis().forward;
        view.camera_mut().set_pose(pose);
        let d = view.clearance();
        let hits = (0..33 * 21).filter_map(|k| view.pick([f64::from(k % 33) * 19.9, f64::from(k / 33) * 19.9]));
        let nearest = hits.map(|h| h.distance).fold(f64::INFINITY, f64::min);
        match d {
            None => assert!(nearest.is_infinite()),
            Some(d) => {
                assert!(d <= nearest + 1e-6, "{i}: {d} {nearest}");
                shows += usize::from(nearest.is_finite());
            }
        }
    }
    assert!(shows > 40, "{shows}");
}

/// A floor, red, with a green rug in its plane, and a door as thick as the wall it is in, green in red: all
/// from handles in both orders, far from the origin and turned.
fn flush(turn: f64, first: bool) -> (Scene, Mat4) {
    let whole = at(v(612.0, -431.0, 3.1), turn, v(1.0, 1.0, 1.0));
    let floor = boxes(&[(v(-30.0, -30.0, -0.2), v(30.0, 60.0, 0.0), 0)]);
    let rug = boxes(&[(v(-2.0, 2.0, -0.01), v(2.0, 30.0, 0.0), 1)]);
    let wall = boxes(&[(v(-12.0, 40.0, 0.0), v(12.0, 40.3, 7.0), 0)]);
    let door = boxes(&[(v(-5.0, 40.0, 1.0), v(5.0, 40.3, 6.0), 1)]);
    let categories = [Category3d::Floor, Category3d::Decoration, Category3d::Wall, Category3d::Door];
    let mut nodes: Vec<Node> = (0u32..).zip(categories).map(|(i, c)| node(i, u64::from(i) + 1, "a", c, whole)).collect();
    // Not all placed alike, so that rounding differs.
    nodes[1].transform = whole.mul(&at(v(0.7, 9.0, 0.0), 0.0, v(1.0, 1.0, 1.0)));
    if first {
        nodes.reverse();
    }
    let materials = vec![paint([0.8, 0.1, 0.1]), paint([0.1, 0.7, 0.1])];
    (Scene { materials, ..scene_of(vec![floor, rug, wall, door], nodes) }, whole)
}

/// Pixels of the rug and of the door that show what they are in, over some pictures from `eye`, and all of them.
fn wrong_ones(gpu: &Offscreen, view: &mut View3d, whole: &Mat4, eye: Vec3, tilt: f64, turn: f64, parallel: bool) -> (usize, usize) {
    let (w, h) = (480u32, 300u32);
    let back = Placement::new(whole).unwrap();
    let (mut wrong, mut all) = (0, 0);
    // A long lens from far away.
    let fov = if eye.y < -200.0 { 0.12 } else { 0.7 };
    for i in 0..8 {
        let k = f64::from(i);
        let eye = whole.apply(eye + v(0.031 * k, 0.057 * k, 0.007 * k));
        let pose = Pose3d { distance: 6.0, azimuth: -turn + 0.0023 * k, elevation: tilt, fov, parallel, ..Pose3d::default() };
        view.camera_mut().set_pose(pose);
        let target = eye + view.camera().basis().forward * 6.0;
        view.camera_mut().set_pose(Pose3d { target, ..pose });
        let (px, _) = gpu.shoot(view, 1, w, h);
        for (x, y) in (0..h).step_by(2).flat_map(|y| (0..w).step_by(2).map(move |x| (x, y))) {
            let (o, d) = back.ray(&view.ray([f64::from(x) + 0.5, f64::from(y) + 0.5]));
            // Where it meets the floor and the wall.
            let on = |s: f64| (s > 0.0).then(|| o + d * s);
            let (f, w_) = (on(-o.z / d.z), on((40.0 - o.y) / d.y));
            let rug = f.is_some_and(|p| (-1.2..2.6).contains(&p.x) && (11.2..38.5).contains(&p.y));
            let door = w_.is_some_and(|p| (-4.9..4.9).contains(&p.x) && (1.1..5.9).contains(&p.z));
            if rug || door {
                let [r, g, _] = pixel(&px, w, [f64::from(x), f64::from(y)]);
                all += 1;
                wrong += usize::from(r > g + 12);
            }
        }
        if i == 0 {
            keep(&format!("flush-{tilt}-{turn}-{parallel}"), &px, w, h);
        }
    }
    (wrong, all)
}

/// In one plane: the smaller one shows, from near and far, whichever came first in the drawing.
#[test]
fn view3d_of_two_faces_in_one_plane_the_same_one_always_shows() {
    let Some(gpu) = Offscreen::new() else { return };
    let spots = [
        (v(0.3, 7.0, 1.6), 0.15, false),
        (v(-1.0, 12.0, 0.4), 0.3, false),
        (v(2.0, -28.0, 1.7), 0.0, false),
        (v(9.0, -320.0, 90.0), 0.25, false),
        (v(0.0, -20.0, 12.0), 0.4, true),
    ];
    let mut before = 0;
    for turn in [0.0, 0.52] {
        for first in [false, true] {
            let (scene, whole) = flush(turn, first);
            let mut view = view_of(scene, 480.0, 300.0);
            bare(&mut view);
            for (eye, tilt, parallel) in spots {
                let (wrong, all) = wrong_ones(&gpu, &mut view, &whole, eye, tilt, turn, parallel);
                assert!(all > 1000 && wrong == 0, "{eye:?} turned {turn}: {wrong} of {all}");
            }
            // The way it was.
            view.nodes.iter_mut().for_each(|n| n.rank = 0);
            view.nodes_gen += 1;
            for (eye, tilt, parallel) in spots {
                before += wrong_ones(&gpu, &mut view, &whole, eye, tilt, turn, parallel).0;
            }
        }
    }
    println!("in one plane: {before} pixels on the wrong side without an order, 0 with it");
}

/// The search goes on over frames, and what it found stays when only a colour changes.
#[test]
fn view3d_the_order_is_looked_for_once() {
    let (scene, _) = flush(0.52, false);
    let mut view = view_of(scene.clone(), 480.0, 300.0);
    let ranks =
        |view: &View3d| view.nodes.iter().map(|n| (n.source, n.rank)).collect::<std::collections::BTreeMap<_, _>>().into_values().collect::<Vec<_>>();
    assert_eq!(ranks(&view), [0; 4]);
    while view.find_order() {}
    // The door has its foot over the floor; the rug and the door are over what they are in.
    assert_eq!(ranks(&view), [0, 1, 0, 1]);
    let mut other = scene.clone();
    other.materials[0].color = [0.0, 0.0, 1.0];
    view.set_scene(Arc::new(other));
    assert_eq!((ranks(&view), view.find_order()), (vec![0, 1, 0, 1], false));
    // An object that came keeps the others as they were until the search is done.
    let mut more = scene;
    more.nodes.push(node(1, 9, "a", Category3d::Generic, at(v(0.0, 0.0, 50.0), 0.0, v(1.0, 1.0, 1.0))));
    view.set_scene(Arc::new(more));
    assert_eq!(ranks(&view), [0, 1, 0, 1, 0]);
    while view.find_order() {}
    assert_eq!(ranks(&view), [0, 1, 0, 1, 0]);
}

/// A real scene (run by hand): `BIDCAD_SCENE` names a DXF with 3D objects. Counts, for each of its cameras,
/// the pixels that look different when depth is rounded in another way: those that flicker when one moves.
#[test]
#[ignore = "a measurement, not a check"]
fn view3d_flicker_of_a_scene() {
    let (Some(gpu), Ok(file)) = (Offscreen::new(), std::env::var("BIDCAD_SCENE")) else { return };
    let drawing = bidcad_io::read_dxf(&std::fs::read(file).unwrap()).unwrap();
    let scene = bidcad_scene::build(&drawing, &bidcad_scene::BuildOptions::default());
    println!("{} objects, {} meshes", scene.nodes.len(), scene.meshes.len());
    let (w, h) = (1200u32, 750u32);
    let mut view = view_of(scene.clone(), f64::from(w), f64::from(h));
    bare(&mut view);
    for c in &scene.cameras {
        let pose = view.camera().from_scene(c, 5.0).unwrap();
        view.camera_mut().set_pose(pose);
        let start = std::time::Instant::now();
        let ahead = (0..100).fold(None, |_, _| view.clearance());
        let took = start.elapsed().as_secs_f64() * 10.0;
        let mut counts = Vec::new();
        for clear in [false, true] {
            let shots: Vec<Vec<u8>> = SHAKES
                .iter()
                .map(|k| {
                    view.shake = (*k, clear);
                    view.mark_dirty();
                    gpu.shoot(&mut view, 1, w, h).0
                })
                .collect();
            let (mut out, mut n) = (shots[0].clone(), 0);
            for i in (0..out.len()).step_by(4) {
                let moved = (0..3).any(|c| {
                    let of = shots.iter().map(|s| s[i + c]);
                    of.clone().max().unwrap() - of.min().unwrap() > 24
                });
                if moved {
                    n += 1;
                    out[i..i + 3].copy_from_slice(&[255, 0, 255]);
                }
            }
            keep(&format!("flicker-{}-{clear}", c.name.replace([' ', '/'], "_")), &out, w, h);
            counts.push(n);
        }
        println!("{}: nearest {ahead:?} ({took:.3} ms); pixels that flicker before and after: {counts:?} of {}", c.name, w * h);
    }
}
