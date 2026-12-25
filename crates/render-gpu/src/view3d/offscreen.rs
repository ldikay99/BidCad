//! The 3D view drawn without a window, into memory: videos and pictures made by programs that have no
//! screen. The feature `native` of this crate brings the interfaces to the cards of each system.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use bidcad_engine::doc::{Category3d, Handle, Material3d};
use bidcad_engine::geom::Mat4;
use bidcad_scene::{MeshPart, Node, Scene, SceneMesh};

use super::gpu::{DEPTH, Target};
use super::{Stats3d, View3d};
use crate::RenderError;
use crate::gpu::GpuFaults;
use crate::view::Canvas;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const PLANES: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const SHADER: &str = include_str!("offscreen.wgsl");
/// Pictures on their way from the card: it draws the next ones while they are fetched.
const ON_THE_WAY: usize = 3;
/// A picture that is not complete after so many frames never will be.
const MOST_FRAMES: usize = 20_000;

/// What draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device3d {
    /// The graphics card, else whatever stands for one.
    #[default]
    Auto,
    Card,
    /// A program that draws like a card, on the processor.
    Processor,
}

/// Bytes copied from the card, and whether they are here: 1 yes, 2 never.
struct Fetch {
    buffer: wgpu::Buffer,
    here: Arc<AtomicU8>,
    sent: wgpu::SubmissionIndex,
}

/// Rows of a texture as they are copied: each begins at a multiple of 256 bytes.
struct Rows {
    /// Bytes of a row, and with what is added to it.
    used: u32,
    long: u32,
    count: u32,
}

impl Rows {
    fn new(used: u32, count: u32) -> Rows {
        Rows { used, long: used.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT), count }
    }
}

/// A device that draws pictures of one size into memory.
pub struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    faults: Arc<GpuFaults>,
    /// The name of what draws, and whether it is a graphics card.
    pub name: String,
    pub card: bool,
    samples: u32,
    /// The same of pictures of light; 0 where the device draws none.
    deep: u32,
    size: (u32, u32),
    out: wgpu::Texture,
    view: wgpu::TextureView,
    msaa: Option<wgpu::TextureView>,
    planes: wgpu::Texture,
    planes_view: wgpu::TextureView,
    pipe: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    fetches: VecDeque<Fetch>,
    /// Buffers that are free again.
    spare: Vec<wgpu::Buffer>,
}

impl Drop for Offscreen {
    fn drop(&mut self) {
        self.device.destroy();
    }
}

/// The devices here are ready at once, or when the thread looks again.
fn wait<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(r) = f.as_mut().poll(&mut cx) {
            return r;
        }
        std::thread::yield_now();
    }
}

fn texture(device: &wgpu::Device, (width, height): (u32, u32), format: wgpu::TextureFormat, samples: u32) -> wgpu::Texture {
    use wgpu::TextureUsages as U;
    let taken = if samples == 1 { U::COPY_SRC | U::TEXTURE_BINDING } else { U::empty() };
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: U::RENDER_ATTACHMENT | taken,
        view_formats: &[],
    })
}

/// Every adapter there is, the best first.
fn adapter(which: Device3d) -> Result<wgpu::Adapter, RenderError> {
    let backends = wgpu::Backends::PRIMARY | wgpu::Backends::GL;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let rank = |a: &wgpu::Adapter| {
        let i = a.get_info();
        let kind = match i.device_type {
            wgpu::DeviceType::DiscreteGpu => 0,
            wgpu::DeviceType::IntegratedGpu => 1,
            wgpu::DeviceType::VirtualGpu => 2,
            wgpu::DeviceType::Other => 3,
            wgpu::DeviceType::Cpu => 4,
        };
        // The older interface only where there is no other.
        (kind, i.backend == wgpu::Backend::Gl)
    };
    let mut list: Vec<wgpu::Adapter> = wait(instance.enumerate_adapters(backends))
        .into_iter()
        .filter(|a| match which {
            Device3d::Auto => true,
            Device3d::Card => rank(a).0 < 4,
            Device3d::Processor => rank(a).0 == 4,
        })
        .collect();
    list.sort_by_key(rank);
    let none = match which {
        Device3d::Card => "there is no graphics card that can draw",
        Device3d::Processor => "nothing here draws on the processor as a card does",
        Device3d::Auto => "there is nothing that can draw",
    };
    list.into_iter().next().ok_or_else(|| RenderError::Adapter(none.into()))
}

/// A few cubes one behind the other.
fn cubes() -> Scene {
    let mut m = SceneMesh::default();
    for axis in 0..3 {
        for side in [-1.0_f32, 1.0] {
            let start = m.positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let place = |[x, y, z]: [f32; 3]| match axis {
                    0 => [x, y, z],
                    1 => [z, x, y],
                    _ => [y, z, x],
                };
                m.positions.push(place([side, a * side, b]));
                m.normals.push(place([side, 0.0, 0.0]));
                m.uvs.push([a, b]);
            }
            m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
        }
    }
    m.parts.push(MeshPart { name: String::new(), start: 0, count: 36, material: 0 });
    let at = |i: f64| Mat4 { m: [[1.0, 0.0, 0.0, i * 1.5], [0.0, 1.0, 0.0, i * 2.5], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] };
    let node = |i: u32| Node {
        name: String::new(),
        handle: Handle(u64::from(i) + 1),
        layer: "0".into(),
        category: Category3d::default(),
        mesh: 0,
        transform: at(f64::from(i)),
    };
    Scene { materials: vec![Material3d::default()], meshes: vec![Arc::new(m)], nodes: (0..4).map(node).collect(), ..Scene::default() }
}

/// What a new device draws first, for nobody. Through the older interface some cards leave out pieces of the
/// first picture of a new device, at times: what they remember of its depth is not ready yet. Once a picture
/// with something in it was drawn **and read back** every later one is right, also one of another size. An empty
/// picture, time, or waiting without reading it back make it rarer and no more.
pub(super) fn first(size: (u32, u32)) -> View3d {
    let mut view = View3d::new();
    view.resize(Canvas::new(f64::from(size.0), f64::from(size.1), 1.0));
    view.set_scene(Arc::new(cubes()));
    view
}

impl Offscreen {
    /// Pictures of `size` pixels; even numbers for [`Offscreen::shoot`].
    pub fn open(size: (u32, u32), which: Device3d) -> Result<Offscreen, RenderError> {
        let adapter = adapter(which)?;
        let info = adapter.get_info();
        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let most = limits.max_texture_dimension_2d;
        if size.0 == 0 || size.1 == 0 || size.0 > most || size.1.saturating_add(size.1 / 2) > most {
            return Err(RenderError::Surface(format!("pictures of {} x {} pixels are too large for this device", size.0, size.1)));
        }
        let what = wgpu::DeviceDescriptor { label: Some("bidcad offscreen"), required_limits: limits, ..Default::default() };
        let (device, queue) = wait(adapter.request_device(&what)).map_err(|e| RenderError::Device(e.to_string()))?;
        let faults = Arc::new(GpuFaults::default());
        let f = Arc::clone(&faults);
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| f.error(e.to_string())));
        let f = Arc::clone(&faults);
        device.set_device_lost_callback(move |reason, message| {
            if reason != wgpu::DeviceLostReason::Destroyed {
                f.device_lost(reason, message);
            }
        });
        let x4 = |f| adapter.get_texture_format_features(f).flags.sample_count_supported(4);
        let samples = if x4(FORMAT) && x4(DEPTH) { 4 } else { 1 };
        let deep = super::deep(&adapter, samples);
        let out = texture(&device, size, FORMAT, 1);
        let view = out.create_view(&Default::default());
        let msaa = (samples > 1).then(|| texture(&device, size, FORMAT, samples).create_view(&Default::default()));
        let planes = texture(&device, (size.0, size.1 + size.1 / 2), PLANES, 1);
        let planes_view = planes.create_view(&Default::default());
        let module =
            device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("offscreen"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("offscreen"),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("corner"), buffers: &[], compilation_options: Default::default() },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("planes"),
                targets: &[Some(PLANES.into())],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("offscreen"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }],
        });
        let card = info.device_type != wgpu::DeviceType::Cpu;
        let (name, fetches, spare) = (info.name.clone(), VecDeque::new(), Vec::new());
        let mut o =
            Offscreen { device, queue, faults, name, card, samples, deep, size, out, view, msaa, planes, planes_view, pipe, group, fetches, spare };
        if info.backend == wgpu::Backend::Gl {
            o.draw(&mut first(size))?;
            o.picture()?;
        }
        o.check()?;
        Ok(o)
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    fn check(&mut self) -> Result<(), RenderError> {
        match self.faults.take() {
            Some(f) if f.lost => Err(RenderError::Lost),
            Some(f) => Err(RenderError::Device(f.message)),
            None => Ok(()),
        }
    }

    /// Draw the view as it is now, complete: all that it needs is brought to the card first.
    pub fn draw(&mut self, view: &mut View3d) -> Result<Stats3d, RenderError> {
        let target = Target {
            device: &self.device,
            queue: &self.queue,
            // One device for each view: numbers of [`crate::Gpu`] begin with 1.
            id: 0,
            format: FORMAT,
            samples: self.samples,
            deep: self.deep,
            size: self.size,
            view: &self.view,
            msaa: self.msaa.as_ref(),
            over: None,
        };
        let mut stats = view.draw_to(&target);
        for _ in 0..MOST_FRAMES {
            if stats.waiting == 0 {
                break;
            }
            stats = view.draw_to(&target);
        }
        self.check()?;
        Ok(stats)
    }

    fn fetch(&mut self, mut encoder: wgpu::CommandEncoder, planes: bool) -> Fetch {
        let (from, rows) = if planes { (&self.planes, self.plane_rows()) } else { (&self.out, self.rows()) };
        let size = u64::from(rows.long) * u64::from(rows.count);
        let kept = self.spare.iter().position(|b| b.size() == size).map(|i| self.spare.swap_remove(i));
        let buffer = kept.unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("offscreen"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        encoder.copy_texture_to_buffer(
            from.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(rows.long), rows_per_image: None },
            },
            from.size(),
        );
        let sent = self.queue.submit([encoder.finish()]);
        let here = Arc::new(AtomicU8::new(0));
        let told = Arc::clone(&here);
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| told.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release));
        Fetch { buffer, here, sent }
    }

    fn receive(&mut self, f: Fetch, rows: &Rows) -> Result<Vec<u8>, RenderError> {
        let gone = |e: String| RenderError::Device(format!("a picture did not come back from the card: {e}"));
        let done = wgpu::PollType::Wait { submission_index: Some(f.sent), timeout: Some(std::time::Duration::from_secs(120)) };
        self.device.poll(done).map_err(|e| gone(e.to_string()))?;
        self.check()?;
        if f.here.load(Ordering::Acquire) != 1 {
            return Err(gone("it was lost".into()));
        }
        let mut out = Vec::with_capacity(rows.used as usize * rows.count as usize);
        {
            let data = f.buffer.slice(..).get_mapped_range().map_err(|e| gone(e.to_string()))?;
            for row in data.chunks_exact(rows.long as usize) {
                out.extend_from_slice(row.get(..rows.used as usize).unwrap_or(row));
            }
        }
        f.buffer.unmap();
        self.spare.push(f.buffer);
        Ok(out)
    }

    fn rows(&self) -> Rows {
        Rows::new(self.size.0 * 4, self.size.1)
    }
    fn plane_rows(&self) -> Rows {
        Rows::new(self.size.0, self.size.1 + self.size.1 / 2)
    }

    /// The last picture drawn: rows from the top, sRGB, four bytes a pixel.
    pub fn picture(&mut self) -> Result<Vec<u8>, RenderError> {
        let encoder = self.device.create_command_encoder(&Default::default());
        let f = self.fetch(encoder, false);
        let rows = self.rows();
        self.receive(f, &rows)
    }

    /// Take the last picture drawn for a video. An earlier one comes back when enough are on their way:
    /// its brightness, then its colours (the layout NV12).
    pub fn shoot(&mut self) -> Result<Option<Vec<u8>>, RenderError> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("offscreen"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.planes_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, &self.group, &[]);
            pass.draw(0..3, 0..1);
        }
        let f = self.fetch(encoder, true);
        self.fetches.push_back(f);
        if self.fetches.len() >= ON_THE_WAY { self.next_shot() } else { Ok(None) }
    }

    /// The next picture that is still on its way.
    pub fn next_shot(&mut self) -> Result<Option<Vec<u8>>, RenderError> {
        let rows = self.plane_rows();
        self.fetches.pop_front().map(|f| self.receive(f, &rows)).transpose()
    }
}
