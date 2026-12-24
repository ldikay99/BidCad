//! Reads the pictures of a drawing ([`bidcad_doc::Picture3d`]) into the pixels that renderers use.

use std::io::Cursor;
use std::sync::{Arc, LazyLock};

use bidcad_doc::{Drawing, Layer3d, Material3d, PictureFile3d, PictureLevel3d, Pixels3d};
use bidcad_geom::Vec3;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::layer::{self, Layers, Spot, Surf};
use crate::pattern::{Sampler, det, linear_to_srgb, srgb_to_linear};
use crate::{MeshPart, SceneMesh};

/// How a graphics card reads the pixels from a buffer: [`words`].
pub const WGSL: &str = include_str!("picture.wgsl");
/// Longest side of a picture as it is drawn; larger files are made smaller.
pub const MAX_SIDE: u32 = 1024;
/// Most pixels a file may have along a side, and most bytes when it is unpacked.
const MAX_FILE_SIDE: u32 = 16_384;
const MAX_UNPACKED: usize = 128 << 20;

/// Linear light of the 256 values of a channel.
static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| std::array::from_fn(|i| srgb_to_linear(i as f32 / 255.0)));

/// Linear light of a stored value.
#[inline]
pub fn linear(v: u8) -> f32 {
    LINEAR.get(usize::from(v)).copied().unwrap_or(1.0)
}

/// Pixels as a file has them: rows from the top, 1 to 4 bytes each (grey, grey and opacity, colour,
/// colour and opacity).
struct Raw {
    width: u32,
    height: u32,
    channels: usize,
    data: Vec<u8>,
}

/// `"PNG"`, `"JPEG"` or `"WebP"`, by how the file begins.
pub fn format(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("PNG"),
        [0xff, 0xd8, 0xff, ..] => Some("JPEG"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("WebP"),
        _ => None,
    }
}

fn allowed(width: u32, height: u32, unpacked: Option<usize>) -> Result<usize, String> {
    if width == 0 || height == 0 {
        return Err("the picture has no pixels".into());
    }
    unpacked
        .filter(|n| *n <= MAX_UNPACKED && width.max(height) <= MAX_FILE_SIDE)
        .ok_or_else(|| format!("the picture is too large ({width} x {height} pixels): make it smaller, {MAX_SIDE} pixels are enough"))
}

fn unpack(bytes: &[u8]) -> Result<Raw, String> {
    let kind = format(bytes).ok_or("the file is not a PNG, JPEG or WebP picture")?;
    let damaged = |e: &dyn std::fmt::Display| format!("the {kind} file is damaged ({e})");
    match kind {
        "PNG" => {
            let mut d = png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: MAX_UNPACKED });
            d.set_transformations(png::Transformations::normalize_to_color8());
            let mut r = d.read_info().map_err(|e| damaged(&e))?;
            let (width, height) = r.info().size();
            let mut data = vec![0; allowed(width, height, r.output_buffer_size())?];
            let o = r.next_frame(&mut data).map_err(|e| damaged(&e))?;
            Ok(Raw { width: o.width, height: o.height, channels: o.color_type.samples(), data })
        }
        "JPEG" => {
            let side = MAX_FILE_SIDE as usize;
            let o = DecoderOptions::default().set_max_width(side).set_max_height(side).jpeg_set_out_colorspace(ColorSpace::RGB);
            let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), o);
            d.decode_headers().map_err(|e| damaged(&e))?;
            let size = |d: &zune_jpeg::JpegDecoder<ZCursor<&[u8]>>| d.info().map_or((0, 0), |i| (u32::from(i.width), u32::from(i.height)));
            let (width, height) = size(&d);
            // A height of 0 is told at the end of the file.
            allowed(width, height.max(1), d.output_buffer_size())?;
            let data = d.decode().map_err(|e| damaged(&e))?;
            let (width, height) = size(&d);
            Ok(Raw { width, height, channels: 3, data })
        }
        _ => {
            let mut d = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|e| damaged(&e))?;
            d.set_memory_limit(MAX_UNPACKED);
            let (width, height) = d.dimensions();
            let mut data = vec![0; allowed(width, height, d.output_buffer_size())?];
            d.read_image(&mut data).map_err(|e| damaged(&e))?;
            Ok(Raw { width, height, channels: if d.has_alpha() { 4 } else { 3 }, data })
        }
    }
}

/// The part of a line of `from` pixels that each of `to` covers: the first pixel, and how much of
/// it and of those after it.
fn shares(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
    let step = f64::from(from) / f64::from(to);
    (0..to)
        .map(|i| {
            let (a, b) = (f64::from(i) * step, (f64::from(i + 1) * step).min(f64::from(from)));
            let first = a.floor();
            let n = ((b - 1e-9).floor() - first).max(0.0) as usize + 1;
            let part = |k: usize| ((b.min(first + k as f64 + 1.0) - a.max(first + k as f64)) / step).max(0.0) as f32;
            (first as usize, (0..n).map(part).collect())
        })
        .collect()
}

/// The mean, in linear light and by opacity, of what each of the new pixels covers. `line(y, out)`
/// gives a line of the old ones: light times opacity, and opacity.
fn shrink(size: (u32, u32), to: (u32, u32), line: impl Fn(usize, &mut Vec<[f32; 4]>)) -> PictureLevel3d {
    let (across, down) = (shares(size.0, to.0), shares(size.1, to.1));
    let mut texels = Vec::with_capacity(to.0 as usize * to.1 as usize);
    let (mut old, mut sum) = (Vec::new(), Vec::new());
    for (first, parts) in &down {
        sum.clear();
        sum.resize(across.len(), [0f32; 4]);
        for (j, part) in parts.iter().enumerate() {
            old.clear();
            line(first + j, &mut old);
            for (s, (first, parts)) in sum.iter_mut().zip(&across) {
                for (p, k) in old.iter().skip(*first).zip(parts) {
                    s.iter_mut().zip(p).for_each(|(s, p)| *s += p * k * part);
                }
            }
        }
        texels.extend(sum.iter().map(|[r, g, b, a]| {
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            [byte(linear_to_srgb(*r)), byte(linear_to_srgb(*g)), byte(linear_to_srgb(*b)), byte(*a)]
        }));
    }
    PictureLevel3d { width: to.0, height: to.1, texels }
}

/// All sizes of a picture from its largest. `texels`: light times opacity as sRGB, and opacity.
pub fn from_texels(key: u64, width: u32, height: u32, mut texels: Vec<[u8; 4]>) -> Pixels3d {
    let (width, height) = (width.clamp(1, MAX_SIDE), height.clamp(1, MAX_SIDE));
    texels.resize(width as usize * height as usize, [0; 4]);
    let mut levels = vec![PictureLevel3d { width, height, texels }];
    while let Some(l) = levels.last().filter(|l| l.width.max(l.height) > 1) {
        let w = l.width as usize;
        let line = |y: usize, out: &mut Vec<[f32; 4]>| {
            let row = l.texels.get(y * w..(y + 1) * w).unwrap_or(&[]);
            out.extend(row.iter().map(|[r, g, b, a]| [linear(*r), linear(*g), linear(*b), f32::from(*a) / 255.0]));
        };
        let next = shrink((l.width, l.height), ((l.width / 2).max(1), (l.height / 2).max(1)), line);
        levels.push(next);
    }
    let [r, g, b, _] = levels.last().and_then(|l| l.texels.first()).copied().unwrap_or_default();
    Pixels3d { key, levels, mean: [r, g, b].map(linear) }
}

/// The texels of every size from this one on, as [`WGSL`] reads them.
pub fn words(p: &Pixels3d, from: usize) -> impl Iterator<Item = u32> + '_ {
    p.levels.iter().skip(from).flat_map(|l| l.texels.iter().map(|t| u32::from_le_bytes(*t)))
}

/// The pixels of a file, or in plain words why it has none.
pub fn read(file: &PictureFile3d) -> Result<Pixels3d, String> {
    let raw = unpack(file.bytes())?;
    let (n, w) = (raw.channels.clamp(1, 4), raw.width as usize);
    if raw.data.len() < w * raw.height as usize * n {
        return Err("the file is damaged (it ends early)".into());
    }
    let (rw, rh) = (raw.width, raw.height);
    let k = (f64::from(MAX_SIDE) / f64::from(rw.max(rh))).min(1.0);
    let to = [rw, rh].map(|v| ((f64::from(v) * k).round() as u32).max(1));
    let rgba = |p: &[u8]| match *p {
        [g] => [g, g, g, 255],
        [g, a] => [g, g, g, a],
        [r, g, b] => [r, g, b, 255],
        [r, g, b, a] => [r, g, b, a],
        _ => [0; 4],
    };
    let line = |y: usize, out: &mut Vec<[f32; 4]>| {
        let row = raw.data.get(y * w * n..(y + 1) * w * n).unwrap_or(&[]);
        out.extend(row.chunks_exact(n).map(|p| {
            let [r, g, b, a] = rgba(p);
            let k = f32::from(a) / 255.0;
            [linear(r) * k, linear(g) * k, linear(b) * k, k]
        }));
    };
    let first = if to == [rw, rh] && !raw.data.chunks_exact(n).any(|p| rgba(p)[3] != 255) {
        raw.data.chunks_exact(n).map(rgba).collect()
    } else {
        shrink((rw, rh), (to[0], to[1]), line).texels
    };
    Ok(from_texels(file.key(), to[0], to[1], first))
}

/// The material with the pixels of the pictures it names; and what is wrong with one.
pub(crate) fn show(d: &Drawing, m: &mut Material3d) -> Option<String> {
    let mut wrong = None;
    for l in &mut m.layers {
        let Some(name) = l.picture_name().map(str::to_string) else { continue };
        match d.picture3d(&name).ok_or_else(|| "there is no such picture in the drawing".to_string()).and_then(|p| p.file.pixels(read)) {
            Ok(p) => l.pixels = Some(p),
            Err(e) => wrong = Some(format!("the picture \"{name}\" of the material \"{}\" is not shown: {e}.", m.name)),
        }
    }
    wrong
}

/// Whether a material shows this picture.
pub fn shows(m: &Material3d, name: &str) -> bool {
    m.layers.iter().filter_map(|l| l.picture_name()).any(|n| n.eq_ignore_ascii_case(name.trim()))
}

/// The pixels a material shows.
pub fn shown(m: &Material3d) -> Option<(&Layer3d, &Arc<Pixels3d>)> {
    m.layers.iter().filter(|l| l.on && l.amount.is_none_or(|a| a > 0.0)).find_map(|l| Some((l, l.picture_name().and(l.pixels.as_ref())?)))
}

/// Whether a material shows a picture that takes the size of what it is on: nothing says how large
/// it is or where.
pub(crate) fn fits(m: &Material3d) -> bool {
    m.layers.iter().any(free)
}

fn free(l: &Layer3d) -> bool {
    l.pixels.is_some() && l.size.is_none() && l.at.is_none() && l.scale.is_none() && !l.repeat
}

/// Such a picture on a surface from `lo` to `hi`, metres.
pub(crate) fn fit(m: &mut Material3d, lo: [f32; 2], hi: [f32; 2]) {
    let whole: [f32; 2] = std::array::from_fn(|k| (hi[k] - lo[k]).max(1e-3));
    for l in m.layers.iter_mut().filter(|l| free(l)) {
        let (sin, cos) = l.turn.filter(|t| t.is_finite()).unwrap_or(0.0).to_radians().sin_cos();
        // Lying on its side it is as wide as the surface is high.
        let [w, h] = if sin.abs() > 0.7072 { [whole[1], whole[0]] } else { whole };
        l.size = Some([w, h]);
        // It turns about its middle.
        l.at = Some([(lo[0] + hi[0] - cos * w + sin * h) / 2.0, (lo[1] + hi[1] - sin * w - cos * h) / 2.0]);
    }
}

/// How far the texture coordinates of a part go. Of a block only the large faces count, not its
/// edges: what is on them belongs to the front.
pub(crate) fn extent(mesh: &SceneMesh, part: &MeshPart) -> Option<([f32; 2], [f32; 2])> {
    let end = part.start.checked_add(part.count)? as usize;
    let tris = mesh.indices.get(part.start as usize..end)?.as_chunks::<3>().0;
    let point = |i: u32| mesh.positions.get(i as usize).map(|p| Vec3::new(p[0].into(), p[1].into(), p[2].into()));
    let cross = |t: &[u32; 3]| {
        let [a, b, c] = t.map(point);
        let (a, b, c) = (a?, b?, c?);
        Some((b - a).cross(c - a))
    };
    // By where they face: the six ways of a die.
    let way = |n: Vec3| {
        let [x, y, z] = [n.x.abs(), n.y.abs(), n.z.abs()];
        let (k, v) = if x >= y && x >= z {
            (0, n.x)
        } else if y >= z {
            (1, n.y)
        } else {
            (2, n.z)
        };
        k * 2 + usize::from(v < 0.0)
    };
    let mut areas = [0.0f64; 6];
    for n in tris.iter().filter_map(cross) {
        if let Some(a) = areas.get_mut(way(n)) {
            *a += n.len();
        }
    }
    let least = areas.iter().fold(0.0f64, |a, b| a.max(*b)) * 0.3;
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for t in tris.iter().filter(|t| cross(t).is_some_and(|n| areas.get(way(n)).is_some_and(|a| *a >= least))) {
        for uv in t.iter().filter_map(|i| mesh.uvs.get(*i as usize)) {
            for k in 0..2 {
                (lo[k], hi[k]) = (lo[k].min(uv[k]), hi[k].max(uv[k]));
            }
        }
    }
    (lo[0] < hi[0] && lo[1] < hi[1]).then_some((lo, hi))
}

/// A material with a picture as images, for files that know neither layers nor placed pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct Print {
    pub width: u32,
    pub height: u32,
    /// Rows from the top of sRGB and 255: the picture on what is below it.
    pub color: Vec<u8>,
    /// Its light in the same form, to be multiplied by `strength`; `None` when it gives none.
    pub light: Option<Vec<u8>>,
    pub strength: f32,
    pub roughness: f32,
    pub metallic: f32,
    /// Where it lies: rows that take metres along the surface (and 1) to parts of the image,
    /// counted from its lower left corner.
    pub place: [[f32; 3]; 2],
    /// Over and over; if not, the outermost pixels go on for ever.
    pub repeat: bool,
}

/// Pixels of the material around a picture that is shown once: whole blocks of a JPEG file, so that
/// they stay of one colour in it.
const MARGIN: u32 = 16;

/// The picture of a material with at most `pixels` along a side; `None` without one.
pub fn print(m: &Material3d, pixels: u32) -> Option<Print> {
    let (l, p) = shown(m)?;
    // Only the picture: other layers follow the world, not the image.
    let m = Material3d { layers: vec![l.clone()], ..m.clone() };
    let layers = Layers::new(&m);
    let a = *layers.iter().next()?;
    let size = p.levels.iter().find(|l| l.width.max(l.height) <= pixels.max(1)).or(p.levels.last())?;
    let margin = if l.repeat { 0 } else { MARGIN };
    let (width, height) = (size.width + 2 * margin, size.height + 2 * margin);
    let (w, h) = (a.scale, a.picture.height);
    let (sin, cos) = det::sincos_turn(a.picture.turn);
    let (pw, ph) = (w / size.width as f32, h / size.height as f32);
    let below = Sampler::new(&m).average();
    let base = Surf { color: below.color, roughness: below.roughness, ..Surf::of(&m) };
    let emission = layer::light(&m);
    let strength = if a.picture.own { l.glow } else { Some(m.emission_strength) }.filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1e4);
    let glows = strength > 0.0 && emission.iter().any(|v| *v > 0.0);
    let byte = |v: f32| (linear_to_srgb(v.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8;
    let n = width as usize * height as usize * 4;
    let (mut color, mut light) = (Vec::with_capacity(n), Vec::with_capacity(if glows { n } else { 0 }));
    let mut middle = base;
    for y in 0..height {
        for x in 0..width {
            let (x, y) = ((x as f32 + 0.5 - margin as f32) * pw, h - (y as f32 + 0.5 - margin as f32) * ph);
            let at = a.picture.at;
            let spot = Spot { uv: [at[0] + x * cos - y * sin, at[1] + x * sin + y * cos], size: pw.min(ph), ..Spot::default() };
            let s = layers.dress(base, &spot);
            color.extend(s.color.map(byte).into_iter().chain([255]));
            if glows {
                light.extend((0..3).map(|k| byte(emission[k] * s.glow[k] / strength)).chain([255]));
            }
            if x > w * 0.5 && x - pw <= w * 0.5 && y > h * 0.5 && y - ph <= h * 0.5 {
                middle = s;
            }
        }
    }
    let (kx, ky) = (size.width as f32 / width as f32, size.height as f32 / height as f32);
    let edge = |n: u32| margin as f32 / n as f32;
    let at = a.picture.at;
    Some(Print {
        width,
        height,
        color,
        light: glows.then_some(light),
        strength,
        roughness: middle.roughness,
        metallic: middle.metallic,
        place: [
            [kx * cos / w, kx * sin / w, edge(width) - kx * (at[0] * cos + at[1] * sin) / w],
            [-ky * sin / h, ky * cos / h, edge(height) - ky * (at[1] * cos - at[0] * sin) / h],
        ],
        repeat: l.repeat,
    })
}

#[cfg(test)]
mod tests;
