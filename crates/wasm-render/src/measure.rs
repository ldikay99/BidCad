//! A little render of its own, to learn how fast this computer is before the real one starts.

use bidcad_doc::{Category3d, Handle, LightKind, Material3d, Scene3d};
use bidcad_geom::{Mat4, Vec3};
use bidcad_raytrace::{Error, Options, Renderer, Tile, look_at};
use bidcad_scene::{MeshPart, Node, Scene, SceneLight, SceneMesh};

const SIDE: u32 = 64;

/// A room with things in it, traced a few hundred paths at a time.
pub struct Measure {
    renderer: Renderer,
    next: u32,
}

impl Measure {
    pub fn new() -> Result<Measure, Error> {
        let camera = look_at("Speed", Vec3::new(0.4, 0.4, 1.6), Vec3::new(3.5, 3.0, 1.0), 1.2);
        let o = Options { width: SIDE, height: SIDE, samples: 1 << 12, camera: Some(camera), ..Options::default() };
        Ok(Measure { renderer: Renderer::prepare(&room(), o, &mut |_| ())?, next: 0 })
    }

    /// Trace some paths, and say how many.
    pub fn step(&mut self) -> Result<u32, Error> {
        const ROWS: u32 = 8;
        let (y, k) = (self.next % (SIDE / ROWS) * ROWS, self.next / (SIDE / ROWS) % (1 << 12));
        self.next = self.next.wrapping_add(1);
        let t = self.renderer.render_tile(Tile { x: 0, y, width: SIDE, height: ROWS }, k..k + 1)?;
        Ok(t.tile.width * t.tile.height * t.samples)
    }
}

/// Five metres by four, open to the sky on one side, a lamp and four thousand small boxes.
fn room() -> Scene {
    let mut mesh = SceneMesh::default();
    let mut put = |lo: [f32; 3], hi: [f32; 3]| {
        for axis in 0..3usize {
            for up in [false, true] {
                let base = mesh.positions.len() as u32;
                for (a, b) in [(false, false), (true, false), (true, true), (false, true)] {
                    let far = |k: usize| {
                        if k == axis {
                            up
                        } else if k == (axis + 1) % 3 {
                            a
                        } else {
                            b
                        }
                    };
                    let at = |k: usize| if far(k) { hi.get(k) } else { lo.get(k) }.copied().unwrap_or(0.0);
                    mesh.positions.push([at(0), at(1), at(2)]);
                    let n = |k: usize| {
                        if k != axis {
                            0.0
                        } else if up {
                            1.0
                        } else {
                            -1.0
                        }
                    };
                    mesh.normals.push([n(0), n(1), n(2)]);
                    mesh.uvs.push([0.0; 2]);
                }
                let turn = if up { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
                mesh.indices.extend(turn.map(|i| base + i));
            }
        }
    };
    put([0.0, 0.0, -0.1], [5.0, 4.0, 0.0]);
    put([0.0, 0.0, 2.6], [5.0, 4.0, 2.7]);
    put([-0.1, 0.0, 0.0], [0.0, 4.0, 2.6]);
    put([5.0, 0.0, 0.0], [5.1, 4.0, 2.6]);
    put([0.0, -0.1, 0.0], [5.0, 0.0, 2.6]);
    for i in 0..4096u32 {
        let (x, y, z) = (i % 16, i / 16 % 16, i / 256);
        let at = [1.5 + 0.2 * x as f32, 0.6 + 0.2 * y as f32, 0.1 * z as f32];
        put(at, [at[0] + 0.05, at[1] + 0.05, at[2] + 0.05]);
    }
    mesh.parts.push(MeshPart { count: mesh.indices.len() as u32, ..MeshPart::default() });
    let mut lamp = Mat4::IDENTITY;
    [lamp.m[0][3], lamp.m[1][3], lamp.m[2][3]] = [2.5, 2.0, 2.4];
    Scene {
        nodes: vec![Node {
            name: String::new(),
            handle: Handle(1),
            layer: String::new(),
            category: Category3d::Generic,
            mesh: 0,
            transform: Mat4::IDENTITY,
        }],
        meshes: vec![mesh.into()],
        materials: vec![Material3d::default()],
        lights: vec![SceneLight {
            name: String::new(),
            handle: Handle(2),
            kind: LightKind::Point,
            transform: lamp,
            power: 40.0,
            color: [1.0; 3],
            size: [0.1; 2],
            angle: 0.0,
            blend: 0.0,
        }],
        bounds: Some((Vec3::new(-0.1, -0.1, -0.1), Vec3::new(5.1, 4.0, 2.7))),
        settings: Scene3d::default(),
        ..Scene::default()
    }
}
