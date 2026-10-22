//! The view uniform and the world <-> device-pixel mapping (pure, tested natively).

use bidcad_engine::geom::{Bounds2, Vec2};

/// Bytes of one layer's view uniform: five `vec4<f32>`.
pub const UNIFORM_SIZE: usize = 80;

/// The canvas: its size in CSS pixels and the device pixel ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    pub css_width: f64,
    pub css_height: f64,
    pub dpr: f64,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas { css_width: 1.0, css_height: 1.0, dpr: 1.0 }
    }
}

/// Largest side of the drawing buffer, in device pixels (the WebGL2 floor for textures is
/// 2048; [`Canvas::device_size`] is clamped further by the device's limit).
pub const MAX_DEVICE_PX: u32 = 16_384;

impl Canvas {
    /// A canvas of `w` x `h` CSS pixels at `dpr`; non-finite or non-positive values fall back to
    /// one pixel and a ratio of one.
    pub fn new(w: f64, h: f64, dpr: f64) -> Canvas {
        let pos = |v: f64, d: f64| if v.is_finite() && v > 0.0 { v } else { d };
        Canvas { css_width: pos(w, 0.0), css_height: pos(h, 0.0), dpr: pos(dpr, 1.0).clamp(0.25, 16.0) }
    }
    /// The drawing buffer size in device pixels (`round(css * dpr)`), at most `max` a side;
    /// `None` while either side is zero (nothing to draw into).
    pub fn device_size(&self, max: u32) -> Option<(u32, u32)> {
        let side = |css: f64| {
            let v = (css * self.dpr).round();
            if v.is_finite() && v >= 1.0 { Some((v.min(f64::from(max.max(1)))) as u32) } else { None }
        };
        Some((side(self.css_width)?, side(self.css_height)?))
    }
}

/// A 2D view of a space on the canvas: world centre and visible height (the engine's `View`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub center: Vec2,
    pub height: f64,
    pub canvas: Canvas,
}

impl Camera {
    /// CSS pixels per world unit.
    pub fn css_scale(&self) -> f64 {
        let s = self.canvas.css_height.max(1.0) / self.height;
        if s.is_finite() && s > 0.0 { s } else { 1.0 }
    }
    /// Device pixels per world unit.
    pub fn scale(&self) -> f64 {
        self.css_scale() * self.canvas.dpr
    }
    /// World units per CSS pixel.
    pub fn pixel_size(&self) -> f64 {
        1.0 / self.css_scale()
    }
    /// The canvas centre in device pixels.
    pub fn center_px(&self) -> [f64; 2] {
        [self.canvas.css_width * self.canvas.dpr / 2.0, self.canvas.css_height * self.canvas.dpr / 2.0]
    }
    /// A world point in device pixels (x right, y down), in f64.
    pub fn to_px(&self, p: Vec2) -> [f64; 2] {
        let s = self.scale();
        let c = self.center_px();
        [c[0] + (p.x - self.center.x) * s, c[1] - (p.y - self.center.y) * s]
    }
    /// [`Camera::to_px`] as f32 (the screen-space overlay layers' position units).
    pub fn px(&self, p: Vec2) -> [f32; 2] {
        let q = self.to_px(p);
        [q[0] as f32, q[1] as f32]
    }
    /// The world point under device pixel `p`.
    pub fn to_world(&self, p: [f64; 2]) -> Vec2 {
        let s = self.scale();
        let c = self.center_px();
        Vec2::new(self.center.x + (p[0] - c[0]) / s, self.center.y - (p[1] - c[1]) / s)
    }
    /// The world area on the canvas.
    pub fn world_bounds(&self) -> Bounds2 {
        let w = self.canvas.css_width * self.canvas.dpr;
        let h = self.canvas.css_height * self.canvas.dpr;
        Bounds2::new(self.to_world([0.0, h]), self.to_world([w, 0.0]))
    }
}

/// Tessellation band of a zoom: `floor(log2(world units per pixel))`; the band changes every
/// 2x of zoom.
pub fn band(px: f64) -> i32 {
    let b = px.max(1e-300).log2().floor();
    if b.is_finite() { b.clamp(-1000.0, 1000.0) as i32 } else { 0 }
}

/// The area a display list is built for: each view with half its larger side of margin all
/// round (panning by up to that much doesn't rebuild), joined. `None` (everything) when a view
/// isn't usable.
pub fn build_window(views: &[Bounds2]) -> Option<Bounds2> {
    let mut w = Bounds2::EMPTY;
    for v in views {
        let side = v.width().max(v.height());
        if v.is_empty() || !side.is_finite() || !v.center().is_finite() {
            return None;
        }
        w = w.union(&v.expand(side * 0.5));
    }
    (!w.is_empty()).then_some(w)
}

/// How the stencil buffer takes part in a layer's draw: a clipped viewport's outline flips a
/// stencil bit ([`Stencil::Mask`], even-odd), then its contents draw only where the bit is set
/// ([`Stencil::Inside`]). The stencil is cleared every frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stencil {
    #[default]
    Off,
    Mask,
    Inside,
}

/// Affine transform applied to origin-relative positions: linear part `a, b, c, d` (as the
/// engine's `Mat3`) and translation.
pub const IDENTITY_XFORM: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// One layer's view uniform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewUniform {
    /// `origin - view centre` (world units, computed in f64 and then cast).
    pub offset: [f32; 2],
    /// Device pixels per position unit.
    pub scale: f32,
    /// The target is an sRGB format: the shader linearises colours.
    pub linear_out: bool,
    /// Where position (0, 0) + offset lands, in device pixels.
    pub center: [f32; 2],
    /// Render target size in device pixels.
    pub target: [f32; 2],
    /// Device pixels per point (CSS pixel).
    pub ppp: f32,
    /// Dash period in points (0 = solid).
    pub dash: f32,
    pub xform: [f32; 6],
}

impl ViewUniform {
    /// World-space geometry stored relative to `origin`, seen through `cam`.
    pub fn world(cam: &Camera, origin: Vec2, target: (u32, u32), linear_out: bool) -> ViewUniform {
        let c = cam.center_px();
        let off = |o: f64, v: f64| {
            let d = (o - v) as f32;
            if d.is_finite() { d } else { 0.0 }
        };
        ViewUniform {
            offset: [off(origin.x, cam.center.x), off(origin.y, cam.center.y)],
            scale: cam.scale() as f32,
            linear_out,
            center: [c[0] as f32, c[1] as f32],
            target: [target.0.max(1) as f32, target.1.max(1) as f32],
            ppp: cam.canvas.dpr as f32,
            dash: 0.0,
            xform: IDENTITY_XFORM,
        }
    }

    /// Geometry already in device pixels (x right, y down): the per-frame overlays.
    pub fn screen(target: (u32, u32), dpr: f64, linear_out: bool) -> ViewUniform {
        ViewUniform {
            offset: [0.0, 0.0],
            scale: 1.0,
            linear_out,
            center: [0.0, 0.0],
            target: [target.0.max(1) as f32, target.1.max(1) as f32],
            ppp: dpr as f32,
            dash: 0.0,
            // y' = -y: the shader flips y back, so positions come out as given.
            xform: [1.0, 0.0, 0.0, -1.0, 0.0, 0.0],
        }
    }

    pub fn with_dash(mut self, dash: f32) -> ViewUniform {
        self.dash = if dash.is_finite() && dash > 0.0 { dash } else { 0.0 };
        self
    }

    pub fn with_xform(mut self, xform: [f32; 6]) -> ViewUniform {
        if xform.iter().all(|v| v.is_finite()) {
            self.xform = xform;
        }
        self
    }

    /// The 80 bytes the shader reads (`struct View`).
    pub fn bytes(&self) -> [u8; UNIFORM_SIZE] {
        let [ma, mb, mc, md, tx, ty] = self.xform;
        let v: [f32; 20] = [
            self.offset[0],
            self.offset[1],
            self.scale,
            if self.linear_out { 1.0 } else { 0.0 },
            self.center[0],
            self.center[1],
            self.target[0],
            self.target[1],
            self.ppp,
            self.dash,
            0.0,
            0.0,
            ma,
            mb,
            mc,
            md,
            tx,
            ty,
            0.0,
            0.0,
        ];
        let mut out = [0u8; UNIFORM_SIZE];
        for (dst, f) in out.as_chunks_mut::<4>().0.iter_mut().zip(v) {
            *dst = f.to_le_bytes();
        }
        out
    }
}
