//! The last fallback: the same [`Scene`](crate::scene::Scene) drawn with the Canvas 2D API, for a worker that can give
//! neither a WebGPU nor a WebGL2 context on the transferred `OffscreenCanvas` (WebKit builds
//! without WebGL in workers, Safari before 17). A browser that draws nothing is worse than one
//! that draws without a GPU pipeline: the drawing, the overlays and the view stay the same.
//!
//! - [`plan`] (pure, tested natively) turns one layer's [`MeshData`] into paths grouped by colour
//!   within each draw-order group, in the layer's own position units. Consecutive segments that
//!   share an end become one subpath (polylines stroke with joins, and their dashes run on).
//! - [`affine`] turns the layer's [`ViewUniform`] into the 2D context's transform (the same
//!   mapping as `to_px` in the shader, in f64), so a pan or zoom redraws the cached paths with a
//!   new transform and never rebuilds them.
//! - `Canvas2d` (wasm32) builds `Path2D` objects from the plan once per mesh and fills/strokes
//!   them each frame: clear, then the layers in [`DRAW_ORDER`](crate::scene::DRAW_ORDER), each group fills, hairlines,
//!   wide lines, then point markers; scissor rectangles and the stencil mask become clip paths.
//!
//! Differences from the GPU path, all cosmetic: no multisampling (the 2D context antialiases),
//! dashes start at a subpath's first point (the shader counts from its cap), hairlines and wide
//! lines of one colour in one group are drawn together (overlap order between colours inside a
//! group follows the first appearance of each colour; fills keep their exact order).

use std::collections::HashMap;

use crate::mesh::{INSTANCE_SIZE, MeshData, VERTEX_SIZE};
use crate::view::ViewUniform;

/// Points of a set of subpaths, in layer position units.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub points: Vec<[f32; 2]>,
    /// The exclusive end (into `points`) of each subpath.
    pub ends: Vec<u32>,
}

impl Shape {
    fn begin(&mut self, a: [f32; 2]) {
        self.points.push(a);
        self.ends.push(len_u32(self.points.len()));
    }

    /// Extend the last subpath to `b`.
    fn to(&mut self, b: [f32; 2]) {
        self.points.push(b);
        if let Some(e) = self.ends.last_mut() {
            *e = len_u32(self.points.len());
        }
    }

    fn last(&self) -> Option<[f32; 2]> {
        if self.ends.is_empty() { None } else { self.points.last().copied() }
    }

    /// The subpaths as point slices.
    pub fn subpaths(&self) -> impl Iterator<Item = &[[f32; 2]]> {
        let mut from = 0usize;
        self.ends.iter().map(move |&e| {
            let e = (e as usize).min(self.points.len());
            let s = self.points.get(from.min(e)..e).unwrap_or(&[]);
            from = e;
            s
        })
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }
}

fn len_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Filled triangles of one colour (each a closed subpath, all wound the same way so a nonzero
/// fill covers their union).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fill {
    pub color: [u8; 4],
    pub shape: Shape,
}

/// Stroked subpaths of one colour and width (points; 0 = a one-device-pixel hairline).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stroke {
    pub color: [u8; 4],
    pub width: f32,
    pub shape: Shape,
}

/// Point markers (zero-length wide segments): squares `width` points a side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dots {
    pub color: [u8; 4],
    pub width: f32,
    pub at: Vec<[f32; 2]>,
}

/// One draw-order group (the part of a layer between two wipeout breaks).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub fills: Vec<Fill>,
    pub lines: Vec<Stroke>,
    pub wide: Vec<Stroke>,
    pub dots: Vec<Dots>,
}

fn f32_at(b: &[u8], o: usize) -> Option<f32> {
    let bytes: [u8; 4] = b.get(o..o + 4)?.try_into().ok()?;
    let v = f32::from_le_bytes(bytes);
    v.is_finite().then_some(v)
}

fn color_at(b: &[u8], o: usize) -> Option<[u8; 4]> {
    b.get(o..o + 4)?.try_into().ok()
}

fn vertex(b: &[u8]) -> Option<([f32; 2], [u8; 4])> {
    Some(([f32_at(b, 0)?, f32_at(b, 4)?], color_at(b, 8)?))
}

/// A wide-line instance: a, b, colour, width, start.
fn instance(b: &[u8]) -> Option<([f32; 2], [f32; 2], [u8; 4], f32, f32)> {
    Some(([f32_at(b, 0)?, f32_at(b, 4)?], [f32_at(b, 8)?, f32_at(b, 12)?], color_at(b, 16)?, f32_at(b, 20)?, f32_at(b, 24)?))
}

/// The element ranges of each draw-order group of a stream with `total` elements.
fn group_ranges(breaks: &[[usize; 3]], k: usize, total: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(breaks.len() + 1);
    let mut from = 0usize;
    for b in breaks.iter().map(|b| b.get(k).copied().unwrap_or(0)).chain(std::iter::once(total)) {
        let to = b.clamp(from, total);
        out.push((from, to));
        from = to;
    }
    out
}

/// Plan the 2D drawing of one layer's mesh: one [`Group`] per draw-order group. Malformed data
/// (a partial vertex, a non-finite value, breaks out of range) is skipped, never a panic.
pub fn plan(mesh: &MeshData) -> Vec<Group> {
    let tris = mesh.tris.as_chunks::<VERTEX_SIZE>().0;
    let lines = mesh.lines.as_chunks::<VERTEX_SIZE>().0;
    let quads = mesh.quads.as_chunks::<INSTANCE_SIZE>().0;
    let g_tris = group_ranges(&mesh.breaks, 0, tris.len());
    let g_lines = group_ranges(&mesh.breaks, 1, lines.len());
    let g_quads = group_ranges(&mesh.breaks, 2, quads.len());
    let mut out = Vec::with_capacity(g_tris.len());
    for ((t, l), q) in g_tris.into_iter().zip(g_lines).zip(g_quads) {
        let mut g = Group::default();
        plan_fills(&mut g, tris.get(t.0 - t.0 % 3..t.1 - t.1 % 3).unwrap_or(&[]));
        plan_lines(&mut g, lines.get(l.0 - l.0 % 2..l.1 - l.1 % 2).unwrap_or(&[]));
        plan_wide(&mut g, quads.get(q.0..q.1).unwrap_or(&[]));
        out.push(g);
    }
    out
}

fn plan_fills(g: &mut Group, verts: &[[u8; VERTEX_SIZE]]) {
    for [ta, tb, tc] in verts.as_chunks::<3>().0 {
        let (Some((a, col)), Some((b, _)), Some((c, _))) = (vertex(ta), vertex(tb), vertex(tc)) else { continue };
        if col[3] == 0 {
            continue;
        }
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if area == 0.0 || !area.is_finite() {
            continue;
        }
        // One winding for every triangle: a nonzero fill then covers their union (two
        // triangles of opposite winding in one path would cancel where they overlap).
        let (b, c) = if area > 0.0 { (b, c) } else { (c, b) };
        // Fills keep their exact order: a new run starts at each change of colour.
        if g.fills.last().is_none_or(|f| f.color != col) {
            g.fills.push(Fill { color: col, shape: Shape::default() });
        }
        let Some(fill) = g.fills.last_mut() else { continue };
        fill.shape.begin(a);
        fill.shape.to(b);
        fill.shape.to(c);
    }
}

fn plan_lines(g: &mut Group, verts: &[[u8; VERTEX_SIZE]]) {
    let mut by_color: HashMap<[u8; 4], usize> = HashMap::new();
    for [sa, sb] in verts.as_chunks::<2>().0 {
        let (Some((a, col)), Some((b, _))) = (vertex(sa), vertex(sb)) else { continue };
        if col[3] == 0 {
            continue;
        }
        let i = *by_color.entry(col).or_insert_with(|| {
            g.lines.push(Stroke { color: col, width: 0.0, shape: Shape::default() });
            g.lines.len() - 1
        });
        let Some(s) = g.lines.get_mut(i) else { continue };
        if s.shape.last() != Some(a) {
            s.shape.begin(a);
        }
        s.shape.to(b);
    }
}

fn plan_wide(g: &mut Group, insts: &[[u8; INSTANCE_SIZE]]) {
    let mut strokes: HashMap<([u8; 4], u32), usize> = HashMap::new();
    let mut dots: HashMap<([u8; 4], u32), usize> = HashMap::new();
    for inst in insts {
        let Some((a, b, col, width, start)) = instance(inst) else { continue };
        if col[3] == 0 || width <= 0.0 {
            continue;
        }
        let key = (col, width.to_bits());
        if a == b {
            let i = *dots.entry(key).or_insert_with(|| {
                g.dots.push(Dots { color: col, width, at: Vec::new() });
                g.dots.len() - 1
            });
            if let Some(d) = g.dots.get_mut(i) {
                d.at.push(a);
            }
            continue;
        }
        let i = *strokes.entry(key).or_insert_with(|| {
            g.wide.push(Stroke { color: col, width, shape: Shape::default() });
            g.wide.len() - 1
        });
        let Some(s) = g.wide.get_mut(i) else { continue };
        // The next segment of the same polyline (it starts where the last one ended, part
        // way along): one subpath, so the join is drawn and the dash runs on.
        if !(start > 0.0 && s.shape.last() == Some(a)) {
            s.shape.begin(a);
        }
        s.shape.to(b);
    }
}

/// The 2D context transform `[a, b, c, d, e, f]` (`x' = a x + c y + e`, `y' = b x + d y + f`)
/// that maps a layer's positions to device pixels as the shader's `to_px` does.
pub fn affine(u: &ViewUniform) -> [f64; 6] {
    let [ma, mb, mc, md, tx, ty] = u.xform.map(f64::from);
    let s = f64::from(u.scale);
    let (ox, oy) = (f64::from(u.offset[0]), f64::from(u.offset[1]));
    let (cx, cy) = (f64::from(u.center[0]), f64::from(u.center[1]));
    [s * ma, -s * mb, s * mc, -s * md, cx + s * (tx + ox), cy - s * (ty + oy)]
}

/// Device pixels per position unit of a transform (its area scale's square root); 0 when it is
/// degenerate or not finite (the layer is not drawn).
pub fn unit(t: &[f64; 6]) -> f64 {
    let k = (t[0] * t[3] - t[1] * t[2]).abs().sqrt();
    if k.is_finite() && k > 0.0 { k } else { 0.0 }
}

/// Where a transform puts position `p`.
pub fn apply(t: &[f64; 6], p: [f32; 2]) -> [f64; 2] {
    let (x, y) = (f64::from(p[0]), f64::from(p[1]));
    [t[0] * x + t[2] * y + t[4], t[1] * x + t[3] * y + t[5]]
}

/// A premultiplied sRGB colour as a CSS colour for the 2D context; `None` when transparent.
pub fn css(c: [u8; 4]) -> Option<String> {
    let a = c[3];
    if a == 0 {
        return None;
    }
    let un = |v: u8| (u32::from(v) * 255 + u32::from(a) / 2) / u32::from(a);
    let [r, g, b] = [un(c[0]).min(255), un(c[1]).min(255), un(c[2]).min(255)];
    Some(if a == 255 { format!("rgb({r},{g},{b})") } else { format!("rgba({r},{g},{b},{:.3})", f32::from(a) / 255.0) })
}

/// The dash pattern `[on, off]` of a layer in its position units (6 on, 4 off of the period),
/// or `None` for solid lines.
pub fn dash_pattern(u: &ViewUniform, unit: f64) -> Option<[f64; 2]> {
    let period = f64::from(u.dash) * f64::from(u.ppp);
    (period > 0.0 && unit > 0.0 && period.is_finite()).then(|| [0.6 * period / unit, 0.4 * period / unit])
}

#[cfg(target_arch = "wasm32")]
pub use web::Canvas2d;

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{CanvasWindingRule, OffscreenCanvas, OffscreenCanvasRenderingContext2d, Path2d};

    use std::collections::HashMap;

    use super::{Group, Shape, affine, apply, css, dash_pattern, plan, unit};
    use crate::RenderError;
    use crate::gpu::{GpuInfo, Presented};
    use crate::scene::{DRAW_ORDER, LAYERS, LayerDraw, PIECE_LAYERS, Scene};
    use crate::view::Stencil;

    /// The backend name the `gpu` event reports for this renderer.
    pub const BACKEND: &str = "canvas2d";

    struct Painted {
        style: String,
        width: f32,
        path: Path2d,
    }

    struct Dots {
        style: String,
        width: f32,
        at: Vec<[f32; 2]>,
    }

    #[derive(Default)]
    struct BuiltGroup {
        fills: Vec<Painted>,
        lines: Vec<Painted>,
        wide: Vec<Painted>,
        dots: Vec<Dots>,
    }

    struct Built {
        key: u64,
        groups: Vec<BuiltGroup>,
    }

    /// Draws a [`Scene`] into an `OffscreenCanvas` with its 2D context.
    pub struct Canvas2d {
        ctx: OffscreenCanvasRenderingContext2d,
        canvas: OffscreenCanvas,
        layers: Vec<Option<Built>>,
        /// The piece layers' pieces (their own draw-order groups) and, per piece layer, the
        /// generation of its shown order and the members of each merged group.
        pieces: HashMap<u64, Vec<BuiltGroup>>,
        drawing: HashMap<usize, (u64, Vec<Vec<(u64, usize)>>)>,
        pub info: GpuInfo,
    }

    fn path_of(shape: &Shape, closed: bool) -> Option<Path2d> {
        let p = Path2d::new().ok()?;
        for sub in shape.subpaths() {
            let mut pts = sub.iter();
            let Some(first) = pts.next() else { continue };
            p.move_to(f64::from(first[0]), f64::from(first[1]));
            for q in pts {
                p.line_to(f64::from(q[0]), f64::from(q[1]));
            }
            if closed {
                p.close_path();
            }
        }
        Some(p)
    }

    fn build(groups: Vec<Group>) -> Vec<BuiltGroup> {
        let painted =
            |color: [u8; 4], width: f32, shape: &Shape, closed: bool| Some(Painted { style: css(color)?, width, path: path_of(shape, closed)? });
        groups
            .into_iter()
            .map(|g| BuiltGroup {
                fills: g.fills.iter().filter_map(|f| painted(f.color, 0.0, &f.shape, true)).collect(),
                lines: g.lines.iter().filter_map(|s| painted(s.color, 0.0, &s.shape, false)).collect(),
                wide: g.wide.iter().filter_map(|s| painted(s.color, s.width, &s.shape, false)).collect(),
                dots: g.dots.into_iter().filter_map(|d| Some(Dots { style: css(d.color)?, width: d.width, at: d.at })).collect(),
            })
            .collect()
    }

    impl Canvas2d {
        /// Take the canvas's 2D context: fails when the canvas already holds another kind of
        /// context (a WebGL2 or WebGPU one) or the browser offers none.
        pub fn new(canvas: &OffscreenCanvas) -> Result<Canvas2d, RenderError> {
            let options = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&options, &JsValue::from_str("alpha"), &JsValue::FALSE);
            let ctx = canvas
                .get_context_with_context_options("2d", &options)
                .map_err(|e| RenderError::Surface(format!("2D context: {e:?}")))?
                .ok_or_else(|| RenderError::Surface("the canvas gives no 2D context".into()))?
                .dyn_into::<OffscreenCanvasRenderingContext2d>()
                .map_err(|_| RenderError::Surface("the canvas gave another kind of context".into()))?;
            let mut layers = Vec::with_capacity(LAYERS);
            layers.resize_with(LAYERS, || None);
            let info = GpuInfo { backend: BACKEND, adapter: "Canvas 2D".into(), format: "rgba8unorm".into(), samples: 1 };
            Ok(Canvas2d { ctx, canvas: canvas.clone(), layers, pieces: HashMap::new(), drawing: HashMap::new(), info })
        }

        /// A canvas of its own for a half of a divided one (`width` x `height` device pixels).
        pub fn half(width: u32, height: u32) -> Result<Canvas2d, RenderError> {
            let c = OffscreenCanvas::new(width.max(1), height.max(1)).map_err(|e| RenderError::Surface(format!("2D canvas: {e:?}")))?;
            Canvas2d::new(&c)
        }

        /// Give it another size. False when it has it already: then its picture stays.
        pub fn resize(&mut self, width: u32, height: u32) -> bool {
            let (w, h) = (width.max(1), height.max(1));
            let other = (self.canvas.width(), self.canvas.height()) != (w, h);
            if other {
                self.canvas.set_width(w);
                self.canvas.set_height(h);
            }
            other
        }

        /// Put the halves of a divided canvas in their places (device pixels), `gap` between them.
        pub fn compose(&mut self, halves: [(&Canvas2d, u32, u32); 2], gap: crate::Rgba) {
            let ctx = &self.ctx;
            if ctx.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0).is_err() {
                return;
            }
            ctx.set_fill_style_str(&css(gap.premul()).unwrap_or_else(|| "rgb(0,0,0)".into()));
            ctx.fill_rect(0.0, 0.0, f64::from(self.canvas.width()), f64::from(self.canvas.height()));
            for (h, x, y) in halves {
                let _ = ctx.draw_image_with_offscreen_canvas(&h.canvas, f64::from(x), f64::from(y));
            }
        }

        /// Draw the prepared `scene` (building the paths of what it changed).
        pub fn render(&mut self, scene: &mut Scene, clock: &dyn Fn() -> f64) -> Result<Presented, RenderError> {
            let t0 = clock();
            let mut bytes = 0u64;
            for i in 0..LAYERS {
                if !scene.pending.get(i).copied().unwrap_or(false) {
                    continue;
                }
                if PIECE_LAYERS.contains(&i) {
                    bytes += self.build_pieces(scene, i);
                    continue;
                }
                let (Some(mesh), Some(key)) = (scene.meshes.get(i), scene.keys.get(i).copied().flatten()) else { continue };
                bytes += mesh.byte_len() as u64;
                let built = Built { key, groups: build(plan(mesh)) };
                if let Some(slot) = self.layers.get_mut(i) {
                    *slot = Some(built);
                }
                scene.uploaded(i);
            }
            let t1 = clock();
            let ctx = &self.ctx;
            let (w, h) = (f64::from(self.canvas.width()), f64::from(self.canvas.height()));
            // Every layer draws between `save` and `restore`: the frame starts from the identity.
            if ctx.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0).is_err() {
                return Ok(Presented::Skipped);
            }
            ctx.set_fill_style_str(&css(scene.clear.premul()).unwrap_or_else(|| "rgb(0,0,0)".into()));
            ctx.fill_rect(0.0, 0.0, w, h);
            // The stencil mask of this frame: its transform and its triangles (even-odd, as the
            // stencil's invert does).
            let mut mask: Option<([f64; 6], Path2d)> = None;
            for &i in &DRAW_ORDER {
                if PIECE_LAYERS.contains(&i) {
                    if let (Some(d), Some((key, groups))) = (scene.draws.get(i), self.drawing.get(&i))
                        && d.visible
                        && scene.keys.get(i).copied().flatten() == Some(*key)
                    {
                        ctx.save();
                        if self.clip(d, mask.as_ref()) {
                            let pieces = &self.pieces;
                            draw_layer(ctx, groups.iter().map(|g| g.iter().filter_map(|(k, j)| pieces.get(k).and_then(|p| p.get(*j)))), d);
                        }
                        ctx.restore();
                    }
                    continue;
                }
                let (Some(d), Some(Some(built)), Some(k)) = (scene.draws.get(i), self.layers.get(i), scene.keys.get(i)) else { continue };
                if !d.visible || Some(built.key) != *k {
                    continue;
                }
                if d.stencil == Stencil::Mask {
                    mask = mask_path(built).map(|p| (affine(&d.uniform), p));
                    continue;
                }
                ctx.save();
                if self.clip(d, mask.as_ref()) {
                    draw_layer(ctx, built.groups.iter().map(std::iter::once), d);
                }
                ctx.restore();
            }
            let t2 = clock();
            scene.stats.upload_ms = t1 - t0;
            scene.stats.encode_ms = t2 - t1;
            scene.stats.upload_bytes = bytes;
            Ok(Presented::Frame)
        }

        /// Paint the 3D view's flat faces over its background, with `edge` lines around them.
        /// `dpr` is device pixels per CSS pixel.
        pub(crate) fn render_faces(
            &mut self,
            faces: &[crate::view3d::FlatFace],
            back: [crate::Rgba; 2],
            picture: Option<&web_sys::ImageBitmap>,
            edge: Option<&str>,
            dpr: f64,
        ) {
            let ctx = &self.ctx;
            let (w, h) = (f64::from(self.canvas.width()), f64::from(self.canvas.height()));
            if ctx.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0).is_err() {
                return;
            }
            let [top, bottom] = back.map(|c| css(c.premul()).unwrap_or_default());
            let gradient = ctx.create_linear_gradient(0.0, 0.0, 0.0, h);
            let _ = gradient.add_color_stop(0.0, &top).and_then(|()| gradient.add_color_stop(1.0, &bottom));
            ctx.set_fill_style_canvas_gradient(&gradient);
            ctx.fill_rect(0.0, 0.0, w, h);
            if let Some(p) = picture {
                let _ = ctx.draw_image_with_image_bitmap_and_dw_and_dh(p, 0.0, 0.0, w, h);
            }
            let _ = ctx.set_line_dash(&js_sys::Array::new());
            ctx.set_line_join("round");
            ctx.set_line_width(1.0);
            for f in faces {
                let Some(fill) = css(f.color.premul()) else { continue };
                ctx.begin_path();
                for (i, p) in f.points.iter().enumerate() {
                    let (x, y) = (f64::from(p[0]) * dpr, f64::from(p[1]) * dpr);
                    if i == 0 { ctx.move_to(x, y) } else { ctx.line_to(x, y) }
                }
                ctx.close_path();
                ctx.set_fill_style_str(&fill);
                ctx.fill();
                // A line in the face's own colour closes the seams between neighbours.
                ctx.set_stroke_style_str(edge.unwrap_or(&fill));
                ctx.stroke();
            }
        }

        /// Paint the marks over the 3D view (device pixels), solid and dashed.
        pub(crate) fn render_over(&mut self, meshes: &[crate::MeshData; 2], dpr: f64) {
            let screen = crate::ViewUniform::screen((self.canvas.width(), self.canvas.height()), dpr, false);
            for (mesh, dash) in meshes.iter().zip([0.0, crate::view3d::DASH]) {
                let groups = build(plan(mesh));
                let d = LayerDraw { visible: true, uniform: screen.with_dash(dash), stencil: Stencil::Off, scissor: None };
                self.ctx.save();
                draw_layer(&self.ctx, groups.iter().map(std::iter::once), &d);
                self.ctx.restore();
            }
        }

        /// Build the paths of the new pieces, drop the ones the scene dropped, and merge the
        /// draw-order groups of piece layer `i`'s shown pieces.
        fn build_pieces(&mut self, scene: &mut Scene, i: usize) -> u64 {
            let mut bytes = 0u64;
            for (key, piece) in scene.drawing.pieces.iter().filter(|(_, p)| p.pending) {
                bytes += piece.mesh.byte_len() as u64;
                self.pieces.insert(*key, build(plan(&piece.mesh)));
            }
            self.pieces.retain(|k, _| scene.drawing.pieces.contains_key(k));
            if let Some((order, generation)) = scene.drawing.layer(i) {
                let groups = crate::drawing::merge_groups(order.iter().map(|k| (*k, self.pieces.get(k).map_or(0, Vec::len))));
                self.drawing.insert(i, (generation, groups));
            }
            scene.uploaded(i);
            bytes
        }

        /// Clip to the layer's scissor rectangle and, inside a viewport, to the mask. False when
        /// nothing of the layer can show.
        fn clip(&self, d: &LayerDraw, mask: Option<&([f64; 6], Path2d)>) -> bool {
            let ctx = &self.ctx;
            if let Some([x, y, w, h]) = d.scissor {
                if w == 0 || h == 0 {
                    return false;
                }
                ctx.begin_path();
                ctx.rect(f64::from(x), f64::from(y), f64::from(w), f64::from(h));
                ctx.clip();
            }
            if d.stencil == Stencil::Inside {
                let Some((t, p)) = mask else { return false };
                if ctx.set_transform(t[0], t[1], t[2], t[3], t[4], t[5]).is_err() {
                    return false;
                }
                ctx.clip_with_path_2d_and_winding(p, CanvasWindingRule::Evenodd);
            }
            true
        }
    }

    fn mask_path(built: &Built) -> Option<Path2d> {
        let p = Path2d::new().ok()?;
        for g in &built.groups {
            for f in &g.fills {
                p.add_path(&f.path);
            }
        }
        Some(p)
    }

    /// Draw a layer's draw-order groups: each group's fills, then hairlines, wide lines and point
    /// markers of all its members (one member per group, except the drawing's merged pieces).
    fn draw_layer<'a, M>(ctx: &OffscreenCanvasRenderingContext2d, groups: impl Iterator<Item = M>, d: &LayerDraw)
    where
        M: Iterator<Item = &'a BuiltGroup> + Clone,
    {
        let t = affine(&d.uniform);
        let k = unit(&t);
        if k == 0.0 || ctx.set_transform(t[0], t[1], t[2], t[3], t[4], t[5]).is_err() {
            return;
        }
        let ppp = f64::from(d.uniform.ppp);
        let dash = dash_pattern(&d.uniform, k).map(|[on, off]| js_sys::Array::of2(&JsValue::from_f64(on), &JsValue::from_f64(off)));
        let solid = js_sys::Array::new();
        ctx.set_line_join("miter");
        for members in groups {
            for g in members.clone() {
                for f in &g.fills {
                    ctx.set_fill_style_str(&f.style);
                    ctx.fill_with_path_2d(&f.path);
                }
            }
            if members.clone().any(|g| !g.lines.is_empty()) {
                // One device pixel whatever the zoom, as the GPU's line primitives.
                ctx.set_line_width(1.0 / k);
                ctx.set_line_cap("butt");
                let _ = ctx.set_line_dash(&solid);
                for s in members.clone().flat_map(|g| &g.lines) {
                    ctx.set_stroke_style_str(&s.style);
                    ctx.stroke_with_path(&s.path);
                }
            }
            if members.clone().any(|g| !g.wide.is_empty()) {
                ctx.set_line_cap("square");
                let _ = ctx.set_line_dash(dash.as_ref().map_or(&solid, |a| a));
                for s in members.clone().flat_map(|g| &g.wide) {
                    ctx.set_line_width(f64::from(s.width) * ppp / k);
                    ctx.set_stroke_style_str(&s.style);
                    ctx.stroke_with_path(&s.path);
                }
            }
            if members.clone().any(|g| !g.dots.is_empty()) {
                // Squares of a fixed size on screen: placed in device pixels.
                if ctx.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0).is_err() {
                    return;
                }
                for dots in members.clone().flat_map(|g| &g.dots) {
                    let side = f64::from(dots.width) * ppp;
                    ctx.set_fill_style_str(&dots.style);
                    for &p in &dots.at {
                        let [x, y] = apply(&t, p);
                        ctx.fill_rect(x - side / 2.0, y - side / 2.0, side, side);
                    }
                }
                if ctx.set_transform(t[0], t[1], t[2], t[3], t[4], t[5]).is_err() {
                    return;
                }
            }
        }
    }
}
