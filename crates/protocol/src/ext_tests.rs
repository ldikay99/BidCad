use serde_json::json;

use super::*;
use crate::colors;

fn samples() -> Vec<ExtRequest> {
    vec![
        ExtRequest::RegistryFonts,
        ExtRequest::FontsRegister(FontRegisterParams { name: "LiberationSans-Regular.ttf".into(), aliases: vec!["arial.ttf".into()] }),
        ExtRequest::FontsNeeds,
        ExtRequest::VfsPut(VfsPathParams { path: "plans/site.dxf".into() }),
        ExtRequest::VfsGet(VfsPathParams { path: "/plans/site.dxf".into() }),
        ExtRequest::VfsList(VfsListParams { dir: Some("plans".into()), recursive: true }),
        ExtRequest::VfsRemove(VfsPathParams { path: "plans".into() }),
        ExtRequest::VfsMkdir(VfsPathParams { path: "lib".into() }),
        ExtRequest::View3dInfo,
        ExtRequest::View3dOrbit(Orbit3dParams { right: 0.5, up: -0.25 }),
        ExtRequest::View3dTurn(Turn3dParams { azimuth: 1.0, elevation: 0.5, smooth: true }),
        ExtRequest::View3dSection(
            serde_json::from_value(json!({"plane": {"point": {"x": 0.0, "y": 0.0, "z": 1.5}, "normal": {"x": 0.0, "y": 0.0, "z": 1.0}}})).unwrap(),
        ),
        ExtRequest::View3dHide(Hidden3d { categories: vec!["wall".into()], layers: vec!["0".into()], handles: vec!["1A".into()] }),
        ExtRequest::View3dOptions(View3dOptions { edge_width: 2.0, grid: false, ..Default::default() }),
        ExtRequest::View3dWalk(Walk3dParams { on: true, room: Some("2F".into()), storey: Some(-1), eyes: Some(1.1), ..Default::default() }),
        ExtRequest::View3dSteer(Steer3dParams { walk: Some([1.0, -0.5]), look: None, mouse: Some([3.0, 4.0]) }),
        ExtRequest::View3dMovement(Movement3d { turn: 2.0, side_keys: crate::SideKeys3d::Rise, ..Default::default() }),
        ExtRequest::View3dHandle(crate::Handle3dParams { mode: Some(crate::HandleMode::Turn), text: Some("45".into()), ..Default::default() }),
        ExtRequest::View3dGo(Go3dParams { to: crate::Go3dTo::Back }),
        ExtRequest::View3dPlan,
        ExtRequest::View3dTool(Tool3dParams { tool: crate::Tool3d::Slide }),
        ExtRequest::View3dRooms,
        ExtRequest::View3dScene(Scene3dParams { camera: Some("Garden".into()), hidden: true, shape: None, moment: None, view: None, film: None }),
        ExtRequest::View3dTour(Tour3dParams { tour: Some("A1".into()), time: Some(1.5), ..Default::default() }),
        ExtRequest::View3dFilm(Film3dParams { tour: "A1".into(), fps: 30.0, shape: 1.5 }),
        ExtRequest::View3dExport(Export3dParams { params: json!({"format": "glb"}) }),
        ExtRequest::DebugDropGpu,
    ]
}

#[test]
fn every_added_method_is_listed_once_and_round_trips() {
    let s = samples();
    assert_eq!(s.len(), EXT_METHODS.len());
    for r in s {
        let env = ExtEnvelope { id: 7, request: r.clone() };
        let v = serde_json::to_value(&env).unwrap();
        assert_eq!(v["method"], r.method());
        assert!(ExtRequest::handles(r.method()));
        assert_eq!(serde_json::from_value::<ExtEnvelope>(v).unwrap(), env);
        // No added method shadows a core one.
        assert!(!crate::METHODS.iter().any(|(m, _)| *m == r.method()), "{}", r.method());
    }
    assert!(!ExtRequest::handles("cmd.execute"));
}

#[test]
fn added_envelopes_parse_as_the_client_writes_them() {
    let e: ExtEnvelope = serde_json::from_value(json!({"id": 3, "method": "registry.fonts"})).unwrap();
    assert_eq!(e.request, ExtRequest::RegistryFonts);
    let e: ExtEnvelope = serde_json::from_value(json!({"id": 4, "method": "vfs.list", "params": {}})).unwrap();
    assert_eq!(e.request, ExtRequest::VfsList(VfsListParams::default()));
    let e: ExtEnvelope = serde_json::from_value(json!({"id": 5, "method": "fonts.register", "params": {"name": "a.ttf"}})).unwrap();
    assert_eq!(e.request, ExtRequest::FontsRegister(FontRegisterParams { name: "a.ttf".into(), aliases: Vec::new() }));
    let e: ExtEnvelope = serde_json::from_value(json!({"id": 6, "method": "fonts.needs"})).unwrap();
    assert_eq!(e.request, ExtRequest::FontsNeeds);
    for bad in [
        json!({"id": 1, "method": "fonts.register", "params": {"aliases": []}}),
        json!({"id": 1, "method": "fonts.register", "params": {"name": "a", "aliases": "b"}}),
        json!({"id": 1, "method": "vfs.put"}),
        json!({"id": 1, "method": "vfs.put", "params": {"path": 5}}),
        json!({"id": 1, "method": "vfs.nope", "params": {}}),
        json!({"id": -1, "method": "registry.fonts"}),
        json!("vfs.get"),
    ] {
        assert!(serde_json::from_value::<ExtEnvelope>(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn ext_methods_ts_types_every_method() {
    let ts = crate::ext_methods_ts();
    for (m, t) in EXT_METHODS {
        assert!(ts.contains(&format!("\"{m}\": {t};")), "{m}");
        assert!(ts.contains(&format!("import type {{ {t} }} from \"./{t}\";")), "{t}");
    }
    assert!(ts.starts_with(crate::export::HEADER));
}

#[test]
fn typescript_export_includes_the_added_types() {
    let dir = std::env::temp_dir().join(format!("bidcad-protocol-ext-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let files = crate::export_typescript(&dir).unwrap();
    for f in [
        "ExtEnvelope.ts",
        "ExtRequest.ts",
        "FontList.ts",
        "FontRegistered.ts",
        "FontNeeds.ts",
        "FontNeed.ts",
        "TextScript.ts",
        "FrameStats.ts",
        "GpuStatus.ts",
        "GpuState.ts",
        "VfsFile.ts",
        "VfsListing.ts",
        "VfsEntryInfo.ts",
        "VfsRemoved.ts",
        "View3dStatus.ts",
        "Camera3dInfo.ts",
        "Scene3dFile.ts",
        "Exported3d.ts",
        "Rooms3d.ts",
        "Plan3d.ts",
        "extMethods.ts",
    ] {
        assert!(files.iter().any(|n| n == f), "{f} in {files:?}");
    }
    let theme = std::fs::read_to_string(dir.join("CanvasTheme.ts")).unwrap();
    for f in ["paper?: string", "paperSurround?: string", "windowStroke?: string", "crossingStroke?: string", "gripHover?: string"] {
        assert!(theme.contains(f), "{f}: {theme}");
    }
    let messages = std::fs::read_to_string(dir.join("WorkerMessage.ts")).unwrap();
    assert!(messages.contains("\"type\": \"frame\"") && messages.contains("\"type\": \"gpu\""), "{messages}");
    let index = std::fs::read_to_string(dir.join("index.ts")).unwrap();
    assert!(index.contains("export * from \"./extMethods\";"), "{index}");
    let layer = std::fs::read_to_string(dir.join("LayerInfo.ts")).unwrap();
    assert!(layer.contains("rgb?: string"), "{layer}");
    let entity = std::fs::read_to_string(dir.join("EntityInfo.ts")).unwrap();
    assert!(entity.contains("rgb?: string") && entity.contains("transparency?: string"), "{entity}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn colours_resolve_through_the_palette_and_the_layer() {
    use bidcad_engine::doc::color::{Color, Rgb};
    use bidcad_engine::doc::{Drawing, Entity, EntityKind, Handle, Layer, Line, Transparency};
    assert_eq!(colors::layer_rgb(Color::Index(1)), "#ff0000");
    assert_eq!(colors::layer_rgb(Color::True(Rgb(1, 2, 3))), "#010203");
    assert_eq!(colors::layer_rgb(Color::ByLayer), colors::layer_rgb(Color::Index(7)));
    let mut d = Drawing::new_metric();
    d.layers.push(Layer { name: "Red".into(), color: Color::Index(1), ..Layer::default() });
    let z = bidcad_engine::doc::geom::Vec3::ZERO;
    let mut e = Entity::new(Handle(0x99), EntityKind::Line(Line { a: z, b: z }));
    e.common.layer = "Red".into();
    assert_eq!(colors::entity_rgb(&d, &e), "#ff0000", "ByLayer through its layer");
    e.common.color = Color::Index(5);
    assert_eq!(colors::entity_rgb(&d, &e), "#0000ff");
    e.common.layer = "Missing".into();
    e.common.color = Color::ByLayer;
    assert_eq!(colors::entity_rgb(&d, &e), colors::layer_rgb(Color::Index(7)));
    assert_eq!(colors::transparency(&Transparency::Percent(40)), "40");
    assert_eq!(colors::transparency(&Transparency::ByBlock), "ByBlock");
    let pal = colors::aci_palette();
    assert_eq!(pal.len(), 256);
    assert!(pal.iter().all(|c| c.len() == 7 && c.starts_with('#')));
}

#[test]
fn renderer_events_are_tagged_and_flat() {
    let m = crate::WorkerMessage::Frame(crate::FrameStats { frames: 3.0, build_ms: 1.5, heap_bytes: 65536.0, ..Default::default() });
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(v["type"], "frame");
    assert_eq!(v["frames"], 3.0);
    assert_eq!(v["buildMs"], 1.5);
    assert_eq!(v["heapBytes"], 65536.0);
    assert_eq!(serde_json::from_value::<crate::WorkerMessage>(v).unwrap(), m);
    let g = crate::WorkerMessage::Gpu(crate::GpuStatus {
        state: crate::GpuState::Ready,
        backend: Some("webgl2".into()),
        samples: Some(4),
        ..Default::default()
    });
    let v = serde_json::to_value(&g).unwrap();
    assert_eq!(v, json!({"type": "gpu", "state": "ready", "backend": "webgl2", "samples": 4}));
    assert_eq!(serde_json::from_value::<crate::WorkerMessage>(v).unwrap(), g);
}

#[test]
fn older_canvas_themes_still_parse() {
    // A theme journaled before the paper and selection-window colours existed.
    let t: crate::CanvasTheme = serde_json::from_value(json!({
        "background": "#000", "gridMinor": "", "gridMajor": "", "axisX": "", "axisY": "", "selection": "",
        "hover": "", "grip": "", "gripHot": "", "snap": "", "crosshair": ""
    }))
    .unwrap();
    assert_eq!(t.paper, None);
    assert_eq!(t.grip_hover, None);
    let v = serde_json::to_value(&t).unwrap();
    assert!(v.get("paper").is_none(), "absent stays absent: {v}");
}

#[test]
fn font_needs_serialize_camel_case() {
    let n = FontNeeds {
        families: vec![FontNeed { name: "Arial".into(), bold: true, italic: false }],
        scripts: vec![TextScript::Arabic, TextScript::Han],
        truncated: false,
    };
    let v = serde_json::to_value(&n).unwrap();
    assert_eq!(v, json!({"families": [{"name": "Arial", "bold": true, "italic": false}], "scripts": ["arabic", "han"], "truncated": false}));
}

#[test]
fn vfs_entries_convert_with_sizes_capped() {
    let e = bidcad_engine::vfs::VfsEntry { path: "a".into(), dir: false, size: u64::MAX };
    assert_eq!(VfsEntryInfo::from(e).size, u32::MAX);
}
