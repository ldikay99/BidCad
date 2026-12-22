//! `view3d.export`: the files the `export3d` command makes, as bytes for the host to save.

use bidcad_engine::Session;
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, map};
use serde_json::Value;

fn mime(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).as_deref() {
        Some("glb") => "model/gltf-binary",
        Some("obj") => "model/obj",
        Some("mtl") => "model/mtl",
        Some("stl") => "model/stl",
        Some("png") => "image/png",
        Some("py") => "text/x-python",
        Some("txt" | "md") => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Run `export3d` and put its files one after the other.
pub(crate) fn run(s: &mut Session, params: Value) -> Result<(p::Exported3d, Vec<u8>), ErrorInfo> {
    let mut params = match params {
        Value::Null => serde_json::Map::new(),
        Value::Object(m) => m,
        _ => return Err(ErrorInfo::new(ErrorCode::BadParams, "`params` must be an object")),
    };
    // With a path the files would leave as downloads of their own.
    params.remove("path");
    let mut r = s.execute("export3d", &Value::Object(params)).map_err(|e| map::error(&e))?;
    let internal = || ErrorInfo::new(ErrorCode::Internal, "The files of the export could not be read.");
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let mut out = p::Exported3d { format: text(&r, "format"), message: text(&r, "message"), ..p::Exported3d::default() };
    if let Some(list) = r.get("problems").and_then(Value::as_array) {
        out.problems =
            list.iter().take(p::MAX_PROBLEMS_3D).map(|v| p::Problem3d { handle: text(v, "handle"), message: text(v, "message") }).collect();
    }
    let mut bytes = Vec::new();
    let files = r.get_mut("files").and_then(Value::as_array_mut).map(std::mem::take).unwrap_or_default();
    // Each file goes before the next is decoded: a textured house is large.
    for f in files {
        let data = f.get("data").and_then(Value::as_str).and_then(bidcad_engine::cmd::file::base64_decode).ok_or_else(internal)?;
        let name = text(&f, "name");
        let (Ok(offset), Ok(length)) = (u32::try_from(bytes.len()), u32::try_from(data.len())) else {
            return Err(ErrorInfo::new(ErrorCode::TooLarge, "The model is too large to export here."));
        };
        bytes.extend_from_slice(&data);
        out.files.push(p::ExportedFile { mime: mime(&name).into(), name, offset, length });
    }
    if out.files.is_empty() {
        return Err(internal());
    }
    Ok((out, bytes))
}
