//! A scene ready to render in Blender: a GLB file and a Python script that opens it.
//!
//! GLB carries the objects, materials, lights and cameras. The script does what the format
//! cannot say: collections, real area lights, sun, sky, exposure and render settings. It also
//! renders or saves without a window (`blender -b -P model.py -- --render out.png`).

use bidcad_scene::Scene;
use serde_json::json;

use super::daylight;
use super::glb::{GlbOptions, write_glb};
use super::{InfoOf, TexturesOf, file_stem, sun_direction};
use crate::{IoError, Result};

/// The script; `@GLB@` and `@SETTINGS@` are replaced by string literals.
const SCRIPT: &str = include_str!("blender_script.py");

/// How [`write_blender`] writes.
#[derive(Clone, Copy, Default)]
pub struct BlenderOptions<'a> {
    /// Name of the files and the scene; "model" when empty.
    pub name: &'a str,
    /// Images of materials with a pattern.
    pub textures: Option<TexturesOf<'a>>,
    /// Schedule data of the objects.
    pub info: Option<InfoOf<'a>>,
}

/// `<name>.glb` and `<name>.py`, to keep in one folder.
pub fn write_blender(scene: &Scene, opts: &BlenderOptions) -> Result<Vec<(String, Vec<u8>)>> {
    let stem = file_stem(opts.name);
    let glb = write_glb(scene, &GlbOptions { name: opts.name, textures: opts.textures, info: opts.info, sun: false, ground: true })?;
    let s = &scene.settings;
    let or = |v: f64, d: f64| if v.is_finite() { v } else { d };
    let to_sun = sun_direction(s);
    let (lo, hi) = scene.bounds.unwrap_or_default();
    let finite = |v: bidcad_geom::Vec3| if v.is_finite() { [v.x, v.y, v.z] } else { [0.0; 3] };
    let light = daylight::daylight(s);
    // Four digits are more than the eye tells apart.
    let short = |v: f64| format!("{v:.3e}").parse::<f64>().unwrap_or(0.0);
    let settings = json!({
        "name": if opts.name.trim().is_empty() { "Model" } else { opts.name.trim() },
        "sunDirection": [to_sun.x, to_sun.y, to_sun.z],
        "sunLight": light.sun,
        "ground": light.ground.map(short),
        "sky": light.sky.iter().flatten().copied().map(short).collect::<Vec<f64>>(),
        "skyRows": daylight::ROWS,
        "lamps": light.lamps,
        "exposure": or(s.exposure, 0.0),
        "camera": s.camera.trim().to_ascii_uppercase(),
        "width": s.width.clamp(16, 32768),
        "height": s.height.clamp(16, 32768),
        "samples": s.samples.clamp(1, 1 << 20),
        "low": finite(lo),
        "high": finite(hi),
    });
    // A JSON string is a valid Python string.
    let literal = |t: &str| serde_json::to_string(t).map_err(|e| IoError::Format(format!("Blender script: {e}")));
    let script = SCRIPT.replacen("\"@SETTINGS@\"", &literal(&settings.to_string())?, 1).replacen("\"@GLB@\"", &literal(&format!("{stem}.glb"))?, 1);
    Ok(vec![(format!("{stem}.glb"), glb), (format!("{stem}.py"), script.into_bytes())])
}
