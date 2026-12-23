//! The card finishes pictures as the processor does.

use bidcad_doc::Grade3d;
use bidcad_raytrace::finish::card::{ENTRIES, Plan, Step, shader};
use bidcad_raytrace::finish::{Needs, recipe_words};
use bidcad_raytrace::{Darkroom, Light};
use bidcad_scene::picture_looks::LOOKS;
use wgpu::util::{BufferInitDescriptor, DeviceExt as _};

fn wait<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let waker = std::task::Waker::noop();
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut std::task::Context::from_waker(waker)) {
            return v;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

struct Card {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipes: Vec<wgpu::ComputePipeline>,
}

impl Card {
    /// `None` when this machine has no adapter that computes.
    fn new() -> Option<Card> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = wait(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        if !adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
            return None;
        }
        println!("adapter: {:?}", adapter.get_info());
        let limits = wgpu::Limits::downlevel_defaults();
        let (device, queue) = wait(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })).ok()?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(shader().into()) });
        let pipe = |entry: &&str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pipes = ENTRIES.iter().map(pipe).collect();
        Some(Card { device, queue, pipes })
    }

    fn picture(&self, light: &Light, grade: &Grade3d, seed: u32) -> Vec<u8> {
        use wgpu::BufferUsages as U;
        let (w, h) = (light.width, light.height);
        let words = recipe_words(grade, seed, true);
        let needs = Needs { around: words[0] & 1 != 0, small: words[0] & 2 != 0, glow: words[0] & 4 != 0 };
        let d = &self.device;
        let bytes = |w: &[u32]| w.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        let buffer = |contents: &[u8], usage| d.create_buffer_init(&BufferInitDescriptor { label: None, contents, usage });
        let kept = buffer(&light.bytes(), U::STORAGE);
        let recipe = buffer(&bytes(&words[1..]), U::STORAGE);
        let plan = Plan::new(w, h);
        let small =
            d.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(plan.rows) * 16, usage: U::STORAGE, mapped_at_creation: false });
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let picture = d.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = picture.create_view(&Default::default());
        let mut e = d.create_command_encoder(&Default::default());
        // The picture in two parts, as a driver makes it.
        let half = h / 16 * 8;
        let steps = [vec![plan.shrink(0, h, 0)], plan.maps(needs), vec![plan.finish(0, half, 0), plan.finish(half, h, 0)]].concat();
        for s in &steps {
            let Step { entry, settings, groups } = s;
            if groups[1] == 0 {
                continue;
            }
            let pipe = &self.pipes[*entry as usize];
            let job = buffer(&bytes(settings), U::UNIFORM);
            let all = [
                job.as_entire_binding(),
                kept.as_entire_binding(),
                recipe.as_entire_binding(),
                small.as_entire_binding(),
                wgpu::BindingResource::TextureView(&view),
            ];
            let used: &[usize] = match ENTRIES[*entry as usize] {
                "shrink" => &[0, 1, 3],
                "finish" => &[0, 1, 2, 3, 4],
                _ => &[0, 3],
            };
            let entries: Vec<_> = used.iter().map(|i| wgpu::BindGroupEntry { binding: *i as u32, resource: all[*i].clone() }).collect();
            let group = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &entries });
            let mut pass = e.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(groups[0], groups[1], 1);
        }
        let row = (w * 4).next_multiple_of(256);
        let back = d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: U::COPY_DST | U::MAP_READ,
            mapped_at_creation: false,
        });
        let to = wgpu::TexelCopyBufferInfo {
            buffer: &back,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        };
        e.copy_texture_to_buffer(picture.as_image_copy(), to, size);
        self.queue.submit([e.finish()]);
        back.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        d.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = back.slice(..).get_mapped_range().unwrap();
        data.chunks(row as usize).flat_map(|r| r[..w as usize * 4].to_vec()).collect()
    }
}

/// Light of everything a picture has: dark and bright, grey and coloured, edges and lamps.
fn light(w: u32, h: u32) -> Light {
    // One as a half float: enough for steps of light without a crate for it.
    let half = |x: f32| (((x * f32::from_bits(0x0780_0000)).to_bits() + 0x1000) >> 13) as u16;
    let mut bytes = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let k = 0.004 * 2f32.powf(u * 9.0);
            let hue = [1.0 + (v * 9.0).sin(), 1.0 + (v * 9.0 + 2.0).sin(), 1.0 + (v * 9.0 + 4.0).sin()].map(|c| 0.08 + 0.5 * c);
            let lamp = (x / 9 + y / 7) % 13 == 0;
            let c = hue.map(|c| {
                if lamp {
                    12.0 * c
                } else if y % 40 < 16 {
                    k
                } else {
                    k * c
                }
            });
            for v in [c[0], c[1], c[2], 1.0] {
                bytes.extend(half(v).to_le_bytes());
            }
        }
    }
    Light::from_bytes(w, h, &bytes).unwrap()
}

#[test]
fn the_card_and_the_processor_finish_alike() {
    let Some(card) = Card::new() else {
        println!("no adapter: skipped");
        return;
    };
    let light = light(203, 118);
    let mut room = Darkroom::new(light.clone());
    let everything = Grade3d {
        exposure: 0.4,
        contrast: 20.0,
        highlights: -60.0,
        shadows: 45.0,
        temperature: 25.0,
        tint: -10.0,
        vibrance: 30.0,
        sharpness: 60.0,
        glow: 70.0,
        softness: 40.0,
        vignette: 50.0,
        grain: 30.0,
        curve: vec![[0.0, 0.05], [0.4, 0.5], [1.0, 0.95]],
        ..Grade3d::default()
    };
    let looks = LOOKS.iter().map(|l| (l.name, Grade3d { look: l.name.into(), ..Grade3d::default() }));
    for (name, g) in looks.chain([("everything", everything)]) {
        let (a, b) = (room.picture(&g, 5), card.picture(&light, &g, 5));
        let off: Vec<u8> = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).collect();
        let (most, more) = (off.iter().max().copied().unwrap_or(0), off.iter().filter(|d| **d > 1).count());
        // Rounding differs by a step; never by one that is seen.
        assert!(most <= 3 && more * 1000 < off.len(), "{name}: {most}, {more} of {}", off.len());
    }
}
