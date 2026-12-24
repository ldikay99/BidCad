//! The pictures of the drawing, which materials show: bring one in, list them, take one out.

use std::sync::Arc;

use bidcad_doc::{
    Drawing, Layer3d, LayerKind3d, MAX_PICTURE_BYTES, MAX_PICTURES, MAX_PICTURES_BYTES, Material3d, Picture3d, PictureFile3d, Pixels3d, picture_bytes,
};
use bidcad_scene::picture::{format, read, shows};
use serde_json::{Value, json};

use super::guide::{self, Def, Guide, Q, guide};
use super::{catalogue, materials, num_opt, text_param};
use crate::cmd::{CommandSpec, bad, file, refused, str_param};
use crate::{Result, Session};

/// Most letters of a name.
const NAME: usize = 80;

fn mb(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / f64::from(1 << 20))
}

/// The bytes that `data` (base64, or a data address of a page) or the file at `path` has.
fn bytes(s: &Session, cmd: &str, p: &Value) -> Result<Vec<u8>> {
    let path = str_param(p, "path").map(str::trim).filter(|t| !t.is_empty());
    match (str_param(p, "data").map(str::trim).filter(|t| !t.is_empty()), path) {
        (Some(d), _) => {
            let text = d.strip_prefix("data:").and_then(|t| t.split_once(',')).map_or(d, |(_, t)| t);
            // Not even read when it cannot fit.
            if text.len() / 4 * 3 > MAX_PICTURE_BYTES + 3 {
                return Err(too_large(cmd, text.len() / 4 * 3));
            }
            file::base64_decode(text).ok_or_else(|| bad(cmd, "`data` is not valid base64"))
        }
        (None, Some(f)) => {
            s.vfs.read(f, MAX_PICTURE_BYTES).map(|b| b.as_ref().clone()).map_err(|e| refused(cmd, format!("The picture cannot be read: {e}.")))
        }
        (None, None) => Err(bad(cmd, "Give the `path` of a PNG, JPEG or WebP file, or its bytes in base64 as `data`.")),
    }
}

fn too_large(cmd: &str, bytes: usize) -> crate::EngineError {
    refused(
        cmd,
        format!(
            "The picture has {}: the most is {}. Make it smaller first; 1024 pixels along its longer side are enough.",
            mb(bytes),
            mb(MAX_PICTURE_BYTES)
        ),
    )
}

/// The name of a file without its folder and its ending.
fn stem(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

fn about(d: &Drawing, p: &Picture3d) -> Value {
    let mut o = json!({ "name": p.name, "format": format(p.file.bytes()), "bytes": p.file.bytes().len() });
    let used: Vec<&str> = d.materials3d.iter().filter(|m| shows(m, &p.name)).map(|m| m.name.as_str()).collect();
    if let Some(o) = o.as_object_mut() {
        match p.file.pixels(read) {
            Ok(x) => {
                o.insert("shownAs".into(), json!([x.width(), x.height()]));
            }
            Err(e) => {
                o.insert("problem".into(), json!(crate::as_sentence(&e)));
            }
        }
        o.insert("materials".into(), json!(used));
    }
    o
}

/// Every picture that layers show is in the drawing.
pub fn known(d: &Drawing, cmd: &str, layers: &[Layer3d]) -> Result<()> {
    let Some(name) = layers.iter().filter_map(Layer3d::picture_name).find(|n| d.picture3d(n).is_none()) else { return Ok(()) };
    let have: Vec<&str> = d.pictures3d.iter().map(|p| p.name.as_str()).collect();
    let have = if have.is_empty() { "it has none yet".into() } else { format!("it has {}", have.join(", ")) };
    Err(refused(cmd, format!("There is no picture \"{name}\" in the drawing ({have}): picture.add brings one in.")))
}

fn run_add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "picture.add";
    let glow = num_opt(cmd, p, "glow")?;
    if glow.is_some_and(|g| !(0.0..=1e4).contains(&g)) {
        return Err(bad(cmd, "`glow` must be a number from 0 to 10000"));
    }
    let with_material = super::flag(cmd, p, "material", true)?;
    let bytes = bytes(s, cmd, p)?;
    if bytes.len() > MAX_PICTURE_BYTES {
        return Err(too_large(cmd, bytes.len()));
    }
    let given = str_param(p, "name").map(str::trim).filter(|t| !t.is_empty());
    let name = given.or_else(|| str_param(p, "path").map(stem)).map(str::trim).filter(|t| !t.is_empty()).unwrap_or("picture").to_string();
    if name.chars().count() > NAME || name.chars().any(char::is_control) {
        return Err(bad(cmd, format!("`name` must be one line of at most {NAME} letters")));
    }
    let mut new = Picture3d { name: name.clone(), file: Arc::new(PictureFile3d::new(bytes)) };
    let pixels: Arc<Pixels3d> = new.file.pixels(read).map_err(|e| refused(cmd, crate::as_sentence(&e)))?;
    let (width, height) = (pixels.width(), pixels.height());
    let d = s.doc()?;
    // The same file again is kept once.
    if let Some(same) = d.pictures3d.iter().find(|o| o.file == new.file) {
        new.file = same.file.clone();
    }
    let mut list = d.pictures3d.clone();
    let full = list.len() >= MAX_PICTURES;
    let replaced = match list.iter_mut().find(|o| o.name.eq_ignore_ascii_case(&name)) {
        Some(o) => {
            o.file = new.file;
            true
        }
        None if full => {
            return Err(refused(cmd, format!("A drawing can have at most {MAX_PICTURES} pictures: picture.delete takes out one that is not used.")));
        }
        None => {
            list.push(new);
            false
        }
    };
    let all = picture_bytes(&list);
    if all > MAX_PICTURES_BYTES {
        return Err(refused(
            cmd,
            format!(
                "With it the pictures of the drawing would have {}: the most is {}. Make them smaller, or delete one.",
                mb(all),
                mb(MAX_PICTURES_BYTES)
            ),
        ));
    }
    // One of that name stays as it is: it may show the picture already. One of the library has other uses:
    // the picture would come with a material that does not show it, or on everything made of that one.
    let made = with_material && catalogue::material(d, &name).is_none();
    if with_material && !made && !replaced && !d.materials3d.iter().any(|m| m.name.eq_ignore_ascii_case(&name)) {
        return Err(refused(
            cmd,
            format!("The library has a material \"{name}\" already: give the picture another name, or \"material\": false to bring it in alone."),
        ));
    }
    if made {
        let shown = Layer3d { picture: name.clone(), glow: glow.map(|g| g as f32), ..Layer3d::new(LayerKind3d::Picture) };
        let dark = glow.is_some_and(|g| g > 0.0);
        let m = Material3d {
            name: name.clone(),
            color: if dark { [0.02; 3] } else { [0.8; 3] },
            roughness: if dark { 0.25 } else { 0.55 },
            layers: vec![shown],
            ..Material3d::default()
        };
        materials::keep(s, m)?;
    }
    s.doc_mut()?.pictures3d = list;
    if let (false, Some(g)) = (made, glow) {
        let own = s.doc_mut()?.materials3d.iter_mut().filter(|m| m.name.eq_ignore_ascii_case(&name)).flat_map(|m| &mut m.layers);
        own.filter(|l| l.picture_name().is_some_and(|n| n.eq_ignore_ascii_case(&name))).for_each(|l| l.glow = Some(g as f32));
    }
    let d = s.doc()?;
    let what = d.picture3d(&name).map(|p| about(d, p)).unwrap_or_default();
    let message = match (made, replaced) {
        (true, _) => format!("Picture \"{name}\" ({width} x {height}) is in the drawing, and a material of that name shows it."),
        (_, true) => format!("Picture \"{name}\" was replaced ({width} x {height})."),
        _ => format!("Picture \"{name}\" ({width} x {height}) is in the drawing."),
    };
    Ok(json!({ "picture": what, "material": made.then_some(&name), "replaced": replaced, "message": message }))
}

fn run_list(s: &mut Session, _: &Value) -> Result<Value> {
    let d = s.doc()?;
    let list: Vec<Value> = d.pictures3d.iter().map(|p| about(d, p)).collect();
    Ok(json!({
        "pictures": list, "bytes": picture_bytes(&d.pictures3d),
        "most": { "pictures": MAX_PICTURES, "bytesOfOne": MAX_PICTURE_BYTES, "bytes": MAX_PICTURES_BYTES },
    }))
}

fn run_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "picture.delete";
    let name = text_param(cmd, p, "name")?.to_string();
    if s.doc()?.picture3d(&name).is_none() {
        return Err(refused(cmd, format!("There is no picture \"{name}\" in the drawing: picture.list shows them.")));
    }
    let d = s.doc_mut()?;
    d.pictures3d.retain(|o| !o.name.eq_ignore_ascii_case(&name));
    let mut n = 0;
    for m in d.materials3d.iter_mut().filter(|m| shows(m, &name)) {
        m.layers.retain(|l| l.picture_name().is_none_or(|t| !t.eq_ignore_ascii_case(&name)));
        n += 1;
    }
    let message = match n {
        0 => format!("Picture \"{name}\" was deleted."),
        1 => format!("Picture \"{name}\" was deleted, and the material that showed it is plain now."),
        n => format!("Picture \"{name}\" was deleted, and the {n} materials that showed it are plain now."),
    };
    Ok(json!({ "changed": n, "message": message }))
}

const ADD: Guide = guide(
    "picture.add",
    &[
        Q::Text { key: "path", msg: "Enter the path of a PNG, JPEG or WebP file", optional: false },
        Q::Text { key: "name", msg: "Enter a name for the picture, or press Enter for that of the file", optional: true },
        Q::Num { key: "glow", msg: "Specify how strongly it shines (3 for a screen), or press Enter for a printed picture", def: Def::Skip },
    ],
);
const DELETE: Guide = guide("picture.delete", &[Q::Text { key: "name", msg: "Enter the name of the picture", optional: false }]);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("picture.add", "Add Picture", run_add)
            .menu(&["3D", "Materials", "Add Picture"])
            .params(
                "{path | data (base64 of a PNG, JPEG or WebP file), name? (that of the file when left out; the same name again replaces it), glow? (how strongly it shines: 0 a print, 3 a screen), material? (false: no material for it)} \u{2192} {picture: {name, format, bytes, shownAs: [w, h], materials}, material, message}. A new material of the same name fills with it the surface it is given to",
            )
            .interactive(|_| guide::run(&ADD)),
        CommandSpec::new("picture.list", "List Pictures", run_list)
            .params("{} \u{2192} {pictures: [{name, format, bytes, shownAs, materials, problem?}], bytes, most}")
            .noundo(),
        CommandSpec::new("picture.delete", "Delete Picture", run_delete)
            .menu(&["3D", "Materials", "Delete Picture"])
            .params("{name} \u{2192} {changed}: materials that showed it are plain then")
            .interactive(|_| guide::run(&DELETE)),
    ]
}
