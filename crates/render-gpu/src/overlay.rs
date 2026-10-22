//! Overlays drawn over (or under) the drawing, rebuilt from engine state whenever it changes:
//! grid and axes, the paper sheet, infinite lines, crosshair and pick box, object snap markers,
//! tracking paths, grips and the selection window. Pure geometry in device pixels (x right,
//! y down), written into [`MeshData`] for the screen-space layers; sizes given in points (CSS
//! pixels) are scaled by the device pixel ratio.

use bidcad_engine::doc::color::Rgb;
use bidcad_engine::geom::{Bounds2, Ellipse, Vec2};
use bidcad_engine::render::{DisplayList, Kind, Sheet};
use bidcad_engine::snap::mode;
use bidcad_engine::snap::tracking::{Acquired, PathShape, Track};

use crate::mesh::{MeshData, prim_points};
use crate::theme::{Rgba, Theme};
use crate::view::Camera;

/// Grid lines closer than this many points are coarsened (x5).
pub const GRID_MIN_PX: f64 = 8.0;
/// Most grid lines drawn along one axis (a guard for absurd zooms).
pub const MAX_GRID_LINES: i64 = 2000;
/// Half the side of an object snap marker, in points.
pub const SNAP_MARKER_HALF: f32 = 5.0;
/// Width of snap marker strokes, in points.
pub const SNAP_MARKER_WIDTH: f32 = 2.0;
/// Most selected objects whose grips are drawn (the engine's GRIPOBJLIMIT also applies).
pub const MAX_GRIP_OBJECTS: usize = 200;
/// Most grips drawn in one frame.
pub const MAX_GRIPS: usize = 20_000;

/// Grid spacing adapted to the zoom: multiply the unit by 5 until lines are at least `min_px`
/// apart (`scale`: pixels per unit). At most 40 steps.
pub fn adaptive(unit: f64, scale: f64, min_px: f64) -> f64 {
    let mut u = if unit.is_finite() && unit > 1e-12 { unit } else { 1.0 };
    let mut guard = 0;
    while u * scale < min_px && guard < 40 {
        u *= 5.0;
        guard += 1;
    }
    u
}

/// What the grid needs from the drafting settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSpec {
    pub on: bool,
    pub iso: bool,
    pub unit: Vec2,
    pub major_every: u32,
    /// SNAPBASE and SNAPANG (radians), for the isometric grid.
    pub origin: Vec2,
    pub angle: f64,
}

/// The rectangular or isometric grid and the axes through the origin, as hairlines.
pub fn grid(m: &mut MeshData, cam: &Camera, g: &GridSpec, theme: &Theme) {
    let wb = cam.world_bounds();
    let (w, h) = (cam.canvas.css_width * cam.canvas.dpr, cam.canvas.css_height * cam.canvas.dpr);
    let (minor_c, major_c) = (theme.grid_minor.premul(), theme.grid_major.premul());
    if g.on && g.iso {
        let mut d = if g.unit.y.is_finite() && g.unit.y > 1e-12 { g.unit.y } else { 1.0 };
        for _ in 0..40 {
            if d * 0.866 * cam.css_scale() >= GRID_MIN_PX {
                break;
            }
            d *= 5.0;
        }
        for l in bidcad_engine::snap::iso::grid_lines(wb, d, g.origin, g.angle, g.major_every) {
            m.line(cam.px(l.a), cam.px(l.b), if l.major { major_c } else { minor_c });
        }
    } else if g.on {
        let unit = if g.unit.x.is_finite() && g.unit.x > 1e-12 { g.unit.x } else { 1.0 };
        let minor = adaptive(unit, cam.css_scale(), GRID_MIN_PX);
        let major = minor * f64::from(g.major_every.max(1));
        let range = |lo: f64, hi: f64| {
            let (a, b) = ((lo / minor).floor(), (hi / minor).ceil());
            (a.is_finite() && b.is_finite() && b - a < MAX_GRID_LINES as f64).then_some((a as i64, b as i64))
        };
        let is_major = |v: f64| ((v / major) - (v / major).round()).abs() < 1e-6;
        if let (Some((x0, x1)), Some((y0, y1))) = (range(wb.min.x, wb.max.x), range(wb.min.y, wb.max.y)) {
            for i in x0..=x1 {
                let x = i as f64 * minor;
                let sx = cam.px(Vec2::new(x, 0.0))[0];
                m.line([sx, 0.0], [sx, h as f32], if is_major(x) { major_c } else { minor_c });
            }
            for j in y0..=y1 {
                let y = j as f64 * minor;
                let sy = cam.px(Vec2::new(0.0, y))[1];
                m.line([0.0, sy], [w as f32, sy], if is_major(y) { major_c } else { minor_c });
            }
        }
    }
    // Axes through the origin.
    let o = cam.px(Vec2::ZERO);
    if (0.0..=h as f32).contains(&o[1]) {
        m.line([0.0, o[1]], [w as f32, o[1]], theme.axis_x.premul());
    }
    if (0.0..=w as f32).contains(&o[0]) {
        m.line([o[0], 0.0], [o[0], h as f32], theme.axis_y.premul());
    }
}

/// A layout's sheet: the grey surround is the clear colour; here the shadow, the sheet and (into
/// `dashed`) the printable-area outline.
pub fn sheet(solid: &mut MeshData, dashed: &mut MeshData, cam: &Camera, sh: &Sheet, theme: &Theme) {
    let ppp = cam.canvas.dpr as f32;
    let a = cam.px(Vec2::new(0.0, sh.size.y));
    let b = cam.px(Vec2::new(sh.size.x, 0.0));
    let off = 5.0 * ppp;
    solid.rect_fill([a[0] + off, a[1] + off], [b[0] + off, b[1] + off], theme.paper_shadow.premul());
    solid.rect_fill(a, b, theme.paper.premul());
    if !sh.printable.is_empty() {
        let p = cam.px(Vec2::new(sh.printable.min.x, sh.printable.max.y));
        let q = cam.px(Vec2::new(sh.printable.max.x, sh.printable.min.y));
        dashed.rect_stroke(p, q, theme.printable.premul(), 1.0);
    }
}

/// The two device-pixel ends of an infinite line or ray, reaching beyond the view.
pub fn clip_infinite(cam: &Camera, base: Vec2, dir: Vec2, ray: bool) -> Option<[[f32; 2]; 2]> {
    if !base.is_finite() || !dir.is_finite() || dir.len() < 1e-12 {
        return None;
    }
    let wb = cam.world_bounds();
    let far = (wb.width() + wb.height()) * 2.0 + base.dist(wb.center());
    if !far.is_finite() {
        return None;
    }
    let a = if ray { base } else { base - dir * far };
    let b = base + dir * far;
    let (pa, pb) = (cam.px(a), cam.px(b));
    (pa.iter().chain(&pb).all(|v| v.is_finite())).then_some([pa, pb])
}

/// The infinite lines and rays `prims` of `list` (as their colours on `bg`).
pub fn infinite_lines(m: &mut MeshData, cam: &Camera, list: &DisplayList, prims: &[usize], bg: Rgb) {
    for prim in prims.iter().filter_map(|&i| list.prims.get(i)) {
        let pts = prim_points(list, prim);
        if let (Kind::Infinite { ray }, Some(b), Some(d)) = (prim.kind, pts.first(), pts.get(1))
            && let Some([a, z]) = clip_infinite(cam, *b, *d, ray)
        {
            m.line(a, z, crate::mesh::premultiplied(prim.display_rgb(bg), prim.alpha()));
        }
    }
}

/// The highlight of selected infinite lines: wide, dashed when `dashed` goes to the dashed layer.
pub fn infinite_highlight(m: &mut MeshData, cam: &Camera, list: &DisplayList, prims: &[usize], color: [u8; 4], width: f32) {
    for prim in prims.iter().filter_map(|&i| list.prims.get(i)) {
        let pts = prim_points(list, prim);
        if let (Kind::Infinite { ray }, Some(b), Some(d)) = (prim.kind, pts.first(), pts.get(1))
            && let Some([a, z]) = clip_infinite(cam, *b, *d, ray)
        {
            m.wide(a, z, color, width, 0.0);
        }
    }
}

/// The crosshair cursor at device pixel `at`: arms `len_pt` points long along `axes` (radians,
/// two directions), a gap of `gap_pt` round the centre, and the pick box (`pickbox_half_pt`).
pub fn crosshair(m: &mut MeshData, at: [f32; 2], ppp: f32, len_pt: f32, axes: [f64; 2], pickbox_half_pt: Option<f32>, color: Rgba) {
    let c = color.premul();
    let len = len_pt * ppp;
    let gap = pickbox_half_pt.unwrap_or(0.0) * ppp;
    for a in axes {
        let dir = [a.cos() as f32, -(a.sin() as f32)];
        if !(dir[0].is_finite() && dir[1].is_finite()) {
            continue;
        }
        let p = |k: f32| [at[0] + dir[0] * k, at[1] + dir[1] * k];
        m.wide(p(-len), p(-gap), c, 1.0, 0.0);
        m.wide(p(gap), p(len), c, 1.0, 0.0);
    }
    if let Some(h) = pickbox_half_pt {
        let h = h * ppp;
        m.rect_stroke([at[0] - h, at[1] - h], [at[0] + h, at[1] + h], c, 1.0);
    }
}

/// The pick box half side in points for PICKBOX, or `None` when it is too small to draw.
pub fn pickbox_half(pickbox: f64) -> Option<f32> {
    let half = (pickbox * 1.5) as f32;
    (half.is_finite() && half >= 1.0).then_some(half)
}

/// The marker glyph of object snap `mode` at device pixel `at`.
pub fn snap_marker(m: &mut MeshData, at: [f32; 2], snap_mode: u32, ppp: f32, color: Rgba) {
    let c = color.premul();
    let s = SNAP_MARKER_HALF * ppp;
    let w = SNAP_MARKER_WIDTH;
    let p = |x: f32, y: f32| [at[0] + x, at[1] + y];
    let poly = |m: &mut MeshData, pts: &[[f32; 2]]| m.wide_polyline(pts, c, w);
    let square = |m: &mut MeshData| poly(m, &[p(-s, -s), p(s, -s), p(s, s), p(-s, s), p(-s, -s)]);
    let circle = |m: &mut MeshData, r: f32| {
        let pts: Vec<[f32; 2]> = (0..=24)
            .map(|i| {
                let t = i as f32 / 24.0 * std::f32::consts::TAU;
                p(r * t.cos(), r * t.sin())
            })
            .collect();
        poly(m, &pts);
    };
    let cross = |m: &mut MeshData| {
        poly(m, &[p(-s, -s), p(s, s)]);
        poly(m, &[p(s, -s), p(-s, s)]);
    };
    match snap_mode {
        mode::END => square(m),
        mode::MID => poly(m, &[p(0.0, -s), p(s, s * 0.8), p(-s, s * 0.8), p(0.0, -s)]),
        mode::CEN | mode::GCEN => circle(m, s),
        mode::QUA => poly(m, &[p(0.0, -s), p(s, 0.0), p(0.0, s), p(-s, 0.0), p(0.0, -s)]),
        mode::INT => cross(m),
        mode::APP => {
            cross(m);
            square(m);
        }
        mode::PER => {
            poly(m, &[p(-s, -s), p(-s, s), p(s, s)]);
            poly(m, &[p(-s, 0.0), p(0.0, 0.0), p(0.0, s)]);
        }
        mode::TAN => {
            circle(m, s * 0.8);
            poly(m, &[p(-s, -s), p(s, -s)]);
        }
        mode::NOD => {
            circle(m, s);
            cross(m);
        }
        mode::INS => poly(m, &[p(-s, -s), p(0.0, -s), p(0.0, 0.0), p(s, 0.0), p(s, s), p(-s, s), p(-s, -s)]),
        // Nearest and the rest: an hourglass.
        _ => poly(m, &[p(-s, -s), p(s, -s), p(-s, s), p(s, s), p(-s, -s)]),
    }
}

/// Acquired tracking points (small `+`, `//` for Parallel) into `solid`, and the paths the cursor
/// is on into `dashed`, `far` world units either way of the cursor.
pub fn tracking(solid: &mut MeshData, dashed: &mut MeshData, cam: &Camera, acquired: &[Acquired], track: Option<&Track>, far: f64, color: Rgba) {
    let c = color.premul();
    let k = cam.canvas.dpr as f32;
    for a in acquired.iter().take(64) {
        let at = cam.px(a.at());
        let p = |x: f32, y: f32| [at[0] + x * k, at[1] + y * k];
        if let Acquired::Parallel { .. } = a {
            solid.wide(p(-5.0, 3.0), p(-1.0, -5.0), c, 1.0, 0.0);
            solid.wide(p(1.0, 3.0), p(5.0, -5.0), c, 1.0, 0.0);
        } else {
            solid.wide(p(-4.0, 0.0), p(4.0, 0.0), c, 1.0, 0.0);
            solid.wide(p(0.0, -4.0), p(0.0, 4.0), c, 1.0, 0.0);
        }
    }
    let Some(tr) = track else { return };
    if !tr.point.is_finite() || !far.is_finite() {
        return;
    }
    for path in tr.paths.iter().take(8) {
        let pts: Vec<[f32; 2]> = match path.shape {
            PathShape::Ray { origin, dir } => {
                let back = (tr.point - origin).dot(dir).clamp(0.0, far);
                vec![cam.px(tr.point - dir * back), cam.px(tr.point + dir * far)]
            }
            PathShape::Line { dir, .. } => vec![cam.px(tr.point - dir * far), cam.px(tr.point + dir * far)],
            PathShape::Circle { center, radius, .. } => {
                if !(radius.is_finite() && radius > 0.0) {
                    continue;
                }
                let (a0, span) = (center.angle_to(tr.point), (far / radius).min(std::f64::consts::PI));
                (0..=96).map(|i| cam.px(Vec2::polar(center, radius, a0 - span + span * f64::from(i) / 48.0))).collect()
            }
            PathShape::Ellipse { center, major, ratio, .. } => {
                let r = major.len() * ratio.min(1.0);
                if !(r.is_finite() && r > 0.0) {
                    continue;
                }
                let e = Ellipse::full(center, major, ratio);
                let (t0, span) = (e.param_of(tr.point), (far / r).min(std::f64::consts::PI));
                (0..=96).map(|i| cam.px(e.at_param(t0 - span + span * f64::from(i) / 48.0))).collect()
            }
        };
        dashed.wide_polyline(&pts, c, 1.0);
    }
    if tr.paths.len() > 1 || tr.object.is_some() {
        let at = cam.px(tr.point);
        let p = |x: f32, y: f32| [at[0] + x * k, at[1] + y * k];
        solid.wide(p(-4.0, -4.0), p(4.0, 4.0), c, 1.0, 0.0);
        solid.wide(p(4.0, -4.0), p(-4.0, 4.0), c, 1.0, 0.0);
    }
}

/// How a grip is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GripState {
    Cold,
    /// Under the cursor.
    Hover,
    /// Being edited.
    Hot,
}

/// One grip: a filled square `half_pt` points from its centre with a thin border.
pub fn grip(m: &mut MeshData, at: [f32; 2], half_pt: f32, ppp: f32, state: GripState, theme: &Theme) {
    let h = half_pt.max(1.0) * ppp;
    let fill = match state {
        GripState::Cold => theme.grip,
        GripState::Hover => theme.grip_hover,
        GripState::Hot => theme.grip_hot,
    };
    let (a, b) = ([at[0] - h, at[1] - h], [at[0] + h, at[1] + h]);
    m.rect_fill(a, b, fill.premul());
    m.rect_stroke(a, b, theme.grip_border.premul(), 1.0);
}

/// The fill of a selection window or crossing area (SELECTIONAREA, WINDOWAREACOLOR,
/// CROSSINGAREACOLOR, SELECTIONAREAOPACITY); `None` when areas aren't filled.
pub fn selection_area_fill(s: &bidcad_engine::Settings, crossing: bool) -> Option<Rgba> {
    let aci = if crossing { s.crossingareacolor } else { s.windowareacolor };
    let c = bidcad_engine::doc::color::aci_rgb(aci);
    s.selectionarea.then(|| Rgba::rgb(c.0, c.1, c.2).alpha(f32::from(s.selectionareaopacity.min(100)) / 100.0))
}

/// The pending selection window from `corner` to `cursor` (world): filled, its outline solid
/// blue for a window (dragged to the right) or dashed green for a crossing (to the left).
pub fn selection_window(
    solid: &mut MeshData,
    dashed: &mut MeshData,
    cam: &Camera,
    corner: Vec2,
    cursor: Vec2,
    fill: Option<Rgba>,
    theme: &Theme,
) -> bool {
    let crossing = cursor.x < corner.x;
    let (a, b) = (cam.px(corner), cam.px(cursor));
    let (min, max) = ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]);
    if let Some(f) = fill {
        solid.rect_fill(min, max, f.premul());
    }
    if crossing {
        dashed.rect_stroke(min, max, theme.crossing_stroke.premul(), 1.0);
    } else {
        solid.rect_stroke(min, max, theme.window_stroke.premul(), 1.0);
    }
    crossing
}

/// The outline of a layout viewport (paper units) as a heavy border.
pub fn viewport_border(m: &mut MeshData, cam: &Camera, outline: &[Vec2], color: Rgba) {
    let mut pts: Vec<[f32; 2]> = outline.iter().map(|p| cam.px(*p)).collect();
    if let Some(f) = pts.first().copied() {
        pts.push(f);
    }
    m.wide_polyline(&pts, color.premul(), 3.0);
}

/// The rectangle of a viewport of `center`, `width` x `height` (paper units).
pub fn viewport_rect(center: Vec2, width: f64, height: f64) -> Bounds2 {
    let half = Vec2::new(width / 2.0, height / 2.0);
    Bounds2::new(center - half, center + half)
}
