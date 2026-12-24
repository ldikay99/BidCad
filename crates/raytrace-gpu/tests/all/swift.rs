//! Frames of videos with few samples: what the frames before, the lens and the shutter do to them.

use bidcad_raytrace::scene_to_bytes;
use bidcad_raytrace_gpu::{Kernel, Part, Session, View, shader};
use wgpu::util::{BufferInitDescriptor, DeviceExt as _};

use crate::finish::wait;
use crate::util::*;

const W: usize = 96;
const H: usize = 64;
type Light = Vec<[f32; 4]>;

struct Card {
    device: wgpu::Device,
    queue: wgpu::Queue,
    module: wgpu::ShaderModule,
    grade: wgpu::ShaderModule,
    session: Session,
}

/// What a kernel reads, besides the settings.
struct Given<'a> {
    light: &'a Light,
    depth: &'a [f32],
    shown: &'a Light,
    last: &'a [u32],
}

impl Card {
    /// `None` when this machine has no adapter that computes.
    fn new() -> Option<Card> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::GL, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let adapter = wait(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        if !adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
            return None;
        }
        let limits = wgpu::Limits { max_storage_buffers_per_shader_stage: 8, ..wgpu::Limits::downlevel_defaults() };
        let (device, queue) = wait(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })).ok()?;
        let of = |k| {
            let source = wgpu::ShaderSource::Wgsl(shader(k, false, false).into());
            device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source })
        };
        let (module, grade) = (of(Kernel::Swift), of(Kernel::Grade));
        let mut b = Build::default();
        let grey = b.material(Default::default());
        b.cuboid(v(0.0, 0.0, 0.0), v(4.0, 3.0, 0.1), grey);
        let session = Session::new(&scene_to_bytes(&b.scene)).unwrap();
        Some(Card { device, queue, module, grade, session })
    }

    /// Settings of a camera at `x` that looks along y; sharp at 4 m.
    fn settings(&self, x: f64, opening: f64, moves: f64, step: u32) -> Vec<u32> {
        let pose = [x, -5.0, 1.5, x, 0.0, 1.5, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 4.0, opening];
        let mut view = View::look(&self.session, &pose, W as u32, H as u32, true).unwrap();
        if moves != 0.0 {
            let mut then = pose;
            (then[0], then[3]) = (x + moves, x + moves);
            view.set_until(&self.session, &then).unwrap();
        }
        let part = Part { width: W as u32, height: H as u32, from: step, to: 1, ..Part::default() };
        view.settings(&self.session, 1, &part).to_vec()
    }

    fn run(&self, entries: &[&str], settings: &[u32], g: &Given) -> Light {
        let floats = |w: &Light| w.iter().flatten().flat_map(|w| w.to_le_bytes()).collect();
        let last = g.last[..16].iter().flat_map(|w| w.to_le_bytes()).collect();
        let empty = || vec![0u8; W * H * 16];
        self.compute(&self.module, entries, settings, g, [floats(g.shown), empty(), empty(), empty(), last], 5)
    }

    /// The light as bright as it shows, with the numbers `how`; the camera is in a building.
    fn expose(&self, settings: &[u32], light: &Light, depth: &[f32], how: &[f32]) -> Light {
        let mut settings = settings.to_vec();
        settings[15] = 1f32.to_bits();
        let how = how.iter().flat_map(|w| w.to_le_bytes()).collect();
        let empty = || vec![0u8; W * H * 16];
        let g = Given { light, depth, shown: light, last: &[] };
        self.compute(&self.grade, &["expose"], &settings, &g, [empty(), how, empty(), empty(), vec![0; 64]], 6)
    }

    /// Run kernels of a file with the light, the depths and five more buffers; what is in the one at `out` after it.
    fn compute(&self, module: &wgpu::ShaderModule, entries: &[&str], settings: &[u32], g: &Given, more: [Vec<u8>; 5], out: usize) -> Light {
        use wgpu::BufferUsages as U;
        let d = &self.device;
        let words = |w: &[u32]| w.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        let floats = |w: &Light| w.iter().flatten().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        let buffer = |contents: &[u8], usage| d.create_buffer_init(&BufferInitDescriptor { label: None, contents, usage });
        let empty = vec![0u8; W * H * 16];
        let guides: Vec<u32> = g.depth.iter().flat_map(|d| [d.to_bits(), 0, 0, 1 << 16]).collect();
        let all = [
            buffer(&words(settings), U::UNIFORM),
            buffer(&empty, U::STORAGE),
            buffer(&floats(g.light), U::STORAGE),
            buffer(&words(&guides), U::STORAGE),
            buffer(&more[0], U::STORAGE | U::COPY_SRC),
            buffer(&more[1], U::STORAGE | U::COPY_SRC),
            buffer(&more[2], U::STORAGE | U::COPY_SRC),
            buffer(&more[3], U::STORAGE | U::COPY_SRC),
            buffer(&more[4], U::UNIFORM),
        ];
        // (The files differ in what they write to.)
        let written = if out == 5 { [5, 6, 7] } else { [4, 6, 7] };
        let ty = |i: usize| match i {
            0 | 8 => wgpu::BufferBindingType::Uniform,
            i if written.contains(&i) => wgpu::BufferBindingType::Storage { read_only: false },
            _ => wgpu::BufferBindingType::Storage { read_only: true },
        };
        let slots: Vec<_> = (0..all.len())
            .map(|i| wgpu::BindGroupLayoutEntry {
                binding: i as u32,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: ty(i), has_dynamic_offset: false, min_binding_size: None },
                count: None,
            })
            .collect();
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &slots });
        let bound: Vec<_> =
            all.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect();
        let group = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &bound });
        let pipes =
            d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], ..Default::default() });
        let mut e = d.create_command_encoder(&Default::default());
        for entry in entries {
            let pipe = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipes),
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            });
            let mut pass = e.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(W as u32 / 8, H as u32 / 8, 1);
        }
        let size = (W * H * 16) as u64;
        let back = d.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: U::COPY_DST | U::MAP_READ, mapped_at_creation: false });
        e.copy_buffer_to_buffer(&all[out], 0, &back, 0, size);
        self.queue.submit([e.finish()]);
        back.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        d.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = back.slice(..).get_mapped_range().unwrap();
        let f = |c: &[u8], i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
        data.chunks(16).map(|c| [f(c, 0), f(c, 4), f(c, 8), f(c, 12)]).collect()
    }
}

fn paint(f: impl Fn(usize, usize) -> f32) -> Light {
    (0..W * H).map(|i| f(i % W, i / W)).map(|v| [v, v, v, 1.0]).collect()
}
/// Mean change of a pixel from one frame to the next.
fn change(a: &Light, b: &Light) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a[0] - b[0]).abs()).sum::<f32>() / a.len() as f32
}

#[test]
fn what_stands_still_stays_and_a_cut_brings_nothing_along() {
    let Some(card) = Card::new() else {
        println!("no adapter: skipped");
        return;
    };
    let depth = vec![4.0; W * H];
    // A wall with an edge, and light that differs in every frame, by up to a tenth.
    let grain = |x: usize, y: usize, n: usize| {
        let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ (n as u32).wrapping_mul(0xC2B2_AE3D);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
        ((h ^ (h >> 15)) % 1001) as f32 / 500.0 - 1.0
    };
    let noisy = |n: usize| paint(|x, y| (if x * 2 < W { 0.2 } else { 0.8 }) * (1.0 + 0.1 * grain(x, y, n)));
    let still = card.settings(1.0, 0.0, 0.0, 1);
    let mut shown =
        card.run(&["steady"], &card.settings(1.0, 0.0, 0.0, 0), &Given { light: &noisy(0), depth: &depth, shown: &noisy(0), last: &still });
    let mut changes = Vec::new();
    for n in 1..12 {
        let light = noisy(n);
        let next = card.run(&["steady"], &still, &Given { light: &light, depth: &depth, shown: &shown, last: &still });
        // The same moment again is the same picture.
        assert_eq!(next, card.run(&["steady"], &still, &Given { light: &light, depth: &depth, shown: &shown, last: &still }));
        changes.push(change(&next, &shown));
        shown = next;
    }
    let raw = change(&noisy(7), &noisy(8));
    assert!(changes[10] < 0.12 * raw, "{changes:?} of {raw}");
    // The edge is where it was, and as sharp.
    let row = |x: usize| shown[W * 32 + x][0];
    assert!(row(W / 2 - 1) < 0.25 && row(W / 2) > 0.7, "{} {}", row(W / 2 - 1), row(W / 2));
    // After a cut only the new picture counts.
    let new = paint(|_, _| 0.05);
    let first = card.run(&["steady"], &card.settings(1.0, 0.0, 0.0, 0), &Given { light: &new, depth: &depth, shown: &shown, last: &still });
    assert!(first.iter().all(|p| (p[0] - 0.05).abs() < 1e-4 && p[3] == 1.0));
    // The light goes out: soon it is dark, and nothing of the picture before is left.
    let mut dark = shown;
    for _ in 0..3 {
        dark = card.run(&["steady"], &still, &Given { light: &new, depth: &depth, shown: &dark, last: &still });
    }
    assert!(dark.iter().all(|p| (p[0] - 0.05).abs() < 0.02), "{:?}", dark[W * 32 + 90]);
}

#[test]
fn what_moves_is_found_where_it_was() {
    let Some(card) = Card::new() else {
        println!("no adapter: skipped");
        return;
    };
    // At 4 m, with half the angle of 0.5: so far does the camera go for five and a half pixels.
    let pixel = 2.0 * 4.0 * 0.5f64.tan() / W as f64;
    let shift = 5.5 * pixel;
    let far = |x: usize| {
        let u = (x as f32 + 0.5) / W as f32 * 2.0 - 1.0;
        u * 0.5f32.tan()
    };
    let depth: Vec<f32> = (0..W * H)
        .map(|i| {
            let (x, y) = (far(i % W), ((i / W) as f32 + 0.5 - H as f32 / 2.0) / (W as f32 / 2.0) * 0.5f32.tan());
            4.0 * (1.0 + x * x + y * y).sqrt()
        })
        .collect();
    let wave = |by: f32| paint(move |x, _| 0.5 + 0.3 * ((x as f32 + by) * 0.35).sin());
    let (now, then) = (card.settings(1.0 + shift, 0.0, 0.0, 1), card.settings(1.0, 0.0, 0.0, 1));
    let mut before = wave(0.0);
    before.iter_mut().for_each(|p| p[3] = 14.0);
    let next = card.run(&["steady"], &now, &Given { light: &wave(5.5), depth: &depth, shown: &before, last: &then });
    let truth = wave(5.5);
    let off = (8..W - 8).map(|x| (next[W * 32 + x][0] - truth[W * 32 + x][0]).abs()).fold(0.0, f32::max);
    assert!(off < 0.02 && next[W * 32 + 40][3] > 8.0, "{off} {:?}", next[W * 32 + 40]);
}

#[test]
fn edges_get_no_outline_and_glass_no_specks_while_the_camera_moves() {
    let Some(card) = Card::new() else {
        println!("no adapter: skipped");
        return;
    };
    let pixel = 2.0 * 4.0 * 0.5f64.tan() / W as f64;
    let depth: Vec<f32> = (0..W * H)
        .map(|i| {
            let far = |x: f32| x / (W as f32 / 2.0) * 0.5f32.tan();
            let (x, y) = (far((i % W) as f32 + 0.5 - W as f32 / 2.0), far((i / W) as f32 + 0.5 - H as f32 / 2.0));
            4.0 * (1.0 + x * x + y * y).sqrt()
        })
        .collect();
    // An edge that goes a third of a pixel to the left in every frame.
    let wall = |n: usize| paint(move |x, _| 0.1 + 0.8 * (x as f32 + 1.0 + n as f32 * 0.35 - 60.0).clamp(0.0, 1.0));
    let at = |n: usize, step| card.settings(1.0 + n as f64 * 0.35 * pixel, 0.0, 0.0, step);
    let mut shown = card.run(&["steady"], &at(0, 0), &Given { light: &wall(0), depth: &depth, shown: &wall(0), last: &at(0, 0) });
    for n in 1..12 {
        shown = card.run(&["steady"], &at(n, 1), &Given { light: &wall(n), depth: &depth, shown: &shown, last: &at(n - 1, 1) });
    }
    let row = &shown[W * 32 + 4..W * 32 + W - 4];
    assert!(row.iter().all(|p| (0.095..0.905).contains(&p[0])), "{:?}", row[44..60].iter().map(|p| p[0]).collect::<Vec<_>>());
}

#[test]
fn what_is_before_a_window_gets_no_rim() {
    let Some(card) = Card::new() else {
        println!("no adapter: skipped");
        return;
    };
    // Dark things in a room before the sky, which is turned down to a tenth. The edge lies between two pixels, and
    // every frame looks at another place in its pixels: it is once here and once there.
    let mut how = vec![0f32; 64];
    how[..4].fill(1.0);
    how[4..7].fill(0.1);
    how[7] = 1.0;
    (how[11], how[12], how[13], how[14]) = (1.0, 2.0, 2.0, 2.0);
    how[16..19].fill(1.0);
    let edge = |n: usize| if n.is_multiple_of(2) { 48 } else { 49 };
    let depth = |n: usize| (0..W * H).map(|i| if i % W < edge(n) { 4.0 } else { 1e4 }).collect::<Vec<f32>>();
    let light = |n: usize| paint(move |x, _| if x < edge(n) { 0.1 } else { 8.0 });
    let still = card.settings(1.0, 0.0, 0.0, 1);
    let mix = |before: bool| {
        let given = |n: usize| if before { card.expose(&still, &light(n), &depth(n), &how) } else { light(n) };
        let mut shown = given(0);
        for n in 1..12 {
            shown = card.run(&["steady"], &still, &Given { light: &given(n), depth: &depth(n), shown: &shown, last: &still });
        }
        let shown = if before { shown } else { card.expose(&still, &shown, &depth(11), &how) };
        shown[W * 32 + 40..W * 32 + 56].iter().map(|p| p[0]).collect::<Vec<_>>()
    };
    let within = |row: &[f32]| row.iter().all(|v| (0.095..0.805).contains(v)) && row.is_sorted_by(|a, b| *a <= b + 1e-3);
    let (first, last) = (mix(true), mix(false));
    assert!(within(&first), "{first:?}");
    assert!(first[8] > 0.2 && first[8] < 0.7, "the edge is between both: {first:?}");
    // The other way round there is a bright rim, or a dark one.
    assert!(!within(&last), "{last:?}");
}

#[test]
fn the_lens_blurs_by_distance_without_halos() {
    let Some(card) = Card::new() else {
        println!("no adapter: skipped");
        return;
    };
    let lens = ["halve", "ahead_of", "even_out", "soften", "blend"];
    let bars = paint(|x, _| if x % 8 < 4 { 0.1 } else { 0.9 });
    let contrast = |p: &Light| {
        let row = &p[W * 32 + 24..W * 32 + 72];
        row.iter().map(|p| p[0]).fold(0.0, f32::max) - row.iter().map(|p| p[0]).fold(9.0, f32::min)
    };
    // At 40 m by six pixels, more than the bars are wide.
    let blurred = |d: f32| {
        let depth = vec![d; W * H];
        contrast(&card.run(&lens, &card.settings(1.0, 0.3, 0.0, 1), &Given { light: &bars, depth: &depth, shown: &bars, last: &[0; 16] }))
    };
    let seen = [4.0, 6.0, 9.0, 40.0].map(blurred);
    assert!(seen[0] > 0.79 && seen[0] > seen[1] && seen[1] > seen[2] && seen[2] > seen[3] && seen[3] < 0.35, "{seen:?}");
    // A dark sharp thing before a bright soft wall: the wall does not shine into it, nor it into the wall.
    let depth: Vec<f32> = (0..W * H).map(|i| if i % W < W / 2 { 4.0 } else { 40.0 }).collect();
    let light = paint(|x, _| if x < W / 2 { 0.02 } else { 1.0 });
    let p = card.run(&lens, &card.settings(1.0, 0.1, 0.0, 1), &Given { light: &light, depth: &depth, shown: &light, last: &[0; 16] });
    let row = |x: usize| p[W * 32 + x][0];
    assert!((0..W / 2 - 2).all(|x| row(x) < 0.05), "{:?}", (40..56).map(row).collect::<Vec<_>>());
    assert!((W / 2 + 3..W).all(|x| row(x) > 0.9), "{:?}", (40..56).map(row).collect::<Vec<_>>());
}

#[test]
fn the_way_of_the_camera_blurs_near_things_more() {
    let Some(card) = Card::new() else {
        println!("no adapter: skipped");
        return;
    };
    let line = paint(|x, _| if x == 48 { 1.0 } else { 0.0 });
    let wide = |d: f32, moves: f64| {
        let depth = vec![d; W * H];
        let g = Given { light: &line, depth: &depth, shown: &line, last: &[0; 16] };
        let p = card.run(&["hurry", "sweep"], &card.settings(1.0, 0.0, moves, 1), &g);
        // Rows differ by a grain that does not show.
        (0..W).filter(|x| (24..40).map(|y| p[W * y + x][0]).sum::<f32>() / 16.0 > 0.02).count()
    };
    let seen = [wide(4.0, 0.0), wide(20.0, 0.1), wide(4.0, 0.1), wide(2.0, 0.1)];
    assert!(seen[0] == 1 && seen[1] <= seen[2] && seen[2] < seen[3] && seen[3] <= 13, "{seen:?}");
}
