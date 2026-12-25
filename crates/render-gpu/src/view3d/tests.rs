use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

use bidcad_engine::doc::{Category3d, Handle, Material3d, Pattern3d, Scene3d};
use bidcad_engine::geom::{Mat4, Vec2, Vec3};
use bidcad_scene::{MeshPart, Node, Scene, SceneCamera, SceneMesh};

use super::gpu::{Corners, FRAME, MeshStore, SHADER, Target, VERTEX, edge_bytes, frame_bytes, mesh_bytes};
use super::*;
use crate::Canvas;
use crate::overlay::GripState;

mod cinema;
mod corners;
mod eye;
mod fight;
mod large;
mod living;
mod peek;

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn near(a: Vec3, b: Vec3, e: f64) -> bool {
    (a - b).len() <= e
}

fn at(p: Vec3, turn: f64, scale: Vec3) -> Mat4 {
    let (s, c) = turn.sin_cos();
    Mat4 { m: [[c * scale.x, -s * scale.y, 0.0, p.x], [s * scale.x, c * scale.y, 0.0, p.y], [0.0, 0.0, scale.z, p.z], [0.0, 0.0, 0.0, 1.0]] }
}

fn cam(w: f64, h: f64, pose: Pose3d) -> Camera3d {
    let mut c = Camera3d::new(pose);
    c.resize(Canvas::new(w, h, 1.0));
    c
}

/// Boxes `(lo, hi, material)`, one part per run of a material.
fn boxes(items: &[(Vec3, Vec3, u32)]) -> SceneMesh {
    let mut m = SceneMesh::default();
    for &(lo, hi, material) in items {
        let start = m.indices.len() as u32;
        let c = camera::corners(lo, hi);
        for (q, n) in [
            ([0, 4, 6, 2], v(-1.0, 0.0, 0.0)),
            ([1, 3, 7, 5], v(1.0, 0.0, 0.0)),
            ([0, 1, 5, 4], v(0.0, -1.0, 0.0)),
            ([2, 6, 7, 3], v(0.0, 1.0, 0.0)),
            ([0, 2, 3, 1], v(0.0, 0.0, -1.0)),
            ([4, 5, 7, 6], v(0.0, 0.0, 1.0)),
        ] {
            quad(&mut m, q.map(|i: usize| c[i]), n);
        }
        for i in 0..8usize {
            for k in [1, 2, 4] {
                if i & k == 0 {
                    m.edges.push([c[i], c[i | k]].map(|p| [p.x as f32, p.y as f32, p.z as f32]));
                }
            }
        }
        match m.parts.last_mut() {
            Some(p) if p.material == material => p.count += 36,
            _ => m.parts.push(MeshPart { name: String::new(), start, count: 36, material }),
        }
    }
    m
}

fn quad(m: &mut SceneMesh, q: [Vec3; 4], n: Vec3) {
    let b = m.positions.len() as u32;
    for p in q {
        m.positions.push([p.x as f32, p.y as f32, p.z as f32]);
        m.normals.push([n.x as f32, n.y as f32, n.z as f32]);
        let uv = if n.z.abs() > 0.5 {
            [p.x, p.y]
        } else if n.x.abs() > 0.5 {
            [p.y, p.z]
        } else {
            [p.x, p.z]
        };
        m.uvs.push(uv.map(|c| c as f32));
    }
    m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| b + i));
}

fn sphere(r: f64, material: u32) -> SceneMesh {
    let (nu, nv) = (32u32, 16u32);
    let mut m = SceneMesh::default();
    for j in 0..=nv {
        for i in 0..=nu {
            let (a, e) = (f64::from(i) / f64::from(nu) * 2.0 * PI, f64::from(j) / f64::from(nv) * PI);
            let n = v(a.cos() * e.sin(), a.sin() * e.sin(), -e.cos());
            m.positions.push([(n.x * r) as f32, (n.y * r) as f32, (n.z * r) as f32]);
            m.normals.push([n.x as f32, n.y as f32, n.z as f32]);
            m.uvs.push([a as f32, e as f32]);
        }
    }
    for j in 0..nv {
        for i in 0..nu {
            let a = j * (nu + 1) + i;
            m.indices.extend([a, a + 1, a + nu + 2, a, a + nu + 2, a + nu + 1]);
        }
    }
    m.parts.push(MeshPart { name: String::new(), start: 0, count: m.indices.len() as u32, material });
    m
}

fn node(mesh: u32, handle: u64, layer: &str, category: Category3d, transform: Mat4) -> Node {
    Node { name: String::new(), handle: Handle(handle), layer: layer.into(), category, mesh, transform }
}

fn scene_of(meshes: Vec<SceneMesh>, nodes: Vec<Node>) -> Scene {
    Scene { meshes: meshes.into_iter().map(Arc::new).collect(), nodes, ..Scene::default() }
}

fn view_of(scene: Scene, w: f64, h: f64) -> View3d {
    let mut view = View3d::new();
    view.resize(Canvas::new(w, h, 1.0));
    view.set_scene(Arc::new(scene));
    view
}

/// A small house: floor, walls with a door and windows, a pitched roof, a table with chairs that
/// share a mesh, a ball, and pipes.
fn house() -> Scene {
    let material = |name: &str, color: [f32; 3], roughness: f32| Material3d { name: name.into(), color, roughness, ..Material3d::default() };
    let materials = vec![
        material("plaster", [0.93, 0.91, 0.87], 0.85),
        Material3d { pattern: Pattern3d::WoodPlanks, ..material("floor", [0.62, 0.43, 0.28], 0.45) },
        material("roof", [0.55, 0.24, 0.18], 0.7),
        Material3d { transmission: 1.0, ..material("glass", [0.85, 0.93, 0.95], 0.02) },
        material("frame", [0.16, 0.17, 0.19], 0.4),
        material("wood", [0.45, 0.28, 0.16], 0.5),
        Material3d { metallic: 1.0, ..material("steel", [0.75, 0.76, 0.78], 0.25) },
        material("grass", [0.36, 0.48, 0.24], 0.95),
        material("cold", [0.10, 0.35, 0.85], 0.4),
    ];
    let t = 0.2;
    let (w, d, h) = (9.0, 6.0, 2.8);
    let walls = boxes(&[
        // South wall with a window and a door.
        (v(0.0, 0.0, 0.0), v(1.2, t, h), 0),
        (v(1.2, 0.0, 0.0), v(3.6, t, 0.9), 0),
        (v(1.2, 0.0, 2.2), v(3.6, t, h), 0),
        (v(3.6, 0.0, 0.0), v(5.0, t, h), 0),
        (v(5.0, 0.0, 2.2), v(6.0, t, h), 0),
        (v(6.0, 0.0, 0.0), v(w, t, h), 0),
        (v(0.0, d - t, 0.0), v(w, d, h), 0),
        // West wall with a window, east wall.
        (v(0.0, t, 0.0), v(t, 1.5, h), 0),
        (v(0.0, 1.5, 0.0), v(t, 4.0, 0.9), 0),
        (v(0.0, 1.5, 2.2), v(t, 4.0, h), 0),
        (v(0.0, 4.0, 0.0), v(t, d - t, h), 0),
        (v(w - t, t, 0.0), v(w, d - t, h), 0),
        (v(5.6, 2.5, 0.0), v(5.7, d - t, h), 0),
    ]);
    let window = boxes(&[
        (v(0.0, 0.07, 0.0), v(2.4, 0.13, 0.06), 4),
        (v(0.0, 0.07, 1.24), v(2.4, 0.13, 1.3), 4),
        (v(0.0, 0.07, 0.06), v(0.06, 0.13, 1.24), 4),
        (v(2.34, 0.07, 0.06), v(2.4, 0.13, 1.24), 4),
        (v(1.17, 0.07, 0.06), v(1.23, 0.13, 1.24), 4),
        (v(0.06, 0.095, 0.06), v(1.17, 0.105, 1.24), 3),
        (v(1.23, 0.095, 0.06), v(2.34, 0.105, 1.24), 3),
    ]);
    let door = boxes(&[(v(0.0, 0.0, 0.0), v(1.0, 0.05, 2.2), 5), (v(0.88, -0.06, 1.0), v(0.94, 0.0, 1.06), 6)]);
    let floor = boxes(&[(v(0.0, 0.0, -0.25), v(w, d, 0.0), 1)]);
    let mut roof = SceneMesh::default();
    let (o, rise) = (0.5, 1.7);
    let (a, b, r) = (v(-o, -o, h), v(-o, d + o, h), v(-o, d / 2.0, h + rise));
    let along = v(w + 2.0 * o, 0.0, 0.0);
    let n = |y: f64| v(0.0, y * rise, d / 2.0 + o).normalized();
    quad(&mut roof, [a, a + along, r + along, r], n(-1.0));
    quad(&mut roof, [r, r + along, b + along, b], n(1.0));
    quad(&mut roof, [a, b, b + along, a + along], v(0.0, 0.0, -1.0));
    let tri = |m: &mut SceneMesh, p: [Vec3; 3], n: Vec3| {
        quad(m, [p[0], p[1], p[2], p[2]], n);
    };
    tri(&mut roof, [a, r, b], v(-1.0, 0.0, 0.0));
    tri(&mut roof, [a + along, b + along, r + along], v(1.0, 0.0, 0.0));
    roof.parts.push(MeshPart { name: String::new(), start: 0, count: roof.indices.len() as u32, material: 2 });
    let f = |p: Vec3| [p.x as f32, p.y as f32, p.z as f32];
    for (p, q) in [
        (a, b),
        (a, r),
        (b, r),
        (a, a + along),
        (b, b + along),
        (r, r + along),
        (a + along, b + along),
        (a + along, r + along),
        (b + along, r + along),
    ] {
        roof.edges.push([f(p), f(q)]);
    }
    let table = boxes(&[
        (v(-0.8, -0.45, 0.72), v(0.8, 0.45, 0.76), 5),
        (v(-0.75, -0.4, 0.0), v(-0.69, -0.34, 0.72), 5),
        (v(0.69, -0.4, 0.0), v(0.75, -0.34, 0.72), 5),
        (v(-0.75, 0.34, 0.0), v(-0.69, 0.4, 0.72), 5),
        (v(0.69, 0.34, 0.0), v(0.75, 0.4, 0.72), 5),
    ]);
    let chair = boxes(&[
        (v(-0.22, -0.22, 0.42), v(0.22, 0.22, 0.46), 5),
        (v(-0.22, 0.18, 0.46), v(0.22, 0.22, 0.95), 5),
        (v(-0.22, -0.22, 0.0), v(-0.18, -0.18, 0.42), 6),
        (v(0.18, -0.22, 0.0), v(0.22, -0.18, 0.42), 6),
        (v(-0.22, 0.18, 0.0), v(-0.18, 0.22, 0.42), 6),
        (v(0.18, 0.18, 0.0), v(0.22, 0.22, 0.42), 6),
    ]);
    let pipe = boxes(&[(v(0.0, 0.0, 0.0), v(4.5, 0.06, 0.06), 8), (v(4.5, 0.0, 0.0), v(4.56, 0.06, 2.0), 8)]);
    let one = v(1.0, 1.0, 1.0);
    let c = v(3.0, 2.8, 0.0);
    use Category3d::*;
    let nodes = vec![
        node(0, 1, "walls", Wall, Mat4::IDENTITY),
        node(1, 2, "windows", Window, at(v(1.2, 0.0, 0.9), 0.0, one)),
        node(1, 3, "windows", Window, at(v(t, 1.5, 0.9), FRAC_PI_2, v(2.5 / 2.4, 1.0, 1.0))),
        node(2, 4, "doors", Door, at(v(5.0, 0.05, 0.0), 0.0, one)),
        node(3, 5, "floor", Floor, Mat4::IDENTITY),
        node(4, 6, "roof", Roof, Mat4::IDENTITY),
        node(5, 7, "furniture", Furniture, at(c, 0.0, one)),
        node(6, 8, "furniture", Furniture, at(c + v(-0.4, 0.75, 0.0), 0.0, one)),
        node(6, 9, "furniture", Furniture, at(c + v(0.4, 0.75, 0.0), 0.0, one)),
        node(6, 10, "furniture", Furniture, at(c + v(-0.4, -0.75, 0.0), PI, one)),
        // Mirrored: its triangles turn the other way.
        node(6, 11, "furniture", Furniture, at(c + v(0.4, -0.75, 0.0), 0.0, v(1.0, -1.0, 1.0))),
        node(7, 12, "furniture", Decoration, at(v(7.4, 1.6, 0.6), 0.0, one)),
        node(7, 13, "garden", Vegetation, at(v(11.0, -1.5, 0.8), 0.0, v(1.3, 1.3, 1.3))),
        node(8, 14, "water", ColdWater, at(v(1.0, 5.6, 0.3), 0.0, one)),
    ];
    Scene {
        materials,
        settings: Scene3d { sun_azimuth: 215f64.to_radians(), ..Scene3d::default() },
        ..scene_of(vec![walls, window, door, floor, roof, table, chair, sphere(0.6, 6), pipe], nodes)
    }
}

fn unit_cube() -> SceneMesh {
    boxes(&[(v(0.0, 0.0, 0.0), v(1.0, 1.0, 1.0), 0)])
}

// ---------------- camera ----------------

fn poses() -> Vec<Pose3d> {
    let mut out = Vec::new();
    for parallel in [false, true] {
        for (azimuth, elevation) in [(0.3, 0.5), (-2.0, -0.4), (3.0, 1.5), (0.0, 0.0)] {
            out.push(Pose3d { target: v(4.0, -3.0, 1.0), distance: 12.0, azimuth, elevation, fov: 0.9, parallel });
        }
    }
    out
}

#[test]
fn points_are_fitted_closer_than_their_box() {
    // A lot, and a way that leaves its corner upwards.
    let mut points = corners(v(0.0, 0.0, 0.0), v(30.0, 20.0, 4.0)).to_vec();
    points.extend((0..=10).map(|i| v(30.0 + f64::from(i) * 3.0, 0.0, 4.0 + f64::from(i) * 2.0)));
    let mut c = cam(780.0, 290.0, Pose3d::default());
    let all = c.fitted_to(&points, 0.3, 0.8, 0.5);
    let whole = c.fitted(v(0.0, 0.0, 0.0), v(60.0, 20.0, 24.0), 0.3, 0.8, 0.5);
    assert!(all.distance < whole.distance * 0.9, "{} {}", all.distance, whole.distance);
    c.set_pose(all);
    for p in &points {
        let (q, depth) = c.project(*p).unwrap();
        assert!(depth > 0.0 && (116.0..=664.0).contains(&q[0]) && (43.0..=247.0).contains(&q[1]), "{q:?}");
    }
    assert_eq!(c.fitted_to(&[], 0.3, 0.8, 0.5), all);
    assert_eq!(c.fitted_to(&[v(f64::NAN, 0.0, 0.0)], 0.3, 0.8, 0.5), all);
}

#[test]
fn a_pool_shows_its_water_and_a_window_stays_clear() {
    let clear = Material3d { transmission: 0.9, opacity: 1.0, pattern: Pattern3d::None, ..Material3d::default() };
    let water = Material3d { pattern: Pattern3d::Water, ..clear.clone() };
    assert!(super::coverage(&clear) < 0.3 && super::coverage(&water) > 0.7);
    // Broken numbers in a file never reach the card.
    assert!(super::coverage(&Material3d { opacity: f32::NAN, transmission: f32::INFINITY, ..water }).is_finite());
}

#[test]
fn the_ground_is_open_over_a_pool_and_closed_elsewhere() {
    // As the shader places it, with a ground that reaches 100 m around the origin.
    let covers = |openings: &[Vec<Vec2>], origin: Vec2, p: Vec2| {
        let b = super::gpu::ground_bytes(openings, origin);
        let n: Vec<f64> = b.as_chunks::<4>().0.iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect();
        let at: Vec<Vec2> = n
            .as_chunks::<3>()
            .0
            .iter()
            .map(|[x, y, far]| if *far > 0.5 { Vec2::new(x * 100.0, y * 100.0) } else { Vec2::new(x + origin.x, y + origin.y) })
            .collect();
        let side = |a: Vec2, b: Vec2| (b - a).cross(p - a) > 0.0;
        at.as_chunks::<3>().0.iter().filter(|[a, b, c]| side(*a, *b) && side(*b, *c) && side(*c, *a)).count()
    };
    let pool = vec![[(3.0, 2.0), (11.0, 2.0), (11.0, 6.0), (3.0, 6.0)].map(|(x, y)| Vec2::new(x, y)).to_vec()];
    for (x, y, n) in [(7.1, 4.3, 0), (3.2, 2.1, 0), (2.9, 4.1, 1), (7.3, 6.2, 1), (-60.3, 41.2, 1), (80.1, -3.3, 1)] {
        assert_eq!(covers(&pool, Vec2::new(0.0, 0.0), Vec2::new(x, y)), n, "{x} {y}");
        assert_eq!(covers(&[], Vec2::new(0.0, 0.0), Vec2::new(x, y)), 1, "{x} {y}");
    }
}

#[test]
fn view3d_rays_and_projection_are_inverse() {
    for (w, h) in [(800.0, 600.0), (400.0, 900.0)] {
        for p in poses() {
            let c = cam(w, h, p);
            assert!(near(c.point_at([w / 2.0, h / 2.0], None), p.target, 1e-9), "the target is in the middle");
            for px in [[10.0, 20.0], [w - 5.0, h / 3.0]] {
                let r = c.ray_from(px, 0.0);
                let (q, depth) = c.project(r.origin + r.dir * 7.0).unwrap();
                assert!((q[0] - px[0]).abs() < 1e-6 && (q[1] - px[1]).abs() < 1e-6, "{p:?} {q:?}");
                assert!(depth > 0.0);
            }
        }
    }
}

#[test]
fn view3d_zoom_orbit_and_pan_hold_the_point_under_the_cursor() {
    for p in poses() {
        let px = [650.0, 120.0];
        let mut c = cam(800.0, 600.0, p);
        let r = c.ray_from(px, 0.0);
        let point = r.origin + r.dir * 9.0;
        let there = |c: &Camera3d, want: [f64; 2]| {
            let q = c.project(point).unwrap().0;
            assert!((q[0] - want[0]).hypot(q[1] - want[1]) < 1e-6, "{p:?}: {q:?}");
        };
        let before = c.pixel_size(c.depth(point));
        c.zoom(2.0, px, Some(point));
        there(&c, px);
        assert!((before / c.pixel_size(c.depth(point)) - 2.0).abs() < 1e-9, "twice as large");
        c.orbit(0.4, 0.2, Some(point));
        there(&c, px);
        c.pan(30.0, -12.0, Some(point));
        there(&c, [680.0, 108.0]);
        let eye = c.eye();
        c.look(0.3, -0.1);
        assert!(near(c.eye(), eye, 1e-9), "looking around keeps the eye");
    }
}

#[test]
fn view3d_camera_approaches_a_point_and_never_goes_through_it() {
    for p in poses() {
        let px = [650.0, 120.0];
        // The point is far behind the target, or in front of it.
        for along in [3.0, 60.0] {
            let mut c = cam(800.0, 600.0, p);
            let r = c.ray_from(px, 0.0);
            let point = r.origin + r.dir * along;
            for _ in 0..60 {
                c.approach(1.5, px, point, 0.15);
                let (q, _) = c.project(point).unwrap();
                assert!((q[0] - px[0]).hypot(q[1] - px[1]) < 1e-3, "{p:?}: {q:?}");
            }
            if !p.parallel {
                let left = (point - c.eye()).len();
                assert!((0.149..0.2).contains(&left), "{p:?}: {left}");
            }
            let before = c.pose();
            c.approach(f64::NAN, px, point, 0.15);
            c.approach(0.0, px, point, 0.15);
            assert_eq!(c.pose(), before);
        }
    }
}

#[test]
fn view3d_fit_shows_the_whole_box_and_no_less() {
    let (lo, hi) = (v(-3.0, 2.0, 0.0), v(12.0, 9.0, 6.0));
    for (w, h) in [(1000.0, 500.0), (300.0, 700.0)] {
        for p in poses() {
            let mut c = cam(w, h, p);
            c.fit(lo, hi, 0.1);
            let q = camera::corners(lo, hi).map(|k| c.project(k).unwrap().0);
            let x = q.iter().map(|q| (q[0] / w - 0.5).abs() * 2.0).fold(0.0, f64::max);
            let y = q.iter().map(|q| (q[1] / h - 0.5).abs() * 2.0).fold(0.0, f64::max);
            assert!(x <= 0.9001 && y <= 0.9001, "{x} {y} {p:?}");
            assert!(x.max(y) > 0.899, "touches the margin: {x} {y} {p:?}");
        }
    }
}

#[test]
fn view3d_standard_views_look_the_right_way() {
    let b = |s: StandardView| {
        let (azimuth, elevation) = s.angles();
        Camera3d::new(Pose3d { azimuth, elevation, ..Pose3d::default() }).basis()
    };
    let (x, y, z) = (v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), Vec3::Z);
    for (s, forward, up) in [
        (StandardView::Front, y, z),
        (StandardView::Back, -y, z),
        (StandardView::Left, x, z),
        (StandardView::Right, -x, z),
        (StandardView::Top, -z, y),
        (StandardView::Bottom, z, -y),
    ] {
        assert!(near(b(s).forward, forward, 1e-9) && near(b(s).up, up, 1e-9), "{s:?} {:?}", b(s));
    }
    let iso = b(StandardView::IsoSouthEast);
    assert!(iso.forward.x < 0.0 && iso.forward.y > 0.0 && iso.forward.z < 0.0);
    let len = |a: Vec3| iso.right.dot(a).hypot(iso.up.dot(a));
    assert!((len(x) - len(y)).abs() < 1e-9 && (len(x) - len(z)).abs() < 1e-9);
}

#[test]
fn view3d_camera_round_trips_through_a_scene_camera() {
    for (w, h) in [(800.0, 600.0), (400.0, 900.0)] {
        for p in poses().into_iter().chain([Pose3d { elevation: FRAC_PI_2, azimuth: 0.7, ..Pose3d::default() }]) {
            let c = cam(w, h, p);
            let (transform, fov, ortho) = c.to_scene();
            assert_eq!(ortho > 0.0, p.parallel);
            let sc = SceneCamera { name: String::new(), handle: Handle(1), transform, fov, ortho, exposure: 1.0, focus: 0.0, opening: 0.0 };
            let q = c.from_scene(&sc, p.distance).unwrap();
            assert!(near(q.target, p.target, 1e-6) && (q.distance - p.distance).abs() < 1e-6 && (q.fov - p.fov).abs() < 1e-9, "{p:?} {q:?}");
            assert!((q.azimuth - p.azimuth).abs() < 1e-6 && (q.elevation - p.elevation).abs() < 1e-6, "{p:?} {q:?}");
        }
    }
    let flat = SceneCamera {
        name: String::new(),
        handle: Handle(1),
        transform: Mat4 { m: [[0.0; 4]; 4] },
        fov: 1.0,
        ortho: 0.0,
        exposure: 1.0,
        focus: 0.0,
        opening: 0.0,
    };
    assert_eq!(cam(10.0, 10.0, Pose3d::default()).from_scene(&flat, 1.0), None);
}

#[test]
fn view3d_transitions_follow_the_clock() {
    let mut c = cam(800.0, 600.0, Pose3d { azimuth: 3.0, ..Pose3d::default() });
    let to = Pose3d { azimuth: -3.0, distance: 5.0, target: v(1.0, 2.0, 3.0), parallel: true, ..Pose3d::default() };
    c.go(to, 1000.0, 400.0);
    assert!(c.moving() && c.tick(1000.0) && (c.pose().azimuth - 3.0).abs() < 1e-9);
    assert!(c.tick(1200.0));
    let mid = c.pose();
    assert!(mid.azimuth.abs() > 3.0 && !mid.parallel && mid.distance < 20.0 && mid.distance > 5.0, "the short way round: {mid:?}");
    assert!(!c.tick(1400.0) && !c.moving());
    assert_eq!(c.pose(), to);
}

/// The smallest depth step a 24-bit buffer (WebGL2 rounds the float one to that) tells apart.
#[test]
fn view3d_depth_resolution_suits_a_house_and_a_site() {
    for (size, inside) in [(30.0, false), (300.0, false), (30.0, true), (300.0, true)] {
        let (lo, hi) = (v(0.0, 0.0, 0.0), v(size, size, 9.0));
        let mut c = cam(1200.0, 700.0, Pose3d::default());
        c.fit(lo, hi, 0.05);
        if inside {
            c.stand(v(1.0, 1.0, 0.0));
        }
        let (near, far) = c.clip_range(lo, hi);
        assert!(near > 0.03 && far > near);
        for p in camera::corners(lo, hi).into_iter().filter(|p| c.depth(*p) > near) {
            let d = c.depth(p);
            let step = d * d / (near * 2f64.powi(24));
            // Less than a pixel's own size, and millimetres for a house.
            assert!(step < c.pixel_size(d) && (size > 50.0 || step < 0.004), "{size} {inside}: {step} at {d}");
        }
    }
}

#[test]
fn view3d_walking_keeps_eye_height_and_climbs() {
    let scene = scene_of(
        vec![boxes(&[(v(-10.0, -10.0, -0.2), v(10.0, 2.0, 0.0), 0), (v(-10.0, 2.0, -0.2), v(10.0, 10.0, 0.5), 0)])],
        vec![node(0, 1, "0", Category3d::Floor, Mat4::IDENTITY)],
    );
    let mut view = view_of(scene, 800.0, 600.0);
    view.camera_mut().set_pose(Pose3d { azimuth: 0.0, ..Pose3d::default() });
    view.camera_mut().stand(v(0.0, 0.0, 0.0));
    assert!((view.camera().eye().z - EYE_HEIGHT).abs() < 1e-9);
    for _ in 0..200 {
        view.walk(WalkInput { forward: 1.0, ..WalkInput::default() }, 0.02);
    }
    let eye = view.camera().eye();
    assert!((eye.y - 4.0 * WALK_SPEED).abs() < 1e-6 && eye.x.abs() < 1e-9, "{eye:?}");
    assert!((eye.z - 0.5 - EYE_HEIGHT).abs() < 1e-3, "stands on the step: {eye:?}");
}

#[test]
fn view3d_camera_survives_hostile_input() {
    let mut c = cam(0.0, f64::NAN, Pose3d::default());
    for x in [f64::NAN, f64::INFINITY, 1e308, -1e308, 0.0] {
        c.orbit(x, x, Some(v(x, 0.0, 0.0)));
        c.look(x, x);
        c.pan(x, x, None);
        c.zoom(x, [x, x], None);
        c.dolly(x);
        c.set_fov(x);
        c.walk(WalkInput { forward: x, turn: x, ..WalkInput::default() }, x, Some(x));
        c.fit(v(x, x, x), v(1.0, 1.0, 1.0), x);
        c.go(Pose3d { distance: x, ..Pose3d::default() }, x, x);
        c.tick(x);
        let p = c.pose();
        assert!(p.target.is_finite() && p.distance.is_finite() && p.azimuth.is_finite() && p.elevation.is_finite(), "{x}: {p:?}");
    }
}

// ---------------- picking ----------------

/// A repeatable sequence of numbers in 0..1.
fn noise(seed: &mut u64) -> f64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 11) as f64 / (1u64 << 53) as f64
}

#[test]
fn view3d_tree_finds_the_same_triangle_as_a_full_search() {
    let mut s = 0x1234_5678_9abc_def1;
    let mut m = SceneMesh::default();
    for i in 0..600u32 {
        let c = [noise(&mut s) * 10.0, noise(&mut s) * 10.0, noise(&mut s) * 10.0];
        for _ in 0..3 {
            m.positions.push(c.map(|x| (x + noise(&mut s)) as f32));
        }
        m.indices.extend([i * 3, i * 3 + 1, i * 3 + 2]);
    }
    let tree = Bvh::build(&m);
    let mut hits = 0;
    for _ in 0..400 {
        let o = v(noise(&mut s) * 30.0 - 10.0, noise(&mut s) * 30.0 - 10.0, -5.0);
        let d = (v(noise(&mut s) * 10.0, noise(&mut s) * 10.0, noise(&mut s) * 10.0) - o).normalized();
        let got = tree.hit(&m, o, d, 0.0, f64::INFINITY);
        // One triangle at a time: no tree.
        let want = (0..600u32)
            .filter_map(|i| {
                let one = SceneMesh {
                    positions: m.positions.clone(),
                    indices: m.indices[i as usize * 3..i as usize * 3 + 3].to_vec().into(),
                    ..SceneMesh::default()
                };
                Bvh::build(&one).hit(&one, o, d, 0.0, f64::INFINITY).map(|h| (h.0, i * 3))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(got, want);
        hits += u32::from(got.is_some());
    }
    assert!(hits > 100, "{hits}");
}

#[test]
fn view3d_pick_reports_the_nearest_object() {
    let turned = at(v(5.0, 0.0, 0.0), 0.3, v(2.0, 1.0, 3.0));
    let nodes = vec![
        node(0, 7, "a", Category3d::Wall, Mat4::IDENTITY),
        node(0, 8, "b", Category3d::Door, turned),
        node(0, 9, "c", Category3d::Roof, at(v(0.0, 4.0, 0.0), 0.0, v(1.0, -1.0, 1.0))),
    ];
    let mut view = view_of(scene_of(vec![unit_cube()], nodes), 800.0, 600.0);
    let down = |x: f64, y: f64| Ray { origin: v(x, y, 10.0), dir: -Vec3::Z };
    let h = view.pick_ray(down(0.5, 0.5)).unwrap();
    assert_eq!((h.handle, h.node), (Handle(7), 0));
    assert!(near(h.point, v(0.5, 0.5, 1.0), 1e-9) && near(h.normal, Vec3::Z, 1e-9) && (h.distance - 9.0).abs() < 1e-9);
    let c = Placement::new(&turned).unwrap().point(v(0.5, 0.5, 1.0));
    let h = view.pick_ray(down(c.x, c.y)).unwrap();
    assert!(h.handle == Handle(8) && near(h.point, c, 1e-9));
    let h = view.pick_ray(down(0.5, 3.5)).unwrap();
    assert!(h.handle == Handle(9) && near(h.normal, Vec3::Z, 1e-9), "mirrored: {h:?}");
    assert_eq!(view.pick_ray(down(2.0, 5.0)), None);
    // From the front, the first one along +Y; without it, the one behind.
    let along = Ray { origin: v(0.5, -5.0, 0.5), dir: v(0.0, 1.0, 0.0) };
    assert_eq!(view.pick_ray(along).unwrap().handle, Handle(7));
    view.set_hidden(&[Category3d::Wall], &[], &[]);
    assert_eq!(view.pick_ray(along).unwrap().handle, Handle(9));
    view.set_hidden(&[Category3d::Wall], &["c".into()], &[]);
    assert_eq!(view.pick_ray(along), None);
    view.set_hidden(&[], &[], &[]);
    // Through the camera, in both projections.
    for parallel in [false, true] {
        view.camera_mut().set_parallel(parallel);
        let top = v(0.5, 0.5, 1.0);
        let px = view.camera().project(top).unwrap().0;
        let h = view.pick(px).unwrap();
        assert!(h.handle == Handle(7) && near(h.point, top, 1e-6), "{h:?}");
    }
}

/// An object that its place mirrors and stretches is the one that has this form itself: what a ray hits, and
/// the picture, light and shadow included.
#[test]
fn view3d_a_mirrored_and_stretched_mesh_looks_as_if_made_so() {
    let place = at(v(0.5, 0.3, 0.8), 0.6, v(-1.3, 0.8, 1.6));
    let p = Placement::new(&place).unwrap();
    assert!(p.mirrored);
    let ball = sphere(0.5, 0);
    let mut made = ball.clone();
    let narrow = |q: Vec3| [q.x as f32, q.y as f32, q.z as f32];
    let wide = |q: &[f32; 3]| v(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]));
    made.positions.iter_mut().for_each(|q| *q = narrow(place.apply(wide(q))));
    let axes = [0, 1, 2].map(|c| v(place.m[0][c], place.m[1][c], place.m[2][c]));
    made.normals.iter_mut().for_each(|q| {
        let n = axes.iter().zip(*q).fold(Vec3::ZERO, |s, (a, q)| s + *a * (f64::from(q) / a.dot(*a)));
        *q = narrow(n * (1.0 / n.len()));
    });
    made.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
    let floor = boxes(&[(v(-3.0, -3.0, -0.1), v(3.0, 3.0, 0.0), 1)]);
    let of = |mesh: SceneMesh, place: Mat4| {
        let nodes = vec![node(0, 1, "a", Category3d::Generic, place), node(1, 2, "a", Category3d::Floor, Mat4::IDENTITY)];
        view_of(Scene { materials: house().materials, ..scene_of(vec![mesh, floor.clone()], nodes) }, 480.0, 360.0)
    };
    let (mut placed, mut made) = (of(ball, place), of(made, Mat4::IDENTITY));
    for i in 0..60 {
        let (a, r) = (f64::from(i) * 0.7, f64::from(i) * 0.012);
        let ray = Ray { origin: v(0.5 + a.cos() * r, 0.3 + a.sin() * r, 5.0), dir: v(0.05, -0.03, -1.0) };
        let (a, b) = (placed.pick_ray(ray).unwrap(), made.pick_ray(ray).unwrap());
        assert!(a.handle == b.handle && near(a.point, b.point, 1e-4) && near(a.normal, b.normal, 1e-3), "{a:?} is not {b:?}");
    }
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: pictures skipped");
        return;
    };
    let (a, b) = (gpu.shoot(&mut placed, 1, 480, 360).0, gpu.shoot(&mut made, 1, 480, 360).0);
    keep("mirrored-placed", &a, 480, 360);
    let off = a.iter().zip(&b).filter(|(a, b)| a.abs_diff(**b) > 6).count();
    assert!(off < a.len() / 500, "{off} of {} values differ", a.len());
}

#[test]
fn view3d_section_is_picked_on_its_cut_face() {
    let mut view = view_of(scene_of(vec![unit_cube()], vec![node(0, 7, "a", Category3d::Wall, Mat4::IDENTITY)]), 800.0, 600.0);
    view.set_section_plane(Some((v(0.0, 0.0, 0.4), Vec3::Z)));
    let h = view.pick_ray(Ray { origin: v(0.5, 0.5, 10.0), dir: -Vec3::Z }).unwrap();
    assert!(near(h.point, v(0.5, 0.5, 0.4), 1e-9) && near(h.normal, Vec3::Z, 1e-9), "{h:?}");
    assert_eq!(view.pick_ray(Ray { origin: v(-5.0, 0.5, 0.7), dir: v(1.0, 0.0, 0.0) }), None, "cut away");
    view.set_section_plane(None);
    view.set_section_box(Some((v(0.6, 0.0, 0.0), v(2.0, 2.0, 2.0))));
    let h = view.pick_ray(Ray { origin: v(-5.0, 0.5, 0.7), dir: v(1.0, 0.0, 0.0) }).unwrap();
    assert!((h.point.x - 0.6).abs() < 1e-9 && near(h.normal, v(-1.0, 0.0, 0.0), 1e-9));
}

#[test]
fn view3d_windows_select_by_projected_bounds() {
    let nodes =
        vec![node(0, 1, "a", Category3d::Wall, Mat4::IDENTITY), node(0, 2, "a", Category3d::Wall, at(v(4.0, 0.0, 0.0), 0.0, v(1.0, 1.0, 1.0)))];
    let mut view = view_of(scene_of(vec![unit_cube()], nodes), 1000.0, 500.0);
    view.go_to(StandardView::Top, None, 0.0, 0.0);
    let px = |view: &View3d, x: f64, y: f64| view.camera().project(v(x, y, 1.0)).unwrap().0;
    let (a, b) = (px(&view, -0.2, -0.2), px(&view, 1.2, 1.2));
    assert_eq!(view.pick_window(b, a, false), [Handle(1)]);
    let b = px(&view, 4.5, 1.2);
    assert_eq!(view.pick_window(a, b, false), [Handle(1)]);
    assert_eq!(view.pick_window(a, b, true), [Handle(1), Handle(2)]);
    // Standing between them, the one behind the eye is in no window.
    view.camera_mut().set_pose(Pose3d { target: v(4.0, 0.5, 0.5), distance: 1.5, azimuth: FRAC_PI_2, elevation: 0.0, ..Pose3d::default() });
    assert_eq!(view.pick_window([-1e6, -1e6], [1e6, 1e6], true), [Handle(2)]);
}

#[test]
fn view3d_snaps_to_corners_midpoints_edges_and_faces() {
    let mut view = view_of(scene_of(vec![unit_cube()], vec![node(0, 1, "a", Category3d::Wall, Mat4::IDENTITY)]), 800.0, 800.0);
    let snap = |view: &View3d, p: Vec3, dx: f64| {
        let q = view.camera().project(p).unwrap().0;
        view.snap([q[0] + dx, q[1]], 8.0, SnapModes::ALL)
    };
    let s = snap(&view, v(0.0, 0.0, 1.0), 4.0).unwrap();
    assert!(s.kind == SnapKind::Vertex && near(s.point, v(0.0, 0.0, 1.0), 1e-9) && (s.offset - 4.0).abs() < 1e-6, "{s:?}");
    let s = snap(&view, v(0.5, 0.0, 1.0), 2.0).unwrap();
    assert!(s.kind == SnapKind::Midpoint && near(s.point, v(0.5, 0.0, 1.0), 1e-9), "{s:?}");
    let s = snap(&view, v(0.25, 0.0, 1.0), 0.0).unwrap();
    assert!(s.kind == SnapKind::Edge && near(s.point, v(0.25, 0.0, 1.0), 1e-6), "{s:?}");
    let s = snap(&view, v(0.5, 0.45, 1.0), 0.0).unwrap();
    assert!(s.kind == SnapKind::Face && near(s.point, v(0.5, 0.45, 1.0), 1e-6), "{s:?}");
    // The far bottom corner hides behind the faces, unless the style shows through them.
    let hidden = v(1.0, 1.0, 0.0);
    assert!(snap(&view, hidden, 0.0).is_none_or(|s| !near(s.point, hidden, 1e-6)));
    view.set_style(Style3d::Wireframe);
    assert!(snap(&view, hidden, 0.0).is_some_and(|s| near(s.point, hidden, 1e-9)));
}

#[test]
fn view3d_lists_everything_under_a_pixel_and_its_edges() {
    let one = |x: f64, h: u64| node(0, h, "a", Category3d::Wall, at(v(x, 0.0, 0.0), 0.0, v(1.0, 1.0, 1.0)));
    let mut view = view_of(scene_of(vec![unit_cube()], vec![one(4.0, 2), one(0.0, 1), one(2.0, 3)]), 800.0, 600.0);
    let along = Ray { origin: v(-5.0, 0.5, 0.5), dir: v(1.0, 0.0, 0.0) };
    let hs = |hits: Vec<Hit>| hits.iter().map(|h| h.handle.0).collect::<Vec<_>>();
    // Each object once although its back is hit too, the nearest first.
    assert_eq!(hs(view.pick_through(along, 10)), [1, 3, 2]);
    assert_eq!(hs(view.pick_through(along, 2)), [1, 3]);
    assert_eq!(view.pick_through(along, 10)[0], view.pick_ray(along).unwrap());
    view.set_hidden(&[], &[], &[Handle(1)]);
    assert_eq!(hs(view.pick_through(along, 10)), [3, 2]);
    let edges = view.edges_of(&[Handle(3)], 100);
    assert!(edges.len() == 12 && edges.iter().flatten().all(|p| (2.0..=3.0).contains(&p.x)), "{edges:?}");
    assert_eq!(view.edges_of(&[Handle(3), Handle(2)], 5).len(), 5);
}

#[test]
fn view3d_marks_are_clipped_at_the_eye_and_redraw_only_when_they_change() {
    let mut view = view_of(scene_of(vec![unit_cube()], vec![node(0, 1, "a", Category3d::Wall, Mat4::IDENTITY)]), 800.0, 600.0);
    view.camera_mut().set_pose(Pose3d { target: v(0.0, 0.0, 0.0), distance: 2.0, azimuth: 0.0, elevation: 0.0, ..Pose3d::default() });
    let (eye, ahead) = (view.camera().eye(), view.camera().basis().forward);
    let side = view.camera().basis().right * 0.5;
    assert_eq!(view.segment(eye - ahead + side, eye - ahead * 3.0), None);
    // From behind the eye to in front of it: it leaves through the side of the canvas.
    let [a, b] = view.segment(eye - ahead + side, eye + ahead * 2.0 + side).unwrap();
    assert!(a[0] > 800.0 && a[0].is_finite() && (b[1] - 300.0).abs() < 1e-6, "{a:?} {b:?}");
    view.drawn_elsewhere();
    let over = Over3d {
        pointer: Some([10.0, 10.0]),
        arm: 20.0,
        window: Some(([300.0, 200.0], [100.0, 50.0])),
        snap: Some((v(0.0, 0.0, 1.0), SnapKind::Vertex)),
        lines: vec![[v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0)]],
        grips: vec![(v(0.0, 0.0, 0.0), GripState::Hot)],
        grip: 5.0,
        ..Over3d::default()
    };
    view.set_over(over.clone());
    assert!(view.needs_redraw());
    let [solid, dashed] = view.over_meshes();
    assert!(!solid.is_empty() && !dashed.is_empty(), "a window to the left is dashed");
    view.drawn_elsewhere();
    view.set_over(over.clone());
    assert!(!view.needs_redraw());
    // Impossible points make no impossible vertices.
    view.set_over(Over3d { lines: vec![[v(f64::NAN, 0.0, 0.0), v(1e300, 0.0, 0.0)], [v(0.0, f64::INFINITY, 0.0), v(1.0, 0.0, 0.0)]], ..over });
    for m in view.over_meshes() {
        let points = m.tris.as_chunks::<{ crate::mesh::VERTEX_SIZE }>().0.iter().map(|c| &c[..8]);
        for p in points.chain(m.quads.as_chunks::<{ crate::mesh::INSTANCE_SIZE }>().0.iter().map(|c| &c[..16])) {
            assert!(p.as_chunks::<4>().0.iter().all(|b| f32::from_le_bytes(*b).is_finite()));
        }
    }
}

// ---------------- scene changes, hostile scenes ----------------

#[test]
fn view3d_moving_a_node_uploads_no_mesh() {
    let first = Arc::new(house());
    let mut view = View3d::new();
    view.set_scene(Arc::clone(&first));
    let mut store: MeshStore<usize> = MeshStore::new();
    let mut sync =
        |v: &View3d, budget: u64| store.sync(v.meshes.iter().map(|m| (m.key(0), &m.data)), |b| b < budget, |m| (Some(m.indices.len()), 100));
    assert_eq!(sync(&view, u64::MAX), (9, 900, 0, 0));
    let gen0 = (view.nodes_gen, view.meshes.len());
    let mut moved = (*first).clone();
    moved.nodes[7].transform = at(v(1.0, 1.0, 0.0), 0.0, v(1.0, 1.0, 1.0));
    view.set_scene(Arc::new(moved.clone()));
    assert_eq!(sync(&view, u64::MAX), (0, 0, 0, 0), "only a transform changed");
    assert!(view.nodes_gen > gen0.0 && view.meshes.len() == gen0.1);
    // One mesh evaluated again, one no longer used.
    let mut again = (*moved.meshes[6]).clone();
    again.positions.reserve(1);
    moved.meshes[6] = Arc::new(again);
    moved.nodes.retain(|n| n.mesh != 5);
    moved.meshes[5] = Arc::clone(&moved.meshes[0]);
    view.set_scene(Arc::new(moved));
    assert_eq!(sync(&view, u64::MAX), (1, 100, 0, 0));
    assert_eq!(store.len(), 8);
    // A budget spreads the work over frames.
    let mut store: MeshStore<usize> = MeshStore::new();
    let mut waits = Vec::new();
    for _ in 0..4 {
        waits.push(store.sync(view.meshes.iter().map(|m| (m.key(0), &m.data)), |b| b < 250, |_| (Some(1), 100)).2);
    }
    assert_eq!(waits, [5, 2, 0, 0]);
}

#[test]
fn view3d_moves_one_node_without_a_new_scene() {
    let nodes =
        vec![node(0, 7, "a", Category3d::Door, Mat4::IDENTITY), node(0, 8, "a", Category3d::Wall, at(v(9.0, 0.0, 0.0), 0.0, v(1.0, 1.0, 1.0)))];
    let mut view = view_of(scene_of(vec![unit_cube()], nodes), 800.0, 600.0);
    let shadows = view.casters_gen;
    view.drawn_elsewhere();
    assert!(view.move_node(0, &at(v(3.0, 0.0, 0.0), 1.2, v(1.0, 1.0, 1.0)), false));
    assert!(view.needs_redraw() && view.casters_gen == shadows, "the shadow waits until it is there");
    assert!(view.move_node(0, &at(v(4.0, 0.0, 0.0), 0.0, v(1.0, 1.0, 1.0)), true) && view.casters_gen > shadows);
    let down = |x: f64| Ray { origin: v(x, 0.5, 10.0), dir: -Vec3::Z };
    assert_eq!((view.pick_ray(down(0.5)), view.pick_ray(down(4.5)).map(|h| h.handle)), (None, Some(Handle(7))));
    // No such node, and no such place.
    let gone = Mat4 { m: [[f64::NAN; 4]; 4] };
    assert!(!view.move_node(9, &Mat4::IDENTITY, true) && !view.move_node(0, &gone, true));
    assert_eq!(view.node_at(0).map(|m| m.m[0][3]), Some(4.0));
    // A ring on the floor is drawn, filled.
    let (lines, fill) = View3d::ring(v(4.5, 0.5, 1.0), 0.3);
    let ring = |view: &mut View3d, over: Over3d| {
        view.set_over(over);
        view.over_meshes()[0].tris.len()
    };
    let open = ring(&mut view, Over3d { lines: lines.clone(), ..Over3d::default() });
    assert!(ring(&mut view, Over3d { lines, fill, ..Over3d::default() }) > open);
}

#[test]
fn view3d_highlight_and_visibility_change_node_data_only() {
    let mut view = View3d::new();
    view.set_scene(Arc::new(house()));
    let casters = view.casters_gen;
    view.highlight(&[Handle(8)], Some(Handle(9)));
    let flags = |view: &View3d, h: u64| view.nodes.iter().find(|n| n.handle == Handle(h)).unwrap().flags;
    assert_eq!((flags(&view, 8), flags(&view, 9), flags(&view, 11), flags(&view, 1)), (1, 2, 4, 0));
    assert_eq!(view.casters_gen, casters, "the shadows stay");
    let before = view.nodes_gen;
    view.highlight(&[Handle(8)], Some(Handle(9)));
    assert_eq!(view.nodes_gen, before, "nothing changed");
    // One node of its own, whatever else has its handle.
    view.highlight(&[], None);
    let chair = view.scene().nodes.iter().position(|n| n.handle == Handle(10)).unwrap();
    view.light_up(vec![chair]);
    let lit: Vec<u64> = view.nodes.iter().filter(|n| n.flags & 2 != 0).map(|n| n.handle.0).collect();
    assert_eq!((lit, view.nodes_gen), (vec![10], before + 2));
    view.light_up(vec![chair]);
    assert_eq!(view.nodes_gen, before + 2, "nothing changed");
    view.set_scene(Arc::new(house()));
    assert!(view.lit().is_empty() && view.nodes.iter().all(|n| n.flags & 2 == 0), "a new scene numbers its nodes anew");
    let casters = view.casters_gen;
    view.set_hidden(&[Category3d::Roof], &["furniture".into()], &[Handle(1)]);
    let shown: Vec<u64> = view.nodes.iter().filter(|n| n.visible).map(|n| n.handle.0).collect();
    assert_eq!(shown, [2, 3, 4, 5, 13, 14]);
    assert!(view.casters_gen > casters);
}

#[test]
fn view3d_draws_glass_back_to_front_and_joins_chairs() {
    let mut view = View3d::new();
    view.resize(Canvas::new(800.0, 600.0, 1.0));
    view.set_scene(Arc::new(house()));
    let l = view.lists();
    let glass: Vec<u32> = l.clear.iter().map(|d| d.first).collect();
    assert_eq!(glass.len(), 2);
    let depth = |i: u32| view.camera().depth(view.nodes[i as usize].center);
    assert!(depth(glass[0]) > depth(glass[1]), "the far window first");
    assert!(l.solid.iter().any(|d| d.mesh == 6 && d.last - d.first == 4), "four chairs in one draw");
    assert!(l.edges.is_empty() && l.marked.is_empty());
    view.highlight(&[8, 9, 10, 12].map(Handle), None);
    let marked: Vec<(u32, u32)> = view.lists().marked.iter().map(|d| (d.mesh, d.last - d.first)).collect();
    assert_eq!(marked, [(6, 3), (7, 1)], "neighbours together");
    view.set_style(Style3d::Wireframe);
    let l = view.lists();
    assert!(!l.solid.is_empty() && l.clear.is_empty() && !l.edges.is_empty(), "faces only for their depth");
    assert!(l.solid.iter().all(|d| d.material == u32::MAX), "without materials");
    // Looking away, nothing is left to draw.
    view.camera_mut().look(PI, 0.0);
    assert_eq!(view.lists().nodes, 0);
}

#[test]
fn view3d_hostile_scenes_are_harmless() {
    let nan = f32::NAN;
    let broken = SceneMesh {
        positions: vec![[nan, 0.0, 0.0], [1.0, f32::INFINITY, 0.0], [1.0, 1.0, 1.0]].into(),
        normals: vec![[nan; 3]].into(),
        uvs: Vec::new().into(),
        indices: vec![0, 1, 2, 7, 8, 9, 1].into(),
        parts: vec![
            MeshPart { name: String::new(), start: 3, count: u32::MAX, material: 99 },
            MeshPart { start: u32::MAX, count: 3, ..MeshPart::default() },
        ],
        edges: vec![[[nan; 3], [0.0; 3]], [[0.0; 3], [1.0; 3]]].into(),
        ..SceneMesh::default()
    };
    let nodes = vec![
        node(0, 1, "a", Category3d::Wall, Mat4::IDENTITY),
        node(1, 2, "a", Category3d::Wall, Mat4 { m: [[f64::NAN; 4]; 4] }),
        node(1, 3, "a", Category3d::Wall, Mat4 { m: [[0.0; 4]; 4] }),
        node(9, 4, "a", Category3d::Wall, Mat4::IDENTITY),
        node(2, 5, "a", Category3d::Wall, Mat4::IDENTITY),
    ];
    let mut scene = scene_of(vec![broken.clone(), unit_cube(), SceneMesh::default()], nodes);
    scene.bounds = Some((v(f64::NAN, 0.0, 0.0), v(1.0, 1.0, 1.0)));
    scene.settings.sun_altitude = f64::NAN;
    scene.settings.exposure = f64::INFINITY;
    let mut view = view_of(scene, 640.0, 480.0);
    assert_eq!(view.nodes.len(), 1);
    for style in Style3d::ALL {
        view.set_style(style);
        let _ = (view.lists(), view.casters(super::lists::Casters::Sun), view.sun(), view.flat_faces(10));
        assert_eq!(frame_bytes(&view, (640, 480), false, view.sun().as_ref(), true, false).len(), FRAME);
    }
    let _ = (view.pick([10.0, 10.0]), view.pick([f64::NAN, 0.0]), view.snap([f64::NAN, 1.0], f64::NAN, SnapModes::ALL));
    let _ = view.pick_window([f64::NAN, 0.0], [1.0, 1.0], true);
    let ([vertices, indices], edges) = (mesh_bytes(&broken, &Corners::of(&broken), 0, 0), edge_bytes(&broken));
    assert_eq!((vertices.len(), indices.len(), edges.len()), (3 * VERTEX as usize, 7 * 4, 4 * 24));
    assert!(vertices.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).step_by(6).all(f32::is_finite));
    assert!(!view.set_textures(0, Textures3d::default()));
}

#[test]
fn view3d_textures_are_asked_for_once() {
    let mut view = View3d::new();
    view.set_scene(Arc::new(house()));
    assert_eq!(view.missing_textures(), [1]);
    assert!(!view.set_textures(1, Textures3d { width: 2, height: 2, color: vec![1; 15], ..Textures3d::default() }));
    assert!(view.set_textures(1, Textures3d { width: 2, height: 2, color: vec![1; 16], size: [1.0, 1.0], ..Textures3d::default() }));
    assert!(view.missing_textures().is_empty());
}

#[test]
fn view3d_patterns_come_with_the_detail_they_show() {
    let pattern = |size| Material3d { pattern: Pattern3d::Tiles, pattern_size: [size; 2], ..Material3d::default() };
    let mut s = scene_of(
        vec![unit_cube(), boxes(&[(Vec3::ZERO, v(1.0, 1.0, 1.0), 1)]), boxes(&[(Vec3::ZERO, v(1.0, 1.0, 1.0), 3)])],
        vec![
            node(0, 1, "a", Category3d::Generic, Mat4::IDENTITY),
            node(1, 2, "a", Category3d::Generic, at(v(30.0, 0.0, 0.0), 0.0, v(9.0, 9.0, 9.0))),
            node(2, 3, "a", Category3d::Generic, at(v(0.0, 500.0, 0.0), 0.0, v(1.0, 1.0, 1.0))),
        ],
    );
    // The first and the last are one pattern; the plain one needs no images.
    s.materials = vec![pattern(0.3), pattern(0.2), Material3d::default(), pattern(0.3)];
    let mut view = view_of(s, 800.0, 600.0);
    let mut look = |distance: f64| {
        let pose = view.camera().pose();
        view.camera_mut().set_pose(Pose3d { target: v(0.5, 0.5, 0.5), distance, parallel: false, ..pose });
        view.pattern_uses()
    };
    let (near, far) = (look(3.0), look(100.0));
    assert_eq!(near.len(), 2);
    let of = |l: &[PatternUse], m: usize| *l.iter().find(|u| u.material == m).unwrap();
    assert_eq!((near[0].material, near[0].side), (0, 0), "the largest first");
    assert!(of(&far, 1).pixels > of(&far, 0).pixels);
    // About as many pixels per metre as the camera shows at the near side of the cube.
    let expected = 1.0 / view.camera().pixel_size(100.0);
    assert!((of(&far, 0).density / expected - 1.0).abs() < 0.03, "{far:?} {expected}");
    assert!(of(&near, 0).density > expected * 30.0);
    // Images that are there tell their size.
    assert!(view.set_textures(3, Textures3d { width: 2, height: 2, color: vec![1; 16], size: [1.0, 1.0], ..Textures3d::default() }));
    assert_eq!(of(&view.pattern_uses(), 0).side, 2);
}

#[test]
fn view3d_redraws_only_when_something_changes() {
    let mut view = View3d::new();
    view.set_scene(Arc::new(house()));
    assert!(view.needs_redraw());
    (view.dirty, view.drawn) = (false, Some(view.camera.clone()));
    assert!(!view.needs_redraw());
    view.set_style(Style3d::Shaded);
    view.resize(view.camera.canvas());
    view.set_scene(Arc::clone(&view.scene.clone()));
    assert!(!view.needs_redraw(), "nothing new");
    view.camera_mut().orbit(0.1, 0.0, None);
    assert!(view.needs_redraw());
}

#[test]
fn view3d_flat_faces_are_sorted_and_limited() {
    let mut view = view_of(house(), 800.0, 600.0);
    let all = view.flat_faces(usize::MAX);
    assert!(all.len() > 300 && all.is_sorted_by(|a, b| a.depth >= b.depth));
    assert_eq!(view.flat_faces(50).as_slice(), &all[all.len() - 50..]);
    view.set_section_plane(Some((v(0.0, 0.0, 1.5), Vec3::Z)));
    assert!(view.flat_faces(usize::MAX).len() < all.len());
}

// ---------------- shader ----------------

#[test]
fn view3d_shader_is_valid_for_webgpu_and_webgl2() {
    valid(SHADER);
    valid(&super::living::shader());
}

fn valid(source: &str) {
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    assert!(module.entry_points.len() >= 15);
    for ep in &module.entry_points {
        let options = naga::back::glsl::Options { version: naga::back::glsl::Version::new_gles(300), ..Default::default() };
        let pipeline = naga::back::glsl::PipelineOptions { shader_stage: ep.stage, entry_point: ep.name.clone(), multiview: None };
        let mut out = String::new();
        let mut w = naga::back::glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default()).unwrap();
        w.write().unwrap_or_else(|e| panic!("{}: {e}", ep.name));
        assert!(out.contains("#version 300 es"), "{}", ep.name);
    }
    assert!(!source.contains("var<storage") && !source.contains("@compute"));
    let mut view = View3d::new();
    view.set_scene(Arc::new(house()));
    let frame = module.types.iter().find(|t| t.1.name.as_deref() == Some("Frame")).unwrap();
    let mut layouter = naga::proc::Layouter::default();
    layouter.update(module.to_ctx()).unwrap();
    assert_eq!(layouter[frame.0].size as usize, FRAME);
    assert_eq!(frame_bytes(&view, (800, 600), false, view.sun().as_ref(), true, false).len(), FRAME);
}

/// Both depth mappings: near is 1, far 0, and the shader's rows agree with `project`.
#[test]
fn view3d_uniform_agrees_with_the_camera() {
    for parallel in [false, true] {
        let mut view = view_of(house(), 800.0, 600.0);
        view.camera_mut().set_parallel(parallel);
        let b = frame_bytes(&view, (800, 600), false, None, false, false);
        let f: Vec<f64> = b.as_chunks::<4>().0.iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect();
        let mut last = f64::INFINITY;
        let (lo, hi) = view.bounds().unwrap();
        let first = if parallel { view.camera().clip_range(lo, hi).0 } else { f[11] };
        let (forward, eye) = (view.camera().basis().forward, view.camera().eye());
        for (i, p) in [v(1.0, 2.0, 3.0), v(8.0, 0.0, 0.5)].into_iter().chain((1..40).map(|i| eye + forward * (first + f64::from(i)))).enumerate() {
            let q = p - eye;
            let row = |r: usize| f[r * 4] * q.x + f[r * 4 + 1] * q.y + f[r * 4 + 2] * q.z + f[r * 4 + 3];
            let w = row(3);
            let px = [(row(0) / w + 1.0) * 400.0, (1.0 - row(1) / w) * 300.0];
            let want = view.camera().project(p).unwrap().0;
            assert!((px[0] - want[0]).abs() < 1e-2 && (px[1] - want[1]).abs() < 1e-2, "{px:?} {want:?}");
            let z = row(2) / w;
            assert!((0.0..=1.0).contains(&z), "{z}");
            if i >= 2 {
                assert!(z < last, "farther is smaller");
                last = z;
            }
        }
    }
}

/// Seen from far away in a tall view the ground comes closer to the eye than the scene does: it must reach
/// the lower edge of the picture all the same.
#[test]
fn view3d_ground_fills_the_picture_from_far_away() {
    for (w, h) in [(420.0, 690.0), (850.0, 690.0), (390.0, 355.0)] {
        let mut view = view_of(house(), w, h);
        for distance in [20.0, 60.0, 300.0] {
            let pose = Pose3d { distance, ..view.camera().pose() };
            view.camera_mut().set_pose(pose);
            let b = frame_bytes(&view, (w as u32, h as u32), false, None, false, false);
            let near = f64::from(f32::from_le_bytes(b.as_chunks::<4>().0[11]));
            let r = view.camera().ray_from([w / 2.0, h - 1.0], 0.0);
            let ground = r.origin + r.dir * ((view.scene().settings.ground_level - r.origin.z) / r.dir.z);
            assert!(near > 0.0 && near <= view.camera().depth(ground), "{w} x {h} at {distance}: {near}");
        }
    }
}

// ---------------- offscreen ----------------

pub(super) fn wait<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(r) = f.as_mut().poll(&mut cx) {
            return r;
        }
        std::thread::yield_now();
    }
}

struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    samples: u32,
    faults: Arc<crate::GpuFaults>,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Offscreen {
    /// `None` when this machine has no usable adapter.
    fn new() -> Option<Offscreen> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            // Also where another crate brings more of them.
            backends: wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = wait(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        // The limits of WebGL2: more would hide mistakes.
        let limits = wgpu::Limits::downlevel_webgl2_defaults();
        let (device, queue) = wait(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })).ok()?;
        let faults = Arc::new(crate::GpuFaults::default());
        let f = Arc::clone(&faults);
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            println!("{e}");
            f.error(e.to_string());
        }));
        let x4 = |f| adapter.get_texture_format_features(f).flags.sample_count_supported(4);
        let samples = if x4(FORMAT) && x4(wgpu::TextureFormat::Depth32Float) { 4 } else { 1 };
        println!("adapter: {:?}, {samples} samples", adapter.get_info());
        let gpu = Offscreen { device, queue, samples, faults };
        gpu.shoot(&mut super::offscreen::first((64, 64)), 0, 64, 64);
        Some(gpu)
    }

    fn target(&self, width: u32, height: u32) -> Picture {
        let make = |sample_count, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage,
                view_formats: &[],
            })
        };
        let out = make(1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let msaa = (self.samples > 1).then(|| make(self.samples, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default()));
        Picture { view: out.create_view(&Default::default()), out, msaa }
    }

    /// Draw until everything is uploaded; the picture as RGBA rows and what the last frame did.
    fn shoot(&self, view: &mut View3d, id: u64, w: u32, h: u32) -> (Vec<u8>, Stats3d) {
        let picture = self.target(w, h);
        let t = picture.of(self, id);
        let mut stats = view.draw_to(&t);
        while view.needs_redraw() {
            stats = view.draw_to(&t);
        }
        (self.read(&picture), stats)
    }

    /// A picture as RGBA rows.
    fn read(&self, picture: &Picture) -> Vec<u8> {
        let (out, size) = (&picture.out, picture.out.size());
        let (w, h) = (size.width, size.height);
        let row = (w * 4).next_multiple_of(256);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut e = self.device.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(
            out.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            size,
        );
        self.queue.submit([e.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        let px = data.chunks(row as usize).flat_map(|r| r[..w as usize * 4].to_vec()).collect();
        assert_eq!(self.faults.take(), None);
        px
    }
}

struct Picture {
    out: wgpu::Texture,
    view: wgpu::TextureView,
    msaa: Option<wgpu::TextureView>,
}

impl Picture {
    fn of<'a>(&'a self, gpu: &'a Offscreen, id: u64) -> Target<'a> {
        let size = (self.out.width(), self.out.height());
        Target {
            device: &gpu.device,
            queue: &gpu.queue,
            id,
            format: FORMAT,
            samples: gpu.samples,
            deep: gpu.samples,
            size,
            view: &self.view,
            msaa: self.msaa.as_ref(),
            over: None,
        }
    }
}

/// Write a picture for a look at it when `BIDCAD_VIEW3D_OUT` names a directory (raw RGBA, the
/// size in the name).
fn keep(name: &str, px: &[u8], w: u32, h: u32) {
    if let Ok(dir) = std::env::var("BIDCAD_VIEW3D_OUT") {
        std::fs::write(format!("{dir}/{name}-{w}x{h}.rgba"), px).unwrap();
    }
}

/// Planks two repeats wide, as a stand-in for the scene crate's baked patterns.
fn planks() -> Textures3d {
    let n = 128u32;
    let mut t = Textures3d { width: n, height: n, size: [0.8, 0.8], ..Textures3d::default() };
    for y in 0..n {
        for x in 0..n {
            let (plank, in_y) = (y / 32, y % 32);
            let gap = in_y == 0 || (x + plank * 47) % n == 0;
            let k = if gap { 0.35 } else { 0.8 + 0.06 * f32::from((plank * 7 % 4) as u8) + 0.05 * ((x as f32 * 0.4 + y as f32 * 2.0).sin()) };
            t.color.extend([(168.0 * k) as u8, (118.0 * k) as u8, (76.0 * k) as u8, 255]);
            t.roughness.push(if gap { 230 } else { 110 });
            t.normal.extend(if in_y == 1 {
                [128, 190, 220, 255]
            } else if in_y == 31 {
                [128, 66, 220, 255]
            } else {
                [128, 128, 255, 255]
            });
        }
    }
    t
}

fn pixel(px: &[u8], w: u32, at: [f64; 2]) -> [i32; 3] {
    let i = ((at[1] as u32 * w + at[0] as u32) * 4) as usize;
    [i32::from(px[i]), i32::from(px[i + 1]), i32::from(px[i + 2])]
}

#[test]
fn view3d_makes_its_programs_in_some_frames() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let (w, h) = (300, 200);
    let (at_once, _) = gpu.shoot(&mut view_of(house(), 300.0, 200.0), 1, w, h);
    let mut view = view_of(house(), 300.0, 200.0);
    view.clock = || 1.0;
    let picture = gpu.target(w, h);
    // The sky alone comes first, and says that there is more to come.
    let mut skies = 0;
    let s = loop {
        let s = view.draw_to(&picture.of(&gpu, 1));
        if s.nodes > 0 {
            break s;
        }
        assert!(s.waiting > 0 && !s.shadows && view.needs_redraw() && skies < 8, "{s:?}");
        skies += 1;
    };
    assert!(skies > 1 && s.waiting == 0 && s.shadows, "{skies} pictures of the sky, then {s:?}");
    // The other half of the split view, or the next drawing, does not wait again.
    view.mark_dirty();
    let (slowly, s) = gpu.shoot(&mut view, 1, w, h);
    assert!(s.nodes > 0 && slowly == at_once);
}

#[test]
fn view3d_renders_a_house_in_every_style() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let (w, h) = (1000u32, 640u32);
    let mut view = view_of(house(), f64::from(w), f64::from(h));
    view.set_theme(&Theme::light());
    view.camera_mut().set_pose(Pose3d { azimuth: 0.5, elevation: 0.42, ..Pose3d::default() });
    let (lo, hi) = view.bounds_of(&(1..=7).map(Handle).collect::<Vec<_>>()).unwrap();
    view.camera_mut().fit(lo, hi, 0.05);
    assert!(view.set_textures(1, planks()));
    view.set_layer_colors(&[
        ("walls".into(), Rgba::rgb(200, 180, 140)),
        ("water".into(), Rgba::rgb(40, 110, 230)),
        ("roof".into(), Rgba::rgb(190, 90, 70)),
    ]);
    let spot = |view: &View3d, p: Vec3| view.camera().project(p).unwrap().0;
    // Facing the sun, in the shade of the eaves, on the roof.
    let wall = v(7.5, 0.0, 1.0);
    let (mut shots, mut light) = (Vec::new(), Vec::new());
    for style in Style3d::ALL {
        view.set_style(style);
        let (px, stats) = gpu.shoot(&mut view, 1, w, h);
        assert!(stats.draws > 5 && stats.nodes == 14 && stats.too_large == 0, "{stats:?}");
        keep(&format!("{style:?}"), &px, w, h);
        if style == Style3d::Flat || style.bare() {
            assert!(!stats.shadows, "{style:?} needs no maps");
        }
        light.push((style, px.iter().map(|b| u64::from(*b)).sum::<u64>()));
        shots.push((style, pixel(&px, w, spot(&view, wall)), pixel(&px, w, [3.0, 3.0])));
    }
    let of = |s: Style3d| shots.iter().find(|x| x.0 == s).unwrap().1;
    let shaded = of(Style3d::Shaded);
    assert!(shaded[0] > 170 && shaded[0] >= shaded[2], "sunlit plaster: {shaded:?}");
    assert_eq!(of(Style3d::HiddenLine), [255; 3]);
    let flat = of(Style3d::Flat);
    assert!(flat[0] > flat[2] + 25, "the layer's colour: {flat:?}");
    let white = of(Style3d::White);
    assert!((white[0] - white[1]).abs() < 25 && white[0] > 150, "{white:?}");
    // Lines on the background: those behind something are faint, or gone.
    let light = |s: Style3d| light.iter().find(|x| x.0 == s).unwrap().1;
    assert!(light(Style3d::Wireframe) < light(Style3d::VisibleLines), "more ink");
    assert!(of(Style3d::VisibleLines)[0] > 210, "nothing on a wall: {:?}", of(Style3d::VisibleLines));
    // The same frame again uploads nothing and keeps the shadows.
    view.set_style(Style3d::Shaded);
    gpu.shoot(&mut view, 1, w, h);
    view.camera_mut().orbit(0.01, 0.0, None);
    let (_, stats) = gpu.shoot(&mut view, 1, w, h);
    assert!(stats.uploaded == 0 && !stats.shadows, "{stats:?}");
    // Another device (after a loss): everything comes back, textures are asked for again.
    let (_, stats) = gpu.shoot(&mut view, 2, w, h);
    assert!(stats.uploaded == 9 && stats.shadows, "{stats:?}");
    assert_eq!(view.missing_textures(), [1]);

    // Cut open at 1.4 m, with a selection and a hovered chair.
    view.set_textures(1, planks());
    view.set_style(Style3d::ShadedEdges);
    view.set_section_plane(Some((v(0.0, 0.0, 1.4), Vec3::Z)));
    view.highlight(&[Handle(7)], Some(Handle(9)));
    view.camera_mut().set_pose(Pose3d { azimuth: 0.4, elevation: 0.9, ..Pose3d::default() });
    view.camera_mut().fit(v(0.0, 0.0, 0.0), v(9.0, 6.0, 1.4), 0.04);
    let (px, _) = gpu.shoot(&mut view, 1, w, h);
    keep("section", &px, w, h);
    let cut = pixel(&px, w, spot(&view, v(7.5, 0.1, 1.4)));
    assert!((cut[0] - 0x3c).abs() < 6 && (cut[2] - 0x55).abs() < 6, "the cut face: {cut:?}");
    let table = pixel(&px, w, spot(&view, v(3.0, 2.8, 0.76)));
    assert!(table[2] > 110 && table[2] + 20 > table[0], "brown wood tinted blue: {table:?}");

    // Inside, at eye height, in the dark theme.
    view.set_section_plane(None);
    view.highlight(&[], None);
    view.set_theme(&Theme::dark());
    view.set_style(Style3d::Shaded);
    view.camera_mut().set_pose(Pose3d { azimuth: -1.1, elevation: 0.0, fov: 1.25, ..Pose3d::default() });
    view.camera_mut().stand(v(5.2, 1.0, 0.0));
    let (px, _) = gpu.shoot(&mut view, 1, w, h);
    keep("inside", &px, w, h);
    view.camera_mut().set_pose(Pose3d { azimuth: 0.5, elevation: 0.42, parallel: true, ..Pose3d::default() });
    view.camera_mut().fit(lo, hi, 0.05);
    view.set_style(Style3d::ShadedEdges);
    let (px, _) = gpu.shoot(&mut view, 1, w, h);
    keep("parallel-dark", &px, w, h);
}

/// Four walls without a roof: the tops of the walls across are no roof, so a sunlit wall is as bright near the
/// corner as in its middle.
#[test]
fn view3d_walls_without_a_roof_are_lit_evenly() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let (w, h) = (800u32, 500u32);
    let t = 0.2;
    let walls = boxes(&[
        (v(0.0, 0.0, 0.0), v(6.0, t, 2.7), 0),
        (v(0.0, 4.0 - t, 0.0), v(6.0, 4.0, 2.7), 0),
        (v(0.0, t, 0.0), v(t, 4.0 - t, 2.7), 0),
        (v(6.0 - t, t, 0.0), v(6.0, 4.0 - t, 2.7), 0),
    ]);
    let mut scene = scene_of(vec![walls], vec![node(0, 1, "walls", Category3d::Wall, Mat4::IDENTITY)]);
    scene.materials = vec![Material3d { color: [0.4; 3], ..Material3d::default() }];
    // From the south, high: the north wall is lit all along its upper edge.
    (scene.settings.sun, scene.settings.north, scene.settings.sun_azimuth, scene.settings.sun_altitude) = (true, PI / 2.0, PI, 1.0);
    let mut view = view_of(scene, f64::from(w), f64::from(h));
    view.camera_mut().set_pose(Pose3d { azimuth: 0.0, elevation: 0.7, ..Pose3d::default() });
    view.camera_mut().fit(v(0.0, 0.0, 0.0), v(6.0, 4.0, 2.7), 0.05);
    let (px, stats) = gpu.shoot(&mut view, 1, w, h);
    keep("walls", &px, w, h);
    assert!(stats.waiting == 0);
    let at = |x: f64| pixel(&px, w, view.camera().project(v(x, 4.0 - t, 2.3)).unwrap().0)[1];
    let middle = at(3.0);
    assert!(middle > 90, "in the sun: {middle}");
    for x in (2..59).map(|i| f64::from(i) * 0.1) {
        assert!(at(x) < middle + 4, "{} at {x}, {middle} in the middle", at(x));
    }
}

/// A room whose roof ends in the middle of its outer walls: the light of the sky does not come in along its corners.
#[test]
fn view3d_a_room_is_a_room_into_its_corners() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let (w, h) = (800u32, 500u32);
    let t = 0.2;
    let walls = boxes(&[
        (v(0.0, 0.0, 0.0), v(6.0, t, 3.3), 0),
        (v(0.0, 4.0 - t, 0.0), v(6.0, 4.0, 3.3), 0),
        (v(0.0, t, 0.0), v(t, 4.0 - t, 3.3), 0),
        (v(6.0 - t, t, 0.0), v(6.0, 4.0 - t, 3.3), 0),
    ]);
    let roof = boxes(&[(v(t / 2.0, t / 2.0, 2.7), v(6.0 - t / 2.0, 4.0 - t / 2.0, 2.9), 0)]);
    let mut scene = scene_of(
        vec![walls, roof],
        vec![node(0, 1, "walls", Category3d::Wall, Mat4::IDENTITY), node(1, 2, "roof", Category3d::Roof, Mat4::IDENTITY)],
    );
    scene.materials = vec![Material3d { color: [0.6; 3], ..Material3d::default() }];
    let mut view = view_of(scene, f64::from(w), f64::from(h));
    view.camera_mut().set_pose(Pose3d { azimuth: 0.0, elevation: 0.0, fov: 1.5, ..Pose3d::default() });
    view.camera_mut().stand(v(3.0, 0.5, 0.0));
    let (px, stats) = gpu.shoot(&mut view, 1, w, h);
    keep("room-corners", &px, w, h);
    assert!(stats.waiting == 0);
    // Blue over red: what the sky gives and a room does not.
    let blue = |x: f64| {
        let p = pixel(&px, w, view.camera().project(v(x, 4.0 - t, 1.5)).unwrap().0);
        (p[2] - p[0], p[1])
    };
    let middle = blue(3.0);
    assert!(middle.1 > 60, "the wall is seen: {middle:?}");
    for x in (5..116).map(|i| f64::from(i) * 0.05) {
        assert!((blue(x).0 - middle.0).abs() < 6, "{:?} at {x}, {middle:?} in the middle", blue(x));
    }
}

/// A street of houses 300 m long under a low sun: lit faces stay even (no shadow acne, no depth
/// fighting), from far away and close by.
#[test]
fn view3d_large_site_under_a_low_sun_is_clean() {
    let Some(gpu) = Offscreen::new() else {
        println!("no adapter: skipped");
        return;
    };
    let one = house();
    let mut site = Scene { nodes: Vec::new(), ..one.clone() };
    for k in 0..40u64 {
        let p = v((k % 10) as f64 * 32.0, (k / 10) as f64 * 30.0, 0.0);
        for n in &one.nodes {
            let mut n = n.clone();
            n.handle = Handle(n.handle.0 + k * 100);
            for (row, d) in n.transform.m.iter_mut().zip([p.x, p.y, p.z]) {
                row[3] += d;
            }
            site.nodes.push(n);
        }
    }
    (site.settings.sun_altitude, site.settings.sun_azimuth) = (0.28, 205f64.to_radians());
    let (w, h) = (1000u32, 640u32);
    let mut view = view_of(site, f64::from(w), f64::from(h));
    // Even within a few steps over a patch of wall between a window and the door.
    let even = |view: &View3d, px: &[u8], at: Vec3, what: &str| {
        let c = view.camera().project(at).unwrap().0;
        let r = (0.25 / view.camera().pixel_size(view.camera().depth(at))).min(30.0) as i32;
        let patch: Vec<[i32; 3]> =
            (-r..=r).flat_map(|y| (-r..=r).map(move |x| [c[0] + f64::from(x), c[1] + f64::from(y)])).map(|p| pixel(px, w, p)).collect();
        let (lo, hi) = patch.iter().fold((255, 0), |(a, b), p| (a.min(p[1]), b.max(p[1])));
        assert!(hi - lo <= 14, "{what}: {lo}..{hi}");
    };
    let (px, _) = gpu.shoot(&mut view, 1, w, h);
    keep("site", &px, w, h);
    view.set_style(Style3d::ShadedEdges);
    let near = v(64.0 + 4.3, 30.0, 1.2);
    for (name, distance) in [("site-near", 14.0), ("site-mid", 90.0)] {
        view.camera_mut().set_pose(Pose3d { target: near, distance, azimuth: 0.35, elevation: 0.3, ..Pose3d::default() });
        let (px, _) = gpu.shoot(&mut view, 1, w, h);
        keep(name, &px, w, h);
        even(&view, &px, near, name);
    }
}

/// Frame cost of a large model (run by hand: `--run-ignored only`): 1,500 different meshes, 6,000
/// objects, 4.6 million triangles in view; and of one house. Prints the work on the CPU and the whole frame.
#[test]
#[ignore = "a measurement, not a check"]
fn view3d_frame_cost() {
    let Some(gpu) = Offscreen::new() else { return };
    let mut nodes = Vec::new();
    let mut meshes: Vec<SceneMesh> = (0..1500)
        .map(|i| boxes(&[(v(0.0, 0.0, 0.0), v(1.0, 0.3, 1.0 + f64::from(i % 7) * 0.3), i % 6), (v(0.0, 0.3, 0.0), v(1.0, 0.5, 0.4), 6)]))
        .collect();
    meshes.push(sphere(0.4, 6));
    for i in 0..6000u32 {
        let mesh = if i < 1500 { i } else { 1500 };
        let p = v(f64::from(i % 80) * 1.4, f64::from(i / 80) * 1.4, if i < 1500 { 0.0 } else { 0.5 });
        nodes.push(node(mesh, u64::from(i), "a", Category3d::Wall, at(p, 0.0, v(1.0, 1.0, 1.0))));
    }
    let scene = Scene { materials: house().materials, ..scene_of(meshes, nodes) };
    for (name, scene) in [("large", scene), ("house", house())] {
        let mut view = view_of(scene, 1920.0, 1080.0);
        for style in [Style3d::Shaded, Style3d::ShadedEdges, Style3d::HiddenLine] {
            view.set_style(style);
            gpu.shoot(&mut view, 1, 1920, 1080);
            let (mut cpu, mut all) = (0.0, 0.0);
            let mut last = Stats3d::default();
            for _ in 0..30 {
                view.camera_mut().orbit(0.002, 0.0, None);
                let t = gpu.target(1920, 1080);
                let start = std::time::Instant::now();
                last = view.draw_to(&t.of(&gpu, 1));
                cpu += start.elapsed().as_secs_f64() * 1e3 / 30.0;
                gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                all += start.elapsed().as_secs_f64() * 1e3 / 30.0;
            }
            println!("{name} {style:?}: {cpu:.2} ms on the CPU, {all:.2} ms in all, {last:?}");
        }
    }
}

/// Pictures of a real scene, to look at (run by hand): `BIDCAD_SCENE` names a file made with
/// `bidcad_raytrace::scene_to_bytes`, `BIDCAD_VIEW3D_OUT` a folder. Its cameras, from the outside and from
/// above, by day and in the evening.
#[test]
#[ignore = "pictures to look at, not a check"]
fn view3d_pictures_of_a_scene() {
    let (Some(gpu), Ok(file)) = (Offscreen::new(), std::env::var("BIDCAD_SCENE")) else { return };
    let scene = bidcad_raytrace::scene_from_bytes(&std::fs::read(file).unwrap()).unwrap();
    let only = std::env::var("BIDCAD_LOOK").unwrap_or_default();
    let (w, h) = (1200u32, 750u32);
    for (time, altitude) in [("day", None), ("evening", Some(2.5f64))] {
        let mut scene = scene.clone();
        if let Some(a) = altitude {
            scene.settings.sun_altitude = a.to_radians();
        }
        let mut view = view_of(scene.clone(), f64::from(w), f64::from(h));
        view.set_options(Options3d { grid: false, ..view.options() });
        for (i, m) in scene.materials.iter().enumerate().filter(|m| m.1.pattern != Pattern3d::None) {
            let b = bidcad_scene::pattern::bake(m, 512);
            let roughness = b.roughness_metallic.as_chunks::<4>().0.iter().map(|c| c[1]).collect();
            let t = Textures3d { width: b.width, height: b.height, color: b.base_color, roughness, normal: b.normal, size: b.size.map(|v| v as f32) };
            assert!(view.set_textures(i, t));
        }
        let middle = view.camera().pose().target;
        let mut looks: Vec<(String, Camera3d)> = Vec::new();
        for c in &scene.cameras {
            let mut camera = view.camera().clone();
            camera.set_pose(camera.from_scene(c, 5.0).unwrap());
            looks.push((c.name.replace([' ', '/'], "_"), camera));
        }
        for (name, distance, elevation) in [("around", 38.0, 0.35), ("above", 55.0, 1.3), ("far", 160.0, 0.5), ("low", 26.0, 0.03)] {
            let mut camera = view.camera().clone();
            camera.set_pose(Pose3d { target: middle, distance, azimuth: 0.6, elevation, ..camera.pose() });
            looks.push((name.into(), camera));
        }
        for (name, camera) in looks.into_iter().filter(|l| only.is_empty() || only.split(',').any(|o| l.0.contains(o))) {
            *view.camera_mut() = camera;
            let (px, _) = gpu.shoot(&mut view, 1, w, h);
            keep(&format!("{name}-{time}"), &px, w, h);
            let mut times: Vec<f64> = (0..40)
                .map(|_| {
                    let (t, start) = (gpu.target(w, h), std::time::Instant::now());
                    view.camera_mut().orbit(1e-5, 0.0, None);
                    view.draw_to(&t.of(&gpu, 1));
                    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                    start.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            times.sort_by(f64::total_cmp);
            println!("{name}-{time}: {:.2} ms, at best {:.2} ms", times[20], times[0]);
        }
    }
}

#[test]
fn view3d_shows_a_picture_of_itself_until_anything_changes() {
    let (w, h) = (320u32, 200u32);
    let mut view = view_of(house(), f64::from(w), f64::from(h));
    let (lo, hi) = view.bounds().unwrap();
    view.camera_mut().fit(lo, hi, 0.05);
    let green = || super::Picture3d::Pixels { width: 8, height: 5, rgba: [10, 200, 30, 255].repeat(40) };
    let (turn, model) = view.turn();
    assert!(view.show_picture(green(), turn) && view.has_picture());
    // Of something else, or no picture at all: what is there stays.
    assert!(!view.show_picture(green(), turn.wrapping_sub(1)));
    assert!(!view.show_picture(super::Picture3d::Pixels { width: 8, height: 5, rgba: vec![0; 3] }, turn));
    assert!(!view.show_picture(super::Picture3d::Pixels { width: 0, height: 5, rgba: Vec::new() }, turn));
    // Selecting something and an equal scene (a change of the plan) keep it.
    let same = Scene::clone(view.scene());
    view.set_scene(Arc::new(same));
    view.highlight(&[Handle(1)], None);
    assert_eq!(view.turn(), (turn, model));
    assert!(view.has_picture());
    if let Some(gpu) = Offscreen::new() {
        for id in [1, 2] {
            // The second device is a new one: the picture comes along.
            let (px, stats) = gpu.shoot(&mut view, id, w, h);
            let colors: Vec<[i32; 3]> =
                (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| pixel(&px, w, [f64::from(x), f64::from(y)])).collect();
            let greens = colors.iter().filter(|c| **c == [10, 200, 30]).count();
            // Only the outline of the selection is over it.
            assert!(greens > colors.len() * 3 / 4 && greens < colors.len(), "{greens} of {}", colors.len());
            assert!(!stats.shadows && stats.draws < 6, "the model is not drawn: {stats:?}");
        }
    } else {
        println!("no adapter: skipped");
    }
    let mut last = (turn, model);
    type Change = fn(&mut View3d);
    let changes: [(Change, bool); 5] = [
        (|v| v.camera_mut().orbit(0.1, 0.0, None), false),
        (|v| v.resize(Canvas::new(300.0, 200.0, 1.0)), false),
        (|v| v.set_hidden(&[], &["roof".to_string()], &[]), true),
        (|v| v.set_section_plane(Some((Vec3::Z, Vec3::Z))), true),
        (
            |v| {
                let mut s = Scene::clone(v.scene());
                s.settings.north += 0.5;
                v.set_scene(Arc::new(s));
            },
            true,
        ),
    ];
    for (i, (change, of_model)) in changes.into_iter().enumerate() {
        let now = view.turn();
        assert!(view.show_picture(green(), now.0));
        change(&mut view);
        assert!(!view.show_picture(green(), now.0), "change {i}: a picture on its way");
        assert!(!view.has_picture(), "change {i}");
        let next = view.turn();
        assert!(next.0 != last.0 && (next.1 != last.1) == of_model, "change {i}: {last:?} {next:?}");
        last = next;
    }
}
