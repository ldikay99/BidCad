//! The GPU half of the 3D view: pipelines, buffers kept per mesh, textures, and the passes of a
//! frame (sun shadows, contact darkening, the model, the highlight outline).
//!
//! Stays inside the WebGL2 limits: vertex, index and uniform buffers and sampled textures only,
//! no base vertex, one sample in every texture that is read. Depth is reversed (1 near, 0 far) in
//! a float buffer; WebGL2 rounds it to steps of 2^-24, so the near plane is as far out as it can
//! be ([`View3d::clearance`]).

use std::cell::LazyCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use bidcad_engine::doc::{Material3d, Pattern3d};
use bidcad_engine::geom::{Vec2, Vec3};
use bidcad_scene::SceneMesh;
use wgpu::util::DeviceExt;

use super::lists::{Casters, Draw, Lists, Sun};
use super::living;
use super::pages::{Pages, Place};
use super::{Picture3d, Stats3d, Style3d, View3d, coverage, pattern_key};
use crate::theme::Rgba;

/// The WGSL module (the same text the shader-validation test checks).
pub const SHADER: &str = include_str!("view3d.wgsl");

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const DATA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Side of the sun shadow map.
const SUN_SIDE: u32 = 2048;
/// Side of the map of what stands under a roof.
const ROOF_SIDE: u32 = 1024;
/// Most vertex data uploaded in one frame, and the time it may take, ms.
const UPLOAD_BUDGET: u64 = 24 << 20;
const UPLOAD_MS: f64 = 12.0;
/// While meshes arrive the shadows follow this often, ms.
const SHADOW_MS: f64 = 200.0;
/// Programs made in one frame, of those that every picture needs.
const PIPES_A_FRAME: usize = 2;
/// Images kept for materials that are not in the scene now (undo, another tab).
const SPARE_TEXTURES: usize = 12;
pub(super) const VERTEX: u64 = 24;
const EDGE_VERTEX: u64 = 24;
const GROUND_VERTEX: u64 = 12;
const INSTANCE: u64 = 56;
/// Bytes of [`Frame`] in the shader: 40 vectors.
pub(super) const FRAME: usize = 44 * 16;
/// The ground is lost in the haze at least this far from the model, metres.
const HAZE: f64 = 320.0;
/// How far below the ground level the ground is drawn, so floors at that level win.
const GROUND_DROP: f64 = 0.02;

/// Where a frame goes.
pub(crate) struct Target<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// Identifies the device; resources of another one are made again.
    pub id: u64,
    pub format: wgpu::TextureFormat,
    pub samples: u32,
    pub size: (u32, u32),
    pub view: &'a wgpu::TextureView,
    /// Drawn into and resolved to `view` when multisampling.
    pub msaa: Option<&'a wgpu::TextureView>,
    /// Draws the marks over the model ([`crate::Gpu::encode_over`]).
    pub over: Option<(&'a crate::Gpu, Option<crate::Part>)>,
}

/// Triangles that know how far the outer edges are ([`living::worn`]).
struct WornGpu {
    corners: wgpu::Buffer,
    runs: Vec<living::Run>,
}

struct EdgesGpu {
    corners: wgpu::Buffer,
    count: u32,
}

/// Things kept per shared mesh: made once, dropped when no scene mesh needs them.
pub(super) struct MeshStore<T> {
    items: HashMap<usize, (Arc<SceneMesh>, Option<T>)>,
}

impl<T> MeshStore<T> {
    pub fn new() -> Self {
        MeshStore { items: HashMap::new() }
    }

    /// Whether all of `meshes` are here.
    pub fn has_all<'a>(&self, mut meshes: impl Iterator<Item = &'a Arc<SceneMesh>>) -> bool {
        meshes.all(|m| self.items.contains_key(&(Arc::as_ptr(m) as usize)))
    }

    /// Keep exactly `meshes`: `make` (which returns the item and its bytes) runs for new ones in
    /// their order, as long as `more` (which gets the bytes so far) agrees. Returns how many were made, their bytes, how many wait
    /// and how many could not be made.
    pub fn sync<'a>(
        &mut self,
        meshes: impl Iterator<Item = &'a Arc<SceneMesh>>,
        more: impl Fn(u64) -> bool,
        mut make: impl FnMut(&SceneMesh) -> (Option<T>, u64),
    ) -> (u32, u64, u32, u32) {
        let mut old = std::mem::take(&mut self.items);
        let (mut made, mut bytes, mut waiting, mut failed) = (0, 0u64, 0, 0);
        for m in meshes {
            let key = Arc::as_ptr(m) as usize;
            let item = match old.remove(&key) {
                Some(i) => i,
                None if !more(bytes) => {
                    waiting += 1;
                    continue;
                }
                None => {
                    let (item, b) = make(m);
                    bytes += b;
                    made += 1;
                    (Arc::clone(m), item)
                }
            };
            failed += u32::from(item.1.is_none());
            self.items.insert(key, item);
        }
        (made, bytes, waiting, failed)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn get(&self, m: &Arc<SceneMesh>) -> Option<&T> {
        self.items.get(&(Arc::as_ptr(m) as usize))?.1.as_ref()
    }
}

/// Made when something is first drawn with it: the browser compiles its program then, which can take
/// tens of milliseconds.
type Pipe = LazyCell<wgpu::RenderPipeline, Box<dyn FnOnce() -> wgpu::RenderPipeline>>;

struct Pipes {
    back: Pipe,
    mesh: Pipe,
    clear: Pipe,
    /// Materials with layers and the like; the same see-through; and along worn edges.
    living: Pipe,
    living_clear: Pipe,
    worn: Pipe,
    cap: Pipe,
    ground: Pipe,
    grid: Pipe,
    edge: Pipe,
    /// Faces without lights, images or shadows; the same see-through; and only their depth.
    plain: Pipe,
    plain_clear: Pipe,
    hide: Pipe,
    /// Edges behind something.
    faint: Pipe,
    sun: Pipe,
    roof: Pipe,
    pre: Pipe,
    pre_ground: Pipe,
    ao: Pipe,
    blur: Pipe,
    mask: Pipe,
    outline: Pipe,
    picture: Pipe,
}

/// Textures of the target's size.
struct Sized {
    size: (u32, u32),
    depth: wgpu::TextureView,
    pre: wgpu::TextureView,
    pre_depth: wgpu::TextureView,
    ao_raw: wgpu::TextureView,
    ao: wgpu::TextureView,
    mask: wgpu::TextureView,
    g_ao: wgpu::BindGroup,
    g_blur: wgpu::BindGroup,
    g_main: wgpu::BindGroup,
    g_outline: wgpu::BindGroup,
}

/// The images of one pattern.
struct Images {
    color: wgpu::TextureView,
    bump: wgpu::TextureView,
    size: [f32; 2],
    /// Pixels across.
    side: u32,
    /// The last [`Resources::turn`] a scene used them.
    used: u64,
}

pub(super) struct Resources {
    id: u64,
    format: wgpu::TextureFormat,
    samples: u32,
    frame: wgpu::Buffer,
    g_frame: wgpu::BindGroup,
    l_image: wgpu::BindGroupLayout,
    l_material: wgpu::BindGroupLayout,
    l_living: wgpu::BindGroupLayout,
    pipes: Pipes,
    /// How many of those that every picture needs are made.
    warm: usize,
    sun_map: wgpu::TextureView,
    /// What the shadow map holds: the sun and the area, then the casters.
    sun_key: Option<([i64; 7], u64)>,
    /// When it was drawn, and whether meshes have come since.
    sun_at: f64,
    sun_old: bool,
    /// The model from above: what it was drawn for, as the shadow map.
    roof_map: wgpu::TextureView,
    roof_key: Option<([i64; 5], u64)>,
    roof_at: f64,
    roof_old: bool,
    /// The sky, and the light it was written for.
    sky: wgpu::Texture,
    sky_view: wgpu::TextureView,
    sky_gen: u64,
    compare: wgpu::Sampler,
    linear: wgpu::Sampler,
    repeat: wgpu::Sampler,
    white: wgpu::TextureView,
    g_plain: wgpu::BindGroup,
    /// The picture shown in place of the model, and which one it is.
    picture: Option<(u64, wgpu::BindGroup)>,
    sized: Option<Sized>,
    meshes: MeshStore<Place>,
    pub(super) pages: Pages,
    /// Made when a style shows them.
    edges: MeshStore<EdgesGpu>,
    /// For the materials that need them, by [`Self::worn_of`].
    worn: MeshStore<WornGpu>,
    worn_of: Vec<bool>,
    /// Which materials are living.
    living: Vec<bool>,
    /// Two triangles per edge, for the mesh with the most edges.
    quads: (wgpu::Buffer, u32),
    instances: (wgpu::Buffer, u64),
    nodes_gen: u64,
    textures: HashMap<u64, Images>,
    /// Counts the changes of the materials.
    turn: u64,
    /// One per scene material, then the plain one, then the ground's.
    materials: Vec<wgpu::BindGroup>,
    materials_gen: u64,
    ground: Plate,
}

/// The ground without its openings, and what it was made for.
struct Plate {
    buffer: wgpu::Buffer,
    corners: u32,
    of: Option<(u64, Vec3)>,
}

/// The ground as triangles for `vs_ground`: a square as large as the ground reaches, without the
/// openings (metres; `origin` is where the view counts from).
pub(super) fn ground_bytes(openings: &[Vec<Vec2>], origin: Vec2) -> Vec<u8> {
    let far = [[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0]];
    let mut out = Vec::new();
    let mut tri = |t: [[f32; 3]; 3]| t.iter().for_each(|p| put(&mut out, p));
    let mut box_ = None;
    for p in openings.iter().flatten().filter(|p| p.is_finite()) {
        let (lo, hi) = box_.unwrap_or((*p, *p));
        box_ = Some((Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y))));
    }
    let [a, b, c, d] = far;
    let Some((lo, hi)) = box_ else {
        tri([a, b, c]);
        tri([a, c, d]);
        return out;
    };
    let (lo, hi) = (lo - Vec2::new(0.5, 0.5), hi + Vec2::new(0.5, 0.5));
    let near = |p: Vec2| [(p.x - origin.x) as f32, (p.y - origin.y) as f32, 0.0];
    let (points, tris) = bidcad_scene::ground::plate(openings, lo, hi);
    for t in tris {
        if let [Some(a), Some(b), Some(c)] = t.map(|i| points.get(i as usize).copied()) {
            tri([near(a), near(b), near(c)]);
        }
    }
    // From the box around the openings to where the ground ends.
    let [e, f, g, h] = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)].map(near);
    for (a, b, f, e) in [(a, b, f, e), (b, c, g, f), (c, d, h, g), (d, a, e, h)] {
        tri([a, b, f]);
        tri([a, f, e]);
    }
    out
}

fn put(out: &mut Vec<u8>, v: &[f32]) {
    v.iter().for_each(|f| out.extend_from_slice(&f.to_le_bytes()));
}

fn v4(v: Vec3, w: f64) -> [f32; 4] {
    [v.x as f32, v.y as f32, v.z as f32, w as f32]
}

fn srgb(c: Rgba, w: f32) -> [f32; 4] {
    [f32::from(c.0) / 255.0, f32::from(c.1) / 255.0, f32::from(c.2) / 255.0, w]
}

fn linear(c: [f32; 3]) -> [f32; 3] {
    c.map(|v| {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    })
}

/// A unit normal folded onto a square, two signed 16-bit values.
fn oct(n: [f32; 3]) -> [u8; 4] {
    let l = n[0].abs() + n[1].abs() + n[2].abs();
    let (mut x, mut y) = if l.is_finite() && l > 0.0 { (n[0] / l, n[1] / l) } else { (0.0, 0.0) };
    if n[2] < 0.0 {
        let s = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
        (x, y) = ((1.0 - y.abs()) * s(x), (1.0 - x.abs()) * s(y));
    }
    let [a, b] = [x, y].map(|v| ((v * 32767.0).round() as i16).to_le_bytes());
    [a[0], a[1], b[0], b[1]]
}

/// Vertex and index bytes of a mesh whose first vertex gets the number `base`. Missing or broken
/// values become harmless ones.
pub(super) fn mesh_bytes(m: &SceneMesh, base: u32) -> [Vec<u8>; 2] {
    let fin = |v: f32| if v.is_finite() { v } else { 0.0 };
    let mut v = Vec::with_capacity(m.positions.len() * VERTEX as usize);
    for (i, p) in m.positions.iter().enumerate() {
        put(&mut v, &p.map(fin));
        v.extend_from_slice(&oct(m.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0])));
        put(&mut v, &m.uvs.get(i).copied().unwrap_or_default().map(fin));
    }
    let n = m.positions.len();
    [v, m.indices.iter().flat_map(|&i| (base + if (i as usize) < n { i } else { 0 }).to_le_bytes()).collect()]
}

/// Four corners for every edge of a mesh.
pub(super) fn edge_bytes(m: &SceneMesh) -> Vec<u8> {
    let mut e = Vec::with_capacity(m.edges.len() * 4 * EDGE_VERTEX as usize);
    for [a, b] in m.edges.iter().filter(|e| e.iter().flatten().all(|v| v.is_finite())) {
        for (p, q) in [(a, b), (a, b), (b, a), (b, a)] {
            put(&mut e, p);
            put(&mut e, q);
        }
    }
    e
}

fn texture(device: &wgpu::Device, size: (u32, u32), format: wgpu::TextureFormat, samples: u32) -> wgpu::TextureView {
    let read = if samples == 1 { wgpu::TextureUsages::TEXTURE_BINDING } else { wgpu::TextureUsages::empty() };
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("view3d_target"),
            size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | read,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// An image with its smaller versions, four bytes per pixel.
fn image(t: &Target<'_>, size: (u32, u32), mut data: Vec<u8>, format: wgpu::TextureFormat) -> wgpu::TextureView {
    let levels = size.0.max(size.1).max(1).ilog2() + 1;
    let texture = t.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("view3d_image"),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let (mut w, mut h) = size;
    for mip_level in 0..levels {
        t.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let at = |x: u32, y: u32, c: usize| u32::from(data.get(((y.min(h - 1) * w + x.min(w - 1)) as usize) * 4 + c).copied().unwrap_or(0));
        let mut next = Vec::with_capacity((nw * nh * 4) as usize);
        for y in 0..nh {
            for x in 0..nw {
                next.extend((0..4).map(|c| {
                    ((at(2 * x, 2 * y, c) + at(2 * x + 1, 2 * y, c) + at(2 * x, 2 * y + 1, c) + at(2 * x + 1, 2 * y + 1, c) + 2) / 4) as u8
                }));
            }
        }
        (data, w, h) = (next, nw, nh);
    }
    texture.create_view(&Default::default())
}

fn buffer(device: &wgpu::Device, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("view3d"),
        size: size.max(16),
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn color_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: Option<(&wgpu::TextureView, Option<&wgpu::TextureView>, wgpu::LoadOp<wgpu::Color>)>,
    depth: Option<(&wgpu::TextureView, f32, bool)>,
) -> wgpu::RenderPass<'e> {
    let color = view.map(|(view, resolve_target, load)| wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target,
        ops: wgpu::Operations { load, store: if resolve_target.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store } },
    });
    let colors = [color];
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("view3d"),
        color_attachments: if colors[0].is_some() { &colors } else { &[] },
        depth_stencil_attachment: depth.map(|(view, clear, keep)| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(clear),
                store: if keep { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

/// The rows of the matrix from positions relative to `sun.center - origin` to the shadow map.
fn sun_rows(sun: &Sun, origin: Vec3) -> [[f32; 4]; 3] {
    let x = if sun.dir.z.abs() > 0.999 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::Z.cross(sun.dir).normalized() };
    let y = sun.dir.cross(x);
    // Whole texels: the shadow edges stay put when the covered area moves.
    let texel = 2.0 * sun.radius / f64::from(SUN_SIDE);
    let c = sun.center;
    let (cx, cy) = ((c.dot(x) / texel).round() * texel, (c.dot(y) / texel).round() * texel);
    let (k, d) = (1.0 / sun.radius, 0.5 / sun.reach);
    [v4(x * k, (origin.dot(x) - cx) * k), v4(y * k, (origin.dot(y) - cy) * k), v4(-sun.dir * d, 0.5 - (origin - c).dot(sun.dir) * d)]
}

/// Metres across of a pixel of the shadow map.
pub(super) fn sun_texel(s: &Sun) -> f64 {
    2.0 * s.radius / f64::from(SUN_SIDE)
}

/// The ground surface is drawn (seen from below it would only be in the way).
fn ground_shown(v: &View3d) -> bool {
    let set = &v.scene.settings;
    v.style.lit() && v.options.ground && set.ground && v.camera.eye().z > set.ground_level
}

/// The uniform the whole frame shares.
pub(super) fn frame_bytes(v: &View3d, size: (u32, u32), linear_out: bool, sun: Option<&Sun>, shadows: bool) -> Vec<u8> {
    let c = &v.camera;
    let (pose, b, eye) = (c.pose(), c.basis(), c.eye());
    let (tx, ty) = c.half_tangents();
    let (lo, hi) = v.bounds.unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let set = &v.scene.settings;
    let level = if set.ground_level.is_finite() { set.ground_level } else { 0.0 };
    let radius = ((hi - lo).len() / 2.0).max(5.0);
    let ground_radius = (radius * 4.0).max((pose.distance * 3.0).min(radius * 40.0));
    let (mut near, mut far) = c.clip_range(lo, hi);
    let (hx, hy) = (tx * pose.distance, ty * pose.distance);
    let mut out = Vec::with_capacity(FRAME);
    if pose.parallel {
        // Room for the ground, which reaches farther than the scene.
        let reach = if v.style.real() { ground_radius.max(radius * 72.0).max(HAZE * 12.0) } else { ground_radius };
        (near, far) = (near - reach, far + reach);
        put(&mut out, &v4(b.right * (1.0 / hx), 0.0));
        put(&mut out, &v4(b.up * (1.0 / hy), 0.0));
        put(&mut out, &v4(b.forward * (-1.0 / (far - near)), far / (far - near)));
        put(&mut out, &[0.0, 0.0, 0.0, 1.0]);
    } else {
        near = v.clearance().map_or(near, |d| near.max(c.nearest(d)));
        if v.options.grid || ground_shown(v) {
            near = near.min(c.ground_near(level));
        }
        #[cfg(test)]
        {
            near *= v.shake.0;
        }
        // Reversed depth without a far plane.
        put(&mut out, &v4(b.right * (1.0 / tx), 0.0));
        put(&mut out, &v4(b.up * (1.0 / ty), 0.0));
        put(&mut out, &[0.0, 0.0, 0.0, near as f32]);
        put(&mut out, &v4(b.forward, 0.0));
    }
    let rows = sun.map_or([[0.0; 4]; 3], |s| sun_rows(s, v.origin));
    rows.iter().for_each(|r| put(&mut out, r));
    put(&mut out, &v4(eye - v.origin, f64::from(u8::from(!pose.parallel))));
    put(&mut out, &v4(b.right, if pose.parallel { hx } else { tx }));
    put(&mut out, &v4(b.up, if pose.parallel { hy } else { ty }));
    put(&mut out, &v4(b.forward, if pose.parallel { near } else { 0.0 }));
    let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    put(&mut out, &[w, h, 1.0 / w, 1.0 / h]);
    let light = v.light();
    let rgb = |c: [f32; 3], w: f32| [c[0], c[1], c[2], w];
    // The sun of the settings as the path tracer has it; a sun placed as a light is warm when low.
    let direct = sun.map_or([0.0; 3], |s| {
        light.sun.unwrap_or_else(|| {
            let high = (s.dir.z / 0.5).clamp(0.0, 1.0) as f32;
            [1.0, 0.72 + 0.23 * high, 0.45 + 0.42 * high].map(|c| c * s.strength.min(100.0) as f32 / std::f32::consts::PI)
        })
    });
    put(&mut out, &v4(sun.map_or(Vec3::Z, |s| s.dir), f64::from(u8::from(shadows))));
    put(&mut out, &rgb(direct, if v.options.contact_shading { 1.0 } else { 0.0 }));
    light.around.iter().for_each(|c| put(&mut out, &rgb(*c, 0.0)));
    put(&mut out, &rgb(light.ground, sun.map_or(0.0, |s| (2.0 * s.radius / f64::from(SUN_SIDE)) as f32)));
    let stops = (set.exposure + f64::from(v.options.exposure)).clamp(-10.0, 10.0);
    let [exposure, rooms, open] = light.exposure(v.adapted);
    put(&mut out, &rgb(light.room, exposure * 2f64.powf(if stops.is_finite() { stops } else { 0.0 }) as f32));
    let roofs = v.roofs().unwrap_or_default();
    let on = f32::from(u8::from(v.style.lit() && roofs.half > 0.0));
    let (over, per) = (roofs.center - v.origin.xy(), 1.0 / roofs.half.max(1e-3));
    put(&mut out, &[over.x as f32, over.y as f32, per as f32, on]);
    put(&mut out, &[(roofs.top - v.origin.z) as f32, (1.0 / roofs.depth.max(1e-3)) as f32, rooms, open]);
    let real = f32::from(u8::from(v.style.real()));
    put(&mut out, &[light.side[0], light.side[1], (radius * 6.0).max(HAZE) as f32, real]);
    let look = &v.look;
    put(&mut out, &srgb(look.top, 0.0));
    put(&mut out, &srgb(look.bottom, 0.0));
    put(&mut out, &srgb(look.ink, f32::from(u8::from(v.options.grid))));
    [look.cut, look.selection, look.hover].iter().for_each(|c| put(&mut out, &srgb(*c, 0.0)));
    // A grid cell is 0.1, 1, 10... metres, about a fortieth of the view.
    let cell = 10f64.powf((pose.distance / 40.0).max(0.02).log10().ceil());
    put(&mut out, &[(level - GROUND_DROP - v.origin.z) as f32, ground_radius as f32, cell as f32, f32::from(u8::from(ground_shown(v)))]);
    let mid = (lo + hi) * 0.5 - v.origin;
    put(&mut out, &[mid.x as f32, mid.y as f32, -v.origin.x as f32, -v.origin.y as f32]);
    let dpr = c.canvas().dpr as f32;
    let width = if v.options.edge_width.is_finite() { v.options.edge_width.clamp(0.25, 16.0) } else { 1.0 };
    put(&mut out, &[v.style.code(), width * dpr / 2.0, 0.002, f32::from(u8::from(linear_out))]);
    put(&mut out, &[v.planes.len().min(8) as f32, 2.0 * dpr, 0.0, 0.0]);
    for i in 0..8 {
        let p = v.planes.get(i).map_or([0.0; 4], |(n, d)| v4(*n, d + n.dot(v.origin)));
        put(&mut out, &p);
    }
    let [x, y, z] = bidcad_scene::layer::world(&v.scene, [v.origin.x, v.origin.y, v.origin.z]);
    put(&mut out, &[x, y, z, v.time as f32]);
    out
}

impl Resources {
    pub fn fits(&self, t: &Target<'_>) -> bool {
        self.id == t.id && self.format == t.format && self.samples == t.samples
    }

    /// Pixels across of a pattern's images, if they are here.
    pub fn texture_side(&self, key: u64) -> Option<u32> {
        self.textures.get(&key).map(|t| t.side)
    }

    pub fn new(t: &Target<'_>) -> Resources {
        use wgpu::{BufferUsages, ShaderStages};
        let device = t.device;
        let module =
            device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("view3d"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let sampled = |sample_type| wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let float = sampled(wgpu::TextureSampleType::Float { filterable: true });
        let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let layout = |kinds: &[wgpu::BindingType]| {
            let entries: Vec<_> = (0..)
                .zip(kinds)
                .map(|(binding, &ty)| wgpu::BindGroupLayoutEntry { binding, visibility: ShaderStages::VERTEX_FRAGMENT, ty, count: None })
                .collect();
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("view3d"), entries: &entries })
        };
        let l_frame = layout(&[uniform]);
        let comparing = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison);
        let l_image =
            layout(&[sampled(wgpu::TextureSampleType::Depth), comparing, float, float, filtering, sampled(wgpu::TextureSampleType::Depth), float]);
        let l_material = layout(&[uniform, float, float, filtering]);
        let l_living = layout(&[uniform, float, float, filtering, uniform]);
        let full = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d"),
            bind_group_layouts: &[Some(&l_frame), Some(&l_image), Some(&l_material)],
            immediate_size: 0,
        });
        let whole = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d_living"),
            bind_group_layouts: &[Some(&l_frame), Some(&l_image), Some(&l_living)],
            immediate_size: 0,
        });
        let small = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d_small"),
            bind_group_layouts: &[Some(&l_frame)],
            immediate_size: 0,
        });

        const V: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm16x2, 2 => Float32x2];
        const E: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        const G: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];
        const I: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Unorm8x4, 7 => Uint32];
        let inst = || Some(wgpu::VertexBufferLayout { array_stride: INSTANCE, step_mode: wgpu::VertexStepMode::Instance, attributes: &I });
        let mesh = [Some(wgpu::VertexBufferLayout { array_stride: VERTEX, step_mode: wgpu::VertexStepMode::Vertex, attributes: &V }), inst()];
        const W: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm16x2, 2 => Float32x2, 8 => Float32x4];
        let worn =
            [Some(wgpu::VertexBufferLayout { array_stride: living::WORN_VERTEX, step_mode: wgpu::VertexStepMode::Vertex, attributes: &W }), inst()];
        let plate = [Some(wgpu::VertexBufferLayout { array_stride: GROUND_VERTEX, step_mode: wgpu::VertexStepMode::Vertex, attributes: &G })];
        let edge = [Some(wgpu::VertexBufferLayout { array_stride: EDGE_VERTEX, step_mode: wgpu::VertexStepMode::Vertex, attributes: &E }), inst()];
        use wgpu::CompareFunction::{Always, GreaterEqual, Less};
        // Depth test and depth write; none for a pass without a depth buffer.
        type DepthUse = Option<(wgpu::CompareFunction, bool)>;
        // A program of its own, made when the first living material is drawn.
        let of = device.clone();
        let layered = Rc::new(LazyCell::new(move || {
            of.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("view3d_living"),
                source: wgpu::ShaderSource::Wgsl(living::shader().into()),
            })
        }));
        let pipe = |vs: &'static str,
                    fs: &'static str,
                    buffers: &[Option<wgpu::VertexBufferLayout<'static>>],
                    format: Option<wgpu::TextureFormat>,
                    depth: DepthUse,
                    blend: bool|
         -> Pipe {
            let layout = match fs {
                "fs_sun" | "fs_pre" | "fs_mask" | "fs_cap" | "fs_plain" | "fs_hide" => &small,
                "fs_living" => &whole,
                _ => &full,
            }
            .clone();
            let (device, module, buffers, samples) = (device.clone(), module.clone(), buffers.to_vec(), t.samples);
            let layered = layered.clone();
            LazyCell::new(Box::new(move || {
                let module: &wgpu::ShaderModule = if fs == "fs_living" { &layered } else { &module };
                // Drawn into the target itself, with its samples.
                let main = matches!(
                    fs,
                    "fs_back" | "fs_mesh" | "fs_living" | "fs_cap" | "fs_ground" | "fs_edge" | "fs_plain" | "fs_hide" | "fs_faint" | "fs_picture"
                );
                let shadow = format.is_none();
                let targets = [Some(wgpu::ColorTargetState {
                    format: format.unwrap_or(DATA),
                    blend: blend.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: if fs == "fs_hide" { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::ALL },
                })];
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(fs),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState { module, entry_point: Some(vs), buffers: &buffers, compilation_options: Default::default() },
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: depth.map(|(compare, write)| wgpu::DepthStencilState {
                        format: DEPTH,
                        depth_write_enabled: Some(write),
                        depth_compare: Some(compare),
                        stencil: Default::default(),
                        bias: match fs {
                            "fs_sun" => wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
                            // Nearer, to win over a neighbour's face in the same plane.
                            "fs_cap" => wgpu::DepthBiasState { constant: 32, slope_scale: 1.0, clamp: 0.0 },
                            _ => Default::default(),
                        },
                    }),
                    multisample: wgpu::MultisampleState { count: if main { samples } else { 1 }, ..Default::default() },
                    fragment: Some(wgpu::FragmentState {
                        module,
                        entry_point: Some(fs),
                        targets: if shadow { &[] } else { &targets },
                        compilation_options: Default::default(),
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            }))
        };
        let out = Some(t.format);
        let pipes = Pipes {
            back: pipe("vs_full", "fs_back", &[], out, Some((Always, false)), false),
            mesh: pipe("vs_mesh", "fs_mesh", &mesh, out, Some((GreaterEqual, true)), false),
            clear: pipe("vs_mesh", "fs_mesh", &mesh, out, Some((GreaterEqual, false)), true),
            living: pipe("vs_living", "fs_living", &mesh, out, Some((GreaterEqual, true)), false),
            living_clear: pipe("vs_living", "fs_living", &mesh, out, Some((GreaterEqual, false)), true),
            worn: pipe("vs_worn", "fs_living", &worn, out, Some((GreaterEqual, true)), false),
            cap: pipe("vs_mesh", "fs_cap", &mesh, out, Some((GreaterEqual, true)), false),
            ground: pipe("vs_ground", "fs_ground", &plate, out, Some((GreaterEqual, true)), true),
            grid: pipe("vs_ground", "fs_ground", &plate, out, Some((GreaterEqual, false)), true),
            edge: pipe("vs_edge", "fs_edge", &edge, out, Some((GreaterEqual, false)), true),
            plain: pipe("vs_mesh", "fs_plain", &mesh, out, Some((GreaterEqual, true)), false),
            plain_clear: pipe("vs_mesh", "fs_plain", &mesh, out, Some((GreaterEqual, false)), true),
            hide: pipe("vs_mesh", "fs_hide", &mesh, out, Some((GreaterEqual, true)), false),
            faint: pipe("vs_edge", "fs_faint", &edge, out, Some((Less, false)), true),
            sun: pipe("vs_sun", "fs_sun", &mesh, None, Some((Less, true)), false),
            roof: pipe("vs_roof", "fs_sun", &mesh, None, Some((Less, true)), false),
            pre: pipe("vs_mesh", "fs_pre", &mesh, Some(DATA), Some((GreaterEqual, true)), false),
            pre_ground: pipe("vs_ground", "fs_pre", &plate, Some(DATA), Some((GreaterEqual, true)), false),
            ao: pipe("vs_full", "fs_ao", &[], Some(DATA), None, false),
            blur: pipe("vs_full", "fs_blur", &[], Some(DATA), None, false),
            mask: pipe("vs_mesh", "fs_mask", &mesh, Some(DATA), None, false),
            outline: pipe("vs_full", "fs_outline", &[], out, None, true),
            picture: pipe("vs_full", "fs_picture", &[], out, Some((Always, false)), false),
        };

        let frame = buffer(device, FRAME as u64, BufferUsages::UNIFORM);
        let g_frame = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view3d"),
            layout: &l_frame,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() }],
        });
        let sampler = |compare: Option<wgpu::CompareFunction>, address: wgpu::AddressMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: address,
                address_mode_v: address,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                compare,
                anisotropy_clamp: if address == wgpu::AddressMode::Repeat { 8 } else { 1 },
                ..Default::default()
            })
        };
        let clamp = wgpu::AddressMode::ClampToEdge;
        let (compare, linear, repeat) =
            (sampler(Some(wgpu::CompareFunction::LessEqual), clamp), sampler(None, clamp), sampler(None, wgpu::AddressMode::Repeat));
        let white = image(t, (1, 1), vec![255; 4], DATA);
        let sun_map = texture(device, (SUN_SIDE, SUN_SIDE), DEPTH, 1);
        let roof_map = texture(device, (ROOF_SIDE, ROOF_SIDE), DEPTH, 1);
        let (columns, rows) = bidcad_raytrace::Daylight::SIZE;
        let sky = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("view3d_sky"),
            size: wgpu::Extent3d { width: columns, height: rows, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sky_view = sky.create_view(&Default::default());
        let g_plain = images(device, &l_image, [&sun_map, &roof_map], &compare, [&white, &white], &linear, &sky_view);
        Resources {
            id: t.id,
            format: t.format,
            samples: t.samples,
            frame,
            g_frame,
            l_image,
            l_material,
            l_living,
            pipes,
            warm: 0,
            sun_map,
            sun_key: None,
            sun_at: 0.0,
            sun_old: true,
            roof_map,
            roof_key: None,
            roof_at: 0.0,
            roof_old: true,
            sky,
            sky_view,
            sky_gen: 0,
            compare,
            linear,
            repeat,
            white,
            g_plain,
            picture: None,
            sized: None,
            meshes: MeshStore::new(),
            pages: Pages::default(),
            edges: MeshStore::new(),
            worn: MeshStore::new(),
            worn_of: Vec::new(),
            living: Vec::new(),
            quads: (buffer(device, 0, BufferUsages::INDEX), 0),
            instances: (buffer(device, 0, BufferUsages::VERTEX), 0),
            nodes_gen: 0,
            textures: HashMap::new(),
            turn: 0,
            materials: Vec::new(),
            materials_gen: 0,
            ground: Plate { buffer: buffer(device, 0, BufferUsages::VERTEX), corners: 0, of: None },
        }
    }

    fn resize(&mut self, t: &Target<'_>) {
        if self.sized.as_ref().is_some_and(|s| s.size == t.size) {
            return;
        }
        let half = (t.size.0.div_ceil(2), t.size.1.div_ceil(2));
        let data = |size| texture(t.device, size, DATA, 1);
        let (pre, ao_raw, ao, mask) = (data(half), data(half), data(half), data(t.size));
        let group = |a, b| {
            let maps = [&self.sun_map, &self.roof_map];
            images(t.device, &self.l_image, maps, &self.compare, [a, b], &self.linear, &self.sky_view)
        };
        self.sized = Some(Sized {
            size: t.size,
            depth: texture(t.device, t.size, DEPTH, t.samples),
            pre_depth: texture(t.device, half, DEPTH, 1),
            g_ao: group(&pre, &self.white),
            g_blur: group(&ao_raw, &pre),
            g_main: group(&ao, &self.white),
            g_outline: group(&mask, &self.white),
            pre,
            ao_raw,
            ao,
            mask,
        });
    }

    fn write_materials(&mut self, t: &Target<'_>, v: &View3d) {
        for (key, x) in &v.textures {
            let mut color = x.color.clone();
            // Roughness travels in the colour's alpha.
            let plain = v.scene.materials.iter().find(|m| pattern_key(m) == *key).map_or(0.6, |m| m.roughness);
            for (i, p) in color.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                p[3] = x.roughness.get(i).copied().unwrap_or((plain.clamp(0.0, 1.0) * 255.0) as u8);
            }
            let base = image(t, (x.width, x.height), color, wgpu::TextureFormat::Rgba8UnormSrgb);
            let flat = || image(t, (1, 1), vec![128, 128, 255, 255], DATA);
            let bump = if x.normal.is_empty() { flat() } else { image(t, (x.width, x.height), x.normal.clone(), DATA) };
            self.textures.insert(*key, Images { color: base, bump, size: x.size, side: x.width.max(x.height), used: 0 });
        }
        let mats = &v.scene.materials;
        self.turn += 1;
        for m in mats {
            if let Some(i) = self.textures.get_mut(&pattern_key(m)) {
                i.used = self.turn;
            }
        }
        let mut spare: Vec<(u64, u64)> = self.textures.iter().filter(|(_, i)| i.used != self.turn).map(|(k, i)| (i.used, *k)).collect();
        spare.sort_unstable_by(|a, b| b.cmp(a));
        spare.iter().skip(SPARE_TEXTURES).for_each(|(_, k)| drop(self.textures.remove(k)));
        let plain = Material3d::default();
        let ground = Material3d { color: [0.42, 0.44, 0.42], roughness: 0.95, ..Material3d::default() };
        let named = &v.scene.settings.ground_material;
        let ground = mats.iter().find(|m| !named.is_empty() && m.name.eq_ignore_ascii_case(named)).unwrap_or(&ground);
        self.materials = mats
            .iter()
            .chain([&plain, ground])
            .enumerate()
            .map(|(i, m)| {
                let tex = self.textures.get(&pattern_key(m));
                let (c, e) = (linear(m.color), linear(m.emission));
                let fin = |x: f32, d: f32| if x.is_finite() { x } else { d };
                let glow = fin(m.emission_strength, 0.0).clamp(0.0, 20.0);
                let f0 = ((fin(m.ior, 1.45) - 1.0) / (fin(m.ior, 1.45) + 1.0)).powi(2).clamp(0.0, 0.3);
                let size = tex.map_or([1.0; 2], |t| t.size).map(|s| if s.is_finite() && s > 1e-4 { 1.0 / s } else { 1.0 });
                let mut b = Vec::with_capacity(64);
                put(&mut b, &[c[0], c[1], c[2], coverage(m)]);
                put(&mut b, &[e[0] * glow, e[1] * glow, e[2] * glow, fin(m.roughness, 0.6).clamp(0.0, 1.0)]);
                put(
                    &mut b,
                    &[fin(m.metallic, 0.0).clamp(0.0, 1.0), f0, fin(m.clearcoat, 0.0).clamp(0.0, 1.0), if tex.is_some() { 1.0 } else { 0.0 }],
                );
                let natural = tex.is_some() && matches!(m.pattern, Pattern3d::Grass | Pattern3d::Gravel);
                put(&mut b, &[size[0], size[1], 1.0, f32::from(u8::from(natural))]);
                let uniform = t.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("view3d_material"),
                    contents: &b,
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let view = |v| wgpu::BindingResource::TextureView(v);
                let resources = [
                    uniform.as_entire_binding(),
                    view(tex.map_or(&self.white, |t| &t.color)),
                    view(tex.map_or(&self.white, |t| &t.bump)),
                    wgpu::BindingResource::Sampler(&self.repeat),
                ];
                // The last two are drawn by programs that know no layers.
                let Some(rows) = living::bytes(m).filter(|_| i < mats.len()) else { return group(t.device, &self.l_material, resources) };
                let rows = wgpu::util::BufferInitDescriptor { label: Some("view3d_layers"), contents: &rows, usage: wgpu::BufferUsages::UNIFORM };
                let rows = t.device.create_buffer_init(&rows);
                let [a, b, c, d] = resources;
                group(t.device, &self.l_living, [a, b, c, d, rows.as_entire_binding()])
            })
            .collect();
        self.living = mats.iter().map(|m| living::bytes(m).is_some()).collect();
        let worn: Vec<bool> = mats.iter().map(living::needs_edges).collect();
        if worn != self.worn_of {
            (self.worn, self.worn_of) = (MeshStore::new(), worn);
        }
        self.materials_gen = v.materials_gen;
    }

    fn write_nodes(&mut self, t: &Target<'_>, v: &View3d) {
        let mut b = Vec::with_capacity(v.nodes.len() * INSTANCE as usize);
        for n in &v.nodes {
            let m = &n.place.m.m;
            let o = [v.origin.x, v.origin.y, v.origin.z];
            for (row, o) in m.iter().zip(o) {
                put(&mut b, &[row[0] as f32, row[1] as f32, row[2] as f32, (row[3] - o) as f32]);
            }
            b.extend_from_slice(&[n.color[0], n.color[1], n.color[2], 255]);
            b.extend_from_slice(&n.flags.to_le_bytes());
        }
        let len = b.len() as u64;
        if len > self.instances.1 {
            self.instances = (buffer(t.device, len.next_power_of_two(), wgpu::BufferUsages::VERTEX), len.next_power_of_two());
        }
        if !b.is_empty() {
            t.queue.write_buffer(&self.instances.0, 0, &b);
        }
        self.nodes_gen = v.nodes_gen;
    }

    fn upload_meshes(&mut self, t: &Target<'_>, v: &View3d, stats: &mut Stats3d) {
        let max = t.device.limits().max_buffer_size;
        let used = || v.meshes.iter().filter(|m| m.count > 0);
        let mut list: Vec<(f64, &Arc<SceneMesh>)> = used().flat_map(|m| m.needed().map(|d| (0.0, d))).collect();
        if !self.meshes.has_all(list.iter().map(|m| m.1)) {
            // What is largest on the screen first.
            for (at, m) in list.iter_mut().zip(used().flat_map(|m| m.needed().map(move |_| m))) {
                let nodes = v.nodes.get(m.first as usize..(m.first + m.count) as usize).unwrap_or(&[]);
                at.0 = nodes.iter().filter(|n| n.visible).filter_map(|n| v.seen(n.center, n.radius)).fold(0.0, f64::max);
            }
            list.sort_by(|a, b| b.0.total_cmp(&a.0));
        }
        let start = (v.clock)();
        let more = |bytes: u64| bytes < UPLOAD_BUDGET && (v.clock)() - start < UPLOAD_MS;
        let (made, bytes, waiting, failed) = self.meshes.sync(list.into_iter().map(|m| m.1), more, |m| {
            // Sizes first: nothing is packed for a mesh that cannot be uploaded.
            let size = [m.positions.len() as u64 * VERTEX, m.indices.len() as u64 * 4];
            if size[0].max(size[1]) > max {
                log::warn!("3D view: a mesh of {} triangles is too large for this device", m.indices.len() / 3);
                return (None, 0);
            }
            if size[0] == 0 || size[1] == 0 {
                return (None, 0);
            }
            (Some(self.pages.add(t.device, t.queue, size, |base| mesh_bytes(m, base))), size[0] + size[1])
        });
        self.pages.flush(t.queue);
        (stats.uploaded, stats.upload_bytes, stats.waiting, stats.too_large) = (made, bytes, waiting + if v.more { 0 } else { v.unmade }, failed);
        for m in used().filter(|_| v.large) {
            let has = |n: &u8| self.meshes.get(m.copy(*n).0).is_some();
            let copies = m.details.as_ref().map_or(0, |d| d.steps().len() as u8);
            let bits = (0..=copies).filter(has).fold(0, |bits, n| bits | 1 << n);
            let new = bits & !m.ready.replace(bits) & m.thrown != 0;
            (self.sun_old, self.roof_old) = (self.sun_old | new, self.roof_old | new);
        }
        // The mesh itself only: on what is small enough for a copy no worn edge shows.
        let wanted = |i: u32| self.worn_of.get(i as usize) == Some(&true);
        let has = |m: &&Arc<SceneMesh>| v.style.lit() && self.worn_of.contains(&true) && m.parts.iter().any(|p| wanted(p.material));
        let (_, bytes, waiting, _) = self.worn.sync(used().map(|m| &m.data).filter(has), more, |m| {
            let (corners, runs) = living::worn(m, wanted);
            let contents = wgpu::util::BufferInitDescriptor { label: Some("view3d_worn"), contents: &corners, usage: wgpu::BufferUsages::VERTEX };
            let fits = !runs.is_empty() && corners.len() as u64 <= max;
            (fits.then(|| WornGpu { corners: t.device.create_buffer_init(&contents), runs }), corners.len() as u64)
        });
        stats.upload_bytes += bytes;
        stats.waiting = stats.waiting.max(waiting);
        // Edges are made for a style that shows them; those there are stay as long as their meshes.
        let shows = v.style.edges();
        let more = |bytes: u64| shows && more(bytes);
        let (made, bytes, waiting, _) = self.edges.sync(used().flat_map(|m| m.needed()).filter(|m| !m.edges.is_empty()), more, |m| {
            let edges = if m.edges.len() as u64 * 4 * EDGE_VERTEX > max { Vec::new() } else { edge_bytes(m) };
            let contents = wgpu::util::BufferInitDescriptor { label: Some("view3d_edges"), contents: &edges, usage: wgpu::BufferUsages::VERTEX };
            let count = (edges.len() as u64 / (4 * EDGE_VERTEX)) as u32;
            ((count > 0).then(|| EdgesGpu { corners: t.device.create_buffer_init(&contents), count }), edges.len() as u64)
        });
        stats.upload_bytes += bytes;
        if shows {
            stats.waiting = stats.waiting.max(waiting);
        }
        if made > 0 {
            let most = self.edges.items.values().filter_map(|m| m.1.as_ref()).map(|m| m.count).max().unwrap_or(0);
            if most > self.quads.1 {
                let ix: Vec<u8> = (0..most).flat_map(|e| [0, 1, 2, 0, 2, 3].map(|k| e * 4 + k)).flat_map(u32::to_le_bytes).collect();
                let b = buffer(t.device, ix.len() as u64, wgpu::BufferUsages::INDEX);
                t.queue.write_buffer(&b, 0, &ix);
                self.quads = (b, most);
            }
        }
    }

    /// Draw the nodes of each item; `material` binds its material first, and draws living ones with the
    /// second of these programs, or the third where the edges are known.
    fn meshes(&self, pass: &mut wgpu::RenderPass<'_>, v: &View3d, draws: &[Draw], material: Option<[&Pipe; 3]>, stats: &mut Stats3d) {
        pass.set_vertex_buffer(1, self.instances.0.slice(..));
        let (mut page, mut mat, mut on) = (None, None, 0);
        for d in draws {
            let Some(g) = v.meshes.get(d.mesh as usize).and_then(|m| self.meshes.get(m.copy(d.copy).0)) else { continue };
            let mut corners = None;
            if let Some(pipes) = material {
                let living = self.living.get(d.material as usize) == Some(&true);
                let worn = |m: &super::MeshRec| {
                    let w = self.worn.get(&m.data)?;
                    living::find(&w.runs, d.start, d.count).map(|first| (w, first))
                };
                // What is seen through is not worn: its program does not know the edges.
                let edged = living && d.copy == 0 && !std::ptr::eq(pipes[1], pipes[2]);
                corners = v.meshes.get(d.mesh as usize).filter(|_| edged).and_then(worn);
                let [plain, alive, edges] = pipes;
                let (next, pipe) = match (corners.is_some(), living) {
                    (true, _) => (2, edges),
                    (false, true) => (1, alive),
                    (false, false) => (0, plain),
                };
                if on != next {
                    pass.set_pipeline(pipe);
                    (on, mat) = (next, None);
                }
            }
            if corners.is_none() && page != Some(g.page) {
                page = Some(g.page);
                pass.set_vertex_buffer(0, g.vertices.slice(..));
                pass.set_index_buffer(g.indices.slice(..), wgpu::IndexFormat::Uint32);
            }
            if material.is_some() && mat != Some(d.material) {
                mat = Some(d.material);
                let plain = v.scene.materials.len();
                let Some(b) = self.materials.get((d.material as usize).min(plain)) else { continue };
                pass.set_bind_group(2, b, &[]);
            }
            if let Some((w, first)) = corners {
                pass.set_vertex_buffer(0, w.corners.slice(..));
                pass.draw(first..first + d.count, d.first..d.last);
                page = None;
            } else {
                pass.draw_indexed(g.first + d.start..g.first + d.start + d.count, 0, d.first..d.last);
            }
            stats.draws += 1;
            stats.triangles += u64::from(d.count / 3) * u64::from(d.last - d.first);
        }
    }

    /// Bring the picture that shows in place of the model. False without one, or when the device cannot have it.
    fn bring_picture(&mut self, t: &Target<'_>, v: &View3d) -> bool {
        let Some(p) = &v.picture else {
            self.picture = None;
            return false;
        };
        if self.picture.as_ref().is_some_and(|q| q.0 == v.picture_gen) {
            return true;
        }
        let (width, height) = p.size();
        if width.max(height) > t.device.limits().max_texture_dimension_2d {
            self.picture = None;
            return false;
        }
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = t.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("view3d_picture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DATA,
            // The browser draws its pictures into it.
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        match p {
            Picture3d::Pixels { rgba, .. } => {
                let rows = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) };
                t.queue.write_texture(texture.as_image_copy(), rgba, rows, size);
            }
            #[cfg(target_arch = "wasm32")]
            Picture3d::Bitmap(b) => t.queue.copy_external_image_to_texture(
                &wgpu::CopyExternalImageSourceInfo {
                    source: wgpu::ExternalImageSource::ImageBitmap(b.clone()),
                    origin: wgpu::Origin2d::ZERO,
                    flip_y: false,
                },
                wgpu::CopyExternalImageDestInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                    color_space: wgpu::PredefinedColorSpace::Srgb,
                    premultiplied_alpha: false,
                },
                size,
            ),
        }
        let view = texture.create_view(&Default::default());
        let maps = [&self.sun_map, &self.roof_map];
        let group = images(t.device, &self.l_image, maps, &self.compare, [&view, &self.white], &self.linear, &self.sky_view);
        self.picture = Some((v.picture_gen, group));
        true
    }

    pub fn draw(&mut self, t: &Target<'_>, v: &View3d) -> Stats3d {
        let mut stats = Stats3d::default();
        self.resize(t);
        self.upload_meshes(t, v, &mut stats);
        if self.nodes_gen != v.nodes_gen {
            self.write_nodes(t, v);
        }
        if self.materials_gen != v.materials_gen {
            self.write_materials(t, v);
        }
        let of = Some((v.materials_gen, v.origin));
        if self.ground.of != of {
            let b = ground_bytes(&v.scene.ground_openings, v.origin.xy());
            let contents = wgpu::util::BufferInitDescriptor { label: Some("view3d_ground"), contents: &b, usage: wgpu::BufferUsages::VERTEX };
            let corners = (b.len() as u64 / GROUND_VERTEX) as u32;
            self.ground = Plate { buffer: t.device.create_buffer_init(&contents), corners, of };
        }
        let warm = self.warm_up(v);
        let pictured = self.bring_picture(t, v);
        let lit = v.style.lit() && !pictured;
        let sun = if lit { v.sun() } else { None };
        let shadows = warm && v.options.shadows && sun.is_some();
        let contact = warm && lit && v.options.contact_shading;
        let filled = ground_shown(v);
        let ground_on = warm && v.bounds.is_some() && (v.options.grid || filled);
        t.queue.write_buffer(&self.frame, 0, &frame_bytes(v, t.size, t.format.is_srgb(), sun.as_ref(), shadows));
        if self.sky_gen != v.light_gen {
            let (width, height, data) = &v.light().sky;
            t.queue.write_texture(
                self.sky.as_image_copy(),
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 8), rows_per_image: Some(*height) },
                wgpu::Extent3d { width: *width, height: *height, depth_or_array_layers: 1 },
            );
            self.sky_gen = v.light_gen;
        }
        let lists = if warm { v.lists() } else { Lists::default() };
        stats.nodes = lists.nodes;
        if !warm {
            stats.waiting = stats.waiting.max(1);
        }
        let mut encoder = t.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("view3d") });

        if let Some(s) = sun.filter(|_| shadows) {
            let q = |x: f64| (x * 4096.0).round() as i64;
            let area = [q(s.dir.x), q(s.dir.y), q(s.dir.z), q(s.center.x), q(s.center.y), q(s.center.z), q(s.radius)];
            self.sun_old |= stats.uploaded > 0 && !v.large || self.sun_key.is_none_or(|k| k.1 != v.casters_gen);
            let now = (v.clock)();
            let due = stats.waiting == 0 || now - self.sun_at >= SHADOW_MS;
            if self.sun_key.is_none_or(|k| k.0 != area) || self.sun_old && due {
                (self.sun_key, self.sun_at, self.sun_old) = (Some((area, v.casters_gen)), now, false);
                stats.shadows = true;
                let mut pass = color_pass(&mut encoder, None, Some((&self.sun_map, 1.0, true)));
                pass.set_pipeline(&self.pipes.sun);
                pass.set_bind_group(0, &self.g_frame, &[]);
                self.meshes(&mut pass, v, &v.casters(Casters::Sun), None, &mut stats);
            }
        }
        if let Some(area) = v.roofs().filter(|_| warm && lit) {
            let q = |x: f64| (x * 4096.0).round() as i64;
            let key = [q(area.center.x), q(area.center.y), q(area.half), q(area.top), q(area.depth)];
            self.roof_old |= stats.uploaded > 0 && !v.large || self.roof_key.is_none_or(|k| k.1 != v.casters_gen);
            let now = (v.clock)();
            let due = stats.waiting == 0 || now - self.roof_at >= SHADOW_MS;
            if self.roof_key.is_none_or(|k| k.0 != key) || self.roof_old && due {
                (self.roof_key, self.roof_at, self.roof_old) = (Some((key, v.casters_gen)), now, false);
                let mut pass = color_pass(&mut encoder, None, Some((&self.roof_map, 1.0, true)));
                pass.set_pipeline(&self.pipes.roof);
                pass.set_bind_group(0, &self.g_frame, &[]);
                self.meshes(&mut pass, v, &v.casters(Casters::Roofs), None, &mut stats);
            }
        }
        let Some(z) = &self.sized else { return stats };
        let blank = |c: f64| wgpu::LoadOp::Clear(wgpu::Color { r: c, g: c, b: c, a: c });
        if contact {
            {
                let mut pass = color_pass(&mut encoder, Some((&z.pre, None, blank(1.0))), Some((&z.pre_depth, 0.0, false)));
                pass.set_pipeline(&self.pipes.pre);
                pass.set_bind_group(0, &self.g_frame, &[]);
                self.meshes(&mut pass, v, &v.casters(Casters::InView), None, &mut stats);
                if filled {
                    pass.set_pipeline(&self.pipes.pre_ground);
                    pass.set_vertex_buffer(0, self.ground.buffer.slice(..));
                    pass.draw(0..self.ground.corners, 0..1);
                }
            }
            for (view, group, pipe) in [(&z.ao_raw, &z.g_ao, &self.pipes.ao), (&z.ao, &z.g_blur, &self.pipes.blur)] {
                let mut pass = color_pass(&mut encoder, Some((view, None, blank(1.0))), None);
                self.full(&mut pass, pipe, group);
            }
        }
        {
            // With marks to come the multisampled picture is kept, and resolved after them.
            let resolve = t.msaa.map(|_| t.view).filter(|_| t.over.is_none());
            let mut pass = color_pass(&mut encoder, Some((t.msaa.unwrap_or(t.view), resolve, blank(0.0))), Some((&z.depth, 0.0, false)));
            if let Some((_, g)) = &self.picture {
                self.full(&mut pass, &self.pipes.picture, g);
            } else {
                self.full(&mut pass, &self.pipes.back, if contact { &z.g_main } else { &self.g_plain });
                if warm {
                    self.model(&mut pass, v, &lists, (lit, filled, ground_on), &mut stats);
                }
            }
        }
        if let Some((g, part)) = t.over {
            g.encode_over(part, &mut encoder, t.view);
        }
        if !lists.marked.is_empty() {
            {
                let mut pass = color_pass(&mut encoder, Some((&z.mask, None, blank(0.0))), None);
                pass.set_pipeline(&self.pipes.mask);
                pass.set_bind_group(0, &self.g_frame, &[]);
                self.meshes(&mut pass, v, &lists.marked, None, &mut stats);
            }
            let mut pass = color_pass(&mut encoder, Some((t.view, None, wgpu::LoadOp::Load)), None);
            self.full(&mut pass, &self.pipes.outline, &z.g_outline);
        }
        t.queue.submit(std::iter::once(encoder.finish()));
        stats
    }

    /// The model, its ground and its lines. `lit`: with the light of the scene; `filled` and `ground`: the ground
    /// hides what is under it, and shows at all.
    fn model(&self, pass: &mut wgpu::RenderPass<'_>, v: &View3d, lists: &Lists, (lit, filled, ground): (bool, bool, bool), stats: &mut Stats3d) {
        pass.set_pipeline(match v.style {
            s if s.bare() => &self.pipes.hide,
            s if s.lit() => &self.pipes.mesh,
            _ => &self.pipes.plain,
        });
        let pipes = [&self.pipes.mesh, &self.pipes.living, &self.pipes.worn];
        self.meshes(pass, v, &lists.solid, lit.then_some(pipes), stats);
        if !v.planes.is_empty() {
            pass.set_pipeline(&self.pipes.cap);
            self.meshes(pass, v, &lists.solid, None, stats);
        }
        if ground && let Some(g) = self.materials.last() {
            pass.set_bind_group(2, g, &[]);
            // The surface hides what is under it, a bare grid does not.
            pass.set_pipeline(if filled { &self.pipes.ground } else { &self.pipes.grid });
            pass.set_vertex_buffer(0, self.ground.buffer.slice(..));
            pass.draw(0..self.ground.corners, 0..1);
        }
        if v.style == Style3d::XRay {
            pass.set_pipeline(&self.pipes.plain_clear);
            self.meshes(pass, v, &lists.clear, None, stats);
        }
        let kinds = [(v.style == Style3d::Wireframe).then_some(&self.pipes.faint), Some(&self.pipes.edge)];
        for pipe in kinds.into_iter().flatten().filter(|_| !lists.edges.is_empty()) {
            pass.set_pipeline(pipe);
            pass.set_vertex_buffer(1, self.instances.0.slice(..));
            pass.set_index_buffer(self.quads.0.slice(..), wgpu::IndexFormat::Uint32);
            for d in &lists.edges {
                let Some(g) = v.meshes.get(d.mesh as usize).and_then(|m| self.edges.get(m.copy(d.copy).0)) else { continue };
                pass.set_vertex_buffer(0, g.corners.slice(..));
                pass.draw_indexed(0..g.count.min(self.quads.1) * 6, 0, d.first..d.last);
                stats.draws += 1;
            }
        }
        if v.style != Style3d::XRay && !lists.clear.is_empty() {
            pass.set_pipeline(&self.pipes.clear);
            let pipes = [&self.pipes.clear, &self.pipes.living_clear, &self.pipes.living_clear];
            self.meshes(pass, v, &lists.clear, Some(pipes), stats);
        }
    }

    /// Makes what every picture of the style is drawn with. All at once would hold up the browser for as
    /// long as half a second; on the screen it takes some frames, which show the sky. True when all is
    /// there, once and for all: what another style needs is made with its first picture.
    fn warm_up(&mut self, v: &View3d) -> bool {
        let p = &self.pipes;
        let all: &[&Pipe] = match v.style {
            s if s.lit() && self.living.contains(&true) => {
                &[&p.back, &p.mesh, &p.sun, &p.ground, &p.roof, &p.pre, &p.pre_ground, &p.ao, &p.blur, &p.living]
            }
            s if s.lit() => &[&p.back, &p.mesh, &p.sun, &p.ground, &p.roof, &p.pre, &p.pre_ground, &p.ao, &p.blur],
            s if s.bare() => &[&p.back, &p.hide, &p.edge],
            _ => &[&p.back, &p.plain, &p.edge],
        };
        // Without a clock nobody looks.
        let to = if (v.clock)() > 0.0 { self.warm.saturating_add(PIPES_A_FRAME) } else { usize::MAX };
        for pipe in all.iter().take(to).skip(self.warm) {
            LazyCell::force(pipe);
        }
        self.warm = if to >= all.len() { usize::MAX } else { to };
        self.warm == usize::MAX
    }

    /// A pass over the whole target.
    fn full(&self, pass: &mut wgpu::RenderPass<'_>, pipe: &wgpu::RenderPipeline, images: &wgpu::BindGroup) {
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &self.g_frame, &[]);
        pass.set_bind_group(1, images, &[]);
        // The plain one: the first of the scene may be a living one.
        if let Some(m) = self.materials.iter().nth_back(1) {
            pass.set_bind_group(2, m, &[]);
        }
        pass.draw(0..3, 0..1);
    }
}

fn group<const N: usize>(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, resources: [wgpu::BindingResource<'_>; N]) -> wgpu::BindGroup {
    let mut binding = 0;
    let entries = resources.map(|resource| {
        binding += 1;
        wgpu::BindGroupEntry { binding: binding - 1, resource }
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("view3d"), layout, entries: &entries })
}

fn images(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    [sun, roofs]: [&wgpu::TextureView; 2],
    compare: &wgpu::Sampler,
    [a, b]: [&wgpu::TextureView; 2],
    linear: &wgpu::Sampler,
    sky: &wgpu::TextureView,
) -> wgpu::BindGroup {
    use wgpu::BindingResource::{Sampler, TextureView};
    group(device, layout, [TextureView(sun), Sampler(compare), TextureView(a), TextureView(b), Sampler(linear), TextureView(roofs), TextureView(sky)])
}
