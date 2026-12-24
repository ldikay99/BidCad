//! Scenes on their way to the card.

use bidcad_doc::{LightKind, Material3d, Pattern3d};
use bidcad_geom::Mat4;
use bidcad_raytrace::{exterior_camera, scene_to_bytes};
use bidcad_raytrace_gpu::{COMMON_ROOM, Error, MAX_SIDE, MAX_TRIANGLES, Part, SETTINGS, Session, View, most_triangles, room_of};
use bidcad_scene::Scene;

use crate::util::*;

fn furnished() -> Scene {
    let mut b = Build::default();
    let wood = b.material(Material3d { name: "wood".into(), pattern: Pattern3d::WoodPlanks, ..Material3d::default() });
    let glow = b.material(Material3d { name: "lamp".into(), emission: [3.0; 3], ..Material3d::default() });
    b.cuboid(v(0.0, 0.0, 0.0), v(4.0, 3.0, 0.1), wood);
    b.cuboid(v(1.0, 1.0, 2.0), v(1.2, 1.2, 2.1), glow);
    b.light(LightKind::Spot, shift(2.0, 1.0, 3.0), 12.0, [0.1, 0.2]).blend = 0.3;
    b.light(LightKind::Point, shift(1.0, 2.0, 2.0), 5.0, [0.1, 0.1]);
    b.scene.cameras.push(exterior_camera(&b.scene, 1.5));
    b.scene
}

fn part() -> Part {
    Part { width: 8, height: 8, to: 4, paths: 1024, cache: true, ..Part::default() }
}

#[test]
fn a_scene_becomes_buffers() {
    let mut s = Session::new(&scene_to_bytes(&furnished())).unwrap();
    let [cells, at, rows, tris] = s.counts();
    assert_eq!(tris, 24);
    assert!(cells > 0 && rows > 0);
    let sizes = [0, 1, 2, 3].map(|i| s.take_buffer(i).len());
    // The cells are in the table; a triangle has three rows of 16 bytes in each of its two buffers.
    assert!(sizes[0] >= (at + cells * rows) as usize * 16, "{sizes:?}");
    assert!(sizes[1] >= 64 && sizes[1] % 64 == 0);
    assert_eq!(sizes[2..], [24 * 48, 24 * 48]);
    assert_eq!(s.take_buffer(2).len(), 0);
    assert_eq!(s.take_buffer(9).len(), 0);
    assert_eq!(s.cameras().len(), 1);
}

#[test]
fn a_scene_is_as_large_as_the_card_has_room_for() {
    let bytes = scene_to_bytes(&furnished());
    let mut s = Session::for_room(&bytes, 24 * 48).unwrap();
    // No buffer is larger than was allowed.
    assert!((1..4).all(|i| s.take_buffer(i).len() <= 24 * 48));
    let e = Session::for_room(&bytes, 24 * 48 - 1).err().unwrap();
    assert_eq!(e.to_string(), "the scene has more than 23 triangles, too many for the graphics card");
    assert!(Session::for_room(&bytes, 0).is_err());
    assert!((2_700_000..2_800_000).contains(&most_triangles(COMMON_ROOM)));
    assert_eq!(most_triangles(u64::MAX), MAX_TRIANGLES);
    // An older page says nothing, which arrives as no number.
    assert!([f64::NAN, f64::INFINITY, 0.0, -5.0].iter().all(|x| room_of(*x) == COMMON_ROOM));
    assert_eq!(room_of(2_147_483_644.0), 2_147_483_644);
}

/// The card is given a mesh that its place mirrors and stretches as the same object made so: the sides of
/// its triangles and its normals too.
#[test]
fn a_mirrored_and_stretched_mesh_is_packed_as_if_made_so() {
    // Corner and sides, and the three normals, of every triangle. Those at the poles of a ball have no width
    // but for rounding.
    let packed = |made: bool| -> Vec<([f32; 9], [[f32; 3]; 3])> {
        let mut b = Build::default();
        let clay = b.paint([0.7, 0.4, 0.2], 0.4);
        let ball = sphere(0.4, 8);
        let (mesh, place) = if made { (formed(&ball, &uneven()), Mat4::IDENTITY) } else { (ball, uneven()) };
        let id = b.mesh(mesh, clay);
        b.place(id, place);
        let mut s = Session::new(&scene_to_bytes(&b.scene)).unwrap();
        let words = |b: Vec<u8>| -> Vec<u32> { b.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect() };
        let (tris, skins) = (words(s.take_buffer(2)), words(s.take_buffer(3)));
        let normal = |w: u32| {
            let [x, y] = [w, w >> 16].map(|v| f32::from(v as u16 as i16) / 32767.0);
            let z = 1.0 - x.abs() - y.abs();
            let t = (-z).max(0.0);
            [x - t.copysign(x), y - t.copysign(y), z]
        };
        let rows = tris.as_chunks::<12>().0.iter().zip(skins.as_chunks::<12>().0);
        rows.map(|(t, s)| ([0, 1, 2, 4, 5, 6, 8, 9, 10].map(|i| f32::from_bits(t[i])), [0, 1, 2].map(|i| normal(s[i]))))
            .filter(|(t, _)| {
                let side = |i: usize| v(t[i].into(), t[i + 1].into(), t[i + 2].into());
                side(3).cross(side(6)).len() > 1e-5
            })
            .collect()
    };
    let (placed, made) = (packed(false), packed(true));
    assert!(placed.len() > 100 && placed.len() == made.len());
    for (t, n) in &placed {
        let apart = |(u, m): &([f32; 9], [[f32; 3]; 3])| {
            let far = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            far(t, u).max(far(n.as_flattened(), m.as_flattened()))
        };
        assert!(made.iter().any(|o| apart(o) < 1e-3), "{t:?} {n:?}");
    }
}

#[test]
fn another_camera_needs_no_packing_and_another_world_does() {
    let mut scene = furnished();
    let mut s = Session::new(&scene_to_bytes(&scene)).unwrap();
    s.take_buffer(1);
    // Another camera, another active one and another size: the same world, seen from there.
    let mut moved = scene.cameras[0].clone();
    moved.name = "Side".into();
    moved.transform = shift(2.0, -6.0, 1.5);
    scene.cameras.insert(0, moved);
    scene.settings.camera = scene.cameras[0].handle.hex();
    scene.settings.width = 320;
    assert!(s.retake(&scene_to_bytes(&scene)).unwrap());
    assert_eq!(s.cameras()[0], "Side");
    let eye = View::new(&s, 3, 8, 8, true).unwrap().camera().transform.m;
    assert_eq!([eye[0][3], eye[1][3], eye[2][3]], [2.0, -6.0, 1.5]);
    // Whatever else differs is another world, and the one held stays.
    let changes: [fn(&mut Scene); 5] = [
        |s| {
            s.nodes.pop();
        },
        |s| s.materials[0].color = [0.5; 3],
        |s| s.lights[0].power = 99.0,
        |s| s.settings.sun_azimuth += 10.0,
        |s| s.ground_openings.push(Vec::new()),
    ];
    for (i, change) in changes.into_iter().enumerate() {
        let mut other = scene.clone();
        change(&mut other);
        other.cameras.clear();
        assert!(!s.retake(&scene_to_bytes(&other)).unwrap(), "{i}");
        assert_eq!(s.cameras().len(), 2, "{i}");
    }
    assert!(s.retake(&[1, 2, 3]).is_err());
}

#[test]
fn settings_tell_the_picture() {
    let s = Session::new(&scene_to_bytes(&furnished())).unwrap();
    let a = View::new(&s, 3, 64, 48, true).unwrap();
    let set = a.settings(&s, 7, &part());
    assert_eq!(set.len(), SETTINGS);
    assert_eq!(set[16..19], [64, 48, 7]);
    assert_eq!(set[20..24], [0, 0, 8, 8]);
    assert_eq!(set[24..28], [0, 4, 1024, 1]);
    // The same camera, told by numbers.
    let c = a.camera();
    let m = &c.transform.m;
    let eye = [m[0][3], m[1][3], m[2][3]];
    let to = [0, 1, 2].map(|k| eye[k] - m[k][2]);
    let pose = [eye[0], eye[1], eye[2], to[0], to[1], to[2], 0.0, 0.0, 1.0, c.fov, c.ortho, c.exposure, 0.0, 0.0];
    let b = View::look(&s, &pose, 64, 48, true).unwrap().settings(&s, 7, &part());
    for (i, (a, b)) in set.iter().zip(&b).take(15).enumerate() {
        let (a, b) = (f32::from_bits(*a), f32::from_bits(*b));
        assert!((a - b).abs() <= 1e-4 * (1.0 + a.abs()), "{i}: {a} {b}");
    }
}

#[test]
fn settings_tell_the_lens_and_the_way_of_the_camera() {
    let s = Session::new(&scene_to_bytes(&furnished())).unwrap();
    let pose = [0.0, -5.0, 1.5, 0.0, 0.0, 1.5, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 4.0, 0.02];
    let mut v = View::look(&s, &pose, 64, 48, true).unwrap();
    let row = |v: &View, k: usize| [0, 1, 2, 3].map(|i| f32::from_bits(v.settings(&s, 7, &part())[k * 4 + i]));
    assert_eq!(row(&v, 18), [0.02, 4.0, 0.0, 0.0]);
    assert_eq!(row(&v, 19), [0.0; 4]);
    let mut then = pose;
    (then[0], then[3]) = (0.25, 0.25);
    v.set_until(&s, &then).unwrap();
    assert_eq!(row(&v, 19), [0.25, 0.0, 0.0, 1.0]);
    assert_eq!([20, 21, 22].map(|k| row(&v, k)), [[0.0; 4]; 3]);
    v.set_aim(0.25, f64::NAN);
    assert_eq!(row(&v, 18), [0.02, 4.0, 0.25, 0.5]);
    assert!(v.set_until(&s, &pose[..3]).is_err());
    // A parallel view has no lens.
    let mut flat = pose;
    flat[10] = 5.0;
    assert_eq!(row(&View::look(&s, &flat, 64, 48, true).unwrap(), 18)[0], 0.0);
}

#[test]
fn hostile_input_is_an_error_or_a_picture() {
    let good = scene_to_bytes(&furnished());
    assert!(matches!(Session::new(&good[..good.len() / 2]), Err(Error::Scene(_))));
    assert!(Session::new(&[]).is_err());
    let s = Session::new(&good).unwrap();
    for (w, h) in [(0, 4), (4, 0), (MAX_SIDE + 1, 4), (u32::MAX, u32::MAX)] {
        assert!(matches!(View::new(&s, 0, w, h, true), Err(Error::Size)));
    }
    // A camera that is not there is the active one.
    assert!(View::new(&s, u32::MAX, 8, 8, true).is_ok());
    assert!(matches!(View::look(&s, &[1.0; 5], 8, 8, true), Err(Error::Pose)));
    for x in [f64::NAN, f64::INFINITY, 0.0, 1e300, -1.0] {
        let Ok(mut v) = View::look(&s, &[x; 14], 8, 8, false) else { continue };
        let _ = v.set_until(&s, &[x; 14]);
        v.set_level(&[f32::NAN, 1.0, f32::INFINITY, 2.0, 1.0]);
        let set = v.settings(&s, 0, &part());
        assert!(set[..12].iter().chain(&set[72..]).all(|w| f32::from_bits(*w).is_finite()), "{x}");
        assert!(v.grade(&[x as f32; 64], 1)[..12].iter().all(|w| w.is_finite()), "{x}");
    }
    let mut h = 3u32;
    for i in 0..400 {
        let mut b = good.clone();
        h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let at = (h >> 8) as usize % b.len();
        b[at] = if i % 3 == 0 { 0xff } else { b[at] ^ (1 << (h & 7)) };
        if let Ok(mut s) = Session::new(&b) {
            let _ = View::new(&s, i % 5, 8, 8, true).map(|v| v.settings(&s, 0, &part()));
            let _ = s.take_buffer(0);
        }
    }
    assert!(Session::new(&scene_to_bytes(&Scene::default())).is_ok());
}
