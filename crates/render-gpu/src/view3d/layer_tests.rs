//! The layers of living materials are written twice, in Rust and in WGSL (`bidcad_scene::layer`): both must
//! give the same surface. Run on whatever adapter the machine has, skipped without one.

use std::sync::Arc;

use bidcad_engine::doc::{Blend3d, LAYER_KINDS, Layer3d, LayerKind3d, LayerMask3d, LayerSpace3d, MaskBy3d, Material3d, Pixels3d};
use bidcad_scene::layer::{FAR, Layers, NO_EDGE, ROWS, Spot, Surf, WGSL};
use bidcad_scene::picture::from_texels;
use wgpu::util::DeviceExt;

use super::tests::wait;

const SPOTS: usize = 160;
/// Rows of a place, and of the surface that comes back.
const ASKED: usize = 10;
const GIVEN: usize = 5;

const HOST: &str = "
@group(0) @binding(0) var<storage, read> layers: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> asked: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> given: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> texels: array<u32>;
fn layer_row(at: u32, row: u32) -> vec4<f32> { return layers[at + row]; }
fn layer_word(i: u32) -> u32 { return texels[i]; }
fn layer_texel(image: u32, size: vec2<u32>, uv: vec2<f32>, level: f32) -> vec4<f32> { return px_texel(image, size, uv, level); }
fn sincos_turn(x: f32) -> vec2<f32> { let a = (x - floor(x)) * 6.2831853; return vec2<f32>(sin(a), cos(a)); }
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i * 10u >= arrayLength(&asked) { return; }
    let r = i * 10u;
    var s: Spot;
    s.world = asked[r].xyz; s.edge = asked[r].w;
    s.object = asked[r + 1u].xyz; s.ground = asked[r + 1u].w;
    s.axis_x = asked[r + 2u].xyz; s.size = asked[r + 2u].w;
    s.axis_y = asked[r + 3u].xyz; s.time = asked[r + 3u].w;
    s.axis_z = asked[r + 4u].xyz;
    let at = u32(asked[r + 4u].w);
    s.n = asked[r + 5u].xyz;
    let count = u32(asked[r + 5u].w);
    s.uv = asked[r + 6u].xy;
    s.grow = asked[r + 6u].zw;
    s.tu = asked[r + 7u].xyz;
    s.tv = asked[r + 8u].xyz;
    s.eye = asked[r + 9u].xyz;
    var b: Surf;
    b.color = vec3<f32>(0.32, 0.21, 0.13);
    b.roughness = 0.7;
    b.coat_roughness = 0.08;
    b.glow = vec3<f32>(1.0);
    let o = dress(b, s, at, count);
    let w = i * 5u;
    given[w] = vec4<f32>(o.color, o.roughness);
    given[w + 1u] = vec4<f32>(o.metallic, o.coat, o.coat_roughness, o.anisotropy);
    given[w + 2u] = vec4<f32>(o.tilt, o.film);
    given[w + 3u] = vec4<f32>(o.film_tilt, o.cover);
    given[w + 4u] = vec4<f32>(o.glow, 0.0);
}
";

fn base() -> Surf {
    Surf { color: [0.32, 0.21, 0.13], roughness: 0.7, coat_roughness: 0.08, glow: [1.0; 3], ..Surf::default() }
}

fn values(s: &Surf) -> [f32; GIVEN * 4] {
    let ([r, g, b], [x, y, z], [u, v, w], [i, j, k]) = (s.color, s.tilt, s.film_tilt, s.glow);
    [r, g, b, s.roughness, s.metallic, s.coat, s.coat_roughness, s.anisotropy, x, y, z, s.film, u, v, w, s.cover, i, j, k, 0.0]
}

/// Every kind alone in its usual form, with every mask and mix, and stacks of layers.
fn materials() -> Vec<(String, Vec<Layer3d>)> {
    let mut out = Vec::new();
    for (k, i) in LAYER_KINDS.iter().enumerate() {
        let l = Layer3d { amount: Some(0.7), seed: 11 + k as u32, ..Layer3d::new(i.kind) };
        out.push((i.name.to_string(), vec![l.clone()]));
        let (by, _) = MaskBy3d::ALL[k % MaskBy3d::ALL.len()];
        let blend = [Blend3d::Mix, Blend3d::Multiply, Blend3d::Screen, Blend3d::Add][k % 4];
        let space = if k % 2 == 0 { LayerSpace3d::World } else { LayerSpace3d::Object };
        let l = Layer3d {
            color: Some([0.8, 0.3, 0.6]),
            roughness: Some(0.35),
            metallic: Some(0.5),
            height: Some(0.4),
            speed: Some(0.6),
            blend: Some(blend),
            space: Some(space),
            mask: LayerMask3d { by, from: Some(0.1), to: Some(0.7) },
            ..l
        };
        out.push((format!("{} changed", i.name), vec![l]));
    }
    let stack = [LayerKind3d::Clouds, LayerKind3d::Wear, LayerKind3d::Moss, LayerKind3d::Wet, LayerKind3d::Dust, LayerKind3d::Drops];
    out.push(("six at once".into(), stack.map(Layer3d::new).to_vec()));
    for (seed, height) in [(0, None), (1, None), (2, None), (3, None), (4, Some(1.0)), (5, Some(1.0))] {
        out.push((format!("{WINDOWS}{seed}"), vec![Layer3d { seed, height, color: Some([0.9, 0.8, 0.7]), ..Layer3d::new(LayerKind3d::Room) }]));
    }
    // Pictures: once and turned, over and over, one that runs, and one that shines.
    let show = |l: Layer3d| Layer3d { picture: "p".into(), pixels: Some(picture()), kind: LayerKind3d::Picture, ..l };
    out.push(("picture".into(), vec![show(Layer3d { size: Some([3.0, 2.0]), at: Some([0.5, 0.2]), turn: Some(20.0), ..Layer3d::default() })]));
    out.push(("wallpaper".into(), vec![show(Layer3d { scale: Some(0.7), repeat: true, amount: Some(0.6), ..Layer3d::default() })]));
    let band = Layer3d { size: Some([4.0, 1.0]), speed: Some(0.3), glow: Some(3.0), color: Some([1.0, 0.7, 0.4]), ..Layer3d::default() };
    out.push(("band over dust".into(), vec![Layer3d::new(LayerKind3d::Dust), show(band)]));
    out
}

const WINDOWS: &str = "windows of a building ";

/// A place in a window of a building, seen from the street, from beside it and from above.
fn window(k: usize, s: &Spot) -> Spot {
    let t = |m: f32| (k as f32 * m).fract();
    let cell = [(t(0.327) * 256.0).floor(), 256.0 + (t(0.713) * 256.0).floor()];
    let (across, up) = (t(0.419) * 2.4 - 1.2, t(0.871) * 1.8 - 0.8);
    let long = (1.0 + across * across + up * up).sqrt();
    let eye = |i: usize| (s.tangents[0][i] * across + s.tangents[1][i] * up - s.n[i]) / long;
    Spot {
        uv: [(cell[0] + 0.05 + 0.9 * t(0.618_034)) * 3.0, (cell[1] + 0.2 + 0.7 * t(0.754_878)) * 3.0],
        grow: [0.9, 1.2],
        eye: [eye(0), eye(1), eye(2)],
        size: [0.0, 0.004, 0.02, 0.06, 0.3, 1.0][k % 6],
        ..*s
    }
}

/// Colours and holes, not of equal sides.
fn picture() -> Arc<Pixels3d> {
    let texels = (0..40 * 28).map(|i: u32| if i.is_multiple_of(9) { [0; 4] } else { [(i * 7) as u8, (i / 40 * 9) as u8, (i % 40 * 6) as u8, 255] });
    Arc::new(from_texels(1, 40, 28, texels.collect()))
}

/// Floors, walls and slopes of an object that is turned, seen from near and far.
fn spots() -> Vec<Spot> {
    (0..SPOTS)
        .map(|k| {
            let t = |m: f32| (k as f32 * m).fract();
            let (x, y) = (t(0.618_034) * 7.0 - 2.0, t(0.754_878) * 5.0 - 1.0);
            let (s, c) = (0.6, 0.8);
            let axes = [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]];
            let (n, tangents) = match k % 3 {
                0 => ([0.0, 0.0, 1.0], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]),
                1 => ([0.0, -1.0, 0.0], [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]),
                _ => ([0.0, -0.6, 0.8], [[1.0, 0.0, 0.0], [0.0, 0.8, 0.6]]),
            };
            let along = |i: usize| tangents[0][i] * x + tangents[1][i] * y;
            let world = [along(0), along(1), along(2)];
            Spot {
                world,
                object: axes.map(|a: [f32; 3]| a.iter().zip(world).map(|(a, b)| a * b).sum()),
                axes,
                n,
                uv: [x, y],
                tangents,
                grow: [1.0; 2],
                eye: n.map(|v| -v),
                edge: if k % 5 == 0 { NO_EDGE } else { t(0.41) * 0.05 },
                ground: world[2],
                size: [0.0, 0.0005, 0.004, 0.05, FAR][k % 5],
                time: [0.0, 1.7, 63.25][k % 3],
            }
        })
        .collect()
}

#[test]
fn view3d_layers_are_the_same_on_the_card_as_on_the_processor() {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::GL, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let Ok(adapter) = wait(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
        println!("no adapter: skipped");
        return;
    };
    let limits = wgpu::Limits::downlevel_defaults();
    let Ok((device, queue)) = wait(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })) else {
        println!("no compute on this adapter: skipped");
        return;
    };
    let (materials, spots) = (materials(), spots());
    let (mut rows, mut asked, mut expected): (Vec<[f32; 4]>, Vec<[f32; 4]>, Vec<_>) = Default::default();
    let v = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
    for (name, layers) in &materials {
        let l = Layers::new(&Material3d { layers: layers.clone(), ..Material3d::default() });
        let at = rows.len();
        rows.extend(l.iter().flat_map(|l| l.image_at(0, 40, 28)));
        assert_eq!(rows.len(), at + l.len() * ROWS);
        for (k, s) in spots.iter().enumerate() {
            let s = &if name.starts_with(WINDOWS) { window(k, s) } else { *s };
            asked.extend([
                v(s.world, s.edge),
                v(s.object, s.ground),
                v(s.axes[0], s.size),
                v(s.axes[1], s.time),
                v(s.axes[2], at as f32),
                v(s.n, l.len() as f32),
                [s.uv[0], s.uv[1], s.grow[0], s.grow[1]],
                v(s.tangents[0], 0.0),
                v(s.tangents[1], 0.0),
                v(s.eye, 0.0),
            ]);
            expected.push(values(&l.dress(base(), s)));
        }
    }
    assert_eq!(asked.len(), expected.len() * ASKED);
    let source = format!("{HOST}{WGSL}{}", bidcad_scene::picture::WGSL);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(source.into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bytes = |rows: &[[f32; 4]]| -> Vec<u8> { rows.iter().flatten().flat_map(|f| f.to_le_bytes()).collect() };
    let input = |rows: &[[f32; 4]]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &bytes(rows), usage: wgpu::BufferUsages::STORAGE })
    };
    let size = (expected.len() * GIVEN * 16) as u64;
    let make = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let (layers, places) = (input(&rows), input(&asked));
    let words: Vec<u8> = bidcad_scene::picture::words(&picture(), 0).flat_map(u32::to_le_bytes).collect();
    let texels = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &words, usage: wgpu::BufferUsages::STORAGE });
    let given = make(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let read = make(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: layers.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: places.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: given.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: texels.as_entire_binding() },
        ],
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(expected.len().div_ceil(64) as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&given, 0, &read, 0, size);
    queue.submit([encoder.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = read.slice(..).get_mapped_range().unwrap().to_vec();
    let got: Vec<f32> = data.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    // Where a step falls between two digits both answers are right: a few places may differ.
    let mut odd = 0;
    for (i, (e, g)) in expected.iter().zip(got.chunks(GIVEN * 4)).enumerate() {
        let worst = e.iter().zip(g).map(|(a, b)| (a - b).abs() / a.abs().max(1.0)).fold(0.0, f32::max);
        if worst.is_nan() || worst >= 4e-3 {
            odd += 1;
            println!("{} at {}: {worst}\n  {e:?}\n  {g:?}", materials[i / SPOTS].0, i % SPOTS);
        }
    }
    println!("{} places on {}, {odd} apart", expected.len(), adapter.get_info().name);
    assert!(odd * 500 <= expected.len(), "{odd} of {} places are not the same", expected.len());
}
