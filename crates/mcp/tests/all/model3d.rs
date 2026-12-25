//! The 3D tools through the protocol, on a small house.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bidcad_engine::cmd::{Sheet, Video, VideoMaker, VideoQuality, VideoStage, VideoState, set_video3d};
use bidcad_mcp::render::{self, RenderWatch};
use bidcad_mcp::{Backend, Headless, Server};
use proptest::prelude::*;
use serde_json::{Value, json};

const NAMES: [&str; 13] = [
    "model_help",
    "model_from_plan",
    "model_storeys",
    "model_check",
    "model_apply",
    "model_read",
    "model_list",
    "model_schedule",
    "model_render",
    "model_export",
    "model_views",
    "model_video",
    "model_video_preview",
];

fn server() -> Server {
    Server::new(Box::new(Headless::default()))
}

fn call(s: &mut Server, name: &str, args: Value) -> Value {
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}});
    let reply = s.handle(msg).expect("reply");
    assert!(reply.get("error").is_none(), "{name}: {reply}");
    reply["result"].clone()
}

/// The result of a call that must work.
fn ok(s: &mut Server, name: &str, args: Value) -> Value {
    let r = call(s, name, args);
    assert_ne!(r["isError"], json!(true), "{name}: {r}");
    r
}

fn error_of(s: &mut Server, name: &str, args: Value) -> String {
    let r = call(s, name, args);
    assert_eq!(r["isError"], json!(true), "{name} should fail: {r}");
    r["content"][0]["text"].as_str().unwrap_or_default().to_string()
}

fn text(r: &Value) -> &str {
    r["content"][0]["text"].as_str().unwrap_or_default()
}

fn house() -> Value {
    json!({
        "units": "m",
        "levels": [{"name": "Ground floor", "elevation": 0, "height": 2.7}],
        "walls": [
            {"id": "south", "points": [[0, 0], [5, 0]], "windows": [{"id": "W1", "middle": 2.5, "width": 2}]},
            {"id": "east", "points": [[5, 0], [5, 4]]},
            {"id": "north", "points": [[5, 4], [0, 4]]},
            {"id": "west", "points": [[0, 4], [0, 0]], "doors": [{"id": "D1", "middle": 0.8}]}
        ],
        "rooms": [{"id": "studio", "name": "Studio", "at": [2, 2], "floor": "floor.oak"}],
        "roof": {"id": "roof", "kind": "flat"},
        "furniture": [{"id": "sofa", "component": "sofa", "wall": "north", "along": 2.2}],
        "cameras": [{"id": "view", "name": "From the door", "from": [0.4, 3.7], "to": [4, 1], "lens": 20}]
    })
}

fn built() -> Server {
    let mut s = server();
    ok(&mut s, "new_drawing", json!({"metric": true}));
    let r = ok(&mut s, "model_apply", json!({"document": house()}));
    assert_eq!(r["structuredContent"]["ok"], true, "{r}");
    s
}

/// The size in the header of a PNG given as base64.
fn png_size(data: &str) -> (u32, u32) {
    let bytes = bidcad_engine::cmd::file::base64_decode(data).expect("base64");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let at = |i: usize| u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    (at(16), at(20))
}

#[test]
fn the_tools_are_listed_with_strict_schemas_and_annotations() {
    let mut s = server();
    let list = s.handle(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    for t in tools {
        let a = &t["annotations"];
        for k in ["readOnlyHint", "destructiveHint", "idempotentHint"] {
            assert!(a[k].is_boolean(), "{}: {k}", t["name"]);
        }
    }
    for name in NAMES {
        let t = tools.iter().find(|t| t["name"] == name).unwrap_or_else(|| panic!("{name} is missing"));
        assert_eq!(t["inputSchema"]["type"], "object");
        assert_eq!(t["inputSchema"]["additionalProperties"], false);
        assert!(t["description"].as_str().unwrap().len() > 80);
    }
    let of = |name: &str| tools.iter().find(|t| t["name"] == name).unwrap().clone();
    assert_eq!(of("model_apply")["inputSchema"]["required"], json!(["document"]));
    assert_eq!(of("model_read")["annotations"]["readOnlyHint"], true);
    assert_eq!(of("model_apply")["annotations"]["destructiveHint"], true);
    // The example of the schema is a document that works.
    let example = of("model_apply")["inputSchema"]["properties"]["document"]["examples"][0].clone();
    ok(&mut s, "new_drawing", json!({"metric": true}));
    let r = ok(&mut s, "model_apply", json!({"document": example}));
    assert_eq!(r["structuredContent"]["ok"], true, "{r}");
}

/// What the engine explains and reads, the tools offer.
#[test]
fn the_tools_know_every_topic_and_every_list_of_the_engine() {
    let mut s = server();
    let list = s.handle(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).unwrap();
    let schema = |name: &str| list["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap()["inputSchema"].clone();
    let (topics, lists) = (schema("model_help"), schema("model_apply"));
    let (topics, lists) = (&topics["properties"]["topic"]["enum"], &lists["properties"]["document"]["properties"]);
    let mut e = bidcad_engine::Session::new();
    let help = |e: &mut bidcad_engine::Session, p: Value| e.execute("model3d.help", &p).unwrap();
    for t in help(&mut e, json!({}))["topics"].as_array().unwrap().clone() {
        assert!(topics.as_array().unwrap().contains(&t), "model_help has no topic {t}");
        for k in help(&mut e, json!({"topic": t}))["lists"].as_array().into_iter().flatten() {
            assert!(lists.get(k["list"].as_str().unwrap()).is_some(), "model_apply does not show the list {}", k["list"]);
        }
    }
}

#[test]
fn an_agent_makes_checks_looks_at_changes_and_exports_a_house() {
    let mut s = server();
    ok(&mut s, "new_drawing", json!({"metric": true}));
    let help = ok(&mut s, "model_help", json!({}));
    assert!(text(&help).contains("model3d.apply"), "{help}");
    let found = ok(&mut s, "model_help", json!({"topic": "components", "search": "sofa"}));
    assert!(text(&found).contains("sofa"), "{found}");
    let example = ok(&mut s, "model_help", json!({"example": "room"}));
    assert!(text(&example).contains("\"walls\""), "{example}");

    let dry = ok(&mut s, "model_apply", json!({"document": house(), "dryRun": true}));
    assert_eq!(dry["structuredContent"]["dryRun"], true);
    assert!(text(&dry).starts_with("It would be"), "{dry}");
    let none = ok(&mut s, "model_list", json!({}));
    assert_eq!(none["structuredContent"]["count"], 0);

    let made = ok(&mut s, "model_apply", json!({"document": house()}));
    assert_eq!(made["structuredContent"]["ok"], true, "{made}");
    assert!(text(&made).contains("Ids: "), "{made}");
    let again = ok(&mut s, "model_apply", json!({"document": house()}));
    assert_eq!(again["structuredContent"]["added"], 0, "{again}");

    let read = ok(&mut s, "model_read", json!({"lists": ["furniture"]}));
    assert_eq!(read["structuredContent"]["document"]["furniture"][0]["id"], "sofa", "{read}");
    assert!(text(&read).contains("\"sofa\""));

    let page = ok(&mut s, "model_list", json!({"limit": 2, "offset": 1}));
    assert_eq!(page["structuredContent"]["returned"], 2);
    assert!(text(&page).contains("offset 3"), "{page}");

    let rooms = ok(&mut s, "model_schedule", json!({"kind": "rooms"}));
    assert!(text(&rooms).contains("Studio"), "{rooms}");

    // Move the sofa and add a window, then look again.
    let change =
        json!({"units": "m", "furniture": [{"id": "sofa", "wall": "north", "along": 3}], "windows": [{"id": "W2", "wall": "east", "middle": 2}]});
    let r = ok(&mut s, "model_apply", json!({"document": change}));
    assert_eq!(r["structuredContent"]["ok"], true, "{r}");

    for view in ["exterior", "interior", "top"] {
        let r = ok(&mut s, "model_render", json!({"view": view, "width": 64, "height": 36, "samples": 1}));
        assert_eq!(r["content"][0]["type"], "image", "{view}");
        assert_eq!(r["content"][0]["mimeType"], "image/png");
        assert_eq!(png_size(r["content"][0]["data"].as_str().unwrap()), (64, 36));
        let line = r["content"][1]["text"].as_str().unwrap();
        assert!(line.contains("Camera \"") && line.contains("64 x 36") && line.contains("1 samples"), "{line}");
    }
    let named = ok(&mut s, "model_render", json!({"camera": "From the door", "width": 32, "height": 32, "samples": 1}));
    assert!(named["content"][1]["text"].as_str().unwrap().contains("From the door"), "{named}");
    let free = ok(
        &mut s,
        "model_render",
        json!({"camera": {"from": [-4000, -6000, 3000], "to": [2500, 2000, 1000]}, "width": 32, "height": 24, "samples": 1}),
    );
    assert_eq!(png_size(free["content"][0]["data"].as_str().unwrap()), (32, 24));

    let glb = ok(&mut s, "model_export", json!({"format": "glb"}));
    assert_eq!(glb["content"][1]["type"], "resource");
    assert_eq!(glb["content"][1]["resource"]["mimeType"], "model/gltf-binary");
    let blob = glb["content"][1]["resource"]["blob"].as_str().unwrap();
    assert!(blob.starts_with("Z2xURg"), "a GLB starts with glTF");
    assert!(glb["structuredContent"]["files"][0].get("data").is_none(), "the bytes are sent once");

    let dir = std::env::temp_dir().join(format!("bidcad-mcp-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("house.glb").to_string_lossy().into_owned();
    let saved = ok(&mut s, "model_export", json!({"format": "blender", "path": path}));
    assert!(dir.join("house.glb").is_file() && dir.join("house.py").is_file(), "{saved}");
    assert!(text(&saved).contains("house.py"));
    std::fs::remove_dir_all(&dir).unwrap();

    let views = ok(&mut s, "model_views", json!({"views": "plan"}));
    assert!(views["structuredContent"]["views"].as_array().is_some_and(|v| !v.is_empty()), "{views}");
}

#[test]
fn a_floor_plan_becomes_a_model() {
    let mut s = server();
    ok(&mut s, "new_drawing", json!({"metric": true}));
    ok(&mut s, "execute", json!({"command": "layer.new", "params": {"name": "A-WALL", "current": true}}));
    ok(&mut s, "command_line", json!({"text": "rectang 0,0 5000,4000"}));
    ok(&mut s, "command_line", json!({"text": "rectang 200,200 4800,3800"}));
    let preview = ok(&mut s, "model_from_plan", json!({"preview": true}));
    assert!(text(&preview).starts_with("The plan would become"), "{preview}");
    let made = ok(&mut s, "model_from_plan", json!({"roof": "gable", "wallHeight": 2.6}));
    assert!(made["structuredContent"]["made"].as_u64().unwrap() > 0, "{made}");
    let walls = ok(&mut s, "model_list", json!({"category": "wall"}));
    assert!(walls["structuredContent"]["count"].as_u64().unwrap() > 0);

    // The plan grows and the model follows it, first when asked and then by itself.
    let longer = json!({"command": "stretch", "params": {"window": [[4000, -1000], [6000, 5000]], "delta": [1000, 0]}});
    ok(&mut s, "execute", longer.clone());
    let told = ok(&mut s, "model_from_plan", json!({"update": true, "preview": true, "follow": true}));
    assert!(text(&told).starts_with("The 3D model is behind the plan") && told["structuredContent"]["follow"] == false, "{told}");
    let done = ok(&mut s, "model_from_plan", json!({"update": true, "follow": true}));
    assert!(done["structuredContent"]["changed"].as_u64().unwrap() > 0 && done["structuredContent"]["follow"] == true, "{done}");
    assert!(text(&done).contains("Changed with the plan"), "{done}");
    ok(&mut s, "execute", longer);
    let same = ok(&mut s, "model_from_plan", json!({"update": true}));
    assert!(text(&same).starts_with("The 3D model is up to date"), "{same}");
}

/// The whole loop of an AI: read the storeys, answer, build, read the findings, correct them.
#[test]
fn storeys_are_decided_and_the_building_is_checked() {
    let mut s = server();
    ok(&mut s, "new_drawing", json!({"metric": true}));
    ok(&mut s, "execute", json!({"command": "layer.new", "params": {"name": "A-WALL", "current": true}}));
    for x in [0, 9000] {
        ok(&mut s, "command_line", json!({"text": format!("rectang {},0 {},4000", x, x + 5000)}));
        ok(&mut s, "command_line", json!({"text": format!("rectang {},200 {},3800", x + 200, x + 4800)}));
    }
    let refused = error_of(&mut s, "model_from_plan", json!({}));
    assert!(refused.contains("[height:1]") && refused.contains("[order]"), "{refused}");
    let told = ok(&mut s, "model_storeys", json!({}));
    assert!(text(&told).contains("Questions (2)") && text(&told).contains("(proposed)"), "{}", text(&told));
    let id = told["structuredContent"]["questions"][1]["id"].as_str().unwrap().to_string();
    assert_eq!(id, "height:1");
    let settled = ok(&mut s, "model_storeys", json!({"action": "accept", "answers": {id: 3.2}}));
    assert_eq!(settled["structuredContent"]["questions"], json!([]), "{settled}");
    assert!(text(&settled).contains("height 3.2 (decided)"), "{}", text(&settled));
    let made = ok(&mut s, "model_from_plan", json!({}));
    assert_eq!(made["structuredContent"]["findings"], json!([]), "{made}");
    ok(&mut s, "model_check", json!({}));

    // One thing wrong after the other, and all corrected.
    ok(&mut s, "model_storeys", json!({"action": "set", "storey": 1, "height": 3.5}));
    let bad = ok(&mut s, "model_check", json!({}));
    assert!(text(&bad).contains("[outdated] error") && text(&bad).contains("corrected by: model3d.update"), "{}", text(&bad));
    let good = ok(&mut s, "model_check", json!({"correct": "all"}));
    assert_eq!((&good["structuredContent"]["clean"], good["structuredContent"]["corrected"].as_array().unwrap().len()), (&json!(true), 1), "{good}");
    assert!(text(&good).contains("Corrected (1)") && text(&good).contains("do not replace the structural calculation"), "{}", text(&good));

    // What stays as it is, with its reason.
    ok(&mut s, "model_storeys", json!({"action": "set", "storey": 1, "height": 3.0}));
    let kept = ok(&mut s, "model_check", json!({"dismiss": "outdated", "reason": "the plan is not finished"}));
    assert!(text(&kept).contains("Reason: the plan is not finished"), "{}", text(&kept));
    let back = ok(&mut s, "model_check", json!({"restore": "all"}));
    assert_eq!(back["structuredContent"]["findings"][0]["id"], "outdated", "{back}");

    for (tool, args, says) in [
        ("model_storeys", json!({"action": "guess"}), "`action` must be one of"),
        ("model_storeys", json!({"action": "set", "storey": 9, "height": 3}), "no storey"),
        ("model_storeys", json!({"action": "set", "storey": 1, "height": 900}), "from 1 to 30"),
        ("model_storeys", json!({"action": "repeat", "storey": 1, "times": 0}), "`times` must be at least"),
        ("model_storeys", json!({"action": "set", "options": {"plans": "all"}}), "only for the action propose"),
        ("model_check", json!({"dismiss": "outdated"}), "reason"),
        ("model_check", json!({"dismiss": "nothing:1", "reason": "it is so"}), "no finding"),
        ("model_check", json!({"correct": "all", "restore": "all"}), "one of"),
    ] {
        let e = error_of(&mut s, tool, args.clone());
        assert!(e.contains(says), "{tool} {args}: {e}");
    }
}

#[test]
fn bad_input_names_the_field() {
    let mut s = built();
    // Wrong entries of a document are problems with their path, and the rest is done.
    let r = ok(&mut s, "model_apply", json!({"document": {"furniture": [{"id": "x", "component": "sofaa", "at": [1, 1]}]}}));
    assert_eq!(r["structuredContent"]["ok"], false, "{r}");
    assert_eq!(r["structuredContent"]["problems"][0]["path"], "furniture[0].component");
    assert!(text(&r).contains("furniture[0].component") && text(&r).contains("Problems"), "{r}");

    for (tool, args, says) in [
        ("model_apply", json!({}), "`document` is required"),
        ("model_apply", json!({"document": 5}), "`document` must be object or string"),
        ("model_apply", json!({"document": {"walls": 3}}), "`document.walls` must be array or object"),
        ("model_apply", json!({"document": {}, "dryRun": "yes"}), "`dryRun` must be boolean"),
        ("model_apply", json!({"document": {}, "dry_run": true}), "`dry_run` is not a known field"),
        ("model_render", json!({"view": "side"}), "`view` must be one of"),
        ("model_render", json!({"camera": {"from": [0, 0, 0]}}), "`camera.to` is required"),
        ("model_render", json!({"width": 100000}), "`width` must be at most"),
        ("model_render", json!({"width": 2048, "height": 2048}), "at most"),
        ("model_render", json!({"camera": "nobody"}), "no camera"),
        ("model_export", json!({"format": "fbx"}), "`format` must be one of"),
        ("model_list", json!({"limit": 0}), "`limit` must be at least"),
        ("model_from_plan", json!({"roof": "dome"}), "roof"),
        ("model_help", json!({"search": "sofa"}), "topic components"),
        ("model_help", json!([1]), "must be object"),
    ] {
        let e = error_of(&mut s, tool, args.clone());
        assert!(e.contains(says), "{tool} {args}: {e}");
    }
    let mut empty = server();
    ok(&mut empty, "new_drawing", json!({"metric": true}));
    assert!(error_of(&mut empty, "model_render", json!({})).contains("nothing to see"));
    assert!(error_of(&mut empty, "model_export", json!({})).contains("nothing to export"));
}

#[test]
fn a_render_stops_when_cancelled_or_out_of_time() {
    let mut b = Headless::default();
    b.call("engine.execute", json!({"command": "new", "params": {"metric": true}})).unwrap();
    b.call("engine.execute", json!({"command": "model3d.apply", "params": {"document": house()}})).unwrap();
    let ask = json!({"command": "render3d", "params": {"view": "exterior", "width": 320, "height": 180, "samples": 64}});
    let stop = RenderWatch { cancel: Some(Arc::new(AtomicBool::new(true))), ..Default::default() };
    let e = render::watched(stop, || b.call("engine.execute", ask.clone())).unwrap_err();
    assert!(e.contains("cancelled"), "{e}");
    let late = RenderWatch { deadline: Some(Arc::new(std::sync::RwLock::new(Some(std::time::Instant::now())))), ..Default::default() };
    let e = render::watched(late, || b.call("engine.execute", ask)).unwrap_err();
    assert!(e.contains("stopped after"), "{e}");
}

#[test]
fn a_long_command_that_is_cancelled_says_so_and_changes_nothing() {
    let mut b = Headless::default();
    b.call("engine.execute", json!({"command": "new", "params": {"metric": true}})).unwrap();
    b.call("engine.execute", json!({"command": "model3d.apply", "params": {"document": house()}})).unwrap();
    let ask = json!({"command": "model3d.tour.build", "params": {}});
    let tours = |b: &mut Headless| b.call("engine.execute", json!({"command": "model3d.tour.list"})).unwrap()["count"].clone();
    let (cancel, seen) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (stop, some) = (cancel.clone(), seen.clone());
    // Somebody follows it and stops it after a while.
    let progress = move |share: f32| {
        some.store(share < 0.5, Ordering::Relaxed);
        stop.store(share >= 0.5, Ordering::Relaxed);
    };
    let watch = RenderWatch { cancel: Some(cancel), progress: Some(Arc::new(progress)), ..Default::default() };
    let e = render::watched(watch, || b.call("engine.execute", ask.clone())).unwrap_err();
    assert_eq!(e, "Film of the Model Being Built was cancelled. Nothing changed.");
    assert!(!seen.load(Ordering::Relaxed));
    let late = RenderWatch { deadline: Some(Arc::new(std::sync::RwLock::new(Some(std::time::Instant::now())))), ..Default::default() };
    assert_eq!(render::watched(late, || b.call("engine.execute", ask.clone())).unwrap_err(), e, "whoever asked is gone");
    assert_eq!(tours(&mut b), json!(0));
    b.call("engine.execute", ask).unwrap();
    assert_eq!(tours(&mut b), json!(1));
}

#[test]
fn a_cancelled_request_is_not_answered() {
    let input = [
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 2}}),
        json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "model_help", "arguments": {}}}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}),
    ];
    let input: String = input.iter().map(|m| format!("{m}\n")).collect();
    let mut out = Vec::new();
    server().serve_watched(Cursor::new(input.into_bytes()), &mut out).unwrap();
    let ids: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["id"].clone()).collect();
    assert_eq!(ids, [json!(1), json!(3)]);
}

/// Makes every video at once, but the second it is asked about is not ready.
struct Quick;

impl VideoMaker for Quick {
    fn start(&self, v: Video) -> Result<VideoState, String> {
        let stage = if v.quality == VideoQuality::Draft { VideoStage::Done } else { VideoStage::Making };
        let (images, bytes) = (v.images(), 2_000_000);
        Ok(VideoState { job: 1, name: v.name, path: v.path, fps: v.fps, images, stage, bytes, drawn: "the card".into(), ..VideoState::default() })
    }
    fn measure(&self, v: Video) -> Result<f64, String> {
        Ok(if v.quality == VideoQuality::High { 95.0 } else { 12.4 })
    }
    fn sheet(&self, s: Sheet) -> Result<Vec<u8>, String> {
        Ok(s.images.iter().map(|i| i.label.clone()).collect::<Vec<_>>().join(",").into_bytes())
    }
    fn look(&self, job: Option<u64>, wait: std::time::Duration) -> Result<VideoState, String> {
        // The tool waits by itself, but no client waits a minute.
        assert!((1..=50).contains(&wait.as_secs()), "{wait:?}");
        let error = "the disk is full".to_string();
        Ok(match job {
            Some(9) => VideoState { job: 9, stage: VideoStage::Failed, error, ..VideoState::default() },
            _ => VideoState {
                job: 1,
                name: "Visit".into(),
                stage: VideoStage::Making,
                images: 90,
                done: 30,
                left: Some(12.0),
                ..VideoState::default()
            },
        })
    }
    fn stop(&self, _: Option<u64>) -> Result<VideoState, String> {
        Ok(VideoState { job: 1, stage: VideoStage::Stopped, ..VideoState::default() })
    }
}

#[test]
fn a_video_is_asked_for_looked_after_and_stopped() {
    let mut s = built();
    let e = error_of(&mut s, "model_video", json!({"path": "a.mp4"}));
    assert!(e.contains("tour"), "{e}");
    let stops = json!([{"from": [0.4, 3.7, 1.6], "to": [4, 1, 1.2], "seconds": 3}, {"from": [2, 3, 1.6], "to": [4, 1, 1.2]}]);
    ok(&mut s, "execute", json!({"command": "model3d.tour.new", "params": {"name": "Visit", "check": false, "stops": stops}}));
    // Without somebody who makes them it says where they are made.
    let e = error_of(&mut s, "model_video", json!({"path": "a.mp4"}));
    assert!(e.contains("3d video"), "{e}");

    set_video3d(&Quick);
    let r = ok(&mut s, "model_video", json!({"path": "a.mp4"}));
    assert_eq!((&r["structuredContent"]["state"], &r["structuredContent"]["left"]), (&json!("making"), &json!(12.0)));
    assert!(text(&r).contains("30 of 90 images, about 12 s left"), "{}", text(&r));
    let r = ok(&mut s, "model_video", json!({"estimate": true}));
    assert!(text(&r).contains("draft about 13 s") && text(&r).contains("high about 2 min"), "{}", text(&r));
    assert_eq!(r["structuredContent"]["estimates"].as_array().map(Vec::len), Some(3));
    let r = ok(&mut s, "model_video", json!({"job": 1, "stop": true}));
    assert!(text(&r).contains("No file was left"), "{}", text(&r));
    let e = error_of(&mut s, "model_video", json!({"job": 9}));
    assert!(e.contains("The disk is full."), "{e}");
    let e = error_of(&mut s, "model_video", json!({"tour": "Garden", "path": "a.mp4"}));
    assert!(e.contains("Visit"), "{e}");
    let e = error_of(&mut s, "model_video", json!({"path": "a.mp4", "quality": "best"}));
    assert!(e.contains("quality") && e.contains("draft"), "{e}");
}

#[test]
fn a_tour_is_looked_at_before_its_video() {
    let mut s = built();
    let stops = json!([{"from": [0.4, 3.7, 1.6], "to": [4, 1, 1.2], "seconds": 3}, {"from": [2, 3, 1.6], "to": [4, 1, 1.2]}]);
    ok(&mut s, "execute", json!({"command": "model3d.tour.new", "params": {"name": "Visit", "check": false, "stops": stops}}));
    set_video3d(&Quick);
    let r = ok(&mut s, "model_video_preview", json!({}));
    assert_eq!((&r["content"][1]["type"], &r["content"][1]["mimeType"]), (&json!("image"), &json!("image/png")));
    assert!(r["structuredContent"].get("data").is_none(), "the picture is there once");
    assert!(text(&r).contains("1: 0 to 3 s"), "{}", text(&r));
}

#[test]
fn the_qualities_have_the_names_of_the_command() {
    let mut s = server();
    let list = s.handle(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).unwrap();
    let t = list["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "model_video").unwrap().clone();
    let q = &t["inputSchema"]["properties"]["quality"];
    assert_eq!(q["enum"], json!(["draft", "fast", "high", "realistic"]));
    let all = bidcad_engine::command_specs();
    let params = all.iter().find(|c| c.id == "model3d.tour.video").unwrap().params;
    assert!(params.contains("draft|fast|high|realistic"), "{params}");
}

fn hostile_value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        prop_oneof![Just(1e308), Just(-1e308), Just(0.0), -1.0e6..1.0e6f64].prop_map(Value::from),
        ".{0,12}".prop_map(Value::from),
        prop_oneof![Just("all"), Just("top"), Just("glb"), Just("{"), Just("walls")].prop_map(Value::from),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::from),
            prop::collection::btree_map(
                prop_oneof![
                    Just("document".to_string()),
                    Just("walls".to_string()),
                    Just("points".to_string()),
                    Just("furniture".to_string()),
                    Just("component".to_string()),
                    Just("topic".to_string()),
                    Just("camera".to_string()),
                    Just("from".to_string()),
                    Just("to".to_string()),
                    Just("width".to_string()),
                    Just("lists".to_string()),
                    Just("kind".to_string()),
                    "[a-z]{1,8}",
                ],
                inner,
                0..4
            )
            .prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, ..ProptestConfig::default() })]

    #[test]
    fn hostile_arguments_never_panic(tool in 0..NAMES.len(), args in hostile_value()) {
        let mut s = server();
        ok(&mut s, "new_drawing", json!({"metric": true}));
        let r = call(&mut s, NAMES[tool], args);
        prop_assert!(r["content"][0].is_object(), "{}", r);
        prop_assert!(!r.to_string().contains("internal error"), "{}", r);
    }
}

/// Hundreds of faces in one plane are moved apart with two looks at the scene, not one for each.
#[test]
fn faces_in_one_plane_are_corrected_together() {
    let (mut looks, mut moves) = (0, 0);
    let (done, now) = bidcad_mcp::model::correct(
        &mut |id, _| {
            if id != "model3d.check" {
                moves += 1;
                return Ok(json!({}));
            }
            looks += 1;
            let one = |i: usize| json!({ "id": format!("same-place:{i}"), "kind": "same-place", "command": { "id": "3dmove", "params": { "handles": [i] } } });
            Ok(json!({ "findings": if looks == 1 { (0..150).map(one).collect() } else { Vec::new() } }))
        },
        None,
    )
    .unwrap();
    assert_eq!((done.len(), looks, moves, &now["findings"]), (150, 2, 150, &json!([])));
}
