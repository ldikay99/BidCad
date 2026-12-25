//! The GPU half of the 3D view: pipelines, buffers kept per mesh, textures, and the passes of a
//! frame (sun shadows, contact darkening, the model, the highlight outline).
//!
//! Stays inside the WebGL2 limits: vertex, index and uniform buffers and sampled textures only,
//! no base vertex, one sample in every texture that is read. Depth is reversed (1 near, 0 far) in
//! a float buffer; WebGL2 rounds it to steps of 2^-24, so the near plane is as far out as it can
//! be ([`View3d::clearance`]).

use std::cell::{LazyCell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use bidcad_engine::doc::{Material3d, Pattern3d, Pixels3d};
use bidcad_engine::geom::{Vec2, Vec3};
use bidcad_scene::{SceneMesh, picture};
use wgpu::util::DeviceExt;

use super::cinema::Cinema;
use super::lists::{BRIDGE, Casters, Draw, Lists, Sun};
use super::living;
use super::pages::{Pages, Place};
use super::table::{ROWS, Spot, Spots, Table, tag};
use super::{Picture3d, Stats3d, Style3d, TABLED, View3d, coverage, pattern_key};
use crate::theme::Rgba;

/// The WGSL module (the same text the shader-validation test checks).
pub const SHADER: &str = include_str!("view3d.wgsl");

pub(super) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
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
pub(super) const VERTEX: u64 = 28;
const EDGE_VERTEX: u64 = 24;
const GROUND_VERTEX: u64 = 12;
/// Bytes that name an object: its number in the list of objects.
const INSTANCE: u64 = 4;
/// Bytes of [`Frame`] in the shader: 40 vectors.
pub(super) const FRAME: usize = 45 * 16;
/// The ground is lost in the haze at least this far from the model, metres.
const HAZE: f64 = 320.0;
/// How far below the ground level the ground is drawn, so floors at that level win.
const GROUND_DROP: f64 = 0.02;

/// Where a frame goes.
#[derive(Clone, Copy)]
pub(crate) struct Target<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// Identifies the device; resources of another one are made again.
    pub id: u64,
    pub format: wgpu::TextureFormat,
    pub samples: u32,
    /// Samples that a picture of light may have ([`super::cinema`]); 0: the device has none.
    pub deep: u32,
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

/// Things kept per mesh, by a number that says which: made once, dropped when nothing needs them.
pub(super) struct MeshStore<T> {
    items: HashMap<u64, Option<T>>,
}

impl<T> MeshStore<T> {
    pub fn new() -> Self {
        MeshStore { items: HashMap::new() }
    }

    /// Whether all of these are here.
    pub fn has_all(&self, mut keys: impl Iterator<Item = u64>) -> bool {
        keys.all(|k| self.items.contains_key(&k))
    }

    /// Keep exactly `meshes`, which may come more than once: `make` (which returns the item and its bytes) runs for new ones in
    /// their order, as long as `more` (which gets the bytes so far) agrees. Returns how many were made, their bytes, how many wait
    /// and how many could not be made.
    pub fn sync<'a>(
        &mut self,
        meshes: impl Iterator<Item = (u64, &'a Arc<SceneMesh>)>,
        more: impl Fn(u64) -> bool,
        mut make: impl FnMut(&SceneMesh) -> (Option<T>, u64),
    ) -> (u32, u64, u32, u32) {
        let mut old = std::mem::take(&mut self.items);
        let (mut made, mut bytes, mut waiting, mut failed) = (0, 0u64, 0, 0);
        for (key, m) in meshes {
            if self.items.contains_key(&key) {
                continue;
            }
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
                    item
                }
            };
            failed += u32::from(item.is_none());
            self.items.insert(key, item);
        }
        (made, bytes, waiting, failed)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn get(&self, key: u64) -> Option<&T> {
        self.items.get(&key)?.as_ref()
    }
}

/// Made when something is first drawn with it: the browser compiles its program then, which can take
/// tens of milliseconds.
type Pipe = LazyCell<wgpu::RenderPipeline, Box<dyn FnOnce() -> wgpu::RenderPipeline>>;

struct Pipes {
    back: Pipe,
    mesh: Pipe,
    clear: Pipe,
    /// Plain materials, each looked up.
    many: Pipe,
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
    small: Pipe,
    blur: Pipe,
    mask: Pipe,
    outline: Pipe,
    picture: Pipe,
}

/// Textures of the target's size.
struct Sized {
    size: (u32, u32),
    /// Normals and depths of that size too, where they are wanted, and the group that makes them smaller.
    whole: Option<(wgpu::TextureView, wgpu::TextureView)>,
    g_small: Option<wgpu::BindGroup>,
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
    /// Depth from -1 to 1, in steps of 2^-24.
    webgl: bool,
    frame: wgpu::Buffer,
    /// What objects are like, the materials of their parts, and what those are like.
    objects: Table,
    dresses: Table,
    looks: Table,
    l_frame: wgpu::BindGroupLayout,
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
    /// Depths of the small picture of a camera, and the sun the shadows were last drawn for.
    small: Option<((u32, u32), wgpu::TextureView)>,
    sun: Option<Sun>,
    cinema: Option<Cinema>,
    meshes: MeshStore<Place>,
    pub(super) pages: Pages,
    /// Small meshes that are there once, close together in pages of their own.
    lone: MeshStore<(Place, Spot)>,
    lone_pages: Pages,
    spots: Rc<RefCell<Spots>>,
    /// The list of objects misses some of these.
    spots_old: bool,
    /// Made when a style shows them.
    edges: MeshStore<EdgesGpu>,
    /// For the materials that need them, by [`Self::worn_of`].
    worn: MeshStore<WornGpu>,
    worn_of: Vec<bool>,
    /// Which materials are living.
    living: Vec<bool>,
    /// The pictures they show, and whether this scene still does.
    pictures: HashMap<u64, (wgpu::TextureView, bool)>,
    /// Two triangles per edge, for the mesh with the most edges.
    quads: (wgpu::Buffer, u32),
    /// The numbers from 0 on, one for each object: how many.
    instances: (wgpu::Buffer, u32),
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

pub(super) fn put(out: &mut Vec<u8>, v: &[f32]) {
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

/// Which part of a mesh each corner belongs to. One that several have in common is there once for each.
pub(super) struct Corners {
    part: Vec<u32>,
    /// For the further ones: which corner, and of which part.
    pub again: Vec<(u32, u32)>,
    /// The indices, where some corners are there more than once.
    indices: Option<Vec<u32>>,
}

impl Corners {
    pub fn of(m: &SceneMesh) -> Corners {
        const FREE: u32 = u32::MAX;
        let n = m.positions.len();
        let mut c = Corners { part: vec![if m.parts.len() > 1 { FREE } else { 0 }; n], again: Vec::new(), indices: None };
        let mut more: HashMap<(u32, u32), u32> = HashMap::new();
        for (k, p) in (0u32..).zip(&m.parts).filter(|_| m.parts.len() > 1) {
            let from = m.indices.len().min(p.start as usize);
            let to = m.indices.len().min(from.saturating_add(p.count as usize));
            for at in from..to {
                let Some(i) = m.indices.get(at).copied() else { continue };
                match c.part.get_mut(i as usize) {
                    None => {}
                    Some(own) if *own == FREE || *own == k => *own = k,
                    Some(_) => {
                        let new = *more.entry((i, k)).or_insert_with(|| {
                            c.again.push((i, k));
                            (n + c.again.len() - 1) as u32
                        });
                        if let Some(slot) = c.indices.get_or_insert_with(|| m.indices.to_vec()).get_mut(at) {
                            *slot = new;
                        }
                    }
                }
            }
        }
        c.part.iter_mut().filter(|p| **p == FREE).for_each(|p| *p = 0);
        c
    }
}

/// Vertices and indices of a mesh, from vertex number `base` on. `spot`: its number when it is drawn with others.
pub(super) fn mesh_bytes(m: &SceneMesh, corners: &Corners, base: u32, spot: u32) -> [Vec<u8>; 2] {
    let fin = |v: f32| if v.is_finite() { v } else { 0.0 };
    let n = m.positions.len() + corners.again.len();
    let mut v = Vec::with_capacity(n * VERTEX as usize);
    for (i, part) in (0u32..).zip(&corners.part).map(|(i, p)| (i, *p)).chain(corners.again.iter().copied()) {
        let i = i as usize;
        put(&mut v, &m.positions.get(i).copied().unwrap_or_default().map(fin));
        v.extend_from_slice(&oct(m.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0])));
        put(&mut v, &m.uvs.get(i).copied().unwrap_or_default().map(fin));
        v.extend_from_slice(&tag(part, spot).to_le_bytes());
    }
    let indices = corners.indices.as_ref().unwrap_or(&m.indices);
    [v, indices.iter().flat_map(|&i| (base + if (i as usize) < n { i } else { 0 }).to_le_bytes()).collect()]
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

pub(super) fn texture(device: &wgpu::Device, size: (u32, u32), format: wgpu::TextureFormat, samples: u32) -> wgpu::TextureView {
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

fn texture_of(t: &Target<'_>, size: (u32, u32), levels: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    t.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("view3d_image"),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn write_level(t: &Target<'_>, texture: &wgpu::Texture, mip_level: u32, (width, height): (u32, u32), data: &[u8]) {
    t.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture, mip_level, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
}

/// A picture of a material: its smaller versions are made already.
fn picture_image(t: &Target<'_>, p: &Pixels3d) -> wgpu::TextureView {
    let texture = texture_of(t, (p.width(), p.height()), p.levels.len().max(1) as u32, wgpu::TextureFormat::Rgba8UnormSrgb);
    for (i, l) in (0..).zip(&p.levels) {
        write_level(t, &texture, i, (l.width, l.height), l.texels.as_flattened());
    }
    texture.create_view(&Default::default())
}

/// An image with its smaller versions, four bytes per pixel.
fn image(t: &Target<'_>, size: (u32, u32), mut data: Vec<u8>, format: wgpu::TextureFormat) -> wgpu::TextureView {
    let levels = size.0.max(size.1).max(1).ilog2() + 1;
    let texture = texture_of(t, size, levels, format);
    let (mut w, mut h) = size;
    for mip_level in 0..levels {
        write_level(t, &texture, mip_level, (w, h), &data);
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

pub(super) fn color_pass<'e>(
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
pub(super) fn frame_bytes(v: &View3d, size: (u32, u32), linear_out: bool, sun: Option<&Sun>, shadows: bool, webgl: bool) -> Vec<u8> {
    let c = &v.camera;
    let (pose, b, eye) = (c.pose(), c.basis(), c.eye());
    let (tx, ty) = c.half_tangents();
    let (lo, hi) = v.bounds.unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let set = &v.scene.settings;
    let level = if set.ground_level.is_finite() { set.ground_level } else { 0.0 };
    let radius = ((hi - lo).len() / 2.0).max(5.0);
    let ground_radius = (radius * 4.0).max((pose.distance * 3.0).min(radius * 40.0));
    let (mut near, mut far) = v.reach().map_or_else(|| c.clip_range(lo, hi), |(lo, hi)| c.clip_range(lo, hi));
    let (hx, hy) = (tx * pose.distance, ty * pose.distance);
    // Within a pixel, for the pictures that make one image of a video.
    let [ox, oy] = v.shot.off;
    let (jx, jy) = (2.0 * ox / f64::from(size.0.max(1)), 2.0 * oy / f64::from(size.1.max(1)));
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
        put(&mut out, &v4(b.right * (1.0 / tx) + b.forward * jx, 0.0));
        put(&mut out, &v4(b.up * (1.0 / ty) + b.forward * jy, 0.0));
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
    light.around.iter().zip([ox, oy, 0.0, 0.0, 0.0, 0.0]).for_each(|(c, w)| put(&mut out, &rgb(*c, w as f32)));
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
    put(&mut out, &[v.style.code(), width * dpr / 2.0, 0.002, if v.light_out { 2.0 } else { f32::from(u8::from(linear_out)) }]);
    let [far_push, step] = super::order::push(webgl);
    put(&mut out, &[v.planes.len().min(8) as f32, 2.0 * dpr, far_push, step]);
    for i in 0..8 {
        let p = v.planes.get(i).map_or([0.0; 4], |(n, d)| v4(*n, d + n.dot(v.origin)));
        put(&mut out, &p);
    }
    let [x, y, z] = bidcad_scene::layer::world(&v.scene, [v.origin.x, v.origin.y, v.origin.z]);
    put(&mut out, &[x, y, z, v.time as f32]);
    put(&mut out, &[jx as f32, jy as f32, 0.0, 0.0]);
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
        let whole = sampled(wgpu::TextureSampleType::Float { filterable: false });
        let l_frame = layout(&[uniform, whole, sampled(wgpu::TextureSampleType::Uint), whole]);
        let comparing = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison);
        let l_image =
            layout(&[sampled(wgpu::TextureSampleType::Depth), comparing, float, float, filtering, sampled(wgpu::TextureSampleType::Depth), float]);
        let l_material = layout(&[uniform, float, float, filtering]);
        let l_living = layout(&[uniform, float, float, filtering, uniform, float]);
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
        let bare = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d_many"),
            bind_group_layouts: &[Some(&l_frame), Some(&l_image)],
            immediate_size: 0,
        });
        let small = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d_small"),
            bind_group_layouts: &[Some(&l_frame)],
            immediate_size: 0,
        });

        const V: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm16x2, 2 => Float32x2, 3 => Uint32];
        const E: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        const G: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];
        const I: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![4 => Uint32];
        let inst = || Some(wgpu::VertexBufferLayout { array_stride: INSTANCE, step_mode: wgpu::VertexStepMode::Instance, attributes: &I });
        let mesh = [Some(wgpu::VertexBufferLayout { array_stride: VERTEX, step_mode: wgpu::VertexStepMode::Vertex, attributes: &V }), inst()];
        const W: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm16x2, 2 => Float32x2, 3 => Uint32, 8 => Float32x4];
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
                "fs_many" => &bare,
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
                    "fs_back"
                        | "fs_mesh"
                        | "fs_many"
                        | "fs_living"
                        | "fs_cap"
                        | "fs_ground"
                        | "fs_edge"
                        | "fs_plain"
                        | "fs_hide"
                        | "fs_faint"
                        | "fs_picture"
                );
                let shadow = format.is_none();
                let targets = [Some(wgpu::ColorTargetState {
                    format: format.unwrap_or(DATA),
                    blend: blend.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: if fs == "fs_hide" { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::ALL },
                })];
                bidcad_scene::alive::alive();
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
            many: pipe("vs_mesh", "fs_many", &mesh, out, Some((GreaterEqual, true)), false),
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
            small: pipe("vs_full", "fs_small", &[], Some(DATA), None, false),
            blur: pipe("vs_full", "fs_blur", &[], Some(DATA), None, false),
            mask: pipe("vs_mesh", "fs_mask", &mesh, Some(DATA), None, false),
            outline: pipe("vs_full", "fs_outline", &[], out, None, true),
            picture: pipe("vs_full", "fs_picture", &[], out, Some((Always, false)), false),
        };

        let frame = buffer(device, FRAME as u64, BufferUsages::UNIFORM);
        let [objects, dresses, looks] =
            [wgpu::TextureFormat::Rgba32Float, wgpu::TextureFormat::R32Uint, wgpu::TextureFormat::Rgba32Float].map(|f| Table::new(device, f));
        let g_frame = shared(device, &l_frame, &frame, [&objects, &dresses, &looks]);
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
            webgl: device.adapter_info().backend == wgpu::Backend::Gl,
            frame,
            objects,
            dresses,
            looks,
            l_frame,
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
            small: None,
            sun: None,
            cinema: None,
            meshes: MeshStore::new(),
            pages: Pages::default(),
            lone: MeshStore::new(),
            lone_pages: Pages::default(),
            spots: Rc::default(),
            spots_old: false,
            edges: MeshStore::new(),
            worn: MeshStore::new(),
            worn_of: Vec::new(),
            living: Vec::new(),
            pictures: HashMap::new(),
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

    fn resize(&mut self, t: &Target<'_>, whole: bool) {
        if self.sized.as_ref().is_some_and(|s| s.size == t.size && s.whole.is_some() == whole) {
            return;
        }
        let half = (t.size.0.div_ceil(2), t.size.1.div_ceil(2));
        let data = |size| texture(t.device, size, DATA, 1);
        let (pre, ao_raw, ao, mask) = (data(half), data(half), data(half), data(t.size));
        let whole = whole.then(|| (data(t.size), texture(t.device, t.size, DEPTH, 1)));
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
            g_small: whole.as_ref().map(|w| group(&w.0, &self.white)),
            whole,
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
        // Pictures that a material of this scene shows are kept, others leave.
        for p in self.pictures.values_mut() {
            p.1 = false;
        }
        for (_, p) in mats.iter().filter_map(picture::shown) {
            self.pictures.entry(p.key).or_insert_with(|| (picture_image(t, p), true)).1 = true;
        }
        self.pictures.retain(|_, p| p.1);
        let mut spare: Vec<(u64, u64)> = self.textures.iter().filter(|(_, i)| i.used != self.turn).map(|(k, i)| (i.used, *k)).collect();
        spare.sort_unstable_by(|a, b| b.cmp(a));
        spare.iter().skip(SPARE_TEXTURES).for_each(|(_, k)| drop(self.textures.remove(k)));
        let plain = Material3d::default();
        let ground = Material3d { color: [0.42, 0.44, 0.42], roughness: 0.95, ..Material3d::default() };
        let named = &v.scene.settings.ground_material;
        let ground = mats.iter().find(|m| !named.is_empty() && m.name.eq_ignore_ascii_case(named)).unwrap_or(&ground);
        let mut rows: Vec<u8> = Vec::with_capacity((mats.len() + 1) * 64);
        self.materials = mats
            .iter()
            .chain([&plain, ground])
            .enumerate()
            .map(|(i, m)| {
                let tex = self.textures.get(&pattern_key(m));
                let (c, e) = (linear(m.color), bidcad_scene::layer::light(m));
                let fin = |x: f32, d: f32| if x.is_finite() { x } else { d };
                let f0 = ((fin(m.ior, 1.45) - 1.0) / (fin(m.ior, 1.45) + 1.0)).powi(2).clamp(0.0, 0.3);
                let size = tex.map_or([1.0; 2], |t| t.size).map(|s| if s.is_finite() && s > 1e-4 { 1.0 / s } else { 1.0 });
                let mut b = Vec::with_capacity(64);
                put(&mut b, &[c[0], c[1], c[2], coverage(m)]);
                put(&mut b, &[e[0].min(20.0), e[1].min(20.0), e[2].min(20.0), fin(m.roughness, 0.6).clamp(0.0, 1.0)]);
                put(
                    &mut b,
                    &[fin(m.metallic, 0.0).clamp(0.0, 1.0), f0, fin(m.clearcoat, 0.0).clamp(0.0, 1.0), if tex.is_some() { 1.0 } else { 0.0 }],
                );
                let natural = tex.is_some() && matches!(m.pattern, Pattern3d::Grass | Pattern3d::Gravel);
                put(&mut b, &[size[0], size[1], 1.0, f32::from(u8::from(natural))]);
                rows.extend_from_slice(&b);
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
                let Some(layers) = living::bytes(m).filter(|_| v.options.living && i < mats.len()) else {
                    return group(t.device, &self.l_material, resources);
                };
                let layers = wgpu::util::BufferInitDescriptor { label: Some("view3d_layers"), contents: &layers, usage: wgpu::BufferUsages::UNIFORM };
                let layers = t.device.create_buffer_init(&layers);
                let [a, b, c, d] = resources;
                let shown = picture::shown(m).and_then(|(_, p)| self.pictures.get(&p.key)).map_or(&self.white, |p| &p.0);
                group(t.device, &self.l_living, [a, b, c, d, layers.as_entire_binding(), view(shown)])
            })
            .collect();
        self.living = mats.iter().map(|m| v.options.living && living::bytes(m).is_some()).collect();
        let worn: Vec<bool> = mats.iter().map(|m| v.options.living && living::needs_edges(m)).collect();
        if worn != self.worn_of {
            (self.worn, self.worn_of) = (MeshStore::new(), worn);
        }
        let dresses = v.dresses.iter().flat_map(|m| m.to_le_bytes()).collect();
        let grown = [self.looks.write(t.device, t.queue, rows), self.dresses.write(t.device, t.queue, dresses)];
        if grown != [false; 2] {
            self.bind_tables(t);
        }
        self.materials_gen = v.materials_gen;
    }

    fn bind_tables(&mut self, t: &Target<'_>) {
        self.g_frame = shared(t.device, &self.l_frame, &self.frame, [&self.objects, &self.dresses, &self.looks]);
    }

    fn write_nodes(&mut self, t: &Target<'_>, v: &View3d) {
        const ROW: usize = ROWS * 16;
        // Every node, then an object that is nowhere, then those by the numbers of small meshes. Hidden ones are
        // nowhere as well: they do no harm between others.
        let base = v.nodes.len();
        let most = self.spots.try_borrow().map_or(0, |s| s.most as usize);
        let mut b = Vec::with_capacity((base + 1 + most) * ROW);
        for n in &v.nodes {
            put_object(&mut b, v, n);
        }
        b.resize((base + 1 + most) * ROW, 0);
        for m in v.meshes.iter().filter(|m| m.lone) {
            let Some((_, spot)) = self.lone.get(m.key(0)) else { continue };
            let (from, to) = (m.first as usize * ROW, (base + spot.number as usize) * ROW);
            if from + ROW <= to && to + ROW <= b.len() {
                b.copy_within(from..from + ROW, to);
            }
        }
        self.spots_old = false;
        if self.objects.write(t.device, t.queue, b) {
            self.bind_tables(t);
        }
        let most = base as u32 + 1;
        if most > self.instances.1 {
            let most = most.next_power_of_two();
            let b: Vec<u8> = (0..most).flat_map(u32::to_le_bytes).collect();
            self.instances = (buffer(t.device, b.len() as u64, wgpu::BufferUsages::VERTEX), most);
            t.queue.write_buffer(&self.instances.0, 0, &b);
        }
        self.nodes_gen = v.nodes_gen;
    }

    fn upload_meshes(&mut self, t: &Target<'_>, v: &View3d, stats: &mut Stats3d) {
        let max = t.device.limits().max_buffer_size;
        let used = || v.meshes.iter().filter(|m| m.count > 0);
        let many = || used().filter(|m| !m.lone);
        let mut list: Vec<(f64, (u64, &Arc<SceneMesh>))> = many().flat_map(|m| m.needed().map(|d| (0.0, d))).collect();
        if !self.meshes.has_all(list.iter().map(|m| m.1.0)) {
            // What is largest on the screen first.
            for (at, m) in list.iter_mut().zip(many().flat_map(|m| m.needed().map(move |_| m))) {
                let nodes = v.nodes.get(m.first as usize..(m.first + m.count) as usize).unwrap_or(&[]);
                at.0 = nodes.iter().filter(|n| n.visible).filter_map(|n| v.seen(n.center, n.radius)).fold(0.0, f64::max);
            }
            list.sort_by(|a, b| b.0.total_cmp(&a.0));
        }
        let start = (v.clock)();
        let more = |bytes: u64| bytes < UPLOAD_BUDGET && (v.clock)() - start < UPLOAD_MS;
        let (made, bytes, waiting, failed) = self.meshes.sync(list.into_iter().map(|m| m.1), more, |m| {
            // Sizes first: nothing is packed for a mesh that cannot be uploaded.
            let corners = Corners::of(m);
            let size = [(m.positions.len() + corners.again.len()) as u64 * VERTEX, m.indices.len() as u64 * 4];
            if size[0].max(size[1]) > max {
                log::warn!("3D view: a mesh of {} triangles is too large for this device", m.indices.len() / 3);
                return (None, 0);
            }
            if size[0] == 0 || size[1] == 0 {
                return (None, 0);
            }
            (Some(self.pages.add(t.device, t.queue, size, |base| mesh_bytes(m, &corners, base, 0))), size[0] + size[1])
        });
        self.pages.flush(t.queue);
        (stats.uploaded, stats.upload_bytes, stats.waiting, stats.too_large) = (made, bytes, waiting + if v.more { 0 } else { v.unmade }, failed);
        let mut lone: Vec<(u64, u64, &Arc<SceneMesh>)> = used().filter(|m| m.lone).map(|m| (0, m.key(0), &m.data)).collect();
        if !self.lone.has_all(lone.iter().map(|m| m.1)) {
            // Those that are near each other in the scene are so in the buffers.
            for (at, m) in lone.iter_mut().zip(used().filter(|m| m.lone)) {
                at.0 = v.nodes.get(m.first as usize).map_or(0, |n| super::detail::quarter(n.center));
            }
            lone.sort_by_key(|m| m.0);
        }
        let (made, bytes, waiting, failed) = self.lone.sync(
            lone.into_iter().map(|m| (m.1, m.2)),
            |b| more(bytes + b),
            |m| {
                let corners = Corners::of(m);
                let size = [(m.positions.len() + corners.again.len()) as u64 * VERTEX, m.indices.len() as u64 * 4];
                let Some(mut spot) = Spot::new(&self.spots).filter(|_| size[0].min(size[1]) > 0) else { return (None, 0) };
                let place = self.lone_pages.add(t.device, t.queue, size, |base| mesh_bytes(m, &corners, base, spot.number));
                let from = u64::from(place.first) * 4;
                spot.lies(&place.indices, from..from + size[1]);
                (Some((place, spot)), size[0] + size[1])
            },
        );
        let swept = self.spots.try_borrow_mut().is_ok_and(|mut s| s.sweep(t.queue));
        self.lone_pages.flush(t.queue);
        self.spots_old |= made > 0 || swept;
        stats.uploaded += made;
        stats.upload_bytes += bytes;
        stats.waiting += waiting;
        stats.too_large += failed;
        for m in used().filter(|_| v.large) {
            let has = |n: &u8| if m.lone { *n == 0 && self.lone.get(m.key(0)).is_some() } else { self.meshes.get(m.key(*n)).is_some() };
            let copies = m.details.as_ref().map_or(0, |d| d.steps().len() as u8);
            let bits = (0..=copies).filter(has).fold(0, |bits, n| bits | 1 << n);
            let new = bits & !m.ready.replace(bits) & m.thrown != 0;
            (self.sun_old, self.roof_old) = (self.sun_old | new, self.roof_old | new);
        }
        // The mesh itself only: on what is small enough for a copy no worn edge shows.
        let wanted = |i: u32| self.worn_of.get(i as usize) == Some(&true);
        let has = |m: &&super::MeshRec| v.style.lit() && self.worn_of.contains(&true) && m.look.iter().any(|p| wanted(p.material));
        let (_, bytes, waiting, _) = self.worn.sync(used().filter(has).map(|m| (living::key(m), &m.data)), more, |m| {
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
        let (made, bytes, waiting, _) = self.edges.sync(used().flat_map(|m| m.needed()).filter(|m| !m.1.edges.is_empty()), more, |m| {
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
            let most = self.edges.items.values().flatten().map(|m| m.count).max().unwrap_or(0);
            if most > self.quads.1 {
                let ix: Vec<u8> = (0..most).flat_map(|e| [0, 1, 2, 0, 2, 3].map(|k| e * 4 + k)).flat_map(u32::to_le_bytes).collect();
                let b = buffer(t.device, ix.len() as u64, wgpu::BufferUsages::INDEX);
                t.queue.write_buffer(&b, 0, &ix);
                self.quads = (b, most);
            }
        }
    }

    /// Draw the nodes of each item; `material` binds its material first, and draws living ones with the
    /// second of these programs, or the third where the edges are known. The fourth looks materials up.
    /// `bridge`: so many triangles that nobody would see may be drawn with the others.
    fn meshes(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        v: &View3d,
        (draws, bridge): (&[Draw], u32),
        material: Option<[&Pipe; 4]>,
        stats: &mut Stats3d,
    ) {
        pass.set_vertex_buffer(1, self.instances.0.slice(..));
        let (mut page, mut mat, mut on) = (None, None, 0);
        let mut lone: Vec<(&Place, Range<u32>)> = Vec::new();
        let mut plain = false;
        for d in draws {
            let Some(m) = v.meshes.get(d.mesh as usize) else { continue };
            if m.lone {
                let Some((g, _)) = self.lone.get(m.key(0)) else { continue };
                lone.push((g, g.first + d.start..g.first + d.start + d.count));
                plain = d.material != TABLED;
                continue;
            }
            let Some(g) = self.meshes.get(m.key(d.copy)) else { continue };
            let mut corners = None;
            if let Some(pipes) = material {
                let living = self.living.get(d.material as usize) == Some(&true);
                let worn = |m: &super::MeshRec| {
                    let w = self.worn.get(living::key(m))?;
                    living::find(&w.runs, d.start, d.count).map(|first| (w, first))
                };
                // What is seen through is not worn: its program does not know the edges.
                let edged = living && d.copy == 0 && !std::ptr::eq(pipes[1], pipes[2]);
                corners = v.meshes.get(d.mesh as usize).filter(|_| edged).and_then(worn);
                let [plain, alive, edges, many] = pipes;
                let (next, pipe) = match (corners.is_some(), living) {
                    _ if d.material == TABLED => (3, many),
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
            if material.is_some() && d.material != TABLED && mat != Some(d.material) {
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
        if lone.is_empty() {
            return;
        }
        if let Some([one, _, _, many]) = material {
            pass.set_pipeline(if plain { one } else { many });
            if let Some(b) = self.materials.iter().nth_back(1).filter(|_| plain) {
                pass.set_bind_group(2, b, &[]);
            }
        }
        // Corners say themselves which object they are of: neighbours in a buffer are one draw.
        lone.sort_unstable_by_key(|(g, at)| (g.page, at.start));
        let object = v.nodes.len() as u32;
        let mut page = None;
        let mut draw = |(g, at): (&Place, Range<u32>)| {
            if page != Some(g.page) {
                page = Some(g.page);
                pass.set_vertex_buffer(0, g.vertices.slice(..));
                pass.set_index_buffer(g.indices.slice(..), wgpu::IndexFormat::Uint32);
            }
            stats.draws += 1;
            stats.triangles += u64::from(at.end - at.start) / 3;
            pass.draw_indexed(at, 0, object..object + 1);
        };
        let mut run: Option<(&Place, Range<u32>)> = None;
        for (g, at) in lone {
            match &mut run {
                Some((o, r)) if o.page == g.page && at.start <= r.end.saturating_add(bridge * 3) => r.end = r.end.max(at.end),
                r => {
                    if let Some(done) = r.replace((g, at)) {
                        draw(done);
                    }
                }
            }
        }
        run.into_iter().for_each(draw);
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

    /// `to`: what the finished picture goes to, where `t` is what the view is drawn as ([`super::cinema`]).
    pub fn draw(&mut self, t: &Target<'_>, to: &Target<'_>, v: &View3d) -> Stats3d {
        let mut stats = Stats3d::default();
        let film = v.light_out;
        let taken = film || t.deep > 0 && v.style.lit() && v.picture.is_none() && v.lens_pixels(t.size).is_some();
        let whole = taken && v.wants_depth(t.size);
        self.resize(t, whole);
        if !taken {
            self.cinema = None;
        } else if self.cinema.as_ref().is_none_or(|c| !c.fits(film)) {
            self.cinema = Some(Cinema::new(to, film, &self.white, &self.linear));
        }
        if let (Some(c), Some(z)) = (&mut self.cinema, &self.sized) {
            c.resize(to, z.whole.as_ref().map(|w| &w.0));
            c.write(to, v);
        }
        self.upload_meshes(t, v, &mut stats);
        if self.nodes_gen != v.nodes_gen || self.spots_old {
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
        self.sun = sun;
        t.queue.write_buffer(&self.frame, 0, &frame_bytes(v, t.size, t.format.is_srgb(), sun.as_ref(), shadows, self.webgl));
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
                self.meshes(&mut pass, v, (&v.casters(Casters::Sun), BRIDGE), None, &mut stats);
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
                self.meshes(&mut pass, v, (&v.casters(Casters::Roofs), 0), None, &mut stats);
            }
        }
        let Some(z) = &self.sized else { return stats };
        let blank = |c: f64| wgpu::LoadOp::Clear(wgpu::Color { r: c, g: c, b: c, a: c });
        if contact || whole {
            {
                let (pre, depth) = z.whole.as_ref().map_or((&z.pre, &z.pre_depth), |w| (&w.0, &w.1));
                let mut pass = color_pass(&mut encoder, Some((pre, None, blank(1.0))), Some((depth, 0.0, false)));
                pass.set_pipeline(&self.pipes.pre);
                pass.set_bind_group(0, &self.g_frame, &[]);
                self.meshes(&mut pass, v, (&v.casters(Casters::InView), BRIDGE), None, &mut stats);
                if filled {
                    pass.set_pipeline(&self.pipes.pre_ground);
                    pass.set_vertex_buffer(0, self.ground.buffer.slice(..));
                    pass.draw(0..self.ground.corners, 0..1);
                }
            }
            if let Some(g) = z.g_small.as_ref().filter(|_| contact) {
                let mut pass = color_pass(&mut encoder, Some((&z.pre, None, blank(1.0))), None);
                self.full(&mut pass, &self.pipes.small, g);
            }
            let shades = [(&z.ao_raw, &z.g_ao, &self.pipes.ao), (&z.ao, &z.g_blur, &self.pipes.blur)];
            for (view, group, pipe) in shades.into_iter().filter(|_| contact) {
                let mut pass = color_pass(&mut encoder, Some((view, None, blank(1.0))), None);
                self.full(&mut pass, pipe, group);
            }
        }
        {
            // With marks to come the multisampled picture is kept, and resolved after them.
            let resolve = t.msaa.map(|_| t.view).filter(|_| t.over.is_none());
            let (color, resolve) = self.cinema.as_ref().and_then(|c| c.picture(to)).unwrap_or((t.msaa.unwrap_or(t.view), resolve));
            let mut pass = color_pass(&mut encoder, Some((color, resolve, blank(0.0))), Some((&z.depth, 0.0, false)));
            if let Some((_, g)) = &self.picture {
                self.full(&mut pass, &self.pipes.picture, g);
            } else {
                self.full(&mut pass, &self.pipes.back, if contact { &z.g_main } else { &self.g_plain });
                if warm {
                    self.model(&mut pass, v, &lists, (lit, filled, ground_on), &mut stats);
                }
            }
        }
        if let Some(c) = &self.cinema {
            c.develop(&mut encoder, to, v);
        }
        if let Some((g, part)) = t.over {
            g.encode_over(part, &mut encoder, t.view);
        }
        if !lists.marked.is_empty() {
            {
                let mut pass = color_pass(&mut encoder, Some((&z.mask, None, blank(0.0))), None);
                pass.set_pipeline(&self.pipes.mask);
                pass.set_bind_group(0, &self.g_frame, &[]);
                self.meshes(&mut pass, v, (&lists.marked, 0), None, &mut stats);
            }
            let mut pass = color_pass(&mut encoder, Some((t.view, None, wgpu::LoadOp::Load)), None);
            self.full(&mut pass, &self.pipes.outline, &z.g_outline);
        }
        t.queue.submit(std::iter::once(encoder.finish()));
        stats
    }

    /// What another camera sees, small and without the shading of corners: with everything that is on the
    /// card for the picture drawn before.
    pub fn small(&mut self, t: &Target<'_>, v: &View3d) {
        if self.warm != usize::MAX {
            return;
        }
        if self.small.as_ref().is_none_or(|s| s.0 != t.size) {
            self.small = Some((t.size, texture(t.device, t.size, DEPTH, t.samples)));
        }
        let Some((_, depth)) = &self.small else { return };
        let (lit, filled) = (v.style.lit(), ground_shown(v));
        let sun = self.sun.filter(|_| lit);
        let shadows = v.options.shadows && sun.is_some();
        t.queue.write_buffer(&self.frame, 0, &frame_bytes(v, t.size, t.format.is_srgb(), sun.as_ref(), shadows, self.webgl));
        let (lists, mut stats) = (v.lists(), Stats3d::default());
        let mut encoder = t.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("view3d_small") });
        {
            let (color, resolve) = (t.msaa.unwrap_or(t.view), t.msaa.map(|_| t.view));
            let mut pass = color_pass(&mut encoder, Some((color, resolve, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT))), Some((depth, 0.0, false)));
            self.full(&mut pass, &self.pipes.back, &self.g_plain);
            self.model(&mut pass, v, &lists, (lit, filled, v.bounds.is_some() && filled), &mut stats);
        }
        t.queue.submit(std::iter::once(encoder.finish()));
    }

    /// The model, its ground and its lines. `lit`: with the light of the scene; `filled` and `ground`: the ground
    /// hides what is under it, and shows at all.
    fn model(&self, pass: &mut wgpu::RenderPass<'_>, v: &View3d, lists: &Lists, (lit, filled, ground): (bool, bool, bool), stats: &mut Stats3d) {
        if lit && (v.light_out || self.living.contains(&true)) {
            // Only depths first: no light, and no layers, are worked out for what is hidden behind something else.
            // Of nothing that gets no colour after, or a hole would be left.
            pass.set_pipeline(&self.pipes.hide);
            self.meshes(pass, v, (&lists.solid, 0), None, stats);
        }
        pass.set_pipeline(match v.style {
            s if s.bare() => &self.pipes.hide,
            s if s.lit() => &self.pipes.mesh,
            _ => &self.pipes.plain,
        });
        let pipes = [&self.pipes.mesh, &self.pipes.living, &self.pipes.worn, &self.pipes.many];
        self.meshes(pass, v, (&lists.solid, BRIDGE), lit.then_some(pipes), stats);
        if !v.planes.is_empty() {
            pass.set_pipeline(&self.pipes.cap);
            self.meshes(pass, v, (&lists.solid, BRIDGE), None, stats);
        } else if !lists.built.is_empty() {
            pass.set_pipeline(&self.pipes.cap);
            self.meshes(pass, v, (&lists.built, 0), None, stats);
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
            self.meshes(pass, v, (&lists.clear, BRIDGE), None, stats);
        }
        let kinds = [(v.style == Style3d::Wireframe).then_some(&self.pipes.faint), Some(&self.pipes.edge)];
        for pipe in kinds.into_iter().flatten().filter(|_| !lists.edges.is_empty()) {
            pass.set_pipeline(pipe);
            pass.set_vertex_buffer(1, self.instances.0.slice(..));
            pass.set_index_buffer(self.quads.0.slice(..), wgpu::IndexFormat::Uint32);
            for d in &lists.edges {
                let Some(g) = v.meshes.get(d.mesh as usize).and_then(|m| self.edges.get(m.key(d.copy))) else { continue };
                pass.set_vertex_buffer(0, g.corners.slice(..));
                pass.draw_indexed(0..g.count.min(self.quads.1) * 6, 0, d.first..d.last);
                stats.draws += 1;
            }
        }
        if v.style != Style3d::XRay && !lists.clear.is_empty() {
            pass.set_pipeline(&self.pipes.clear);
            let pipes = [&self.pipes.clear, &self.pipes.living_clear, &self.pipes.living_clear, &self.pipes.many];
            self.meshes(pass, v, (&lists.clear, 0), Some(pipes), stats);
        }
    }

    /// Makes what every picture of the style is drawn with. All at once would hold up the browser for as
    /// long as half a second; on the screen it takes some frames, which show the sky. True when all is
    /// there, once and for all: what another style needs is made with its first picture.
    fn warm_up(&mut self, v: &View3d) -> bool {
        let p = &self.pipes;
        let mut all: Vec<&Pipe> = match v.style {
            s if s.lit() => vec![&p.back, &p.mesh, &p.sun, &p.ground, &p.roof, &p.pre, &p.pre_ground, &p.ao, &p.blur],
            s if s.bare() => vec![&p.back, &p.hide, &p.edge],
            _ => vec![&p.back, &p.plain, &p.edge],
        };
        if v.style.lit() {
            all.extend(self.living.contains(&true).then_some(&p.living));
            all.extend(v.large.then_some(&p.many));
        }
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

/// What an object is like, for the shader: its matrix, then colour, marks and where its materials are.
fn put_object(out: &mut Vec<u8>, v: &View3d, n: &super::NodeRec) {
    if !n.visible {
        out.resize(out.len() + ROWS * 16, 0);
        return;
    }
    let o = [v.origin.x, v.origin.y, v.origin.z];
    for (row, o) in n.place.m.m.iter().zip(o) {
        put(out, &[row[0] as f32, row[1] as f32, row[2] as f32, (row[3] - o) as f32]);
    }
    // Whole numbers below 2^24 are exact.
    let [r, g, b] = n.color.map(u32::from);
    let top = if n.top.is_finite() { (n.top - v.origin.z) as f32 } else { 1e30 };
    put(out, &[(r << 16 | g << 8 | b) as f32, n.word() as f32, n.dress as f32, top]);
}

/// What every program has.
fn shared(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, frame: &wgpu::Buffer, tables: [&Table; 3]) -> wgpu::BindGroup {
    let [a, b, c] = tables.map(|t| wgpu::BindingResource::TextureView(&t.view));
    group(device, layout, [frame.as_entire_binding(), a, b, c])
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
