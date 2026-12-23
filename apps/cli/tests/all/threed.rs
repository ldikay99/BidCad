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

/// Two plans side by side that say neither which one is below nor how high they are.
fn two_plans(dir: &Path) {
    let mut args = vec!["run".to_string(), "--metric".into(), "--cmd".into(), r#"layer.new {"name":"A-WALL","current":true}"#.into()];
    for x in [0, 9000] {
        for (a, b, c, d) in [(0, 0, 5000, 4000), (200, 200, 4800, 3800)] {
            args.extend(["--cmd".into(), format!(r#"rectang {{"p1":[{},{b}],"p2":[{},{d}]}}"#, x + a, x + c)]);
        }
    }
    args.extend(["--save".into(), "plan.dxf".into()]);
    expect(&cli(dir, &args.iter().map(String::as_str).collect::<Vec<_>>()), 0);
}

#[test]
fn storeys_are_asked_answered_built_checked_and_corrected() {
    let f = Folder::new("storeys");
    let dir = f.0.as_path();
    two_plans(dir);
    let report = |args: &[&str], code: i32| -> Value { serde_json::from_str(&expect(&cli(dir, args), code).0).unwrap() };
    // Nothing is made while the plan leaves questions open; they are told with their options.
    let (text, said) = expect(&cli(dir, &["3d", "plan.dxf", "--out", "m.dxf"]), 5);
    assert!(said.contains("nothing was made") && text.contains("[height:1]") && text.contains("(proposed)"), "{said} {text}");
    assert!(!dir.join("m.dxf").exists());
    let asked = report(&["3d", "plan.dxf", "--out", "m.dxf", "--report", "json"], 5);
    let ids: Vec<&str> = asked["model"]["questions"].as_array().unwrap().iter().map(|q| q["id"].as_str().unwrap()).collect();
    assert_eq!((ids.as_slice(), &asked["ok"]), (&["order", "height:1"][..], &false.into()), "{asked:#}");
    let told = report(&["3d", "storeys", "plan.dxf", "--report", "json"], 0);
    assert_eq!(told["model"]["questions"], asked["model"]["questions"]);
    // An answer that is none.
    let (_, said) = expect(&cli(dir, &["3d", "plan.dxf", "--answers", r#"{"height:1":"tall"}"#]), 1);
    assert!(said.contains("answers.height:1") || said.contains("height:1"), "{said}");

    // Answered while it is made.
    let made = report(&["3d", "plan.dxf", "--answers", r#"{"height:1":3.2}"#, "--accept", "--out", "a.dxf", "--report", "json"], 0);
    assert_eq!((&made["model"]["levels"][1]["elevation"], &made["model"]["findings"]), (&3200.0.into(), &serde_json::json!([])), "{made:#}");
    // Or before, and kept in the plan.
    let set = r#"model3d.storeys.set {"storey":1,"height":3.4,"name":"Shop"}"#;
    let (text, _) = expect(&cli(dir, &["3d", "storeys", "plan.dxf", "--accept", "--cmd", set, "--out", "s.dxf"]), 0);
    assert!(text.contains("1 Shop: floor 0") && text.contains("height 3.4 (decided)") && !text.contains("Questions"), "{text}");
    expect(&cli(dir, &["3d", "s.dxf", "--out", "m.dxf"]), 0);
    let (text, _) = expect(&cli(dir, &["3d", "check", "m.dxf"]), 0);
    assert!(text.contains("do not replace the structural calculation of an engineer"), "{text}");

    // A storey that changes leaves the model behind it.
    let set = r#"model3d.storeys.set {"storey":1,"height":3}"#;
    expect(&cli(dir, &["3d", "storeys", "m.dxf", "--cmd", set, "--out", "n.dxf"]), 0);
    let found = report(&["3d", "check", "n.dxf", "--report", "json"], 3);
    assert_eq!(found["model"]["findings"][0]["kind"], "outdated", "{found:#}");
    let done = report(&["3d", "check", "n.dxf", "--correct", "all", "--out", "o.dxf", "--report", "json"], 0);
    assert_eq!((&done["model"]["clean"], &done["model"]["corrected"][0]["finding"]), (&true.into(), &"outdated".into()), "{done:#}");
    expect(&cli(dir, &["3d", "check", "o.dxf"]), 0);
    // Or it is dismissed with a reason, which stays in the drawing.
    expect(&cli(dir, &["3d", "check", "n.dxf", "--dismiss", "outdated", "--reason", "later", "--out", "p.dxf"]), 0);
    let (text, _) = expect(&cli(dir, &["3d", "check", "p.dxf"]), 0);
    assert!(text.contains("Dismissed") && text.contains("Reason: later"), "{text}");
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
        &["3d", "storeys"],
        &["3d", "storeys", "a.dxf", "--cmd", "model3d.storeys.set [1]"],
        &["3d", "check", "a.dxf", "--dismiss", "x"],
        &["3d", "check", "a.dxf", "--render", "a.png"],
        &["3d", "a.dxf", "--answers", "[]"],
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

#[test]
fn a_tour_becomes_a_video_file_and_a_wrong_name_says_which_there_are() {
    let f = Folder::new("video");
    let dir = f.0.as_path();
    let wall = r#"wall {"points":[[0,4000],[5000,4000]],"height":2700}"#;
    let tour = r#"model3d.tour.new {"name":"Walk","check":false,"stops":[{"from":[0,0,1600],"to":[0,4000,1600],"seconds":1},{"from":[5000,0,1600],"to":[5000,4000,1600]}]}"#;
    expect(&cli(dir, &["run", "--metric", "--cmd", wall, "--cmd", tour, "--save", "wall.dxf"]), 0);
    let (_, e) = expect(&cli(dir, &["3d", "video", "wall.dxf", "--tour", "Garden", "--out", "a.mp4"]), 1);
    assert!(e.contains("Garden") && e.contains("Walk"), "{e}");
    let (help, _) = expect(&cli(dir, &["3d", "video", "--help"]), 0);
    assert!(help.contains("--quality draft"), "{help}");

    let out = cli(dir, &["3d", "video", "wall.dxf", "--out", "films/a.mp4", "--quality", "draft", "--size", "160x90", "--report", "json"]);
    let e = String::from_utf8_lossy(&out.stderr);
    if e.contains("nothing that can draw") || e.contains("ffmpeg, which is not installed") {
        return eprintln!("skipped: {e}");
    }
    let (text, _) = expect(&out, 0);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((v["state"].as_str(), v["images"].as_u64(), v["quality"].as_str()), (Some("done"), Some(30), Some("draft")), "{v}");
    let b = std::fs::read(dir.join("films/a.mp4")).unwrap();
    assert_eq!((&b[4..8], b.len() as u64), (&b"ftyp"[..], v["bytes"].as_u64().unwrap()));
    assert_eq!(std::fs::read_dir(dir.join("films")).unwrap().count(), 1);
}
