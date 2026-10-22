//! Canvas colours. The UI sends its design tokens as CSS colours (protocol `settings.set
//! {theme}`); [`Theme::set`] takes them by name. The built-in values are the dark theme's and
//! only stand in until the UI's tokens arrive (or for tokens the protocol does not carry yet).

use bidcad_engine::doc::color::Rgb;

/// A straight (not premultiplied) sRGB colour with alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba(r, g, b, 255)
    }
    pub fn to_rgb(self) -> Rgb {
        Rgb(self.0, self.1, self.2)
    }
    /// Premultiplied bytes, as the vertex data carries colours.
    pub fn premul(self) -> [u8; 4] {
        crate::mesh::premultiplied(self.to_rgb(), self.3)
    }
    /// This colour at `opacity` (0..=1) times its own alpha.
    pub fn alpha(self, opacity: f32) -> Rgba {
        let o = if opacity.is_finite() { opacity.clamp(0.0, 1.0) } else { 1.0 };
        Rgba(self.0, self.1, self.2, (f32::from(self.3) * o).round().clamp(0.0, 255.0) as u8)
    }
    /// Relative luminance (0 black .. 1 white).
    pub fn luminance(self) -> f32 {
        (0.299 * f32::from(self.0) + 0.587 * f32::from(self.1) + 0.114 * f32::from(self.2)) / 255.0
    }
    /// The colour as a wgpu clear colour (sRGB values in 0..=1, opaque).
    pub fn to_f64(self) -> [f64; 4] {
        [f64::from(self.0) / 255.0, f64::from(self.1) / 255.0, f64::from(self.2) / 255.0, 1.0]
    }
}

/// Every colour the canvas draws that does not come from the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub background: Rgba,
    pub paper: Rgba,
    /// Around the sheet in a layout.
    pub paper_surround: Rgba,
    pub paper_shadow: Rgba,
    /// The printable-area outline on the sheet.
    pub printable: Rgba,
    pub grid_minor: Rgba,
    pub grid_major: Rgba,
    pub axis_x: Rgba,
    pub axis_y: Rgba,
    pub selection: Rgba,
    pub hover: Rgba,
    pub grip: Rgba,
    pub grip_hot: Rgba,
    pub grip_hover: Rgba,
    pub grip_border: Rgba,
    pub snap: Rgba,
    pub crosshair: Rgba,
    pub window_stroke: Rgba,
    pub crossing_stroke: Rgba,
    /// The border of the layout viewport being worked in.
    pub viewport_border: Rgba,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::dark()
    }
}

impl Theme {
    pub fn dark() -> Theme {
        Theme {
            background: Rgba::rgb(0x22, 0x28, 0x2f),
            paper: Rgba::rgb(0xff, 0xff, 0xff),
            paper_surround: Rgba::rgb(0x50, 0x57, 0x63),
            paper_shadow: Rgba(0, 0, 0, 110),
            printable: Rgba::rgb(150, 150, 150),
            grid_minor: Rgba::rgb(0x29, 0x30, 0x3a),
            grid_major: Rgba::rgb(0x31, 0x39, 0x45),
            axis_x: Rgba::rgb(0x56, 0x28, 0x29),
            axis_y: Rgba::rgb(0x28, 0x4a, 0x2e),
            selection: Rgba::rgb(0x4a, 0x8f, 0xff),
            hover: Rgba::rgb(0x9c, 0xc6, 0xff),
            grip: Rgba::rgb(0x2f, 0x6b, 0xff),
            grip_hot: Rgba::rgb(0xff, 0x3b, 0x3b),
            grip_hover: Rgba::rgb(0xff, 0x7f, 0x9f),
            grip_border: Rgba::rgb(0x10, 0x30, 0x80),
            snap: Rgba::rgb(0x2f, 0xd0, 0x62),
            crosshair: Rgba::rgb(0xe8, 0xe8, 0xe8),
            window_stroke: Rgba::rgb(0x6f, 0xa8, 0xff),
            crossing_stroke: Rgba::rgb(0x7f, 0xe0, 0x7f),
            viewport_border: Rgba::rgb(0x2a, 0x2a, 0x2a),
        }
    }

    pub fn light() -> Theme {
        Theme {
            background: Rgba::rgb(0xfa, 0xfb, 0xfc),
            grid_minor: Rgba::rgb(0xec, 0xee, 0xf1),
            grid_major: Rgba::rgb(0xdb, 0xdf, 0xe4),
            axis_x: Rgba::rgb(0xec, 0xb6, 0xb6),
            axis_y: Rgba::rgb(0xb6, 0xdf, 0xbc),
            crosshair: Rgba::rgb(0x20, 0x20, 0x20),
            window_stroke: Rgba::rgb(0x1f, 0x5f, 0xd0),
            crossing_stroke: Rgba::rgb(0x1f, 0x9a, 0x3a),
            ..Theme::dark()
        }
    }

    /// Set the token `name` (camelCase, as the protocol names them) from a CSS colour. False when
    /// the name is unknown or the colour can't be read; the old colour stays.
    pub fn set(&mut self, name: &str, css: &str) -> bool {
        let Some(c) = parse_css_color(css) else { return false };
        let slot = match name {
            "background" => &mut self.background,
            "paper" => &mut self.paper,
            "paperSurround" => &mut self.paper_surround,
            "gridMinor" => &mut self.grid_minor,
            "gridMajor" => &mut self.grid_major,
            "axisX" => &mut self.axis_x,
            "axisY" => &mut self.axis_y,
            "selection" => &mut self.selection,
            "hover" => &mut self.hover,
            "grip" => &mut self.grip,
            "gripHot" => &mut self.grip_hot,
            "gripHover" => &mut self.grip_hover,
            "snap" => &mut self.snap,
            "crosshair" => &mut self.crosshair,
            "windowStroke" => &mut self.window_stroke,
            "crossingStroke" => &mut self.crossing_stroke,
            _ => return false,
        };
        *slot = c;
        true
    }

    /// Whether the model-space background is light (colour 7 then draws black).
    pub fn light_background(&self) -> bool {
        self.background.luminance() > 0.5
    }
}

/// Read a CSS colour: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb(r, g, b)`, `rgba(r, g, b, a)`
/// (commas or spaces, `/` before alpha, alpha as 0..1 or a percentage), `white`, `black`,
/// `transparent`. Anything else is `None`.
pub fn parse_css_color(s: &str) -> Option<Rgba> {
    let s = s.trim();
    if s.len() > 64 {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    match lower.as_str() {
        "white" => return Some(Rgba::rgb(255, 255, 255)),
        "black" => return Some(Rgba::rgb(0, 0, 0)),
        "transparent" => return Some(Rgba(0, 0, 0, 0)),
        _ => {}
    }
    if let Some(hex) = lower.strip_prefix('#') {
        let digit = |i: usize| hex.get(i..i + 1).and_then(|d| u8::from_str_radix(d, 16).ok());
        let pair = |i: usize| hex.get(i..i + 2).and_then(|d| u8::from_str_radix(d, 16).ok());
        return match hex.len() {
            3 | 4 => {
                let d = |i| digit(i).map(|v| v * 17);
                Some(Rgba(d(0)?, d(1)?, d(2)?, if hex.len() == 4 { d(3)? } else { 255 }))
            }
            6 | 8 => Some(Rgba(pair(0)?, pair(2)?, pair(4)?, if hex.len() == 8 { pair(6)? } else { 255 })),
            _ => None,
        };
    }
    let inner = lower.strip_prefix("rgba(").or_else(|| lower.strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split([',', ' ', '/']).map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let channel = |t: &str| -> Option<u8> {
        let v = match t.strip_suffix('%') {
            Some(p) => p.parse::<f64>().ok()? * 2.55,
            None => t.parse::<f64>().ok()?,
        };
        v.is_finite().then(|| v.round().clamp(0.0, 255.0) as u8)
    };
    let alpha = |t: &str| -> Option<u8> {
        let v = match t.strip_suffix('%') {
            Some(p) => p.parse::<f64>().ok()? / 100.0,
            None => t.parse::<f64>().ok()?,
        };
        v.is_finite().then(|| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
    };
    let a = match parts.get(3) {
        Some(t) => alpha(t)?,
        None => 255,
    };
    Some(Rgba(channel(parts.first()?)?, channel(parts.get(1)?)?, channel(parts.get(2)?)?, a))
}
