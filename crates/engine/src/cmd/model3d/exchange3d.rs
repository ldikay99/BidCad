//! 3D files out and in: GLB, a package for Blender, OBJ and STL; and the triangles that go into
//! DXF files with the definitions.

use std::collections::{BTreeMap, BTreeSet};

use bidcad_doc::{Drawing, EntityKind, Handle, MeshData3d, Model3d};
use bidcad_geom::Vec3;
use bidcad_io::MeshDetail;
use bidcad_io::model3d::{
    BlenderOptions, GlbOptions, ImportOptions, ObjOptions, StlOptions, UpAxis, is_3d_import, read_3d, write_blender, write_glb, write_obj, write_stl,
};
use serde_json::{Value, json};

use super::guide::{self, Guide, Q, guide};
use super::{Extras, add_models, angle_opt, catalogue, elevation, flag, in_model_space, pt3_opt, size_opt, xf};
use crate::cmd::{CommandSpec, bad, file, refused, str_param};
use crate::{Result, Session};

/// Whether a drawing has 3D objects anywhere, blocks included.
fn has_models(d: &Drawing) -> bool {
    let is = |k: &EntityKind| matches!(k, EntityKind::Model3d(_));
    d.model.iter().any(|e| is(&e.kind))
        || d.layouts.iter().any(|l| l.entities.iter().any(|e| is(&e.kind)))
        || d.blocks.values().any(|b| b.entities.iter().any(|e| is(&e.kind)))
}

/// A drawing file with its 3D objects shown to other programs in `detail`.
/// `None` for drawings without 3D objects: those go through the host's own writer.
pub fn write_drawing(
    d: &Drawing,
    path: &str,
    version: Option<bidcad_dxf::Version>,
    binary: bool,
    detail: MeshDetail,
) -> Option<std::result::Result<Vec<u8>, String>> {
    if !has_models(d) {
        return None;
    }
    let mesh = |m: &Model3d| -> Option<MeshData3d> { bidcad_scene::evaluate(d, m).ok() };
    let o = bidcad_io::SaveOptions { version, binary };
    Some(bidcad_io::write_with_detail(d, path, &o, detail, Some(&mesh)).map_err(|e| e.to_string()))
}

const FORMATS: [&str; 4] = ["glb", "blender", "obj", "stl"];

/// The unit a file is written or read in, metres.
fn unit(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(t)) => {
            let u = match t.trim().to_ascii_lowercase().as_str() {
                "mm" | "millimetres" | "millimeters" => 0.001,
                "cm" | "centimetres" | "centimeters" => 0.01,
                "m" | "metres" | "meters" => 1.0,
                "in" | "inches" => 0.0254,
                "ft" | "feet" => 0.3048,
                "" | "auto" => return Ok(None),
                _ => return Err(bad(cmd, format!("`{key}` must be one of: mm, cm, m, in, ft"))),
            };
            Ok(Some(u))
        }
        Some(_) => Ok(Some(
            size_opt(cmd, p, key)?
                .filter(|v| *v < 1e6)
                .ok_or_else(|| bad(cmd, format!("`{key}` must be mm, cm, m, in, ft or metres in one unit")))?,
        )),
    }
}

fn up_axis(cmd: &str, p: &Value) -> Result<Option<UpAxis>> {
    match str_param(p, "up").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "auto") => Ok(None),
        Some("y") => Ok(Some(UpAxis::Y)),
        Some("z") => Ok(Some(UpAxis::Z)),
        Some(_) => Err(bad(cmd, "`up` must be y or z")),
    }
}

/// The files of an export, named, in memory.
fn files(
    cmd: &str,
    s: &Session,
    p: &Value,
    format: &str,
    name: &str,
    only: Option<BTreeSet<Handle>>,
) -> Result<(Vec<(String, Vec<u8>)>, Vec<Value>)> {
    let d = s.doc()?;
    let tolerance = size_opt(cmd, p, "tolerance")?.unwrap_or(0.002).clamp(1e-5, 10.0);
    let scene = bidcad_scene::build(
        d,
        &bidcad_scene::BuildOptions { tolerance, only, plan_objects: flag(cmd, p, "planObjects", true)?, ..Default::default() },
    );
    let problems = scene.problems.iter().map(|(h, m)| json!({ "handle": h.hex(), "message": m })).collect();
    let textured = flag(cmd, p, "textures", true)?;
    let pixels = super::count_opt(cmd, p, "textureSize", u64::from(bidcad_scene::pattern::MAX_BAKE_PIXELS))?;
    let pixels = pixels.and_then(|n| u32::try_from(n).ok()).unwrap_or(catalogue::TEXTURE_PIXELS);
    let bake = |m: &bidcad_doc::Material3d| if textured { catalogue::bake(m, pixels) } else { None };
    let info = |h: Handle| -> BTreeMap<String, String> {
        match d.entity(h).map(|e| &e.kind) {
            Some(EntityKind::Model3d(m)) => m.info.clone(),
            _ => BTreeMap::new(),
        }
    };
    let fail = |e: bidcad_io::IoError| refused(cmd, crate::as_sentence(&e.to_string()));
    let list = match format {
        "glb" => {
            let o = GlbOptions {
                name,
                textures: Some(&bake),
                info: Some(&info),
                sun: flag(cmd, p, "sun", true)?,
                ground: flag(cmd, p, "ground", false)?,
            };
            vec![(format!("{name}.glb"), write_glb(&scene, &o).map_err(fail)?)]
        }
        "blender" => write_blender(&scene, &BlenderOptions { name, textures: Some(&bake), info: Some(&info) }).map_err(fail)?,
        "obj" => {
            let o = ObjOptions { name, unit: unit(cmd, p, "unit")?.unwrap_or(1.0), up: up_axis(cmd, p)?.unwrap_or(UpAxis::Y), textures: Some(&bake) };
            write_obj(&scene, &o).map_err(fail)?
        }
        _ => vec![(format!("{name}.stl"), write_stl(&scene, &StlOptions { unit: unit(cmd, p, "unit")?.unwrap_or(0.001) }).map_err(fail)?)],
    };
    Ok((list, problems))
}

/// The folder and the name without extension of a path.
fn split(path: &str) -> (&str, &str) {
    let at = path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let (dir, file) = path.split_at_checked(at).unwrap_or(("", path));
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    (dir, if stem.is_empty() { "model" } else { stem })
}

fn run_export(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export3d";
    let path = str_param(p, "path").map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let ending = path.as_deref().and_then(|t| t.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
    let format = match str_param(p, "format").map(|t| t.trim().trim_start_matches('.').to_ascii_lowercase()).filter(|t| !t.is_empty()) {
        Some(f) => f,
        None => ending.filter(|e| FORMATS.contains(&e.as_str())).unwrap_or_else(|| "glb".into()),
    };
    if !FORMATS.contains(&format.as_str()) {
        return Err(bad(cmd, format!("`format` must be one of: {}", FORMATS.join(", "))));
    }
    let only = if p.get("handles").is_some() || flag(cmd, p, "selection", false)? {
        Some(crate::cmd::targets(s, p)?).filter(|v| !v.is_empty()).map(BTreeSet::from_iter)
    } else {
        None
    };
    let d = s.doc()?;
    if only.is_none() && d.model.iter().next().is_none() {
        return Err(refused(cmd, "There is nothing to export yet: draw something first."));
    }
    let title = path.clone().unwrap_or_else(|| s.state().map(|d| d.title.clone()).unwrap_or_default());
    let (dir, stem) = split(&title);
    let (dir, stem) = (if path.is_some() { dir.to_string() } else { String::new() }, stem.to_string());
    let (list, problems) = files(cmd, s, p, &format, &stem, only)?;
    let mut out = Vec::new();
    let mut bytes = 0;
    for (i, (name, data)) in list.iter().enumerate() {
        bytes += data.len();
        if path.is_some() {
            // The first file takes the name asked for; the others go beside it.
            let to = match (&path, i) {
                (Some(p), 0)
                    if p.rsplit_once('.').is_some_and(|(_, e)| name.to_ascii_lowercase().ends_with(&format!(".{}", e.to_ascii_lowercase()))) =>
                {
                    p.clone()
                }
                _ => format!("{dir}{name}"),
            };
            crate::cmd::exchange::write_file(cmd, &to, data)?;
            out.push(json!({ "name": name, "path": to, "bytes": data.len() }));
        } else {
            out.push(json!({ "name": name, "data": file::base64_encode(data), "bytes": data.len() }));
        }
    }
    let left = if problems.is_empty() { String::new() } else { format!(" {} objects could not be built and were left out.", problems.len()) };
    let names: Vec<&str> = list.iter().map(|(n, _)| n.as_str()).collect();
    Ok(json!({ "format": format, "files": out, "bytes": bytes, "problems": problems, "message": format!("Exported {}.{left}", names.join(", ")) }))
}

fn run_import(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "import3d";
    in_model_space(cmd, s)?;
    let path = str_param(p, "path").map(str::trim).filter(|t| !t.is_empty());
    let name = str_param(p, "name").map(str::trim).filter(|t| !t.is_empty()).or(path).unwrap_or_default().to_string();
    let bytes = match (path, str_param(p, "data")) {
        (_, Some(b)) => file::base64_decode(b).ok_or_else(|| bad(cmd, "`data` is not valid base64"))?,
        (Some(f), None) => s
            .vfs
            .read(f, bidcad_io::model3d::MAX_IMPORT_BYTES)
            .map(|b| b.as_ref().clone())
            .map_err(|e| refused(cmd, crate::as_sentence(&e.to_string())))?,
        (None, None) => return Err(bad(cmd, "Give the `path` of a GLB, glTF, OBJ or STL file, or its `data` and `name`.")),
    };
    if !is_3d_import(&name) {
        return Err(refused(cmd, "Choose a GLB, glTF, OBJ or STL file (its name must end in .glb, .gltf, .obj or .stl)."));
    }
    // The materials of an OBJ are in a file beside it.
    let beside = path.and_then(|f| f.rsplit_once('.')).map(|(stem, _)| format!("{stem}.mtl"));
    let mtl = match str_param(p, "materials") {
        Some(t) => Some(t.to_string()),
        None => {
            beside.filter(|_| name.to_ascii_lowercase().ends_with(".obj")).and_then(|f| s.vfs.read_text(&f, 64 << 20).ok()).map(|t| t.to_string())
        }
    };
    let stem = split(&name).1.to_string();
    let opts =
        ImportOptions { drawing_unit: bidcad_scene::metres_per_unit(s.doc()?), file_unit: unit(cmd, p, "unit")?, up: up_axis(cmd, p)?, name: stem };
    let mut got = read_3d(&bytes, &name, mtl.as_deref(), &opts).map_err(|e| refused(cmd, crate::as_sentence(&e.to_string())))?;
    if got.objects.is_empty() {
        return Err(refused(cmd, "That file has no 3D objects."));
    }
    let k = size_opt(cmd, p, "scale")?.unwrap_or(1.0);
    let turn = angle_opt(cmd, p, "rotation")?.unwrap_or(0.0);
    let at = pt3_opt(cmd, p, "at", elevation(cmd, s, p)?)?;
    let mut place = xf::rotate_about(Vec3::ZERO, Vec3::Z, turn).mul(&xf::scale_about(Vec3::ZERO, Vec3::new(k, k, k)));
    if let Some(at) = at {
        // The middle of its base goes to the point.
        let boxes = got.objects.iter().map(super::plan::box_of).reduce(|a, b| {
            (Vec3::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y), a.0.z.min(b.0.z)), Vec3::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y), a.1.z.max(b.1.z)))
        });
        let base = boxes.map_or(Vec3::ZERO, |(a, b)| Vec3::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0, a.z));
        place = xf::translate(at).mul(&place).mul(&xf::translate(-base));
    }
    got.objects.iter_mut().for_each(|m| m.placement = place.mul(&m.placement));
    // Materials the drawing does not have yet.
    for mut m in got.materials {
        let d = s.doc_mut()?;
        // The file has images of them, not the pictures themselves.
        m.layers.retain(|l| l.picture_name().is_none_or(|n| d.picture3d(n).is_some()));
        if !m.name.is_empty() && !d.materials3d.iter().any(|o| o.name.eq_ignore_ascii_case(&m.name)) {
            d.materials3d.push(m);
        }
    }
    let mut handles = Vec::new();
    let mut left = 0;
    let extras = Extras::read(
        cmd,
        &json!({ "layer": p.get("layer"), "category": p.get("category"), "material": p.get("material"), "color": p.get("color") }),
    )?;
    for (m, layer) in got.objects.into_iter().zip(got.layers.into_iter().chain(std::iter::repeat(String::new()))) {
        if super::check::model(&m).is_err() {
            left += 1;
            continue;
        }
        let r = add_models(s, cmd, vec![m], &extras.or_layer(&layer))?;
        handles.extend(r.get("handles").and_then(Value::as_array).cloned().unwrap_or_default());
    }
    if handles.is_empty() {
        return Err(refused(cmd, "None of the objects of that file could be used: they have no volume or their coordinates are damaged."));
    }
    let mut notes = got.notes;
    if left > 0 {
        notes.push(format!("{left} damaged objects were left out."));
    }
    let message = format!("{} 3D objects imported. {}", handles.len(), notes.join(" ")).trim().to_string();
    Ok(json!({ "handles": handles, "notes": notes, "message": message }))
}

const EXPORT: Guide = guide(
    "export3d",
    &[
        Q::Choice { key: "format", msg: "Which format?", options: &[("GLB", "glb"), ("Blender", "blender"), ("OBJ", "obj"), ("STL", "stl")] },
        Q::Text { key: "path", msg: "Enter file name", optional: false },
    ],
);
const IMPORT: Guide = guide(
    "import3d",
    &[
        Q::Text { key: "path", msg: "Enter name of the GLB, OBJ or STL file", optional: false },
        Q::Point { key: "at", msg: "Specify where the middle of its base goes, or press Enter to keep its own place", from: None, optional: true },
    ],
);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("import3d", "Import 3D...", run_import)
            .menu(&["3D", "Import and Export", "Import 3D..."])
            .params(
                "{path | data: base64, name: \"chair.glb\"; at?: [x, y, z?] (the middle of its base; else its own place), unit? (mm|cm|m|in|ft of the file), up? (y|z), scale?, rotation? (degrees), layer?, category?, material?, materials? (text of the .mtl of an OBJ)} → {handles, notes}",
            )
            .interactive(|_| guide::run(&IMPORT)),
        CommandSpec::new("export3d", "Export 3D...", run_export)
            .menu(&["3D", "Import and Export", "Export 3D..."])
            .params(
                "{format? (glb|blender|obj|stl), path?, handles? | selection? (else everything), textures?, textureSize? (pixels, 512), sun?, ground?, planObjects? (2D objects with thickness), tolerance? (metres), unit? (of OBJ and STL: mm|cm|m|in|ft), up? (y|z, of OBJ)} → {format, files: [{name, bytes, path? | data (base64)}], problems}",
            )
            .noundo()
            .interactive(|_| guide::run(&EXPORT)),
    ]
}
