//! Display list -> GPU vertex data (pure Rust, tested natively).
//!
//! Three buffers per mesh: hairline segments (`lines`, two 12-byte vertices each), filled
//! triangles (`tris`, three 12-byte vertices each) and wide lines / point markers (`quads`, one
//! 28-byte instance per segment, drawn as a screen-space rectangle by `vs_quad`). Positions are
//! `f32` relative to a per-build origin (the difference is taken in `f64` first), colours are
//! premultiplied sRGB bytes. A wipeout starts a new draw-order group ([`MeshData::breaks`]).

use std::ops::Range;

use bidcad_engine::doc::color::Rgb;
use bidcad_engine::geom::{Bounds2, Vec2};
use bidcad_engine::render::{DPrim, DisplayList, Kind};

/// Line/triangle vertex: position (2 x f32, relative to the origin) + colour (4 x u8, sRGB,
/// premultiplied by its alpha).
pub const VERTEX_SIZE: usize = 12;
/// Wide-line / point instance: a, b (2 x f32 each) + colour (4 x u8) + width in points (f32) +
/// length along its polyline before `a` (f32, in the layer's position units; dashing).
pub const INSTANCE_SIZE: usize = 28;
/// Vertices (or instances) per GPU buffer at most; divisible by 2 and 3 so no segment or
/// triangle straddles two buffers. Smaller when the device's buffer limit asks for it
/// ([`chunk_len`]).
pub const CHUNK: usize = 4_194_300;
/// Point markers are 1.5 x 1.5 points.
pub const POINT_SIZE: f32 = 1.5;
/// Opacity of filled areas in the selection and hover highlight: see-through, so lines and text
/// on (and under) a highlighted hatch stay visible.
pub const HIGHLIGHT_FILL_ALPHA: f32 = 0.5;

/// CPU-side vertex data for one layer, waiting to be uploaded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub lines: Vec<u8>,
    pub tris: Vec<u8>,
    pub quads: Vec<u8>,
    /// Draw-order breaks, one before each wipeout mask: the fill vertices, line vertices and
    /// quad instances drawn before it. Each group is drawn fills, lines, quads in turn.
    pub breaks: Vec<[usize; 3]>,
}

impl MeshData {
    pub fn line_vertices(&self) -> usize {
        self.lines.len() / VERTEX_SIZE
    }
    pub fn tri_vertices(&self) -> usize {
        self.tris.len() / VERTEX_SIZE
    }
    pub fn quad_instances(&self) -> usize {
        self.quads.len() / INSTANCE_SIZE
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.tris.is_empty() && self.quads.is_empty()
    }
    /// Bytes held (for statistics).
    pub fn byte_len(&self) -> usize {
        self.lines.len() + self.tris.len() + self.quads.len()
    }
    /// Append `other` after this mesh's elements (drawn on top), its breaks moved past them.
    pub fn append(&mut self, other: &MeshData) {
        let off = [self.tri_vertices(), self.line_vertices(), self.quad_instances()];
        self.breaks.extend(other.breaks.iter().map(|b| [b[0].saturating_add(off[0]), b[1].saturating_add(off[1]), b[2].saturating_add(off[2])]));
        self.lines.extend_from_slice(&other.lines);
        self.tris.extend_from_slice(&other.tris);
        self.quads.extend_from_slice(&other.quads);
    }
    /// Element totals: fill vertices, line vertices, quad instances (the order of a break).
    pub fn totals(&self) -> [usize; 3] {
        [self.tri_vertices(), self.line_vertices(), self.quad_instances()]
    }
    /// Empty it, keeping the allocations (per-frame overlay meshes are rebuilt in place).
    pub fn clear(&mut self) {
        self.lines.clear();
        self.tris.clear();
        self.quads.clear();
        self.breaks.clear();
    }

    /// A hairline from `a` to `b` (layer units).
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], c: [u8; 4]) {
        if finite2(a) && finite2(b) {
            push_vertex(&mut self.lines, a, c);
            push_vertex(&mut self.lines, b, c);
        }
    }
    /// A filled triangle.
    pub fn tri(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], col: [u8; 4]) {
        if finite2(a) && finite2(b) && finite2(c) {
            push_vertex(&mut self.tris, a, col);
            push_vertex(&mut self.tris, b, col);
            push_vertex(&mut self.tris, c, col);
        }
    }
    /// A wide segment `width` points wide; `start` is the length along its polyline before `a`
    /// (dash phase).
    pub fn wide(&mut self, a: [f32; 2], b: [f32; 2], c: [u8; 4], width: f32, start: f32) {
        if finite2(a) && finite2(b) && width.is_finite() && start.is_finite() {
            push_instance(&mut self.quads, a, b, c, width, start);
        }
    }
    /// A wide polyline; the dash phase runs on along it.
    pub fn wide_polyline(&mut self, pts: &[[f32; 2]], c: [u8; 4], width: f32) {
        let mut run = 0.0f32;
        for w in pts.windows(2) {
            if let [a, b] = w {
                self.wide(*a, *b, c, width, run);
                run += ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            }
        }
    }
    /// An axis-aligned filled rectangle.
    pub fn rect_fill(&mut self, min: [f32; 2], max: [f32; 2], c: [u8; 4]) {
        let (a, b, cc, d) = ([min[0], min[1]], [max[0], min[1]], [max[0], max[1]], [min[0], max[1]]);
        self.tri(a, b, cc, c);
        self.tri(a, cc, d, c);
    }
    /// An axis-aligned rectangle outline `width` points wide (closed, the dash running on).
    pub fn rect_stroke(&mut self, min: [f32; 2], max: [f32; 2], c: [u8; 4], width: f32) {
        let pts = [[min[0], min[1]], [max[0], min[1]], [max[0], max[1]], [min[0], max[1]], [min[0], min[1]]];
        self.wide_polyline(&pts, c, width);
    }
}

fn finite2(p: [f32; 2]) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

/// `p` relative to `origin`, subtracted in f64 before the cast; `None` when it is not finite
/// (a hostile vertex, or one too far from the origin for f32).
pub fn rel(p: Vec2, origin: Vec2) -> Option<[f32; 2]> {
    let q = [(p.x - origin.x) as f32, (p.y - origin.y) as f32];
    finite2(q).then_some(q)
}

fn push_vertex(out: &mut Vec<u8>, p: [f32; 2], c: [u8; 4]) {
    out.extend_from_slice(&p[0].to_le_bytes());
    out.extend_from_slice(&p[1].to_le_bytes());
    out.extend_from_slice(&c);
}

fn push_instance(out: &mut Vec<u8>, a: [f32; 2], b: [f32; 2], c: [u8; 4], width: f32, start: f32) {
    for v in [a[0], a[1], b[0], b[1]] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&c);
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
}

/// The points of a primitive; empty when its range is outside the list (a hostile or
/// truncated list never panics here, unlike an unchecked `start + len`).
pub fn prim_points<'a>(list: &'a DisplayList, p: &DPrim) -> &'a [Vec2] {
    let src = match p.kind {
        Kind::Tris | Kind::Mask => &list.tris,
        _ => &list.verts,
    };
    let start = p.start as usize;
    match start.checked_add(p.len as usize) {
        Some(end) => src.get(start..end).unwrap_or(&[]),
        None => &[],
    }
}

/// Lineweight in screen points for a primitive, or `None` for a hairline.
pub fn wide_width(lw: f32, lwdisplay: bool) -> Option<f32> {
    if !lwdisplay || lw.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    let w = (lw * 3.78).clamp(1.0, 12.0);
    (w > 1.0).then_some(w)
}

/// `c` with alpha `a`, premultiplied (as the pipelines blend).
pub fn premultiplied(c: Rgb, a: u8) -> [u8; 4] {
    let k = |v: u8| u8::try_from((u32::from(v) * u32::from(a) + 127) / 255).unwrap_or(v);
    [k(c.0), k(c.1), k(c.2), a]
}

/// A premultiplied colour at `alpha` (0..=1) opacity.
pub fn translucent(c: [u8; 4], alpha: f32) -> [u8; 4] {
    let a = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 1.0 };
    let m = |v: u8| (f32::from(v) * a).round().clamp(0.0, 255.0) as u8;
    [m(c[0]), m(c[1]), m(c[2]), m(c[3])]
}

/// Convert a display list into vertex data relative to `origin`, colours resolved against `bg`
/// (the model-space canvas, or the paper for a layout). Infinite lines are not meshed: they are
/// clipped to the view every frame.
pub fn build_mesh(list: &DisplayList, origin: Vec2, bg: Rgb, lwdisplay: bool) -> MeshData {
    let mut m = MeshData::default();
    reserve_for(&mut m, std::iter::once(list));
    build_mesh_into(&mut m, list, origin, bg, lwdisplay);
    m
}

/// Reserve room in `m` for the hairlines and fills of `lists` (at most 64 MB per stream up
/// front; the vectors still grow past it when needed).
pub fn reserve_for<'a>(m: &mut MeshData, lists: impl IntoIterator<Item = &'a DisplayList>) {
    const RESERVE: usize = 64 << 20;
    let (mut lines, mut tris) = (0usize, 0usize);
    for l in lists {
        lines = lines.saturating_add(l.segment_count().saturating_mul(2 * VERTEX_SIZE));
        tris = tris.saturating_add(l.tris.len().saturating_mul(VERTEX_SIZE));
    }
    m.lines.reserve(lines.min(RESERVE));
    m.tris.reserve(tris.min(RESERVE));
}

/// [`build_mesh`] appending to `m`: the mesh of lists meshed one after another into one
/// [`MeshData`] is the mesh of the lists appended into one display list (wipeout breaks count
/// everything before them).
pub fn build_mesh_into(m: &mut MeshData, list: &DisplayList, origin: Vec2, bg: Rgb, lwdisplay: bool) {
    for prim in &list.prims {
        let col = premultiplied(prim.display_rgb(bg), prim.alpha());
        let pts = prim_points(list, prim);
        match prim.kind {
            Kind::Polyline => match wide_width(prim.lw, lwdisplay) {
                Some(w) => {
                    for s in pts.windows(2) {
                        if let [a, b] = s
                            && let (Some(a), Some(b)) = (rel(*a, origin), rel(*b, origin))
                        {
                            m.wide(a, b, col, w, 0.0);
                        }
                    }
                }
                None => {
                    for s in pts.windows(2) {
                        if let [a, b] = s
                            && let (Some(a), Some(b)) = (rel(*a, origin), rel(*b, origin))
                        {
                            m.line(a, b, col);
                        }
                    }
                }
            },
            Kind::Tris => push_tris(m, pts, origin, col),
            Kind::Mask => {
                m.breaks.push([m.tri_vertices(), m.line_vertices(), m.quad_instances()]);
                push_tris(m, pts, origin, [bg.0, bg.1, bg.2, 255]);
            }
            Kind::Point => {
                if let Some(p) = pts.first().and_then(|q| rel(*q, origin)) {
                    m.wide(p, p, col, POINT_SIZE, 0.0);
                }
            }
            Kind::Infinite { .. } => {}
        }
    }
}

fn push_tris(m: &mut MeshData, pts: &[Vec2], origin: Vec2, col: [u8; 4]) {
    for t in pts.as_chunks::<3>().0 {
        if let [a, b, c] = t
            && let (Some(a), Some(b), Some(c)) = (rel(*a, origin), rel(*b, origin), rel(*c, origin))
        {
            m.tri(a, b, c, col);
        }
    }
}

/// Vertex data drawing primitives `prims` of `list` in `color` (premultiplied): the selection or
/// hover highlight. Lines become `width`-point quads with a running dash phase; fills are filled
/// see-through, or with `dashed` (SELECTIONEFFECT 0) outlined; a wipeout is always outlined
/// (filling it would hide the drawing). Infinite lines are left to the per-frame overlay.
/// Deterministic: rebuilding gives identical bytes (the dashes never crawl).
pub fn build_highlight_mesh(list: &DisplayList, prims: &[usize], origin: Vec2, color: [u8; 4], width: f32, dashed: bool) -> MeshData {
    let mut m = MeshData::default();
    let run_line = |m: &mut MeshData, pts: &[Vec2]| {
        let mut run = 0.0f64;
        for s in pts.windows(2) {
            if let [a, b] = s {
                if let (Some(pa), Some(pb)) = (rel(*a, origin), rel(*b, origin)) {
                    m.wide(pa, pb, color, width, run as f32);
                }
                let d = a.dist(*b);
                if d.is_finite() {
                    run += d;
                }
            }
        }
    };
    for prim in prims.iter().filter_map(|&i| list.prims.get(i)) {
        let pts = prim_points(list, prim);
        match prim.kind {
            Kind::Polyline => run_line(&mut m, pts),
            Kind::Point => {
                if let Some(p) = pts.first().and_then(|q| rel(*q, origin)) {
                    m.wide(p, p, color, 3.0, 0.0);
                }
            }
            Kind::Tris if !dashed => push_tris(&mut m, pts, origin, translucent(color, HIGHLIGHT_FILL_ALPHA)),
            Kind::Tris | Kind::Mask => {
                // `DisplayList::fill_outlines` adds `start + len` unchecked: only valid ranges.
                if !pts.is_empty() {
                    for line in list.fill_outlines(prim) {
                        run_line(&mut m, &line);
                    }
                }
            }
            Kind::Infinite { .. } => {}
        }
    }
    m
}

/// The vertex origin for a display list seen at `view_center` / `view_height`: the list's centre
/// normally; at deep zoom (the view much smaller than the drawing) a point near the view, snapped
/// to a coarse grid so panning re-uploads only every few dozen screens. Non-finite or empty
/// inputs fall back to the list's centre, or zero.
pub fn choose_origin(bounds: &Bounds2, view_center: Vec2, view_height: f64) -> Vec2 {
    let size = bounds.width().max(bounds.height());
    let fallback = if bounds.is_empty() || !bounds.center().is_finite() { Vec2::ZERO } else { bounds.center() };
    if bounds.is_empty()
        || !view_center.is_finite()
        || view_height.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        || !view_height.is_finite()
        || view_height * 2000.0 >= size
    {
        return fallback;
    }
    let step = view_height * 64.0;
    let o = Vec2::new((view_center.x / step).round() * step, (view_center.y / step).round() * step);
    if o.is_finite() { o } else { fallback }
}

/// Elements (vertices or instances of `stride` bytes) per GPU buffer: [`CHUNK`], or fewer so a
/// buffer stays within `max_buffer_size`; a multiple of 6 (no segment or triangle is split).
pub fn chunk_len(stride: usize, max_buffer_size: u64) -> usize {
    let stride = stride.max(1);
    let by_limit = usize::try_from(max_buffer_size).unwrap_or(usize::MAX) / stride;
    let n = CHUNK.min(by_limit);
    (n - n % 6).max(6)
}

/// For batches holding `counts` elements each, call `f(batch index, range)` for the parts that
/// cover `range` of the batches laid end to end. No allocation (it runs per draw call).
pub fn for_each_batch_range(counts: &[u32], range: Range<usize>, mut f: impl FnMut(usize, Range<u32>)) {
    let mut off = 0usize;
    for (j, &n) in counts.iter().enumerate() {
        let n = n as usize;
        let end = off.saturating_add(n);
        let (lo, hi) = (range.start.max(off), range.end.min(end));
        if lo < hi {
            let (a, b) = (u32::try_from(lo - off).unwrap_or(u32::MAX), u32::try_from(hi - off).unwrap_or(u32::MAX));
            f(j, a..b);
        }
        off = end;
    }
}

/// [`for_each_batch_range`] collected (tests).
pub fn batch_ranges(counts: &[u32], range: Range<usize>) -> Vec<(usize, Range<u32>)> {
    let mut out = Vec::new();
    for_each_batch_range(counts, range, |j, r| out.push((j, r)));
    out
}
