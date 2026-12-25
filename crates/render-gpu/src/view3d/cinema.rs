//! What makes a picture of the view one of a camera: depth of field from the depth of the picture, and
//! for the images of a video light in place of display colours, several pictures added up to one image
//! (smooth edges, soft shadows, what the camera passes blurred along its way) and a glow round what is
//! brighter than white. Within the limits of WebGL2, as all of the view.

use wgpu::util::DeviceExt;

use super::camera::Pose3d;
use super::gpu::{Target, color_pass, put, texture};
use super::{Stats3d, View3d};

/// The WGSL module.
pub(super) const SHADER: &str = include_str!("cinema.wgsl");
/// Light, not display colours.
pub(crate) const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Samples per pixel of pictures of light where others have `samples`; 0 where the device draws none.
pub(crate) fn deep(adapter: &wgpu::Adapter, samples: u32) -> u32 {
    let f = adapter.get_texture_format_features(LIGHT);
    let draws = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    if !f.allowed_usages.contains(draws) || !f.flags.contains(wgpu::TextureFormatFeatureFlags::BLENDABLE) {
        return 0;
    }
    if samples > 1 && f.flags.sample_count_supported(4) { 4 } else { 1 }
}
/// The largest blur, in heights of the picture: what is larger is another picture.
const MOST: f64 = 0.045;
/// Less than this many pixels nobody sees.
const LEAST: f64 = 0.6;
/// Sizes of the glow, each twice as large as the last.
const GLOWS: usize = 6;
const GLOW: f32 = 0.16;
/// `TILE` of the shader.
const TILE: u32 = 12;
/// `SQUARE` of the shader.
const SQUARE: u32 = 16;
const UNIFORM: usize = 7 * 16;
/// Most pictures for one image.
pub const MOST_SHOTS: usize = 24;

/// The lens a picture is taken with: metres to what is sharp, and radius of its opening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens3d {
    pub focus: f64,
    pub opening: f64,
}

/// A camera and how far it leans.
pub type Place3d = (Pose3d, f64);

/// The image of a video: its pictures (at least one) are taken one after the other while the shutter is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Film3d {
    /// Where the camera is in the middle of the time of each, and at its end when it moves.
    pub shots: Vec<(Place3d, Option<Place3d>)>,
    /// What is brighter than white glows.
    pub glow: bool,
}

/// Which picture of an image is drawn: its share, and where it looks within a pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shot {
    pub first: bool,
    pub last: bool,
    pub share: f32,
    /// Parts of a pixel, -0.5 to 0.5.
    pub off: [f64; 2],
    /// Where the camera is at the end of its time.
    pub until: Option<Place3d>,
}

impl Default for Shot {
    fn default() -> Self {
        Shot { first: true, last: true, share: 1.0, off: [0.0; 2], until: None }
    }
}

/// The digits of `i` in base `b` behind the point: spread evenly from 0 to 1.
fn spread(mut i: usize, b: usize) -> f64 {
    let (mut k, mut out) = (1.0, 0.0);
    while i > 0 {
        k /= b as f64;
        out += k * (i % b) as f64;
        i /= b;
    }
    out
}

impl Shot {
    pub fn of(i: usize, n: usize, until: Option<Place3d>) -> Shot {
        // The pictures follow each other in time: neighbours look elsewhere in the pixel.
        let at = |b| if n > 1 { spread(i + 1, b) - 0.5 } else { 0.0 };
        Shot { first: i == 0, last: i + 1 == n, share: 1.0 / n as f32, off: [at(2), at(3)], until }
    }
}

impl View3d {
    /// What is sharp, `None`: everything. It shows where the card can do it.
    pub fn set_lens(&mut self, lens: Option<Lens3d>) {
        let lens = lens.filter(|l| l.focus.is_finite() && l.focus > 1e-3 && l.opening.is_finite() && l.opening > 0.0);
        if self.lens != lens {
            self.lens = lens;
            self.dirty = true;
        }
    }

    pub fn lens(&self) -> Option<Lens3d> {
        self.lens
    }

    /// The next pictures are the images of a video ([`Film3d`]); `None`: those of a screen.
    pub fn set_film(&mut self, film: Option<Film3d>) {
        self.film = film.filter(|f| !f.shots.is_empty());
        self.dirty = true;
    }

    pub fn film(&self) -> Option<&Film3d> {
        self.film.as_ref()
    }

    /// Pixels of blur for each 1/metre off the focus, where the lens blurs anything that can be seen.
    pub(super) fn lens_pixels(&self, size: (u32, u32)) -> Option<(f64, f64)> {
        let l = self.lens.filter(|_| !self.camera.pose().parallel)?;
        let per = l.opening.min(1.0) * f64::from(size.0) / (2.0 * self.camera.half_tangents().0.max(1e-6));
        // What is right before the eye or at the horizon blurs the most.
        (per * (1.0 / l.focus).max(2.0) > LEAST).then_some((per, 1.0 / l.focus))
    }

    /// The picture needs to know how far away everything in it is.
    pub(super) fn wants_depth(&self, size: (u32, u32)) -> bool {
        self.lens_pixels(size).is_some() || self.shot.until.is_some()
    }

    /// Everything that makes one image: all pictures of a film, or the one of a screen.
    pub(super) fn takes(&mut self, target: &Target<'_>, mut draw: impl FnMut(&mut View3d) -> Stats3d) -> Stats3d {
        let shots = self.film.as_ref().filter(|_| target.deep > 0).map(|f| f.shots.clone());
        let Some(shots) = shots else { return draw(self) };
        let (pose, roll) = (self.camera.pose(), self.camera.roll());
        let mut stats = Stats3d::default();
        let n = shots.len().min(MOST_SHOTS);
        for (i, ((at, lean), until)) in shots.iter().take(n).enumerate() {
            self.camera.set_pose(*at);
            self.camera.lean(*lean);
            self.shot = Shot::of(i, n, *until);
            let s = draw(self);
            stats = Stats3d { draws: stats.draws + s.draws, triangles: stats.triangles + s.triangles, waiting: stats.waiting.max(s.waiting), ..s };
            // Not all is there yet: it is drawn again anyway.
            if stats.waiting > 0 {
                break;
            }
        }
        self.camera.set_pose(pose);
        self.camera.lean(roll);
        self.shot = Shot::default();
        stats
    }
}

struct Pass {
    pipe: wgpu::RenderPipeline,
}

/// Pictures between the view's and the finished one.
struct Between {
    size: (u32, u32),
    /// Made with the depth of the picture.
    deep: bool,
    /// The view's, before the lens; with samples where they are not the target's own.
    color: wgpu::TextureView,
    many: Option<wgpu::TextureView>,
    half: wgpu::TextureView,
    near: wgpu::TextureView,
    far_near: [wgpu::TextureView; 2],
    soft: wgpu::TextureView,
    /// The sum of the pictures of an image, and its glow in all sizes.
    sum: Option<(wgpu::TextureView, Vec<wgpu::TextureView>)>,
    /// The fastest moves of squares, and the picture blurred along them.
    moved: Option<(wgpu::TextureView, wgpu::TextureView)>,
    g_hurry: wgpu::BindGroup,
    g_sweep: Option<wgpu::BindGroup>,
    /// From the picture, and from the moved one.
    g_halve: [wgpu::BindGroup; 2],
    g_soften: wgpu::BindGroup,
    g_near: wgpu::BindGroup,
    g_gather: wgpu::BindGroup,
    g_join: [wgpu::BindGroup; 2],
    g_glow: Vec<wgpu::BindGroup>,
    g_show: Option<wgpu::BindGroup>,
}

pub(super) struct Cinema {
    /// It takes light of a film, not the display colours of a screen.
    film: bool,
    uniform: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    linear: wgpu::Sampler,
    white: wgpu::TextureView,
    halve: Pass,
    soften: Pass,
    near: Pass,
    gather: Pass,
    join: Pass,
    hurry: Option<Pass>,
    sweep: Option<Pass>,
    keep: Option<Pass>,
    bright: Option<Pass>,
    down: Option<Pass>,
    up: Option<Pass>,
    show: Option<Pass>,
    between: Option<Between>,
}

impl Cinema {
    pub fn new(t: &Target<'_>, film: bool, white: &wgpu::TextureView, linear: &wgpu::Sampler) -> Cinema {
        let device = t.device;
        let module = device
            .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("view3d_cinema"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let picture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view3d_cinema"),
            entries: &[
                entry(0, uniform),
                entry(1, picture),
                entry(2, picture),
                entry(3, picture),
                entry(4, picture),
                entry(5, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let whole = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d_cinema"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let one =
            wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let add = Some(wgpu::BlendState { color: one, alpha: one });
        let pass = |fs: &str, formats: &[wgpu::TextureFormat], blend: Option<wgpu::BlendState>, count: u32| {
            let targets: Vec<_> =
                formats.iter().map(|&format| Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })).collect();
            bidcad_scene::alive::alive();
            let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&whole),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_all"), buffers: &[], compilation_options: Default::default() },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState { count, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    targets: &targets,
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            });
            Pass { pipe }
        };
        let light = [LIGHT];
        let on = |fs: &str, formats: &[wgpu::TextureFormat], blend, count| film.then(|| pass(fs, formats, blend, count));
        Cinema {
            film,
            uniform: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("view3d_cinema"),
                contents: &[0; UNIFORM],
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            }),
            halve: pass("fs_halve", &light, None, 1),
            soften: pass("fs_soften", &light, None, 1),
            near: pass("fs_near", &light, None, 1),
            gather: pass("fs_gather", &[LIGHT, LIGHT], None, 1),
            join: if film { pass("fs_join", &light, add, 1) } else { pass("fs_join", &[t.format], None, t.samples) },
            hurry: on("fs_hurry", &light, None, 1),
            sweep: on("fs_sweep", &light, None, 1),
            keep: on("fs_keep", &light, add, 1),
            bright: on("fs_bright", &light, None, 1),
            down: on("fs_down", &light, None, 1),
            up: on("fs_up", &light, add, 1),
            show: on("fs_show", &[t.format], None, 1),
            layout,
            linear: linear.clone(),
            white: white.clone(),
            between: None,
        }
    }

    pub fn fits(&self, film: bool) -> bool {
        self.film == film
    }

    /// `pre`: normals and depth of the picture, of the same size, where they are wanted.
    pub fn resize(&mut self, t: &Target<'_>, pre: Option<&wgpu::TextureView>) {
        if self.between.as_ref().is_some_and(|b| b.size == t.size && b.deep == pre.is_some()) {
            return;
        }
        let group = |views: [&wgpu::TextureView; 4]| {
            let picture = |i: u32, v| wgpu::BindGroupEntry { binding: i, resource: wgpu::BindingResource::TextureView(v) };
            let [a, b, c, d] = views;
            t.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("view3d_cinema"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() },
                    picture(1, a),
                    picture(2, b),
                    picture(3, c),
                    picture(4, d),
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.linear) },
                ],
            })
        };
        let w = &self.white;
        let deep = pre.is_some();
        let pre = pre.unwrap_or(w);
        let make = |size, format, samples| texture(t.device, size, format, samples);
        let half = (t.size.0.div_ceil(2), t.size.1.div_ceil(2));
        let color = make(t.size, if self.film { LIGHT } else { t.format }, 1);
        let many = (self.film && t.deep > 1).then(|| make(t.size, LIGHT, t.deep));
        let (a, soft, far, close) = (make(half, LIGHT, 1), make(half, LIGHT, 1), make(half, LIGHT, 1), make(half, LIGHT, 1));
        let near = make((half.0.div_ceil(TILE), half.1.div_ceil(TILE)), LIGHT, 1);
        let moved = (self.film && deep).then(|| (make((t.size.0.div_ceil(SQUARE), t.size.1.div_ceil(SQUARE)), LIGHT, 1), make(t.size, LIGHT, 1)));
        let (tiles, swept) = moved.as_ref().map_or((w, &color), |(t, s)| (t, s));
        let sum = self.film.then(|| {
            let mut size = half;
            let glows = (0..GLOWS).map(|_| {
                let g = make(size, LIGHT, 1);
                size = (size.0.div_ceil(2), size.1.div_ceil(2));
                g
            });
            (glows.collect::<Vec<_>>(), make(t.size, LIGHT, 1))
        });
        let sum = sum.map(|(glows, sum)| (sum, glows));
        let g_glow = sum.iter().flat_map(|(s, g)| [s].into_iter().chain(g).map(|x| group([x, w, w, w]))).collect();
        let g_show = sum.as_ref().and_then(|(s, g)| g.first().map(|g| group([s, g, w, w])));
        self.between = Some(Between {
            size: t.size,
            deep,
            g_hurry: group([w, pre, w, w]),
            g_sweep: moved.as_ref().map(|_| group([&color, pre, tiles, w])),
            g_halve: [&color, swept].map(|a| group([a, pre, w, w])),
            g_soften: group([&a, w, w, w]),
            g_near: group([&a, w, w, w]),
            g_gather: group([&soft, &near, w, w]),
            g_join: [&color, swept].map(|a| group([a, pre, &far, &close])),
            g_glow,
            g_show,
            color,
            many,
            half: a,
            near,
            far_near: [far, close],
            soft,
            sum,
            moved,
        });
    }

    /// Where the view draws its picture: with samples, and what they are resolved to.
    pub fn picture<'a>(&'a self, t: &Target<'a>) -> Option<(&'a wgpu::TextureView, Option<&'a wgpu::TextureView>)> {
        let b = self.between.as_ref()?;
        let many = if self.film { b.many.as_ref() } else { t.msaa };
        Some(many.map_or((&b.color, None), |m| (m, Some(&b.color))))
    }

    /// Give the lens and the share of the picture that is drawn next.
    pub fn write(&self, t: &Target<'_>, v: &View3d) {
        let (per, focus) = v.lens_pixels(t.size).unwrap_or_default();
        let most = (f64::from(t.size.1.max(t.size.0 / 2)) * MOST).clamp(2.0, f64::from(4 * TILE));
        let linear = f32::from(u8::from(t.format.is_srgb()));
        let mut b = Vec::with_capacity(UNIFORM);
        put(&mut b, &[per as f32, focus as f32, most as f32, if self.film { 2.0 } else { linear }]);
        let turn = v.shot.off[0] as f32 * std::f32::consts::TAU;
        put(&mut b, &[v.shot.share, turn, f32::from(u8::from(!self.film)), linear]);
        let glow = v.film.as_ref().is_some_and(|f| f.glow);
        put(&mut b, &[if glow { GLOW / GLOWS as f32 } else { 0.0 }, 0.0, 0.0, 0.0]);
        let mut then = v.camera.clone();
        if let Some((pose, roll)) = v.shot.until {
            then.set_pose(pose);
            then.lean(roll);
        }
        let (now, to) = (v.camera.basis(), then.basis());
        let ((hx, hy), (tx, ty)) = (v.camera.half_tangents(), then.half_tangents());
        put(&mut b, &[hx as f32, hy as f32, tx as f32, ty as f32]);
        let by = v.camera.eye() - then.eye();
        for axis in [to.right, to.up, to.forward] {
            put(&mut b, &[axis.dot(now.right), axis.dot(now.up), axis.dot(now.forward), axis.dot(by)].map(|v| v as f32));
        }
        t.queue.write_buffer(&self.uniform, 0, &b);
    }

    /// From the picture of the view to the target.
    pub fn develop(&self, encoder: &mut wgpu::CommandEncoder, t: &Target<'_>, v: &View3d) {
        let Some(b) = &self.between else { return };
        let run = |encoder: &mut wgpu::CommandEncoder, p: &Pass, g: &wgpu::BindGroup, to: &wgpu::TextureView, keep: bool| {
            let load = if keep { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) };
            full(&mut color_pass(encoder, Some((to, None, load)), None), p, g);
        };
        let mut from = 0;
        if let (Some(_), Some(hurry), Some(sweep), Some((tiles, swept)), Some(g)) = (v.shot.until, &self.hurry, &self.sweep, &b.moved, &b.g_sweep) {
            run(encoder, hurry, &b.g_hurry, tiles, false);
            run(encoder, sweep, g, swept, false);
            from = 1;
        }
        let [g_halve, g_join] = [&b.g_halve, &b.g_join].map(|g| if from == 1 { &g[1] } else { &g[0] });
        let blurs = v.lens_pixels(t.size).is_some();
        if blurs {
            run(encoder, &self.halve, g_halve, &b.half, false);
            run(encoder, &self.soften, &b.g_soften, &b.soft, false);
            run(encoder, &self.near, &b.g_near, &b.near, false);
            let to = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })
            };
            let [far, near] = &b.far_near;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("view3d_gather"),
                color_attachments: &[to(far), to(near)],
                ..Default::default()
            });
            full(&mut pass, &self.gather, &b.g_gather);
        }
        let Some((sum, glows)) = &b.sum else {
            // On the screen marks may follow, which want the samples kept.
            let resolve = t.msaa.map(|_| t.view).filter(|_| t.over.is_none());
            let load = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            full(&mut color_pass(encoder, Some((t.msaa.unwrap_or(t.view), resolve, load)), None), &self.join, g_join);
            return;
        };
        let Some(add) = (if blurs { Some(&self.join) } else { self.keep.as_ref() }) else { return };
        run(encoder, add, g_join, sum, !v.shot.first);
        if !v.shot.last {
            return;
        }
        let (Some(bright), Some(down), Some(up), Some(show), Some(g_show)) = (&self.bright, &self.down, &self.up, &self.show, &b.g_show) else {
            return;
        };
        let glows: &[_] = if v.film.as_ref().is_some_and(|f| f.glow) { glows } else { &[] };
        for (i, (g, to)) in b.g_glow.iter().zip(glows).enumerate() {
            run(encoder, if i == 0 { bright } else { down }, g, to, false);
        }
        // From the largest down, each one takes the last.
        for (g, to) in b.g_glow.iter().skip(2).zip(glows).rev() {
            run(encoder, up, g, to, true);
        }
        run(encoder, show, g_show, t.view, false);
    }
}

fn full(pass: &mut wgpu::RenderPass<'_>, p: &Pass, g: &wgpu::BindGroup) {
    pass.set_pipeline(&p.pipe);
    pass.set_bind_group(0, g, &[]);
    pass.draw(0..3, 0..1);
}
