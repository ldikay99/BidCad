//! The form of the bytes of a scene has a number: whoever changes the form changes the number.

use std::sync::Arc;

use bidcad_doc::{
    Blend3d, Category3d, Grade3d, Handle, LAYER_KINDS, Layer3d, LayerKind3d, LayerMask3d, LayerSpace3d, LightKind, MaskBy3d, Material3d, Pattern3d,
    Scene3d,
};
use bidcad_geom::{Mat4, Vec2, Vec3};
use bidcad_raytrace::{scene_from_bytes, scene_to_bytes};
use bidcad_scene::moving::{Mover, MoverKind, Piece, Step, Tie, Track, Way};
use bidcad_scene::picture::from_texels;
use bidcad_scene::{MeshPart, Node, Scene, SceneCamera, SceneLight, SceneMesh};

/// Every form there was: its number, and what [`full`] gives in it. A line that is here never changes: another
/// form is a new line, and `VERSION` in `src/bytes.rs` one more.
const FORMS: [(u32, u64); 3] = [(4, 0xf23091fbb1aa8518), (5, 0x655a5a883f391254), (6, 0x4ac8b8db74be237b)];

/// A scene with something in every field that is written. The values are said here, none comes from a default.
fn full() -> Scene {
    let m = Mat4 { m: [[1.0, 2.0, 3.0, 4.0], [5.0, 6.0, 7.0, 8.0], [9.0, 10.0, 11.0, 12.0], [0.0, 0.0, 0.0, 1.0]] };
    let v = Vec3::new(1.0, 2.0, 3.0);
    let track = Track { y: 1.0, out: 2.0, top: 3.0, radius: 4.0, coil: true, low: 5.0, high: 6.0, lift: 7.0 };
    let fold = Way::Fold { first: Vec2::new(1.0, 2.0), inner: 3.0, outer: 4.0, inset: 5.0, each: 6.0, nth: 7, side: 8.0, from: 9.0, to: 10.0 };
    let ways = [
        Way::Turn { pin: v, axis: v, from: 0.25, to: 0.5 },
        Way::Slide { by: v },
        fold,
        Way::Track(track),
        Way::Gather { pin: v, axis: v, left: 0.125 },
    ];
    let mover = |kind, tie| Mover { name: "", kind, of: 3, low: -1.0, share: 0.5, tie, ready: true };
    let mesh = SceneMesh {
        positions: vec![[1.0, 2.0, 3.0]].into(),
        normals: vec![[4.0, 5.0, 6.0]].into(),
        uvs: vec![[7.0, 8.0]].into(),
        indices: vec![0, 0, 0].into(),
        parts: vec![MeshPart { name: "part".into(), start: 0, count: 3, material: 0 }],
        movers: vec![
            mover(MoverKind::Leaf, Tie::Free),
            mover(MoverKind::Sash, Tie::After(1)),
            mover(MoverKind::Lamp, Tie::Turns),
            mover(MoverKind::Screen, Tie::Inside(2)),
        ]
        .into(),
        pieces: vec![Piece {
            steps: ways.into_iter().map(|way| Step { mover: 1, way, span: [0.25, 0.75] }).collect(),
            place: m,
            runs: vec![[0, 3]],
            edges: [0, 0],
        }]
        .into(),
        ..SceneMesh::default()
    };
    let layer = Layer3d {
        on: true,
        amount: Some(0.5),
        scale: Some(0.25),
        seed: 7,
        color: Some([0.25, 0.5, 0.75]),
        roughness: Some(0.125),
        metallic: Some(0.375),
        height: Some(0.625),
        mask: LayerMask3d { by: MaskBy3d::ALL[MaskBy3d::ALL.len() - 1].0, from: Some(1.0), to: Some(2.0) },
        blend: Some(Blend3d::Add),
        space: Some(LayerSpace3d::World),
        speed: Some(3.0),
        picture: "poster".into(),
        size: Some([1.0, 2.0]),
        at: Some([3.0, 4.0]),
        turn: Some(5.0),
        repeat: true,
        glow: Some(6.0),
        pixels: Some(Arc::new(from_texels(77, 2, 1, vec![[1, 2, 3, 4], [5, 6, 7, 8]]))),
        ..Layer3d::new(LayerKind3d::Moss)
    };
    let material = Material3d {
        name: "stuff".into(),
        color: [0.125, 0.25, 0.375],
        color2: [0.5, 0.625, 0.75],
        roughness: 0.875,
        metallic: 0.0625,
        opacity: 0.1875,
        transmission: 0.3125,
        ior: 1.5,
        clearcoat: 0.4375,
        emission: [0.5625, 0.6875, 0.8125],
        emission_strength: 0.9375,
        pattern: Pattern3d::Brushed,
        pattern_size: [2.0, 3.0],
        bump: 4.0,
        sheen: 5.0,
        anisotropy: 6.0,
        thin: 7.0,
        coat_roughness: 8.0,
        iridescence: 9.0,
        layers: vec![layer],
    };
    let settings = Scene3d {
        sun: true,
        sun_azimuth: 1.0,
        sun_altitude: 2.0,
        sun_strength: 3.0,
        sky_strength: 4.0,
        north: 5.0,
        ground: false,
        ground_level: 6.0,
        ground_material: "stuff".into(),
        exposure: 7.0,
        grade: Grade3d { contrast: 8.0, ..Grade3d::default() },
        camera: "1F".into(),
        width: 9,
        height: 10,
        samples: 11,
        ..Scene3d::default()
    };
    Scene {
        meshes: vec![mesh.into()],
        nodes: vec![Node { name: "node".into(), handle: Handle(1), layer: "0".into(), category: Category3d::Decoration, mesh: 0, transform: m }],
        materials: vec![material],
        lights: vec![SceneLight {
            name: "light".into(),
            handle: Handle(2),
            kind: LightKind::Sun,
            transform: m,
            power: 1.0,
            color: [0.25, 0.5, 0.75],
            size: [2.0, 3.0],
            angle: 4.0,
            blend: 5.0,
        }],
        cameras: vec![SceneCamera {
            name: "camera".into(),
            handle: Handle(3),
            transform: m,
            fov: 1.0,
            ortho: 2.0,
            exposure: 3.0,
            focus: 4.0,
            opening: 5.0,
        }],
        settings,
        bounds: Some((v, v)),
        ground_openings: vec![vec![Vec2::new(1.0, 2.0)]],
        time: 12.0,
        ..Scene::default()
    }
}

#[test]
fn another_form_of_the_bytes_has_another_number() {
    let bytes = scene_to_bytes(&full());
    assert_eq!(scene_from_bytes(&bytes).unwrap(), full(), "what is written is read");
    let (head, rest) = bytes.split_at(8);
    let number = u32::from_le_bytes(head[4..].try_into().unwrap());
    // Kinds of layers are written as their places in the list.
    let kinds = LAYER_KINDS.iter().flat_map(|k| k.name.bytes());
    let hash = rest.iter().copied().chain(kinds).fold(0xcbf2_9ce4_8422_2325, |h: u64, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    assert!(FORMS.is_sorted_by(|a, b| a.0 < b.0), "every form has its own number");
    assert_eq!(
        FORMS.last(),
        Some(&(number, hash)),
        "the bytes of a scene have another form: raise VERSION in src/bytes.rs and add ({number}, {hash:#018x}) with the new number to FORMS"
    );
}
