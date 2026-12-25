//! The 3D commands of the command line: `3d` (a floor plan or a building document becomes a
//! model, pictures and files), `render` and `export3d`. Every step is an engine command; this
//! module only reads the arguments, names the files and tells what happened.
//!
//! Exit codes: 0 done; 1 something failed; 2 the command line is wrong; 3 done, but with
//! `problems` (entries of a building document or objects that were left out) or with errors in the
//! building; 4 Blender is missing or failed (everything else was written); 5 the plan leaves
//! questions about its storeys open and nothing was made.

use std::io::{IsTerminal, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use bidcad_engine::Session;
use bidcad_mcp::model;
use bidcad_mcp::render::{self, RenderLimits, RenderWatch};
use serde_json::{Map, Value, json};

/// Largest building document read.
const MAX_DOCUMENT_BYTES: u64 = 32 << 20;

pub const HELP_3D: &str = "usage:
  bidcad-cli 3d PLAN.dxf [PLAN OPTIONS] [OUTPUTS]
  bidcad-cli 3d storeys PLAN.dxf [STOREY OPTIONS] [--out PLAN.dxf] [--report json|text]
  bidcad-cli 3d check MODEL.dxf [CHECK OPTIONS] [--out MODEL.dxf] [--report json|text]
  bidcad-cli 3d apply MODEL.json [BASE.dxf] [--dry-run] [--all-or-none] [OUTPUTS]
  bidcad-cli 3d video MODEL.dxf --out FILM.mp4 [--tour NAME] [--quality Q] ... (3d video --help)

The first form turns a 2D floor plan into a 3D model. When the drawing already has a model made from
its plan, only what changed in the plan is changed in it: what was edited, added or erased by hand
stays. What the plan does not say about its storeys is asked: nothing is made until every question
has an answer or the proposal is accepted. `3d storeys` tells which plan is which storey, how high
each one is and why, and changes it. `3d check` looks for what is wrong with the building and
corrects it. `3d apply` makes or changes a model from a building document (see
`bidcad-cli run --metric --cmd 'model3d.help {}'`), in a new metric drawing or in BASE.

plan options:
  --roof flat|gable|hip|none   kind of roof (default flat)
  --wall-height H              wall height, metres or with a unit such as 270cm
  --plan-options JSON          any other option of model3d.fromPlan, such as '{\"furniture\":false}'
  --preview                    only tell what would be made or changed
  --again                      make the model again from the start: changes by hand are lost
  --restore-erased             bring back what was erased from the model by hand
  --answers JSON               answers by the id of the question, such as '{\"height:1\":3.2}'
  --accept                     take what is proposed for the questions without an answer

storey options (kept in the drawing with --out):
  --answers JSON, --accept     as above
  --cmd 'ID JSON'              a command such as 'model3d.storeys.set {\"storey\":1,\"height\":3.4}'; repeatable

check options (kept in the drawing with --out):
  --correct all|ID             run the command that corrects a finding; repeatable
  --dismiss ID --reason TEXT   do not tell it again until what it comes from changes

outputs (any number of them):
  --out MODEL.dxf              save the drawing with its 3D objects (.dxf or .dwg)
  --render PICTURE.png         render a picture
  --view V                     exterior, interior, top, all, or a camera name; repeatable
                               (several pictures are named PICTURE-view.png)
  --size WxH                   picture size in pixels (default 1600x900)
  --samples N                  light paths per pixel (default 128; 32 to 64 for a draft)
  --time S                     the moment in seconds, for water, rain and signs that move
  --threads N                  processor threads of the render (default: all but one)
  --glb FILE.glb               3D model with materials, lights and cameras
  --obj FILE.obj               OBJ with its materials
  --stl FILE.stl               triangles only
  --blender FOLDER             GLB and the script that opens it in Blender
  --blender-render FILE.png    render with an installed Blender, without a window
  --blender-path PROGRAM       where Blender is (else BIDCAD_BLENDER, else PATH)
  --report json|text           what to print on standard output (default text)

examples:
  bidcad-cli 3d house.dxf --out house-3d.dxf --render house.png --view exterior --view interior
  bidcad-cli 3d house-3d.dxf --out house-3d.dxf --report json
  bidcad-cli 3d house.dxf --roof gable --render draft.png --size 960x540 --samples 48
  bidcad-cli 3d apply house.json --out house.dxf --render house.png --view all
  bidcad-cli 3d apply changes.json house.dxf --out house.dxf --report json
  bidcad-cli 3d house.dxf --blender house-blender --blender-render photo.png
  bidcad-cli 3d storeys flats.dxf --report json
  bidcad-cli 3d flats.dxf --answers '{\"repeat:2\":5}' --accept --out flats-3d.dxf
  bidcad-cli 3d check flats-3d.dxf --correct all --out flats-3d.dxf

exit codes: 0 done, 1 failed, 2 wrong command line, 3 done with problems, 4 Blender failed,
5 the storeys have open questions and nothing was made.";

pub const HELP_RENDER: &str = "usage:
  bidcad-cli render DRAWING PICTURE.png [--view V]... [--size WxH] [--samples N] [--time S] [--grade WORDS|JSON]
    [--look NAME] [--automatic] [--threads N] [--report json|text]

Renders the 3D objects of a drawing. --view: exterior, interior, top, all, or a camera name;
without it the drawing's active camera. --grade: light and colour of the finished picture, in
words (\"warmer, a little more contrast\") or as {\"contrast\": 10}; --look: a ready-made look of the picture
(render.look lists them); --automatic: exposure and white measured from the picture.

examples:
  bidcad-cli render house.dxf house.png --view exterior --size 1920x1080 --samples 256
  bidcad-cli render house.dxf room.png --view interior --samples 48 --look \"natural\" --grade \"warmer\"";

pub const HELP_EXPORT3D: &str = "usage:
  bidcad-cli export3d DRAWING OUT [--format glb|blender|obj|stl] [--report json|text]

Writes the 3D objects of a drawing. The format comes from the ending of OUT (.glb, .obj, .stl);
for Blender give --format blender and a folder.

examples:
  bidcad-cli export3d house.dxf house.glb
  bidcad-cli export3d house.dxf house-blender --format blender";

#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub code: u8,
    pub message: String,
}

pub(crate) fn usage(message: impl Into<String>, help: &str) -> Failure {
    let first = help.lines().take_while(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    Failure { code: 2, message: format!("{}\n{first}\n(--help shows options and examples)", message.into()) }
}

pub(crate) fn failed(message: impl Into<String>) -> Failure {
    Failure { code: 1, message: message.into() }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Report {
    #[default]
    Text,
    Json,
}

#[derive(Debug, Default, PartialEq)]
struct Options {
    files: Vec<String>,
    out: Option<String>,
    picture: Option<String>,
    views: Vec<String>,
    size: Option<(u32, u32)>,
    samples: Option<u32>,
    /// Of the picture: `grade`, `look`, `automatic` of render3d.
    colour: Map<String, Value>,
    /// The moment of the picture, seconds.
    time: Option<f64>,
    threads: Option<usize>,
    glb: Option<String>,
    obj: Option<String>,
    stl: Option<String>,
    blender: Option<String>,
    blender_render: Option<String>,
    blender_path: Option<String>,
    plan: Map<String, Value>,
    format: Option<String>,
    dry_run: bool,
    all_or_none: bool,
    preview: bool,
    again: bool,
    restore: bool,
    answers: Option<Value>,
    accept: bool,
    commands: Vec<(String, Value)>,
    correct: Vec<String>,
    dismiss: Option<String>,
    reason: Option<String>,
    report: Report,
}

const OUTPUT_FLAGS: &[&str] = &[
    "--out",
    "--render",
    "--view",
    "--size",
    "--samples",
    "--grade",
    "--look",
    "--automatic",
    "--time",
    "--threads",
    "--glb",
    "--obj",
    "--stl",
    "--blender",
    "--blender-render",
    "--blender-path",
    "--report",
];
const PLAN_FLAGS: &[&str] = &["--roof", "--wall-height", "--plan-options", "--preview", "--again", "--restore-erased", "--answers", "--accept"];
const STOREY_FLAGS: &[&str] = &["--answers", "--accept", "--cmd", "--out", "--report"];
const CHECK_FLAGS: &[&str] = &["--correct", "--dismiss", "--reason", "--out", "--report"];

/// Read the arguments of a command that accepts the flags of `known`.
fn parse(args: &[String], known: &[&[&str]], help: &str) -> Result<Options, Failure> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if !a.starts_with("--") {
            o.files.push(a.clone());
            continue;
        }
        if !known.iter().any(|k| k.contains(&a.as_str())) {
            return Err(usage(format!("unknown option {a}"), help));
        }
        match a.as_str() {
            "--dry-run" => {
                o.dry_run = true;
                continue;
            }
            "--all-or-none" => {
                o.all_or_none = true;
                continue;
            }
            "--preview" => {
                o.preview = true;
                continue;
            }
            "--again" => {
                o.again = true;
                continue;
            }
            "--restore-erased" => {
                o.restore = true;
                continue;
            }
            "--accept" => {
                o.accept = true;
                continue;
            }
            "--automatic" => {
                o.colour.insert("automatic".into(), json!(true));
                continue;
            }
            _ => {}
        }
        let v = it.next().filter(|v| !v.starts_with("--")).ok_or_else(|| usage(format!("{a} needs a value"), help))?;
        let ending = |allowed: &[&str]| -> Result<Option<String>, Failure> {
            let e = Path::new(v).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
            if e.is_some_and(|e| allowed.contains(&e.as_str())) {
                Ok(Some(v.clone()))
            } else {
                Err(usage(format!("{a} needs a file ending in .{}, not `{v}`", allowed.join(" or .")), help))
            }
        };
        match a.as_str() {
            "--out" => o.out = ending(&["dxf", "dwg"])?,
            "--render" => o.picture = ending(&["png"])?,
            "--blender-render" => o.blender_render = ending(&["png"])?,
            "--glb" => o.glb = ending(&["glb"])?,
            "--obj" => o.obj = ending(&["obj"])?,
            "--stl" => o.stl = ending(&["stl"])?,
            "--blender" => o.blender = Some(v.clone()),
            "--blender-path" => o.blender_path = Some(v.clone()),
            "--view" => o.views.push(v.clone()),
            "--size" => o.size = Some(size(v).ok_or_else(|| usage(format!("--size needs WIDTHxHEIGHT from 16 to 16384, not `{v}`"), help))?),
            "--samples" => {
                let n = v.parse::<u32>().ok().filter(|n| (1..=4096).contains(n));
                o.samples = Some(n.ok_or_else(|| usage(format!("--samples needs a number from 1 to 4096, not `{v}`"), help))?);
            }
            "--grade" => {
                let g = serde_json::from_str::<Value>(v).ok().filter(Value::is_object);
                o.colour.insert("grade".into(), g.unwrap_or_else(|| json!(v)));
            }
            "--look" => {
                o.colour.insert("look".into(), json!(v));
            }
            "--time" => {
                let n = v.parse::<f64>().ok().filter(|n| (0.0..=86_400.0).contains(n));
                o.time = Some(n.ok_or_else(|| usage(format!("--time needs a number of seconds from 0 to 86400, not `{v}`"), help))?);
            }
            "--threads" => {
                let n = v.parse::<usize>().ok().filter(|n| (1..=256).contains(n));
                o.threads = Some(n.ok_or_else(|| usage(format!("--threads needs a number from 1 to 256, not `{v}`"), help))?);
            }
            "--report" => {
                o.report = match v.as_str() {
                    "json" => Report::Json,
                    "text" => Report::Text,
                    _ => return Err(usage(format!("--report is json or text, not `{v}`"), help)),
                }
            }
            "--roof" => {
                if !["flat", "gable", "hip", "none"].contains(&v.as_str()) {
                    return Err(usage(format!("--roof is flat, gable, hip or none, not `{v}`"), help));
                }
                o.plan.insert("roof".into(), json!(v));
            }
            "--wall-height" => {
                let h = v.parse::<f64>().ok().filter(|h| h.is_finite()).map_or_else(|| json!(v), |h| json!(h));
                o.plan.insert("wallHeight".into(), h);
            }
            "--plan-options" => match serde_json::from_str::<Value>(v) {
                Ok(Value::Object(more)) => o.plan.extend(more),
                _ => return Err(usage("--plan-options needs a JSON object", help)),
            },
            "--answers" => match serde_json::from_str::<Value>(v) {
                Ok(v @ Value::Object(_)) => o.answers = Some(v),
                _ => return Err(usage("--answers needs a JSON object, such as '{\"height:1\":3.2}'", help)),
            },
            "--cmd" => {
                let (id, params) = v.trim().split_once(char::is_whitespace).unwrap_or((v.trim(), "{}"));
                match serde_json::from_str::<Value>(params) {
                    Ok(p @ Value::Object(_)) => o.commands.push((id.to_string(), p)),
                    _ => return Err(usage(format!("--cmd needs a command and a JSON object, not `{v}`"), help)),
                }
            }
            "--correct" => o.correct.push(v.clone()),
            "--dismiss" => o.dismiss = Some(v.clone()),
            "--reason" => o.reason = Some(v.clone()),
            "--format" => {
                if !["glb", "blender", "obj", "stl"].contains(&v.as_str()) {
                    return Err(usage(format!("--format is glb, blender, obj or stl, not `{v}`"), help));
                }
                o.format = Some(v.clone());
            }
            _ => return Err(usage(format!("unknown option {a}"), help)),
        }
    }
    // Commands that render only when asked: the picture's options need the picture.
    let asked = known.iter().any(|k| k.contains(&"--render"));
    if asked
        && o.picture.is_none()
        && o.blender_render.is_none()
        && (!o.views.is_empty() || o.size.is_some() || o.samples.is_some() || !o.colour.is_empty())
    {
        return Err(usage("--view, --size, --samples, --grade, --look and --automatic need --render PICTURE.png", help));
    }
    Ok(o)
}

fn size(v: &str) -> Option<(u32, u32)> {
    let (w, h) = v.split_once(['x', 'X'])?;
    let side = |t: &str| t.trim().parse::<u32>().ok().filter(|n| (16..=16_384).contains(n));
    Some((side(w)?, side(h)?))
}

/// Progress on standard error.
pub(crate) fn say(message: &str) {
    let _ = writeln!(std::io::stderr(), "{message}");
}

pub(crate) fn execute(s: &mut Session, id: &str, params: &Value) -> Result<Value, Failure> {
    s.execute(id, params).map_err(|e| failed(e.to_string()))
}

pub(crate) fn open(s: &mut Session, path: &str) -> Result<(), Failure> {
    say(&format!("Reading {path} ..."));
    execute(s, "open", &json!({ "path": path })).map(|_| ())
}

/// The folder of a file, made when it does not exist.
pub(crate) fn make_folder(path: &str) -> Result<(), Failure> {
    match Path::new(path).parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(p) => std::fs::create_dir_all(p).map_err(|e| failed(format!("{}: {e}", p.display()))),
        None => Ok(()),
    }
}

fn file_bytes(path: &str) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// `picture.png` as `picture-view.png`.
fn with_suffix(path: &str, suffix: &str) -> String {
    let clean: String = suffix.chars().take(60).map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' }).collect();
    let p = Path::new(path);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("picture");
    p.with_file_name(format!("{stem}-{clean}.png")).to_string_lossy().into_owned()
}

/// The stem of the files of a Blender package, as the writer of the script makes it.
fn package_name(source: &str) -> String {
    let stem = Path::new(source).file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let s: String = stem.trim().chars().take(80).map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect();
    let s = s.trim_matches(|c| c == '.' || c == '_').to_string();
    if s.is_empty() { "model".into() } else { s }
}

/// What a run made, for the report.
#[derive(Default)]
struct Done {
    files: Vec<Value>,
    problems: Vec<String>,
    notes: Vec<String>,
}

impl Done {
    fn file(&mut self, kind: &str, path: &str, seconds: f64, more: Value) {
        let mut v = json!({ "kind": kind, "path": path, "bytes": file_bytes(path), "seconds": (seconds * 100.0).round() / 100.0 });
        if let (Some(o), Value::Object(more)) = (v.as_object_mut(), more) {
            o.extend(more);
        }
        say(&format!("Wrote {path}"));
        self.files.push(v);
    }
}

fn save_drawing(s: &mut Session, path: &str, done: &mut Done) -> Result<(), Failure> {
    let t = Instant::now();
    make_folder(path)?;
    execute(s, "saveas", &json!({ "path": path }))?;
    done.file("drawing", path, t.elapsed().as_secs_f64(), Value::Null);
    Ok(())
}

fn export(s: &mut Session, format: &str, path: &str, done: &mut Done) -> Result<(), Failure> {
    let t = Instant::now();
    make_folder(path)?;
    say(&format!("Exporting {format} ..."));
    let r = execute(s, "export3d", &json!({ "format": format, "path": path }))?;
    for p in r["problems"].as_array().into_iter().flatten() {
        done.problems.push(format!("object {}: {}", p["handle"].as_str().unwrap_or("?"), p["message"].as_str().unwrap_or_default()));
    }
    let written: Vec<&str> = r["files"].as_array().into_iter().flatten().filter_map(|f| f["path"].as_str()).collect();
    for f in written {
        done.file(format, f, t.elapsed().as_secs_f64(), Value::Null);
    }
    Ok(())
}

/// The pictures asked for: (suffix, parameters of render3d, whether it may be skipped).
fn shots(s: &mut Session, views: &[String]) -> Result<Vec<(String, Map<String, Value>, bool)>, Failure> {
    let shot = |name: &str, key: &str, optional| {
        let mut p = Map::new();
        p.insert(key.into(), json!(name));
        (name.to_string(), p, optional)
    };
    if views.is_empty() {
        return Ok(vec![(String::new(), Map::new(), false)]);
    }
    let mut out = Vec::new();
    for v in views {
        match v.to_ascii_lowercase().as_str() {
            "exterior" | "interior" | "top" => out.push(shot(&v.to_ascii_lowercase(), "view", false)),
            "all" => {
                out.push(shot("exterior", "view", false));
                out.push(shot("interior", "view", true));
                let scene = execute(s, "model3d.scene", &json!({}))?;
                for c in scene["cameras"].as_array().into_iter().flatten().take(32) {
                    let handle = c["handle"].as_str().unwrap_or_default();
                    let name = c["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(handle);
                    let mut p = Map::new();
                    p.insert("camera".into(), json!(handle));
                    out.push((name.to_string(), p, false));
                }
            }
            _ => out.push(shot(v, "camera", false)),
        }
    }
    Ok(out)
}

/// Prints the share of a render that is done.
fn progress_of(label: String) -> Arc<dyn Fn(f32) + Send + Sync> {
    let terminal = std::io::stderr().is_terminal();
    let step = if terminal { 1 } else { 25 };
    let last = AtomicU32::new(u32::MAX);
    Arc::new(move |share: f32| {
        let percent = (share.clamp(0.0, 1.0) * 100.0) as u32;
        let shown = percent / step * step;
        if last.swap(shown, Ordering::Relaxed) != shown {
            let mut err = std::io::stderr();
            let _ = if terminal { write!(err, "\r{label} {shown}%") } else { writeln!(err, "{label} {shown}%") };
            let _ = err.flush();
        }
    })
}

fn pictures(s: &mut Session, o: &Options, path: &str, done: &mut Done) -> Result<(), Failure> {
    let list = shots(s, &o.views)?;
    let several = list.len() > 1;
    make_folder(path)?;
    for (name, mut params, optional) in list {
        let to = if several { with_suffix(path, &name) } else { path.to_string() };
        params.insert("path".into(), json!(to));
        if let Some((w, h)) = o.size {
            params.insert("width".into(), json!(w));
            params.insert("height".into(), json!(h));
        }
        if let Some(n) = o.samples {
            params.insert("samples".into(), json!(n));
        }
        params.extend(o.colour.clone());
        if let Some(t) = o.time {
            params.insert("time".into(), json!(t));
        }
        let label = if name.is_empty() { "Rendering".to_string() } else { format!("Rendering {name}") };
        let how = RenderWatch { progress: Some(progress_of(label)), ..Default::default() };
        let t = Instant::now();
        render::take_report();
        let r = render::watched(how, || s.execute("render3d", &Value::Object(params)));
        if std::io::stderr().is_terminal() {
            say("");
        }
        match r {
            Ok(_) => {
                let more = render::take_report()
                    .map_or(Value::Null, |r| json!({ "view": name, "camera": r.camera, "width": r.width, "height": r.height, "samples": r.samples }));
                done.file("picture", &to, t.elapsed().as_secs_f64(), more);
            }
            Err(e) if optional => done.notes.push(format!("No {name} picture: {e}")),
            Err(e) => return Err(failed(e.to_string())),
        }
    }
    Ok(())
}

// ---------- Blender ----------

/// The Blender program: the one given, else `BIDCAD_BLENDER`, else `PATH` and the usual places.
fn find_blender(given: Option<&str>) -> Option<PathBuf> {
    let file = |p: PathBuf| p.is_file().then_some(p);
    if let Some(p) = given {
        return file(PathBuf::from(p));
    }
    if let Some(p) = std::env::var_os("BIDCAD_BLENDER").filter(|p| !p.is_empty()) {
        return file(PathBuf::from(p));
    }
    let name = if cfg!(windows) { "blender.exe" } else { "blender" };
    let on_path = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(name)).find(|p| p.is_file()));
    on_path.or_else(|| {
        ["/usr/bin/blender", "/usr/local/bin/blender", "/snap/bin/blender", "/Applications/Blender.app/Contents/MacOS/Blender"]
            .into_iter()
            .find_map(|p| file(PathBuf::from(p)))
    })
}

/// Run Blender on the package script, without a window and at low priority.
fn blender_render(program: &Path, script: &str, o: &Options, picture: &str) -> Result<(), String> {
    let picture = std::path::absolute(picture).map_err(|e| format!("{picture}: {e}"))?;
    let nice = ["/usr/bin/nice", "/bin/nice"].into_iter().find(|p| Path::new(p).is_file());
    let mut c = match nice {
        Some(nice) => {
            let mut c = std::process::Command::new(nice);
            c.args(["-n", "19"]).arg(program);
            c
        }
        None => std::process::Command::new(program),
    };
    c.args(["-b", "--factory-startup", "-noaudio", "--python-exit-code", "1", "-P", script, "--", "--render"]).arg(&picture);
    if let Some(n) = o.samples {
        c.arg("--samples").arg(n.to_string());
    }
    if let Some((w, h)) = o.size {
        c.arg("--size").arg(format!("{w}x{h}"));
    }
    if let Some(n) = o.threads {
        c.arg("--threads").arg(n.to_string());
    }
    let camera = o.views.iter().find(|v| !["exterior", "interior", "top", "all"].contains(&v.to_ascii_lowercase().as_str()));
    if let Some(name) = camera {
        c.arg("--camera").arg(name);
    }
    let out = c.stdin(std::process::Stdio::null()).output().map_err(|e| format!("{}: {e}", program.display()))?;
    if out.status.success() && picture.is_file() {
        return Ok(());
    }
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let last = lines.get(lines.len().saturating_sub(12)..).unwrap_or_default().join("\n");
    Err(format!("Blender did not make the picture ({}). Its last lines:\n{last}", out.status))
}

/// A folder that is removed when dropped.
struct TempFolder(PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every output asked for, in the order drawing, exports, pictures, Blender.
fn outputs(s: &mut Session, o: &Options, source: &str, done: &mut Done) -> Result<Option<Failure>, Failure> {
    if let Some(p) = &o.out {
        save_drawing(s, p, done)?;
    }
    for (format, path) in [("glb", &o.glb), ("obj", &o.obj), ("stl", &o.stl)] {
        if let Some(p) = path {
            export(s, format, p, done)?;
        }
    }
    let name = package_name(source);
    let package = |folder: &Path| folder.join(format!("{name}.glb")).to_string_lossy().into_owned();
    if let Some(folder) = &o.blender {
        export(s, "blender", &package(Path::new(folder)), done)?;
    }
    if let Some(p) = &o.picture {
        pictures(s, o, p, done)?;
    }
    let Some(picture) = &o.blender_render else { return Ok(None) };
    let Some(program) = find_blender(o.blender_path.as_deref()) else {
        let looked = o.blender_path.as_deref().map_or_else(|| "Blender was not found.".to_string(), |p| format!("There is no program at `{p}`."));
        let ready = o.blender.as_ref().map_or_else(
            || "Add --blender FOLDER to get the files and render them where Blender is.".to_string(),
            |f| format!("The files are ready in {f}: blender -b -P {name}.py -- --render picture.png"),
        );
        return Ok(Some(Failure {
            code: 4,
            message: format!("{looked} Install Blender 4.2 or newer, or give it with --blender-path PROGRAM. {ready}"),
        }));
    };
    let temp = match &o.blender {
        Some(_) => None,
        None => Some(TempFolder(std::env::temp_dir().join(format!("bidcad-blender-{}", std::process::id())))),
    };
    let folder = match (&o.blender, &temp) {
        (Some(f), _) => PathBuf::from(f),
        (None, Some(t)) => {
            let path = package(&t.0);
            make_folder(&path)?;
            execute(s, "export3d", &json!({ "format": "blender", "path": path }))?;
            t.0.clone()
        }
        (None, None) => return Ok(None),
    };
    let script = folder.join(format!("{name}.py")).to_string_lossy().into_owned();
    make_folder(picture)?;
    say(&format!("Rendering with {} ...", program.display()));
    let t = Instant::now();
    match blender_render(&program, &script, o, picture) {
        Ok(()) => done.file("blender picture", picture, t.elapsed().as_secs_f64(), Value::Null),
        Err(e) => return Ok(Some(Failure { code: 4, message: e })),
    }
    Ok(None)
}

// ---------- reports ----------

/// Lines of the findings of fromPlan or apply.
fn findings(out: &mut Vec<String>, title: &str, list: &Value, line: impl Fn(&Value) -> String) {
    let Some(a) = list.as_array().filter(|a| !a.is_empty()) else { return };
    out.push(format!("{title}:"));
    out.extend(a.iter().take(30).map(|v| format!("  - {}", line(v))));
    if a.len() > 30 {
        out.push(format!("  - ... and {} more (--report json lists them all)", a.len() - 30));
    }
}

fn report_text(model: &Value, done: &Done) -> String {
    let mut out = Vec::new();
    if let Some(m) = model["message"].as_str() {
        out.push(m.to_string());
    }
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
    let field = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    findings(&mut out, "Problems (not done)", &model["problems"], |v| {
        format!("{}: {} {}", field(v, "path"), field(v, "message"), field(v, "suggestion"))
    });
    findings(&mut out, "Advice", &model["advice"], |v| format!("{}: {} {}", field(v, "id"), field(v, "message"), field(v, "suggestion")));
    let storeys = if model["units"].is_string() { format!("Storeys, in {}", field(model, "units")) } else { "Storeys".into() };
    findings(&mut out, &storeys, &model["storeys"], model::storey);
    findings(&mut out, "Questions", &model["questions"], model::question);
    findings(&mut out, "Corrected", &model["corrected"], |v| {
        let e = field(v, "error");
        let how = if e.is_empty() { String::new() } else { format!(" was refused: {e}") };
        format!("[{}] {} {}{how}", field(v, "finding"), v["command"]["id"].as_str().unwrap_or_default(), v["command"]["params"])
    });
    findings(&mut out, "Findings", &model["findings"], model::finding);
    findings(&mut out, "Dismissed", &model["dismissed"], |v| format!("[{}] {} Reason: {}", field(v, "id"), field(v, "message"), field(v, "reason")));
    let said = |n: &str| model["message"].as_str().is_some_and(|m| m.contains(n));
    if let (Some(n), true) = (model["note"].as_str().filter(|n| !said(n)), model["findings"].is_array()) {
        out.push(n.to_string());
    }
    findings(&mut out, "Assumptions", &model["assumptions"], text);
    findings(&mut out, "Warnings", &model["warnings"], text);
    findings(&mut out, "To look at", &model["doubtful"], |v| {
        format!("{} {}: {} {}", field(v, "handle"), field(v, "name"), field(v, "doubt"), field(v, "suggestion"))
    });
    let change = |v: &Value| {
        let what: Vec<&str> = v["what"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let what = if what.is_empty() { String::new() } else { format!(": {}", what.join(", ")) };
        format!("{} {} {}{what}", field(v, "change"), field(v, "handle"), field(v, "name")).replace("  ", " ")
    };
    findings(&mut out, "Changed with the plan", &model["changes"], change);
    findings(&mut out, "To look at", &model["conflicts"], |v| {
        format!("{} {} {}", field(v, "handle"), field(v, "message"), field(v, "suggestion")).trim_start().to_string()
    });
    findings(&mut out, "Left out of the plan", &model["leftOut"], |v| {
        format!("{} {}: {} {}", field(v, "handle"), field(v, "what"), field(v, "reason"), field(v, "suggestion"))
    });
    out.extend(done.notes.iter().cloned());
    out.extend(done.problems.iter().map(|p| format!("Left out: {p}")));
    for f in &done.files {
        let picture =
            f["camera"].as_str().map(|c| format!(", camera \"{c}\", {}x{}, {} samples", f["width"], f["height"], f["samples"])).unwrap_or_default();
        out.push(format!("{}: {} ({} bytes{picture}, {} s)", field(f, "kind"), field(f, "path"), f["bytes"], f["seconds"]));
    }
    out.join("\n")
}

/// Print the report and turn what happened into the exit code.
fn finish(o: &Options, source: &str, model: Value, done: Done, later: Option<Failure>, start: Instant) -> Result<u8, Failure> {
    let errors = usize::try_from(model["errors"].as_u64().unwrap_or(0)).unwrap_or(usize::MAX);
    let problems = (model["problems"].as_array().map_or(0, Vec::len) + done.problems.len()).saturating_add(errors);
    match o.report {
        Report::Json => {
            let mut model = model;
            if let Some(m) = model.as_object_mut() {
                m.remove("handles");
            }
            let r = json!({
                "ok": later.is_none() && problems == 0, "source": source, "model": model, "files": done.files,
                "problems": done.problems, "notes": done.notes,
                "seconds": (start.elapsed().as_secs_f64() * 100.0).round() / 100.0,
            });
            outln!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
        }
        Report::Text => outln!("{}", report_text(&model, &done)),
    }
    match later {
        Some(f) => Err(f),
        None => Ok(if problems > 0 { 3 } else { 0 }),
    }
}

fn session(o: &Options) -> Session {
    let mut limits = RenderLimits::local();
    let env = std::env::var("BIDCAD_RENDER_THREADS").ok().and_then(|t| t.parse::<usize>().ok()).filter(|n| (1..=256).contains(n));
    if let Some(n) = o.threads.or(env) {
        limits.threads = n;
    }
    render::install(limits);
    Session::empty()
}

/// The parameters of `model3d.apply` from the file: a document, or `{"document": ...}` with the
/// other parameters beside it.
fn document(path: &str) -> Result<Map<String, Value>, Failure> {
    let size = std::fs::metadata(path).map_err(|e| failed(format!("{path}: {e}")))?.len();
    if size > MAX_DOCUMENT_BYTES {
        return Err(failed(format!("{path}: a building document is at most {} MB", MAX_DOCUMENT_BYTES >> 20)));
    }
    let text = std::fs::read_to_string(path).map_err(|e| failed(format!("{path}: {e}")))?;
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| failed(format!("{path}: not JSON: {e}")))?;
    let Value::Object(o) = value else { return Err(failed(format!("{path}: a building document is a JSON object"))) };
    if o.contains_key("document") {
        return Ok(o);
    }
    let mut p = Map::new();
    p.insert("document".into(), Value::Object(o));
    Ok(p)
}

fn apply(args: &[String]) -> Result<u8, Failure> {
    let start = Instant::now();
    let o = parse(args, &[OUTPUT_FLAGS, &["--dry-run", "--all-or-none"]], HELP_3D)?;
    let (json_file, base) = match o.files.as_slice() {
        [j] => (j.clone(), None),
        [j, b] => (j.clone(), Some(b.clone())),
        _ => return Err(usage("3d apply needs MODEL.json and at most one base drawing", HELP_3D)),
    };
    let mut params = document(&json_file)?;
    if o.dry_run {
        params.insert("dryRun".into(), json!(true));
    }
    if o.all_or_none {
        params.insert("allOrNone".into(), json!(true));
    }
    let mut s = session(&o);
    match &base {
        Some(b) => open(&mut s, b)?,
        None => {
            s.new_drawing(true);
        }
    }
    say(&format!("Making the model from {json_file} ..."));
    let model = execute(&mut s, "model3d.apply", &Value::Object(params))?;
    let mut done = Done::default();
    let nothing = o.dry_run || (o.all_or_none && model["ok"] == false);
    let source = base.as_deref().unwrap_or(&json_file);
    let later = if nothing { None } else { outputs(&mut s, &o, source, &mut done)? };
    finish(&o, &json_file, model, done, later, start)
}

fn from_plan(args: &[String]) -> Result<u8, Failure> {
    let start = Instant::now();
    let o = parse(args, &[OUTPUT_FLAGS, PLAN_FLAGS], HELP_3D)?;
    let [plan] = o.files.as_slice() else { return Err(usage("3d needs one floor plan (a DXF or DWG file)", HELP_3D)) };
    let mut s = session(&o);
    open(&mut s, plan)?;
    let has_model = execute(&mut s, "model3d.status", &json!({}))?["model"] == true;
    let update = has_model && !o.again;
    say(if update { "Updating the 3D model from its plan ..." } else { "Making 3D from the plan ..." });
    let t = Instant::now();
    let mut params = o.plan.clone();
    if o.preview {
        params.insert("preview".into(), json!(true));
    }
    if update && o.restore {
        params.insert("restore".into(), json!(true));
    }
    if let Some(a) = &o.answers {
        params.insert("answers".into(), a.clone());
    }
    if o.accept {
        params.insert("accept".into(), json!(true));
    }
    let command = if update { "model3d.update" } else { "model3d.fromplan" };
    let mut model = match execute(&mut s, command, &Value::Object(params.clone())) {
        Ok(m) => m,
        Err(e) => {
            // Open questions are no failure of the plan: they are told with their options.
            params.insert("preview".into(), json!(true));
            let asked = execute(&mut s, command, &Value::Object(params)).ok().filter(|m| m["questions"].as_array().is_some_and(|q| !q.is_empty()));
            let Some(m) = asked.filter(|_| !o.preview) else { return Err(e) };
            let keys = ["storeys", "questions", "warnings"];
            let told: Map<String, Value> = keys.into_iter().map(|k| (k.to_string(), m[k].clone())).collect();
            let later = Failure { code: 5, message: format!("nothing was made. {} (--answers and --accept)", e.message) };
            return finish(&o, plan, Value::Object(told), Done::default(), Some(later), start);
        }
    };
    if let Some(m) = model.as_object_mut() {
        m.insert("seconds".into(), json!((t.elapsed().as_secs_f64() * 100.0).round() / 100.0));
    }
    say(model["message"].as_str().unwrap_or_default());
    let mut done = Done::default();
    let later = if o.preview { None } else { outputs(&mut s, &o, plan, &mut done)? };
    finish(&o, plan, model, done, later, start)
}

/// Which plan is which storey: tell it, answer the questions, change it.
fn storeys(args: &[String]) -> Result<u8, Failure> {
    let start = Instant::now();
    let o = parse(args, &[STOREY_FLAGS], HELP_3D)?;
    let [plan] = o.files.as_slice() else { return Err(usage("3d storeys needs one drawing with floor plans", HELP_3D)) };
    let mut s = session(&o);
    open(&mut s, plan)?;
    let mut now = None;
    if o.answers.is_some() || o.accept {
        let p = json!({ "answers": o.answers.clone().unwrap_or_else(|| json!({})), "accept": o.accept });
        now = Some(execute(&mut s, "model3d.storeys.propose", &p)?);
    }
    for (id, p) in &o.commands {
        if !id.to_ascii_lowercase().starts_with("model3d.") {
            return Err(failed(format!("--cmd runs the commands of the model, such as model3d.storeys.set, not `{id}`")));
        }
        now = Some(execute(&mut s, id, p)?);
    }
    let told = match now.filter(|n| n["storeys"].is_array() && n["units"].is_string()) {
        Some(n) => n,
        None => execute(&mut s, "model3d.storeys", &json!({}))?,
    };
    let mut done = Done::default();
    if let Some(p) = &o.out {
        save_drawing(&mut s, p, &mut done)?;
    }
    finish(&o, plan, told, done, None, start)
}

/// What is wrong with the building, and its corrections.
fn check(args: &[String]) -> Result<u8, Failure> {
    let start = Instant::now();
    let o = parse(args, &[CHECK_FLAGS], HELP_3D)?;
    let [drawing] = o.files.as_slice() else { return Err(usage("3d check needs one drawing with a 3D model", HELP_3D)) };
    if o.dismiss.is_some() != o.reason.is_some() {
        return Err(usage("--dismiss ID and --reason TEXT go together", HELP_3D));
    }
    let mut s = session(&o);
    open(&mut s, drawing)?;
    let mut corrected = Vec::new();
    if !o.correct.is_empty() {
        let only = (!o.correct.iter().any(|c| c.eq_ignore_ascii_case("all"))).then_some(o.correct.as_slice());
        corrected = model::correct(&mut |id, p| s.execute(id, &p).map_err(|e| e.to_string()), only).map_err(failed)?.0;
    }
    if let (Some(f), Some(why)) = (&o.dismiss, &o.reason) {
        execute(&mut s, "model3d.check.dismiss", &json!({ "finding": f, "reason": why }))?;
    }
    let mut told = execute(&mut s, "model3d.check", &json!({}))?;
    if let Some(m) = told.as_object_mut().filter(|_| !corrected.is_empty()) {
        m.insert("corrected".into(), json!(corrected));
    }
    let mut done = Done::default();
    if let Some(p) = &o.out {
        save_drawing(&mut s, p, &mut done)?;
    }
    let open = told["findings"].as_array().is_some_and(|l| !l.is_empty());
    finish(&o, drawing, told, done, None, start).map(|code| if open { 3 } else { code })
}

fn render_drawing(args: &[String]) -> Result<u8, Failure> {
    let start = Instant::now();
    let known: &[&str] = &["--view", "--size", "--samples", "--time", "--grade", "--look", "--automatic", "--threads", "--report"];
    let mut o = parse(args, &[known], HELP_RENDER)?;
    let [drawing, picture] = o.files.as_slice() else { return Err(usage("render needs a drawing and a picture", HELP_RENDER)) };
    let (drawing, picture) = (drawing.clone(), picture.clone());
    if !picture.to_ascii_lowercase().ends_with(".png") {
        return Err(usage(format!("the picture must end in .png, not `{picture}`"), HELP_RENDER));
    }
    o.picture = Some(picture);
    let mut s = session(&o);
    open(&mut s, &drawing)?;
    let mut done = Done::default();
    let later = outputs(&mut s, &o, &drawing, &mut done)?;
    finish(&o, &drawing, Value::Null, done, later, start)
}

fn export_drawing(args: &[String]) -> Result<u8, Failure> {
    let start = Instant::now();
    let o = parse(args, &[&["--format", "--report"]], HELP_EXPORT3D)?;
    let [drawing, out] = o.files.as_slice() else { return Err(usage("export3d needs a drawing and an output", HELP_EXPORT3D)) };
    let ending = Path::new(out).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    let format = match (&o.format, ending.as_deref()) {
        (Some(f), _) => f.clone(),
        (None, Some(e @ ("glb" | "obj" | "stl"))) => e.to_string(),
        _ => return Err(usage("end the output in .glb, .obj or .stl, or give --format", HELP_EXPORT3D)),
    };
    let mut s = session(&o);
    open(&mut s, drawing)?;
    let mut done = Done::default();
    let path =
        if format == "blender" { Path::new(out).join(format!("{}.glb", package_name(drawing))).to_string_lossy().into_owned() } else { out.clone() };
    export(&mut s, &format, &path, &mut done)?;
    finish(&o, drawing, Value::Null, done, None, start)
}

/// Run `3d`, `render` or `export3d`; the exit code, or what went wrong.
pub fn run(command: &str, args: &[String]) -> Result<u8, Failure> {
    let help = match command {
        "render" => HELP_RENDER,
        "export3d" => HELP_EXPORT3D,
        _ => HELP_3D,
    };
    let video = command == "3d" && args.first().is_some_and(|a| a == "video");
    if !video && args.iter().any(|a| a == "--help" || a == "-h") {
        outln!("{help}");
        return Ok(0);
    }
    match command {
        "render" => render_drawing(args),
        "export3d" => export_drawing(args),
        _ => match args.first().map(String::as_str) {
            Some("apply") => apply(args.get(1..).unwrap_or_default()),
            Some("storeys") => storeys(args.get(1..).unwrap_or_default()),
            Some("video") => crate::video::run(args.get(1..).unwrap_or_default()),
            Some("check") => check(args.get(1..).unwrap_or_default()),
            _ => from_plan(args),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn arguments_are_checked_before_anything_runs() {
        let bad = |a: &[&str]| parse(&args(a), &[OUTPUT_FLAGS, PLAN_FLAGS], HELP_3D).unwrap_err();
        for (a, say) in [
            (&["p.dxf", "--sise", "1x1"][..], "unknown option --sise"),
            (&["p.dxf", "--render"], "--render needs a value"),
            (&["p.dxf", "--render", "a.jpg"], ".png"),
            (&["p.dxf", "--out", "a.svg"], ".dxf or .dwg"),
            (&["p.dxf", "--render", "a.png", "--size", "10x10"], "WIDTHxHEIGHT"),
            (&["p.dxf", "--render", "a.png", "--samples", "0"], "1 to 4096"),
            (&["p.dxf", "--roof", "dome"], "flat, gable"),
            (&["p.dxf", "--view", "top"], "need --render"),
            (&["p.dxf", "--plan-options", "[1]"], "JSON object"),
            (&["p.dxf", "--report", "xml"], "json or text"),
            (&["p.dxf", "--answers", "3.2"], "JSON object"),
            (&["p.dxf", "--correct", "all"], "unknown option --correct"),
        ] {
            let e = bad(a);
            assert_eq!(e.code, 2, "{a:?}");
            assert!(e.message.contains(say), "{a:?}: {}", e.message);
        }
        let o = parse(
            &args(&["p.dxf", "--render", "a.png", "--size", "960x540", "--wall-height", "270cm", "--roof", "hip"]),
            &[OUTPUT_FLAGS, PLAN_FLAGS],
            HELP_3D,
        )
        .unwrap();
        assert_eq!(o.size, Some((960, 540)));
        assert_eq!(o.plan["wallHeight"], "270cm");
        assert_eq!(o.plan["roof"], "hip");
    }

    #[test]
    fn picture_names_follow_the_view() {
        assert_eq!(with_suffix("out/a.png", "Living room/1"), "out/a-Living_room_1.png");
        assert_eq!(package_name("/x/my house.dxf"), "my_house");
        assert_eq!(package_name("/x/___.dxf"), "model");
    }

    #[test]
    fn a_missing_blender_is_not_found() {
        assert_eq!(find_blender(Some("/nowhere/blender")), None);
    }
}
