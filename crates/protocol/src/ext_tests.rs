use serde_json::json;

use super::*;
use crate::colors;

fn samples() -> Vec<ExtRequest> {
    vec![
        ExtRequest::RegistryFonts,
        ExtRequest::VfsPut(VfsPathParams { path: "plans/site.dxf".into() }),
        ExtRequest::VfsGet(VfsPathParams { path: "/plans/site.dxf".into() }),
        ExtRequest::VfsList(VfsListParams { dir: Some("plans".into()), recursive: true }),
        ExtRequest::VfsRemove(VfsPathParams { path: "plans".into() }),
        ExtRequest::VfsMkdir(VfsPathParams { path: "lib".into() }),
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
    for bad in [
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
    for f in ["ExtEnvelope.ts", "ExtRequest.ts", "FontList.ts", "VfsFile.ts", "VfsListing.ts", "VfsEntryInfo.ts", "VfsRemoved.ts", "extMethods.ts"] {
        assert!(files.iter().any(|n| n == f), "{f} in {files:?}");
    }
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
fn vfs_entries_convert_with_sizes_capped() {
    let e = bidcad_engine::vfs::VfsEntry { path: "a".into(), dir: false, size: u64::MAX };
    assert_eq!(VfsEntryInfo::from(e).size, u32::MAX);
}
