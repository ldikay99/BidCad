//! `3d`, `render` and `export3d` end to end, with small pictures of few samples.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// A folder removed when the test ends, passed or not.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("bidcad-cli-3d-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Folder(p)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bidcad-cli")).args(args).current_dir(dir).env("BIDCAD_RENDER_THREADS", "2").output().expect("run bidcad-cli")
}

#[track_caller]
fn expect(out: &Output, code: i32) -> (String, String) {
    let text = (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned());
    assert_eq!(out.status.code(), Some(code), "stdout: {}\nstderr: {}", text.0, text.1);
    text
}

fn png_size(path: &Path) -> (u32, u32) {
    let b = std::fs::read(path).unwrap();
    assert_eq!(&b[..8], b"\x89PNG\r\n\x1a\n", "{}", path.display());
    let at = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (at(16), at(20))
}

/// A floor plan of one room: the two faces of its walls.
fn plan(dir: &Path) {
    let out = cli(
        dir,
        &[
            "run",
            "--metric",
            "--cmd",
            r#"layer.new {"name":"A-WALL","current":true}"#,
            "--cmd",
            r#"rectang {"p1":[0,0],"p2":[5000,4000]}"#,
            "--cmd",
            r#"rectang {"p1":[200,200],"p2":[4800,3800]}"#,
            "--save",
            "plan.dxf",
        ],
    );
    expect(&out, 0);
}

#[test]
fn a_plan_becomes_a_model_pictures_and_files() {
    let f = Folder::new("plan");
    let dir = f.0.as_path();
    plan(dir);
    let out = cli(
        dir,
        &[
            "3d",
            "plan.dxf",
            "--roof",
            "flat",
            "--wall-height",
            "2.6",
            "--out",
            "out/model.dxf",
            "--render",
            "out/shot.png",
            "--view",
            "exterior",
            "--view",
            "interior",
            "--size",
            "64x36",
            "--samples",
            "1",
            "--glb",
            "out/model.glb",
            "--obj",
            "out/model.obj",
            "--stl",
            "out/model.stl",
            "--blender",
            "out/blender",
            "--report",
            "json",
        ],
    );
    let (stdout, stderr) = expect(&out, 0);
    assert!(stderr.contains("Making 3D") && stderr.contains("Rendering exterior"), "{stderr}");
    let report: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["ok"], true, "{report}");
    assert!(report["model"]["made"].as_u64().unwrap() > 0);
    for name in ["model.dxf", "shot-exterior.png", "shot-interior.png", "model.glb", "model.obj", "model.stl", "blender/plan.glb", "blender/plan.py"]
    {
        let path = dir.join("out").join(name);
        assert!(std::fs::metadata(&path).is_ok_and(|m| m.len() > 0), "{name}: {report}");
    }
    assert_eq!(png_size(&dir.join("out/shot-interior.png")), (64, 36));
    assert!(report["files"].as_array().unwrap().iter().any(|f| f["camera"].is_string() && f["samples"] == 1), "{report}");

    // The saved model renders and exports by itself.
    let out = cli(dir, &["render", "out/model.dxf", "again.png", "--view", "top", "--size", "48x48", "--samples", "1"]);
    let (stdout, _) = expect(&out, 0);
    assert!(stdout.contains("again.png"), "{stdout}");
    assert_eq!(png_size(&dir.join("again.png")), (48, 48));
    expect(&cli(dir, &["export3d", "out/model.dxf", "again.glb"]), 0);
    expect(&cli(dir, &["export3d", "out/model.dxf", "package", "--format", "blender"]), 0);
    assert!(dir.join("again.glb").is_file() && dir.join("package/model.py").is_file());
}

#[test]
fn a_drawing_with_a_model_is_updated_from_its_plan() {
    let f = Folder::new("update");
    let dir = f.0.as_path();
    plan(dir);
    expect(&cli(dir, &["3d", "plan.dxf", "--roof", "none", "--out", "m.dxf"]), 0);
    let report = |args: &[&str]| -> Value { serde_json::from_str(&expect(&cli(dir, args), 0).0).unwrap() };
    let same = report(&["3d", "m.dxf", "--report", "json"]);
    assert_eq!((&same["model"]["changed"], &same["model"]["added"], &same["model"]["removed"]), (&0.into(), &0.into(), &0.into()), "{same}");
    // Another material by hand, and a longer room in the plan.
    let wall = expect(&cli(dir, &["run", "m.dxf", "--cmd", r#"model3d.list {"category":"wall"}"#]), 0).0;
    let at = wall.find("\"handle\"").unwrap();
    let handle = wall[at..].split('"').nth(3).unwrap().to_string();
    let paint = format!(r#"model3d.set {{"handles":["{handle}"],"patch":{{"material":"brick"}}}}"#);
    let longer = r#"stretch {"window":[[4000,-1000],[6000,5000]],"delta":[1000,0]}"#;
    expect(&cli(dir, &["run", "m.dxf", "--cmd", &paint, "--cmd", longer, "--save", "n.dxf"]), 0);
    let told = report(&["3d", "n.dxf", "--preview", "--out", "none.dxf", "--report", "json"]);
    assert!(told["model"]["changed"].as_u64().unwrap() > 0 && told["model"]["preview"] == true, "{told}");
    assert!(!dir.join("none.dxf").exists());
    let (text, said) = expect(&cli(dir, &["3d", "n.dxf", "--out", "n.dxf"]), 0);
    assert!(said.contains("Updating the 3D model") && text.contains("Changed with the plan:"), "{said} {text}");
    let after = expect(&cli(dir, &["run", "n.dxf", "--cmd", &format!(r#"model3d.get {{"handles":["{handle}"]}}"#)]), 0).0;
    assert!(after.contains("brick"), "{after}");
    let again = report(&["3d", "n.dxf", "--again", "--report", "json"]);
    assert!(again["model"]["made"].as_u64().unwrap() > 0, "{again}");
}

#[test]
fn a_building_document_is_applied_and_problems_have_their_own_exit_code() {
    let f = Folder::new("apply");
    let dir = f.0.as_path();
    let house = r#"{"units":"m","walls":[{"id":"s","points":[[0,0],[4,0]]},{"id":"e","points":[[4,0],[4,3]]},
        {"id":"n","points":[[4,3],[0,3]]},{"id":"w","points":[[0,3],[0,0]]}],"rooms":[{"id":"r","at":[2,1]}],"roof":{"id":"roof"}}"#;
    std::fs::write(dir.join("house.json"), house).unwrap();
    let out =
        cli(dir, &["3d", "apply", "house.json", "--out", "house.dxf", "--render", "h.png", "--view", "all", "--size", "32x32", "--samples", "1"]);
    let (stdout, _) = expect(&out, 0);
    assert!(stdout.contains("added"), "{stdout}");
    assert!(dir.join("house.dxf").is_file() && dir.join("h-exterior.png").is_file());

    let change = r#"{"document":{"furniture":[{"id":"a","component":"sofaa","at":[1,1]},{"id":"b","component":"sofa","wall":"n","along":2}]}}"#;
    std::fs::write(dir.join("change.json"), change).unwrap();
    let out = cli(dir, &["3d", "apply", "change.json", "house.dxf", "--out", "changed.dxf", "--report", "json"]);
    let (stdout, _) = expect(&out, 3);
    let report: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["model"]["problems"][0]["path"], "furniture[0].component", "{report}");
    assert!(dir.join("changed.dxf").is_file(), "the good entries are made and saved");

    // A dry run and an all-or-nothing run with problems write nothing.
    expect(&cli(dir, &["3d", "apply", "change.json", "house.dxf", "--dry-run", "--out", "none.dxf"]), 3);
    expect(&cli(dir, &["3d", "apply", "change.json", "house.dxf", "--all-or-none", "--out", "none.dxf"]), 3);
    assert!(!dir.join("none.dxf").exists());
}

#[test]
fn a_missing_blender_is_said_and_the_rest_is_written() {
    let f = Folder::new("blender");
    let dir = f.0.as_path();
    plan(dir);
    let out = cli(dir, &["3d", "plan.dxf", "--out", "m.dxf", "--blender", "pkg", "--blender-render", "p.png", "--blender-path", "/nowhere/blender"]);
    let (_, stderr) = expect(&out, 4);
    assert!(stderr.contains("/nowhere/blender") && stderr.contains("--blender-path"), "{stderr}");
    assert!(dir.join("m.dxf").is_file() && dir.join("pkg/plan.py").is_file());
}

#[test]
fn wrong_command_lines_exit_with_two_and_failures_with_one() {
    let f = Folder::new("usage");
    let dir = f.0.as_path();
    for args in [
        &["3d"][..],
        &["3d", "a.dxf", "b.dxf"],
        &["3d", "a.dxf", "--colour", "red"],
        &["3d", "a.dxf", "--view", "top"],
        &["3d", "apply"],
        &["render", "a.dxf"],
        &["render", "a.dxf", "a.jpg"],
        &["render", "a.dxf", "a.png", "--samples", "many"],
        &["export3d", "a.dxf", "a.fbx"],
    ] {
        let (stdout, stderr) = expect(&cli(dir, args), 2);
        assert!(stdout.is_empty() && stderr.contains("usage:"), "{args:?}: {stderr}");
    }
    expect(&cli(dir, &["3d", "missing.dxf"]), 1);
    std::fs::write(dir.join("bad.json"), "[1").unwrap();
    let (_, stderr) = expect(&cli(dir, &["3d", "apply", "bad.json"]), 1);
    assert!(stderr.contains("not JSON"), "{stderr}");
    for command in ["3d", "render", "export3d"] {
        let (stdout, _) = expect(&cli(dir, &[command, "--help"]), 0);
        assert!(stdout.starts_with("usage:") && stdout.contains("examples:"), "{stdout}");
    }
}
