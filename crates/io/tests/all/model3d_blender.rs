//! The Blender package. Set `BIDCAD_BLENDER_OUT` to a folder to have the test scene written there,
//! to open it with a real Blender.

use bidcad_io::model3d::{BlenderOptions, read_gltf, write_blender};
use bidcad_scene::Scene;

use crate::model3d_scene::{check_people, people, scene, textures};

/// The value of a string literal assigned in the script.
fn literal(script: &str, start: &str) -> String {
    let line = script.lines().find_map(|l| l.strip_prefix(start)).unwrap_or_else(|| panic!("{start}"));
    let text = &line[..=line.rfind('"').unwrap()];
    serde_json::from_str(text).unwrap()
}

#[test]
fn a_package_is_a_glb_and_a_script_that_names_it() {
    let files = write_blender(&scene(), &BlenderOptions { name: "Casa «A» 1", textures: Some(&textures), info: None }).unwrap();
    assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["Casa__A__1.glb", "Casa__A__1.py"]);
    let got = read_gltf(&files[0].1, &Default::default()).unwrap();
    assert_eq!(got.objects.len(), 15, "ten parts, three lights and two cameras");
    let script = std::str::from_utf8(&files[1].1).unwrap();
    assert_eq!(literal(script, "GLB = "), "Casa__A__1.glb");
    let s: serde_json::Value = serde_json::from_str(&literal(script, "SETTINGS = json.loads(")).unwrap();
    assert_eq!((&s["name"], &s["camera"], &s["width"], &s["samples"]), (&"Casa «A» 1".into(), &"30".into(), &320.into(), &16.into()));
    assert!(!script.contains("@GLB@") && !script.contains("@SETTINGS@"));
    // The daylight of BidCad's own pictures: a warm sun and a table of a blue sky.
    let sun: Vec<f64> = s["sunLight"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert!(sun[0] > sun[2] && (2.0..4.6).contains(&sun[1]), "{sun:?}");
    let sky: Vec<f64> = s["sky"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert_eq!(sky.len(), s["skyRows"].as_u64().unwrap() as usize * 32 * 3);
    assert!(sky[sky.len() - 1] > sky[sky.len() - 3], "blue overhead");
    // What a person who opens the file reads first.
    assert!(script.starts_with("\"\"\"") && script.lines().take(8).any(|l| l.contains("HOW TO USE IT")));
    if let Some(dir) = std::env::var_os("BIDCAD_BLENDER_OUT") {
        for (name, bytes) in files {
            std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
        }
    }
}

/// People of several sizes and sides, the figure once.
#[test]
fn mirrored_people_stand_right_in_the_package() {
    let s = people();
    let files = write_blender(&s, &BlenderOptions { name: "people", textures: None, info: None }).unwrap();
    check_people(&files[0].1, &s);
}

/// Names and numbers of a drawing are data in the script, never code.
#[test]
fn hostile_names_and_settings_stay_data() {
    let mut s = Scene::default();
    s.settings.camera = "\"); import os; os.system(\"x\")\n#".into();
    s.settings.sun_altitude = f64::NAN;
    s.settings.sun_strength = f64::INFINITY;
    s.settings.width = u32::MAX;
    s.settings.samples = 0;
    let name = "../../a\"\"\"\n'\\\nimport os # @GLB@ \"@SETTINGS@\"";
    let files = write_blender(&s, &BlenderOptions { name, ..BlenderOptions::default() }).unwrap();
    assert!(files.iter().all(|f| !f.0.contains(['/', '\\', '"', '\n'])), "{}", files[0].0);
    let script = std::str::from_utf8(&files[1].1).unwrap();
    let v: serde_json::Value = serde_json::from_str(&literal(script, "SETTINGS = json.loads(")).unwrap();
    assert_eq!((v["name"].as_str(), v["samples"].as_u64(), v["width"].as_u64()), (Some(name), Some(1), Some(32768)));
    assert_eq!(literal(script, "GLB = "), files[0].0);
    assert!(!script.lines().any(|l| l.trim_start().starts_with("import os #")));
}

/// Blender's picture is balanced and exposed like BidCad's own: every number that one of them
/// has, the other has too.
#[test]
fn the_script_exposes_a_picture_like_the_path_tracer() {
    let script = include_str!("../../src/model3d/blender_script.py");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../raytrace/src");
    let ours = ["balance.rs", "tonemap.rs"].map(|f| std::fs::read_to_string(folder.join(f)).unwrap()).concat();
    let number = |text: &str, start: String, end: &str| -> f64 {
        let line = text.lines().find_map(|l| l.trim_start_matches("pub ").strip_prefix(&start)).unwrap_or_else(|| panic!("no {start}"));
        line.trim_end_matches(end).parse().unwrap()
    };
    let daylight = include_str!("../../src/model3d/daylight.rs");
    for (name, file) in [("LAMPS_BY_DAY", "lib.rs"), ("DAY_SKY", "tracer.rs")] {
        let theirs = std::fs::read_to_string(folder.join(file)).unwrap();
        assert_eq!(number(daylight, format!("const {name}: f64 = "), ";"), number(&theirs, format!("const {name}: f32 = "), ";"), "{name}");
    }
    let names = ["OPEN", "MOST", "VIEW", "VIEW_TAKEN", "FREE", "TAKEN", "KEY", "NORMAL", "ROOM", "LAMPLIGHT", "ADAPT", "FIXED", "BEND", "WHITE"];
    for name in names {
        assert_eq!(number(script, format!("{name} = "), ""), number(&ours, format!("const {name}: f32 = "), ";"), "{name}");
    }
    let render = std::fs::read_to_string(folder.join("render.rs")).unwrap();
    assert!(render.contains(&format!("white_balance: {},", number(script, "BALANCE = ".into(), ""))));
}
