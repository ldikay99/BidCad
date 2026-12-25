//! wgpu: the device, the surface, the pipelines and the per-layer buffers, and drawing a
//! prepared [`Scene`].
//!
//! The surface comes from the caller (`bidcad-wasm` turns the transferred `OffscreenCanvas` into
//! a [`wgpu::SurfaceTarget`]). [`connect`] tries WebGPU first and falls back to WebGL2. WebGPU
//! is tried with an adapter request that does not touch the canvas, because a canvas that has
//! handed out a `webgpu` context can never give a `webgl2` one.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use wgpu::util::DeviceExt;

use crate::RenderError;
use crate::mesh::{INSTANCE_SIZE, VERTEX_SIZE, chunk_len, for_each_batch_range};
use crate::scene::{DRAW_ORDER, DYNAMIC, LAYER_OVER, LAYER_OVER_DASHED, LAYERS, PIECE_LAYERS, Scene};
use crate::view::{Stencil, UNIFORM_SIZE};

/// The WGSL module (the same text the shader-validation test checks).
pub const SHADER: &str = include_str!("shader.wgsl");

/// The module that puts the halves of a divided canvas together.
pub const COMPOSE_SHADER: &str = include_str!("compose.wgsl");

/// The depth/stencil format (stencil clipping of layout viewports; the depth aspect is unused).
/// Supported for render attachments on WebGPU and WebGL2.
pub const STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// The layers of the marks over the 3D view.
const OVER_LAYERS: [usize; 2] = [LAYER_OVER, LAYER_OVER_DASHED];

/// Numbers the connections.
static CONNECTIONS: AtomicU64 = AtomicU64::new(1);

/// Which backends [`connect`] may use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackendChoice {
    /// WebGPU when the browser offers an adapter, else WebGL2.
    #[default]
    Auto,
    /// WebGL2 only (`?gpu=webgl`, tests, and after repeated WebGPU device loss).
    WebGl,
    /// No GPU pipeline: the Canvas 2D fallback ([`crate::canvas2d`]) at once (tests of the
    /// fallback in any browser). [`connect`] refuses it.
    Canvas2d,
}

/// What the renderer connected to (reported to the UI and in the logs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuInfo {
    /// `"webgpu"` or `"webgl2"`.
    pub backend: &'static str,
    pub adapter: String,
    pub format: String,
    pub samples: u32,
}

/// GPU trouble wgpu reported: uncaptured errors (validation, out of memory) and device loss.
/// wgpu's default handler panics on the first uncaptured error, which would trap the worker;
/// the handlers [`connect`] installs record them here, and the renderer recovers.
#[derive(Debug, Default)]
pub struct GpuFaults {
    state: Mutex<FaultState>,
}

#[derive(Debug, Default)]
struct FaultState {
    errors: u64,
    errors_seen: u64,
    lost: bool,
    lost_seen: bool,
    /// The device is being dropped on purpose: its `Destroyed` loss is not a fault.
    dropping: bool,
    last: String,
}

/// What [`GpuFaults::take`] reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuFault {
    pub errors: u64,
    pub lost: bool,
    pub message: String,
}

impl GpuFaults {
    /// Errors logged in full before only every 1000th is.
    const LOGGED: u64 = 10;

    pub fn error(&self, message: String) {
        let Ok(mut s) = self.state.lock() else { return };
        s.errors = s.errors.saturating_add(1);
        if s.errors <= Self::LOGGED || s.errors % 1000 == 0 {
            log::error!("GPU error #{}: {message}", s.errors);
        }
        s.last = message;
    }

    pub fn device_lost(&self, reason: wgpu::DeviceLostReason, message: String) {
        let Ok(mut s) = self.state.lock() else { return };
        // Dropping the device on purpose reports `Destroyed`; a `destroy()` from elsewhere (a
        // test hook, the browser) is a loss like any other.
        if s.dropping && reason == wgpu::DeviceLostReason::Destroyed {
            return;
        }
        log::error!("GPU device lost ({reason:?}): {message}");
        s.lost = true;
        s.last = message;
    }

    /// The device has been lost (now or earlier).
    pub fn is_lost(&self) -> bool {
        self.state.lock().map(|s| s.lost).unwrap_or(true)
    }

    fn set_dropping(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.dropping = true;
        }
    }

    /// Faults reported since the last call, if any.
    pub fn take(&self) -> Option<GpuFault> {
        let Ok(mut s) = self.state.lock() else { return None };
        if s.errors == s.errors_seen && s.lost == s.lost_seen {
            return None;
        }
        s.errors_seen = s.errors;
        s.lost_seen = s.lost;
        Some(GpuFault { errors: s.errors, lost: s.lost, message: s.last.clone() })
    }
}

#[derive(Clone)]
struct Batch {
    buffer: wgpu::Buffer,
    count: u32,
    /// Bytes the buffer holds (dynamic layers write into it while the data fits).
    capacity: u64,
}

/// One layer's GPU side: its view uniform and the vertex buffers of its mesh.
struct Layer {
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    key: Option<u64>,
    lines: Vec<Batch>,
    tris: Vec<Batch>,
    quads: Vec<Batch>,
    counts: [Vec<u32>; 3],
    breaks: Vec<[usize; 3]>,
}

/// One piece of the drawing layer on the GPU: its buffers, its own draw-order breaks and its
/// element totals (fill vertices, line vertices, quad instances).
#[derive(Default)]
struct PieceBuffers {
    lines: Vec<Batch>,
    tris: Vec<Batch>,
    quads: Vec<Batch>,
    breaks: Vec<[usize; 3]>,
    totals: [usize; 3],
}

struct Pipelines {
    line: wgpu::RenderPipeline,
    tri: wgpu::RenderPipeline,
    quad: wgpu::RenderPipeline,
}

/// What [`Gpu::render`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presented {
    /// A frame went to the screen.
    Frame,
    /// Nothing drawn this time (no surface texture, zero size); try again next frame.
    Skipped,
}

/// One of the two pictures of a divided canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Plan,
    Model,
}

/// What a picture is drawn with besides its colours: the multisample target (when multisampling)
/// and the stencil.
struct Attachments {
    size: (u32, u32),
    msaa: Option<wgpu::TextureView>,
    stencil: wgpu::TextureView,
}

/// A picture of a divided canvas, kept until its part changes.
struct Half {
    /// Its left top corner on the canvas, device pixels.
    at: (u32, u32),
    color: wgpu::TextureView,
    with: Attachments,
    bind_group: wgpu::BindGroup,
    drawn: bool,
}

/// Copies the halves to the canvas.
struct Compose {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

/// A connected GPU drawing into the canvas.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    pub info: GpuInfo,
    pub faults: Arc<GpuFaults>,
    samples: u32,
    /// The same of pictures of light; 0 where the device draws none.
    deep: u32,
    /// For pictures of the whole canvas; none while it is divided.
    whole: Option<Attachments>,
    /// The plan and the 3D view, while the canvas is divided.
    halves: Option<[Half; 2]>,
    /// The small picture of a camera over the 3D view.
    peek: Option<Half>,
    compose: Compose,
    off: Pipelines,
    inside: Pipelines,
    mask: wgpu::RenderPipeline,
    layers: Vec<Layer>,
    /// Elements per vertex buffer (device limit).
    chunk_vertices: usize,
    chunk_instances: usize,
    max_side: u32,
    /// The drawing layer's pieces by key (shown, or uploaded ahead for a list being built).
    pieces: HashMap<u64, PieceBuffers>,
    /// Different for every connection: resources made for another device cannot be used.
    id: u64,
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // Free the GPU memory now rather than when the browser collects the device.
        self.faults.set_dropping();
        self.device.destroy();
    }
}

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4];
    wgpu::VertexBufferLayout { array_stride: VERTEX_SIZE as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ATTRS }
}

fn instance_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4, 3 => Float32, 4 => Float32];
    wgpu::VertexBufferLayout { array_stride: INSTANCE_SIZE as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &ATTRS }
}

/// Connect to the GPU and configure a surface of `size` device pixels. `target` makes the
/// surface target from the canvas (called once per attempt that touches the canvas).
pub async fn connect(
    target: &dyn Fn() -> wgpu::SurfaceTarget<'static>,
    choice: BackendChoice,
    size: (u32, u32),
    msaa: bool,
) -> Result<Gpu, RenderError> {
    if choice == BackendChoice::Canvas2d {
        return Err(RenderError::Adapter("the 2D canvas was asked for".into()));
    }
    if choice == BackendChoice::Auto {
        match connect_webgpu(target, size, msaa).await {
            Ok(g) => return Ok(g),
            Err(e) => log::info!("WebGPU unavailable, using WebGL2: {e}"),
        }
    }
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::GL, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let surface = instance.create_surface(target()).map_err(|e| RenderError::Surface(e.to_string()))?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .map_err(|e| RenderError::Adapter(e.to_string()))?;
    Gpu::new(adapter, surface, "webgl2", size, msaa).await
}

async fn connect_webgpu(target: &dyn Fn() -> wgpu::SurfaceTarget<'static>, size: (u32, u32), msaa: bool) -> Result<Gpu, RenderError> {
    let instance = wgpu::util::new_instance_with_webgpu_detection(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
    .await;
    // No surface yet: asking for an adapter must not claim the canvas for WebGPU.
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })
        .await
        .map_err(|e| RenderError::Adapter(e.to_string()))?;
    if adapter.get_info().backend != wgpu::Backend::BrowserWebGpu {
        return Err(RenderError::Adapter("no WebGPU adapter".into()));
    }
    let surface = instance.create_surface(target()).map_err(|e| RenderError::Surface(e.to_string()))?;
    Gpu::new(adapter, surface, "webgpu", size, msaa).await
}

impl Gpu {
    async fn new(
        adapter: wgpu::Adapter,
        surface: wgpu::Surface<'static>,
        backend: &'static str,
        size: (u32, u32),
        msaa: bool,
    ) -> Result<Gpu, RenderError> {
        let alimits = adapter.limits();
        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(alimits.clone());
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor { label: Some("bidcad"), required_limits: limits, ..Default::default() })
            .await
            .map_err(|e| RenderError::Device(e.to_string()))?;
        // Before any resource exists: wgpu's default handler would panic (a worker trap).
        let faults = Arc::new(GpuFaults::default());
        let f = Arc::clone(&faults);
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| f.error(e.to_string())));
        let f = Arc::clone(&faults);
        device.set_device_lost_callback(move |reason, message| f.device_lost(reason, message));

        let caps = surface.get_capabilities(&adapter);
        // A non-sRGB format: the vertex colours are sRGB bytes blended as such (as the raster
        // reference does); an sRGB-only surface gets them linearised in the shader.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| RenderError::Surface("the surface offers no format".into()))?;
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto)
        };
        let max_side = device.limits().max_texture_dimension_2d.max(1);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: Default::default(),
            width: size.0.clamp(1, max_side),
            height: size.1.clamp(1, max_side),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 1,
            alpha_mode,
            view_formats: Vec::new(),
        };
        surface.configure(&device, &config);

        let x4 = |f: wgpu::TextureFormat| adapter.get_texture_format_features(f).flags.sample_count_supported(4);
        let samples = if msaa && x4(format) && x4(STENCIL_FORMAT) { 4 } else { 1 };
        let deep = crate::view3d::deep(&adapter, samples);
        let module = device
            .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("bidcad_canvas"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bidcad_view"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bidcad_canvas"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let face = |compare, pass_op| wgpu::StencilFaceState {
            compare,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op,
        };
        let pipeline = |label: &str, vs: &str, topology: wgpu::PrimitiveTopology, buffer: wgpu::VertexBufferLayout<'static>, s: Stencil| {
            let stencil = match s {
                Stencil::Off => wgpu::StencilState::default(),
                Stencil::Mask => {
                    let f = face(wgpu::CompareFunction::Always, wgpu::StencilOperation::Invert);
                    wgpu::StencilState { front: f, back: f, read_mask: 1, write_mask: 1 }
                }
                Stencil::Inside => {
                    let f = face(wgpu::CompareFunction::Equal, wgpu::StencilOperation::Keep);
                    wgpu::StencilState { front: f, back: f, read_mask: 1, write_mask: 0 }
                }
            };
            bidcad_scene::alive::alive();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    buffers: &[Some(buffer)],
                    compilation_options: Default::default(),
                },
                primitive: wgpu::PrimitiveState { topology, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: STENCIL_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil,
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: if s == Stencil::Mask { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::ALL },
                    })],
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::PrimitiveTopology::{LineList, TriangleList};
        let off = Pipelines {
            line: pipeline("bidcad_lines", "vs_line", LineList, vertex_layout(), Stencil::Off),
            tri: pipeline("bidcad_fills", "vs_line", TriangleList, vertex_layout(), Stencil::Off),
            quad: pipeline("bidcad_quads", "vs_quad", TriangleList, instance_layout(), Stencil::Off),
        };
        let inside = Pipelines {
            line: pipeline("bidcad_clip_lines", "vs_line", LineList, vertex_layout(), Stencil::Inside),
            tri: pipeline("bidcad_clip_fills", "vs_line", TriangleList, vertex_layout(), Stencil::Inside),
            quad: pipeline("bidcad_clip_quads", "vs_quad", TriangleList, instance_layout(), Stencil::Inside),
        };
        let mask = pipeline("bidcad_clip_mask", "vs_line", TriangleList, vertex_layout(), Stencil::Mask);
        let layers = (0..LAYERS)
            .map(|_| {
                let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("bidcad_view"),
                    size: UNIFORM_SIZE as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("bidcad_view"),
                    layout: &bgl,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
                });
                Layer {
                    uniform,
                    bind_group,
                    key: None,
                    lines: Vec::new(),
                    tris: Vec::new(),
                    quads: Vec::new(),
                    counts: Default::default(),
                    breaks: Vec::new(),
                }
            })
            .collect();
        let max_buffer = device.limits().max_buffer_size;
        let info = GpuInfo { backend, adapter: adapter.get_info().name, format: format!("{format:?}"), samples };
        let whole = Some(attachments(&device, config.format, (config.width, config.height), samples));
        let compose = Compose::new(&device, format);
        log::info!("GPU: {backend} on {:?}, {:?}, {samples}x samples", info.adapter, format);
        Ok(Gpu {
            device,
            queue,
            surface,
            config,
            info,
            faults,
            samples,
            deep,
            whole,
            halves: None,
            peek: None,
            compose,
            off,
            inside,
            mask,
            layers,
            chunk_vertices: chunk_len(VERTEX_SIZE, max_buffer),
            chunk_instances: chunk_len(INSTANCE_SIZE, max_buffer),
            max_side,
            pieces: HashMap::new(),
            id: CONNECTIONS.fetch_add(1, Ordering::Relaxed),
        })
    }

    /// Largest drawing-buffer side the device takes.
    pub fn max_side(&self) -> u32 {
        self.max_side
    }

    /// The surface format is sRGB (the shader then linearises colours).
    pub fn linear_out(&self) -> bool {
        self.config.format.is_srgb()
    }

    /// The drawing buffer is now `size` device pixels: reconfigure the surface and recreate the
    /// multisample and stencil targets.
    pub fn resize(&mut self, size: (u32, u32)) {
        let (w, h) = (size.0.clamp(1, self.max_side), size.1.clamp(1, self.max_side));
        if (w, h) == (self.config.width, self.config.height) {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.reconfigure();
    }

    fn reconfigure(&mut self) {
        self.surface.configure(&self.device, &self.config);
        let size = (self.config.width, self.config.height);
        if self.halves.is_none() && self.whole.as_ref().is_none_or(|w| w.size != size) {
            self.whole = Some(attachments(&self.device, self.config.format, size, self.samples));
        }
    }

    /// Divide the canvas into the plan's and the 3D view's rectangles (`x, y, width, height` in
    /// device pixels), or give it back to one picture. Returns which of the two pictures have to be
    /// drawn again: moving a half keeps its picture.
    pub fn divide(&mut self, rects: Option<[[u32; 4]; 2]>) -> [bool; 2] {
        let Some(rects) = rects else {
            if self.halves.take().is_none() {
                return [false; 2];
            }
            self.whole = Some(attachments(&self.device, self.config.format, (self.config.width, self.config.height), self.samples));
            return [true; 2];
        };
        self.whole = None;
        let mut old: [Option<Half>; 2] = match self.halves.take() {
            Some([a, b]) => [Some(a), Some(b)],
            None => [None, None],
        };
        let mut fresh = [false; 2];
        let mut half = |i: usize| {
            let [x, y, w, h] = rects.get(i).copied().unwrap_or([0, 0, 1, 1]);
            let size = (w.clamp(1, self.max_side), h.clamp(1, self.max_side));
            let kept = old.get_mut(i).and_then(Option::take).filter(|o| o.with.size == size);
            if let Some(f) = fresh.get_mut(i) {
                *f = kept.is_none();
            }
            match kept {
                Some(k) => Half { at: (x, y), ..k },
                None => self.half((x, y), size),
            }
        };
        let halves = [half(0), half(1)];
        self.halves = Some(halves);
        fresh
    }

    fn half(&self, at: (u32, u32), size: (u32, u32)) -> Half {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bidcad_half"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bidcad_half"),
            layout: &self.compose.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&color) }],
        });
        Half { at, color, with: attachments(&self.device, self.config.format, size, self.samples), bind_group, drawn: false }
    }

    /// A small picture at a place of the 3D view: made for its size, device pixels; none: not wanted any more.
    pub(crate) fn peek_at(&mut self, rect: Option<[u32; 4]>) {
        let Some([x, y, w, h]) = rect.filter(|r| r[2] > 0 && r[3] > 0) else {
            self.peek = None;
            return;
        };
        let size = (w.min(self.max_side), h.min(self.max_side));
        self.peek = Some(match self.peek.take().filter(|p| p.with.size == size) {
            Some(p) => Half { at: (x, y), ..p },
            None => self.half((x, y), size),
        });
    }

    /// Where the small picture is drawn into.
    pub(crate) fn peek_target(&self) -> Option<crate::view3d::Target<'_>> {
        let p = self.peek.as_ref()?;
        Some(crate::view3d::Target {
            device: &self.device,
            queue: &self.queue,
            id: self.id,
            format: self.config.format,
            samples: self.samples,
            deep: self.deep,
            size: p.with.size,
            view: &p.color,
            msaa: p.with.msaa.as_ref(),
            over: None,
        })
    }

    /// Put the small picture on a picture of the 3D view.
    pub(crate) fn put_peek(&self, part: Option<Part>, view: &wgpu::TextureView) {
        let (Some(p), Some(on)) = (&self.peek, self.picture(part).map(|w| w.size)) else { return };
        let ((x, y), (w, h)) = (p.at, p.with.size);
        if x.saturating_add(w) > on.0 || y.saturating_add(h) > on.1 {
            return;
        }
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("bidcad_peek") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bidcad_peek"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.compose.pipeline);
            pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
            pass.set_bind_group(0, &p.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
    }

    fn part(&self, part: Part) -> Option<&Half> {
        self.halves.as_ref().and_then(|h| h.get(part as usize))
    }

    /// The colours of a half, to draw into; it counts as drawn from now on.
    pub(crate) fn half_view(&mut self, part: Part) -> Result<Option<wgpu::TextureView>, RenderError> {
        if self.faults.is_lost() {
            return Err(RenderError::Lost);
        }
        Ok(self.halves.as_mut().and_then(|h| h.get_mut(part as usize)).map(|h| {
            h.drawn = true;
            h.color.clone()
        }))
    }

    /// Put the halves on the canvas, `gap` between them (and where one has no picture yet).
    pub fn compose(&mut self, gap: crate::Rgba) -> Result<Presented, RenderError> {
        let Some((texture, suboptimal)) = self.acquire()? else { return Ok(Presented::Skipped) };
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("bidcad_compose") });
        {
            let c = gap.to_f64();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bidcad_compose"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: c[0], g: c[1], b: c[2], a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.compose.pipeline);
            let (tw, th) = (self.config.width, self.config.height);
            for h in self.halves.iter().flatten().filter(|h| h.drawn) {
                let ((x, y), (w, height)) = (h.at, h.with.size);
                // The canvas may have shrunk already: its halves follow with the next message.
                if x.saturating_add(w) > tw || y.saturating_add(height) > th {
                    continue;
                }
                pass.set_viewport(x as f32, y as f32, w as f32, height as f32, 0.0, 1.0);
                pass.set_bind_group(0, &h.bind_group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        self.present(texture, suboptimal);
        Ok(Presented::Frame)
    }

    /// The size and the attachments of the picture of a part (none: the whole canvas).
    fn picture(&self, part: Option<Part>) -> Option<&Attachments> {
        match part {
            Some(p) => self.part(p).map(|h| &h.with),
            None => self.whole.as_ref(),
        }
    }

    /// Simulate a device loss (test hook): destroy the device and report it lost, as the browser
    /// reports a real one (WebGPU's `lost` promise, WebGL2's `webglcontextlost`). wgpu's own
    /// `Destroyed` report on WebGL2 waits for the queue to drain, which a lost context never does.
    pub fn lose_device(&self) {
        self.device.destroy();
        self.faults.device_lost(wgpu::DeviceLostReason::Unknown, "device destroyed (test hook)".into());
    }

    /// Let the device run its callbacks without waiting (WebGL2 reports errors and a destroyed
    /// device from here; on WebGPU the browser's event loop does it and this is free).
    pub fn maintain(&self) {
        if let Err(e) = self.device.poll(wgpu::PollType::Poll) {
            self.faults.error(e.to_string());
        }
    }

    fn upload(&mut self, i: usize, scene: &mut Scene) -> u64 {
        let mut bytes = 0u64;
        {
            let (Some(layer), Some(mesh), Some(key)) = (self.layers.get_mut(i), scene.meshes.get(i), scene.keys.get(i).copied().flatten()) else {
                return 0;
            };
            let dynamic = DYNAMIC.get(i).copied().unwrap_or(false);
            let streams = [
                (&mesh.lines, VERTEX_SIZE, self.chunk_vertices),
                (&mesh.tris, VERTEX_SIZE, self.chunk_vertices),
                (&mesh.quads, INSTANCE_SIZE, self.chunk_instances),
            ];
            for (k, (data, stride, chunk)) in streams.into_iter().enumerate() {
                let batches = match k {
                    0 => &mut layer.lines,
                    1 => &mut layer.tris,
                    _ => &mut layer.quads,
                };
                bytes += data.len() as u64;
                write_stream(&self.device, &self.queue, batches, data, stride, chunk, dynamic);
                if let Some(c) = layer.counts.get_mut(k) {
                    c.clear();
                    c.extend(batches.iter().map(|b| b.count));
                }
            }
            layer.breaks.clone_from(&mesh.breaks);
            layer.key = Some(key);
        }
        scene.uploaded(i);
        bytes
    }

    /// Upload the new pieces, free the ones the scene dropped, and lay piece layer `i`'s shown ones
    /// end to end as the layer's batches (their breaks merged), so the layer draws as
    /// one mesh: per draw-order group every piece's fills, then lines, then wide lines.
    fn upload_pieces(&mut self, scene: &mut Scene, i: usize) -> u64 {
        let mut bytes = 0u64;
        for (key, piece) in scene.drawing.pieces.iter().filter(|(_, p)| p.pending) {
            let mut pb = PieceBuffers { breaks: piece.mesh.breaks.clone(), totals: piece.mesh.totals(), ..Default::default() };
            let streams = [
                (&mut pb.lines, &piece.mesh.lines, VERTEX_SIZE, self.chunk_vertices),
                (&mut pb.tris, &piece.mesh.tris, VERTEX_SIZE, self.chunk_vertices),
                (&mut pb.quads, &piece.mesh.quads, INSTANCE_SIZE, self.chunk_instances),
            ];
            for (batches, data, stride, chunk) in streams {
                bytes += data.len() as u64;
                write_stream(&self.device, &self.queue, batches, data, stride, chunk, false);
            }
            self.pieces.insert(*key, pb);
        }
        self.pieces.retain(|k, _| scene.drawing.pieces.contains_key(k));
        if let (Some(layer), Some((order, generation))) = (self.layers.get_mut(i), scene.drawing.layer(i)) {
            let shown: Vec<&PieceBuffers> = order.iter().filter_map(|k| self.pieces.get(k)).collect();
            layer.lines = shown.iter().flat_map(|p| p.lines.iter().cloned()).collect();
            layer.tris = shown.iter().flat_map(|p| p.tris.iter().cloned()).collect();
            layer.quads = shown.iter().flat_map(|p| p.quads.iter().cloned()).collect();
            for (k, batches) in [&layer.lines, &layer.tris, &layer.quads].into_iter().enumerate() {
                if let Some(c) = layer.counts.get_mut(k) {
                    c.clear();
                    c.extend(batches.iter().map(|b| b.count));
                }
            }
            layer.breaks = crate::drawing::global_breaks(shown.iter().map(|p| (p.breaks.as_slice(), p.totals)));
            layer.key = Some(generation);
        }
        scene.uploaded(i);
        bytes
    }

    /// The canvas's next texture and whether the surface wants to be configured again after it is
    /// presented; `None` when there is nothing to draw into this time.
    pub(crate) fn acquire(&mut self) -> Result<Option<(wgpu::SurfaceTexture, bool)>, RenderError> {
        if self.faults.is_lost() {
            return Err(RenderError::Lost);
        }
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => return Ok(Some((t, false))),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => return Ok(Some((t, true))),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => self.reconfigure(),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {}
            wgpu::CurrentSurfaceTexture::Validation => {
                self.faults.error("the surface texture failed validation".into());
                self.reconfigure();
            }
        }
        Ok(None)
    }

    pub(crate) fn present(&mut self, texture: wgpu::SurfaceTexture, suboptimal: bool) {
        self.queue.present(texture);
        if suboptimal {
            self.reconfigure();
        }
    }

    /// The marks over the 3D view, solid and dashed, into the layers the 2D overlays use (the 2D
    /// view writes those again for every frame of its own).
    pub(crate) fn upload_over(&mut self, meshes: &[crate::MeshData; 2], dpr: f64, size: (u32, u32)) {
        let screen = crate::ViewUniform::screen(size, dpr, self.linear_out());
        for ((i, mesh), dash) in OVER_LAYERS.into_iter().zip(meshes).zip([0.0, crate::view3d::DASH]) {
            let Some(layer) = self.layers.get_mut(i) else { continue };
            let Layer { uniform, lines, tris, quads, counts, breaks, key, .. } = layer;
            let streams = [
                (lines, &mesh.lines, VERTEX_SIZE, self.chunk_vertices),
                (tris, &mesh.tris, VERTEX_SIZE, self.chunk_vertices),
                (quads, &mesh.quads, INSTANCE_SIZE, self.chunk_instances),
            ];
            for ((batches, data, stride, chunk), count) in streams.into_iter().zip(counts.iter_mut()) {
                write_stream(&self.device, &self.queue, batches, data, stride, chunk, true);
                count.clear();
                count.extend(batches.iter().map(|b| b.count));
            }
            breaks.clear();
            *key = None;
            self.queue.write_buffer(uniform, 0, &screen.with_dash(dash).bytes());
        }
    }

    /// Draw the marks of [`Gpu::upload_over`] over the picture so far and resolve it into `view`.
    pub(crate) fn encode_over(&self, part: Option<Part>, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
        let Some(with) = self.picture(part) else { return };
        let (target, resolve_target) = match &with.msaa {
            Some(m) => (m, Some(view)),
            None => (view, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("view3d_over"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: if resolve_target.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &with.stencil,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
            }),
            ..Default::default()
        });
        for l in OVER_LAYERS.iter().filter_map(|i| self.layers.get(*i)) {
            pass.set_bind_group(0, &l.bind_group, &[]);
            draw_layer(&mut pass, l, [&self.off.tri, &self.off.line, &self.off.quad], false);
        }
    }

    /// The canvas (or a part of it) as the 3D view's target; `view` is the texture to draw into.
    /// `over`: the marks uploaded last are drawn over the model.
    pub(crate) fn target<'a>(&'a self, part: Option<Part>, view: &'a wgpu::TextureView, over: bool) -> Option<crate::view3d::Target<'a>> {
        let with = self.picture(part)?;
        Some(crate::view3d::Target {
            device: &self.device,
            queue: &self.queue,
            id: self.id,
            format: self.config.format,
            samples: self.samples,
            deep: self.deep,
            size: with.size,
            view,
            msaa: with.msaa.as_ref(),
            over: over.then_some((self, part)),
        })
    }

    /// Draw the prepared `scene` (uploading what it changed) and present, or draw it into a part of
    /// the canvas for the next [`Gpu::compose`].
    pub fn render(&mut self, scene: &mut Scene, part: Option<Part>, clock: &dyn Fn() -> f64) -> Result<Presented, RenderError> {
        let (view, screen) = match part {
            Some(p) => match self.half_view(p)? {
                Some(v) => (v, None),
                None => return Ok(Presented::Skipped),
            },
            None => match self.acquire()? {
                Some((t, suboptimal)) => (t.texture.create_view(&wgpu::TextureViewDescriptor::default()), Some((t, suboptimal))),
                None => return Ok(Presented::Skipped),
            },
        };
        let t0 = clock();
        let mut bytes = 0u64;
        for i in 0..LAYERS {
            if scene.pending.get(i).copied().unwrap_or(false) {
                bytes += if PIECE_LAYERS.contains(&i) { self.upload_pieces(scene, i) } else { self.upload(i, scene) };
            }
        }
        for i in 0..LAYERS {
            if let (Some(l), Some(d)) = (self.layers.get(i), scene.draws.get(i))
                && d.visible
            {
                self.queue.write_buffer(&l.uniform, 0, &d.uniform.bytes());
            }
        }
        let t1 = clock();
        let Some(with) = self.picture(part) else { return Ok(Presented::Skipped) };
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("bidcad_frame") });
        {
            let c = scene.clear.to_f64();
            let clear = wgpu::Color { r: c[0], g: c[1], b: c[2], a: 1.0 };
            let (target, resolve) = match &with.msaa {
                Some(m) => (m, Some(&view)),
                None => (&view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bidcad_canvas"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: if resolve.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &with.stencil,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_stencil_reference(1);
            let (tw, th) = with.size;
            for &i in &DRAW_ORDER {
                let (Some(l), Some(d), Some(k)) = (self.layers.get(i), scene.draws.get(i), scene.keys.get(i)) else { continue };
                if !d.visible || l.key.is_none() || l.key != *k {
                    continue;
                }
                let scissored = match d.scissor {
                    Some([x, y, w, h]) => {
                        let (x, y) = (x.min(tw), y.min(th));
                        let (w, h) = (w.min(tw - x), h.min(th - y));
                        if w == 0 || h == 0 {
                            continue;
                        }
                        pass.set_scissor_rect(x, y, w, h);
                        true
                    }
                    None => false,
                };
                pass.set_bind_group(0, &l.bind_group, &[]);
                let (tri, line, quad) = match d.stencil {
                    Stencil::Off => (&self.off.tri, &self.off.line, &self.off.quad),
                    Stencil::Inside => (&self.inside.tri, &self.inside.line, &self.inside.quad),
                    Stencil::Mask => (&self.mask, &self.mask, &self.mask),
                };
                draw_layer(&mut pass, l, [tri, line, quad], d.stencil == Stencil::Mask);
                if scissored {
                    pass.set_scissor_rect(0, 0, tw, th);
                }
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        if let Some((texture, suboptimal)) = screen {
            self.present(texture, suboptimal);
        }
        let t2 = clock();
        scene.stats.upload_ms = t1 - t0;
        scene.stats.encode_ms = t2 - t1;
        scene.stats.upload_bytes = bytes;
        Ok(Presented::Frame)
    }
}

/// The multisample colour target (when `samples > 1`) and the stencil target of a picture.
fn attachments(device: &wgpu::Device, color: wgpu::TextureFormat, size: (u32, u32), samples: u32) -> Attachments {
    let extent = wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 };
    let tex = |label: &str, format: wgpu::TextureFormat| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    };
    let msaa = (samples > 1).then(|| tex("bidcad_msaa", color));
    Attachments { size, msaa, stencil: tex("bidcad_stencil", STENCIL_FORMAT) }
}

impl Compose {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Compose {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bidcad_compose"),
            source: wgpu::ShaderSource::Wgsl(COMPOSE_SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bidcad_compose"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bidcad_compose"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bidcad_compose"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_compose"), buffers: &[], compilation_options: Default::default() },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_compose"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        Compose { pipeline, layout }
    }
}

/// Put `data` into a stream's buffers: a dynamic stream rewrites its buffer while the data fits
/// (no allocation per frame), anything else gets new buffers of at most `chunk` elements.
fn write_stream(device: &wgpu::Device, queue: &wgpu::Queue, batches: &mut Vec<Batch>, data: &[u8], stride: usize, chunk: usize, dynamic: bool) {
    let count = |n: usize| u32::try_from(n / stride).unwrap_or(u32::MAX);
    if data.is_empty() {
        if dynamic {
            batches.truncate(1);
            for b in batches.iter_mut() {
                b.count = 0;
            }
        } else {
            batches.clear();
        }
        return;
    }
    let chunk_bytes = chunk.saturating_mul(stride);
    if dynamic && data.len() <= chunk_bytes {
        if let [b] = batches.as_mut_slice()
            && data.len() as u64 <= b.capacity
        {
            queue.write_buffer(&b.buffer, 0, data);
            b.count = count(data.len());
            return;
        }
        // Grow to the next power of two (at least 64 KiB), within one chunk.
        let cap = (data.len().max(64 << 10)).checked_next_power_of_two().unwrap_or(chunk_bytes).min(chunk_bytes.max(data.len()));
        let cap = (cap as u64).div_ceil(4) * 4;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bidcad_dynamic"),
            size: cap,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, data);
        batches.clear();
        batches.push(Batch { buffer, count: count(data.len()), capacity: cap });
        return;
    }
    batches.clear();
    for c in data.chunks(chunk_bytes.max(stride)) {
        if c.len() < stride {
            continue;
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("bidcad_mesh"),
            contents: c,
            usage: wgpu::BufferUsages::VERTEX,
        });
        batches.push(Batch { buffer, count: count(c.len()), capacity: c.len() as u64 });
    }
}

/// Draw one layer: per draw-order group fills, then lines, then wide lines.
fn draw_layer(pass: &mut wgpu::RenderPass<'_>, l: &Layer, pipelines: [&wgpu::RenderPipeline; 3], mask: bool) {
    let [tris_c, lines_c, quads_c] = [&l.counts[1], &l.counts[0], &l.counts[2]];
    let total = |c: &[u32]| c.iter().map(|&n| n as usize).sum::<usize>();
    // A stencil mask draws only its triangles.
    let all = [total(tris_c), if mask { 0 } else { total(lines_c) }, if mask { 0 } else { total(quads_c) }];
    let mut from = [0usize; 3];
    let streams: [(&[Batch], &[u32]); 3] = [(&l.tris, tris_c), (&l.lines, lines_c), (&l.quads, quads_c)];
    for to in l.breaks.iter().copied().chain(std::iter::once(all)) {
        for (k, (batches, counts)) in streams.iter().enumerate() {
            let (Some(&f), Some(&t), Some(p)) = (from.get(k), to.get(k), pipelines.get(k)) else { continue };
            let t = t.min(all.get(k).copied().unwrap_or(0));
            if f >= t {
                continue;
            }
            pass.set_pipeline(p);
            for_each_batch_range(counts, f..t, |j, r| {
                if let Some(b) = batches.get(j) {
                    pass.set_vertex_buffer(0, b.buffer.slice(..));
                    // Wide lines are instanced: six vertices per instance.
                    if k == 2 { pass.draw(0..6, r) } else { pass.draw(r, 0..1) }
                }
            });
        }
        from = to;
    }
}
