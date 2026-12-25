//! Objects whose triangles are stored once look as those that have their own: the same scene both ways on
//! the card, with the same chances.

use std::collections::HashMap;
use std::sync::Arc;

use bidcad_doc::{Category3d, Handle, Layer3d, LayerKind3d, LayerMask3d, LightKind, MaskBy3d, Material3d, Scene3d};
use bidcad_geom::Mat4;
use bidcad_raytrace::{Film, Options, Renderer, Tile, look_at, scene_to_bytes};
use bidcad_raytrace_gpu::{COMMON_ROOM, Kernel, Part, Session, View, shader};
use bidcad_scene::picture::from_texels;
use bidcad_scene::tour::{Assembly, Stand, Tracks};
use bidcad_scene::{MeshPart, Scene, SceneMesh};
use wgpu::BufferUsages as U;
use wgpu::util::{BufferInitDescriptor, DeviceExt as _};

use crate::finish::wait;
use crate::util::*;

const W: u32 = 96;
const H: u32 = 64;
const PLACES: u32 = W * H / 2;
const SAMPLES: u32 = 32;
/// Side of the squares in which two pictures are compared.
const SIDE: u32 = 16;

struct Card {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// A file of kernels, and what they see in the order of the bindings: the settings, then those that are only
/// read and those that are written to.
type Uses = (Kernel, &'static [&'static str], &'static [&'static str], &'static [&'static str]);
const FILES: [Uses; 5] = [
    (Kernel::Cells, &["see"], &["table", "nodes", "tris"], &["cells"]),
    (Kernel::Flow, &["start", "begin"], &["table"], &["paths", "queue", "counters", "film", "guides", "cache", "settled"]),
    (Kernel::Trace, &["trace", "look"], &["table", "nodes", "tris"], &["paths", "looks", "queue", "counters"]),
    (Kernel::Shade, &["shade"], &["table", "tris", "skins"], &["paths", "looks", "queue", "counters", "cache"]),
    (Kernel::Args, &["between", "around", "first"], &[], &["counters", "args"]),
];

impl Card {
    /// `None` when this machine has no adapter that computes.
    fn new() -> Option<Card> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::GL, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let adapter = wait(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        if !adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
            return None;
        }
        println!("adapter: {:?}", adapter.get_info().name);
        let limits = wgpu::Limits { max_storage_buffers_per_shader_stage: 8, ..wgpu::Limits::downlevel_defaults() };
        let (device, queue) = wait(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })).ok()?;
        Some(Card { device, queue })
    }

    fn read(&self, from: &wgpu::Buffer) -> Vec<u32> {
        let d = &self.device;
        let back =
            d.create_buffer(&wgpu::BufferDescriptor { label: None, size: from.size(), usage: U::COPY_DST | U::MAP_READ, mapped_at_creation: false });
        let mut e = d.create_command_encoder(&Default::default());
        e.copy_buffer_to_buffer(from, 0, &back, 0, from.size());
        self.queue.submit([e.finish()]);
        back.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        d.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = back.slice(..).get_mapped_range().unwrap();
        data.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect()
    }

    /// The mean light of every pixel, as `packages/engine-client/src/card/tracer.ts` makes it.
    fn picture(&self, s: Session) -> Vec<[f32; 3]> {
        self.picture_at(s, &[])
    }

    /// The same at the last of the `times` of a film, for which the scene was put in place at each of them.
    fn picture_at(&self, mut s: Session, times: &[f64]) -> Vec<[f32; 3]> {
        let d = &self.device;
        let view = View::new(&s, 0, W, H, true).unwrap();
        let (living, copies) = (s.living(), s.copies());
        let [cells, at, rows, _] = s.counts();
        let mut have: HashMap<&str, wgpu::Buffer> = HashMap::new();
        let usage = U::STORAGE | U::COPY_SRC | U::COPY_DST;
        for (i, name) in (0..).zip(["table", "nodes", "tris", "skins"]) {
            have.insert(name, d.create_buffer_init(&BufferInitDescriptor { label: Some(name), contents: &s.take_buffer(i), usage }));
        }
        // The look around comes first, when nothing that moves is there.
        let names = ["table", "nodes", "tris", "skins"];
        let told: Vec<(&str, u32, Vec<u8>)> =
            times.iter().flat_map(|t| s.at(*t).unwrap().changes).map(|c| (names[c.buffer as usize], c.at, c.bytes)).collect();
        let pixels = u64::from(W * H) * 16;
        let places = u64::from(PLACES);
        for (name, size) in [
            ("paths", places * 160),
            ("looks", places * 3 * 48),
            ("queue", places * 12),
            ("counters", 48),
            ("film", pixels),
            ("guides", pixels),
            ("settled", pixels),
            ("cache", (1 << 19) * 20),
            ("args", 48),
            ("cells", u64::from(cells.max(1).next_multiple_of(64) * rows) * 16),
        ] {
            have.insert(name, d.create_buffer(&wgpu::BufferDescriptor { label: Some(name), size, usage, mapped_at_creation: false }));
        }
        let settings =
            d.create_buffer(&wgpu::BufferDescriptor { label: None, size: 368, usage: U::UNIFORM | U::COPY_DST, mapped_at_creation: false });
        let mut pipes = HashMap::new();
        for (kernel, entries, read, written) in FILES {
            let mut bound: Vec<(&wgpu::Buffer, wgpu::BufferBindingType)> = Vec::new();
            if kernel != Kernel::Args {
                bound.push((&settings, wgpu::BufferBindingType::Uniform));
            }
            bound.extend(read.iter().map(|n| (&have[n], wgpu::BufferBindingType::Storage { read_only: true })));
            bound.extend(written.iter().map(|n| (&have[n], wgpu::BufferBindingType::Storage { read_only: false })));
            let slots: Vec<_> = (0..)
                .zip(&bound)
                .map(|(binding, (_, ty))| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: *ty, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                })
                .collect();
            let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &slots });
            let all: Vec<_> = (0..).zip(&bound).map(|(binding, (b, _))| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }).collect();
            let group = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &all });
            let layout =
                d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], ..Default::default() });
            let source = wgpu::ShaderSource::Wgsl(shader(kernel, living, copies).into());
            let module = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source });
            for entry in entries {
                let pipe = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&layout),
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                });
                pipes.insert(*entry, (pipe, group.clone()));
            }
        }
        let run = |steps: &[(&str, u32)]| {
            let mut e = d.create_command_encoder(&Default::default());
            for (entry, groups) in steps {
                let (pipe, group) = &pipes[entry];
                let mut pass = e.begin_compute_pass(&Default::default());
                pass.set_pipeline(pipe);
                pass.set_bind_group(0, group, &[]);
                pass.dispatch_workgroups(*groups, 1, 1);
            }
            self.queue.submit([e.finish()]);
        };
        let tell = |part: &Part| {
            let words = view.settings(&s, 5, part);
            self.queue.write_buffer(&settings, 0, &words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>());
        };
        if cells > 0 {
            tell(&Part { x: 0, y: cells, width: 1, height: 1, to: 1, ..Part::default() });
            run(&[("see", cells.div_ceil(64))]);
            let mut e = d.create_command_encoder(&Default::default());
            e.copy_buffer_to_buffer(&have["cells"], 0, &have["table"], u64::from(at) * 16, u64::from(cells * rows) * 16);
            self.queue.submit([e.finish()]);
        }
        for (name, at, bytes) in told {
            self.queue.write_buffer(&have[name], u64::from(at), &bytes);
        }
        tell(&Part { width: W, height: H, to: SAMPLES, paths: PLACES, ..Part::default() });
        let all = PLACES / 64;
        run(&[("start", all), ("first", 1)]);
        for _ in 0..400 {
            let round = [("trace", all), ("shade", all), ("between", 1), ("look", all * 3), ("begin", all), ("around", 1)];
            run(&round.repeat(24));
            if self.read(&have["counters"])[3] == 0 {
                let film = self.read(&have["film"]);
                return film.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]].map(f32::from_bits)).collect();
            }
        }
        panic!("paths are still under way");
    }
}

/// One mesh behind another, each a part with its material.
fn joined(parts: &[(SceneMesh, u32)]) -> SceneMesh {
    let mut out = SceneMesh::default();
    for (m, material) in parts {
        let (first, start) = (out.positions.len() as u32, out.indices.len() as u32);
        out.positions.extend(m.positions.iter().copied());
        out.normals.extend(m.normals.iter().copied());
        out.uvs.extend(m.uvs.iter().copied());
        out.indices.extend(m.indices.iter().map(|i| i + first));
        out.parts.push(MeshPart { name: String::new(), start, count: m.indices.len() as u32, material: *material });
    }
    out
}

/// A room with six copies of one form: a body, a lamp in it, a glass pane, and a box. They stand turned, uneven
/// and mirrored, and have two sets of materials.
fn scene(living: bool) -> Scene {
    let mut b =
        Build { scene: Scene { settings: Scene3d { sun: false, sky_strength: 0.15, ground: false, ..Scene3d::default() }, ..Scene::default() } };
    let wall = b.paint([0.75, 0.75, 0.75], 0.9);
    // Four squares of colour, over and over; it shines on the lamps.
    let texels: Vec<[u8; 4]> =
        (0..16 * 12u32).map(|i| [[230, 40, 30, 255], [30, 210, 60, 255], [40, 60, 220, 255], [0; 4]][((i % 16 / 8) + i / 96 * 2) as usize]).collect();
    let pixels = Some(Arc::new(from_texels(5, 16, 12, texels)));
    let picture = |glow: Option<f32>| {
        let shown = Layer3d {
            picture: "squares".into(),
            pixels: pixels.clone(),
            size: Some([0.3, 0.2]),
            repeat: true,
            glow,
            ..Layer3d::new(LayerKind3d::Picture)
        };
        if living { vec![shown] } else { Vec::new() }
    };
    let glow = |emission: [f32; 3]| Material3d { emission, emission_strength: 6.0, layers: picture(Some(5.0)), ..Material3d::default() };
    let worn = |color: [f32; 3]| {
        let mut m = Material3d { color, roughness: 0.35, ..Material3d::default() };
        if living {
            let wear = Layer3d { color: Some([1.0, 0.9, 0.2]), scale: Some(0.06), ..Layer3d::new(LayerKind3d::Wear) };
            let edge = Layer3d {
                color: Some([0.1, 0.9, 0.9]),
                scale: Some(0.05),
                mask: LayerMask3d { by: MaskBy3d::Edge, from: Some(0.13), to: Some(0.11) },
                amount: Some(1.0),
                ..Layer3d::new(LayerKind3d::Noise)
            };
            m.layers = vec![wear, edge, Layer3d { scale: Some(0.2), ..Layer3d::new(LayerKind3d::Clouds) }];
        }
        m
    };
    let [red, blue] = [[0.7, 0.15, 0.1], [0.1, 0.2, 0.7]].map(|c| b.material(worn(c)));
    let [warm, cold] = [[1.0, 0.6, 0.2], [0.2, 0.7, 1.0]].map(|c| b.material(glow(c)));
    let metal = b.material(Material3d { metallic: 1.0, roughness: 0.12, layers: picture(None), ..worn([0.9, 0.7, 0.3]) });
    let glass = b.material(Material3d { transmission: 1.0, roughness: 0.02, color: [0.6, 1.0, 0.7], ..Material3d::default() });
    b.cuboid(v(-3.0, -3.0, -0.1), v(3.0, 3.0, 0.0), wall);
    b.cuboid(v(-3.0, 1.5, 0.0), v(3.0, 1.6, 2.5), wall);
    let form = |body: u32, lamp: u32, base: u32| {
        joined(&[
            (sphere(0.3, 24), body),
            (cuboid(v(0.34, -0.1, -0.1), v(0.42, 0.1, 0.25)), lamp),
            (cuboid(v(-0.3, -0.42, -0.2), v(0.3, -0.414, 0.3)), glass),
            (cuboid(v(-0.32, -0.32, -0.45), v(0.32, 0.32, -0.32)), base),
        ])
    };
    let meshes = [form(red, warm, metal), form(blue, cold, metal)].map(|m| {
        b.scene.meshes.push(Arc::new(m));
        b.scene.meshes.len() as u32 - 1
    });
    for i in 0..6u32 {
        let (x, y) = (f64::from(i % 3) * 1.2 - 1.2, f64::from(i / 3) * 1.1 - 0.6);
        let (sin, cos) = (f64::from(i) * 0.9).sin_cos();
        // As it is, larger, mirrored, and pulled out of shape.
        let (kx, ky, kz) = [(1.0, 1.0, 1.0), (-1.0, 1.0, 1.0), (1.4, 1.4, 1.4), (0.7, 1.3, 1.7), (-1.3, 0.8, 1.5), (1.0, 1.0, -1.0)][i as usize];
        let lean = if i == 4 { 0.35 } else { 0.0 };
        let m = [[cos * kx, -sin * ky, lean, x], [sin * kx, cos * ky, 0.0, y], [0.0, 0.0, kz, 0.47 * f64::abs(kz)], [0.0, 0.0, 0.0, 1.0]];
        b.place(meshes[i as usize % 2], Mat4 { m });
    }
    b.light(LightKind::Point, shift(0.5, -2.0, 2.2), 40.0, [0.1, 0.1]);
    b.scene.cameras.push(look_at("front", v(0.4, -4.2, 2.0), v(0.0, 0.0, 0.5), 0.75));
    b.scene
}

/// Brightness, and how far two pictures are apart in squares, as a share of it.
fn apart(a: &[[f32; 3]], b: &[[f32; 3]]) -> (f32, f32, f32) {
    let squares = |p: &[[f32; 3]]| {
        let mut out = vec![[0f32; 3]; (W * H / SIDE / SIDE) as usize];
        for (i, c) in p.iter().enumerate() {
            let (x, y) = (i as u32 % W / SIDE, i as u32 / W / SIDE);
            (0..3).for_each(|k| out[(y * W / SIDE + x) as usize][k] += c[k] / (SIDE * SIDE) as f32);
        }
        out
    };
    let (a, b) = (squares(a), squares(b));
    let all = b.iter().flatten().sum::<f32>() / (b.len() * 3) as f32;
    let far: Vec<f32> = a.iter().flatten().zip(b.iter().flatten()).map(|(a, b)| (a - b).abs() / all).collect();
    (all, far.iter().sum::<f32>() / far.len() as f32, far.iter().copied().fold(0.0, f32::max))
}

fn compare(living: bool) {
    let Some(card) = Card::new() else {
        println!("no adapter: skipped");
        return;
    };
    let scene = scene(living);
    let bytes = scene_to_bytes(&scene);
    let own = Session::new(&bytes).unwrap();
    let count = own.counts()[3];
    assert!(!own.copies() && own.living() == living);
    // With less room than that the six are stored once.
    let once = Session::for_room(&bytes, u64::from(count - 1) * 48).unwrap();
    assert!(once.copies() && once.counts()[3] * 4 < count, "{} of {count}", once.counts()[3]);
    let (own, once) = (card.picture(own), card.picture(once));
    let (light, mean, most) = apart(&once, &own);
    println!("living {living}: light {light}, apart {mean} on average, {most} at most");
    let o = Options { width: W, height: H, samples: SAMPLES, ..Options::from_scene(&scene) };
    let r = Renderer::new(Arc::new(scene), o).unwrap();
    let mut film = Film::new(W, H).unwrap();
    film.merge(&r.render_tile(Tile { x: 0, y: 0, width: W, height: H }, 0..SAMPLES).unwrap()).unwrap();
    let level = f64::from(r.level());
    let there: Vec<[f32; 3]> = (0..W * H).map(|i| film.mean(i % W, i / W).map(|c| (c * level) as f32)).collect();
    let [(all, one, _), (_, other, _)] = [apart(&own, &there), apart(&once, &there)];
    println!("processor: light {all}, own {one} from it, once {other}");
    assert!(mean < 0.005 && most < 0.05, "{mean} {most}");
    assert!((light - all).abs() < 0.04 * all && other < one + 0.01, "{light} {all}, {one} {other}");
}

#[test]
fn a_form_stored_once_looks_as_its_copies_would() {
    compare(false);
}

/// A yard in the sun with two walls, a table and a ball on its way down.
fn yard() -> Scene {
    let mut b = Build { scene: Scene { settings: Scene3d { ground: false, ..Scene3d::default() }, ..Scene::default() } };
    let (stone, wood) = (b.paint([0.7, 0.7, 0.65], 0.9), b.paint([0.5, 0.25, 0.1], 0.6));
    let of = |b: &mut Build, c: Category3d, h: u64, lo, hi, m| {
        b.cuboid(lo, hi, m);
        let n = b.scene.nodes.last_mut().unwrap();
        (n.category, n.handle) = (c, Handle(h));
    };
    of(&mut b, Category3d::Site, 10, v(-6.0, -6.0, -0.2), v(6.0, 6.0, 0.0), stone);
    of(&mut b, Category3d::Wall, 11, v(-3.0, 1.0, 0.0), v(3.0, 1.4, 2.6), stone);
    of(&mut b, Category3d::Wall, 12, v(-3.0, -1.5, 0.0), v(-2.6, 1.0, 2.6), stone);
    of(&mut b, Category3d::Furniture, 13, v(-1.0, -0.8, 0.0), v(0.6, 0.0, 0.8), wood);
    of(&mut b, Category3d::Furniture, 14, v(1.4, -0.9, 0.0), v(2.2, 0.1, 1.1), wood);
    b.scene.cameras.push(look_at("front", v(1.5, -7.0, 3.6), v(0.0, 0.0, 1.0), 0.8));
    b.scene
}

#[test]
fn a_film_puts_what_moves_where_a_scene_of_that_moment_has_it() {
    let tracks = r#"[{"channel":"build","keys":[{"time":0,"value":0},{"time":10,"value":1}]}]"#;
    let scene = yard();
    let bytes = scene_to_bytes(&scene);
    let film = || Session::for_film(&bytes, COMMON_ROOM, tracks).unwrap();
    let order = Assembly::new(&scene);
    assert!(film().copies() && order.moving().count() >= 4);
    // Everything is somewhere at the end, and a second look at the same moment changes nothing.
    let mut s = film();
    assert!(!s.at(10.0).unwrap().changes.is_empty());
    assert!(s.at(10.0).unwrap().changes.is_empty() && s.at(f64::NAN).is_some());
    let Some(card) = Card::new() else {
        println!("no adapter: skipped");
        return;
    };
    // In the middle of the time in which a wall rises, and of that in which something comes down.
    let told = Tracks::new(&serde_json::from_str::<Vec<bidcad_doc::Track3d>>(tracks).unwrap());
    let stage = |time: f64| told.stage(time);
    let middle = |which: fn(&Stand) -> bool| {
        let on: Vec<f64> = (0..=100).map(|t| f64::from(t) / 10.0).filter(|t| order.stands(stage(*t)).iter().any(which)).collect();
        on[on.len() / 2]
    };
    for time in [middle(|s| matches!(s, Stand::UpTo(_))), middle(|s| matches!(s, Stand::At(_)))] {
        let mut there = scene.clone();
        order.apply(&mut there, stage(time));
        assert!(there.nodes.len() < 2 * scene.nodes.len());
        let own = card.picture(Session::new(&scene_to_bytes(&there)).unwrap());
        // From one end of the film to the other before it.
        let moved = card.picture_at(film(), &[10.0, 0.0, time]);
        let (light, mean, most) = apart(&moved, &own);
        println!("at {time}: light {light}, apart {mean} on average, {most} at most");
        assert!(light > 0.0 && mean < 0.03 && most < 0.25, "{time}: {mean} {most}");
    }
}

#[test]
fn layers_lie_on_every_copy_as_on_an_object_of_its_own() {
    compare(true);
}
