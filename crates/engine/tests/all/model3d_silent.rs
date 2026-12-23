//! Questions and findings are answers of commands. They are never in what is drawn, plotted,
//! rendered or exported: every format the crates write is looked at here.

use std::collections::BTreeMap;
use std::sync::Arc;

use bidcad_doc::{Drawing, Space};
use bidcad_io::PdfOptions;
use serde_json::{Value, json};

use crate::houses::{self, v};
use crate::model3d::Rig;
use crate::model3d_storeys::{FROM, doc, sheet};

/// A word that is in no drawing, for the reason of a dismissal.
const MARK: &str = "Zqxjk";

/// The texts of all findings and questions, whole and the parts between the numbers and names.
fn said(l: &[&Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in l {
        for k in ["findings", "dismissed", "questions"] {
            for f in v[k].as_array().into_iter().flatten() {
                for t in ["message", "suggestion", "text", "why"] {
                    out.extend(f[t].as_str().map(str::to_string));
                }
            }
        }
        out.extend(v["note"].as_str().map(str::to_string));
    }
    let whole = out.clone();
    for t in whole {
        out.extend(t.split(['"', '.', ':', ',', ';', '%']).map(str::trim).filter(|p| p.len() > 18).map(str::to_string));
    }
    out.sort();
    out.dedup();
    out
}

fn has(bytes: &[u8], t: &str) -> bool {
    let wide: Vec<u8> = t.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let high: Vec<u8> = t.encode_utf16().flat_map(u16::to_be_bytes).collect();
    [t.as_bytes(), &wide, &high].iter().any(|n| bytes.windows(n.len()).any(|w| w == *n))
}

/// Every file the crates write of a drawing, by its name.
fn files(d: &Drawing) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for name in ["a.dxf", "a.dwg", "a.dwt", "a.svg", "a.png", "a.pdf"] {
        out.insert(name.to_string(), bidcad_io::write(d, name).unwrap_or_else(|e| panic!("{name}: {e}")));
    }
    let layouts: Vec<Space> = std::iter::once(Space::Model).chain(d.layouts.iter().map(|l| Space::Paper(l.name.clone()))).collect();
    for (i, s) in layouts.iter().enumerate() {
        let o = PdfOptions { compress: false, ..PdfOptions::default() };
        out.insert(format!("sheet {i}.pdf"), bidcad_io::pdf(d, s, &o).unwrap());
        out.insert(format!("sheet {i}.svg"), bidcad_io::svg::export(d, s).into_bytes());
        out.insert(format!("sheet {i}.png"), bidcad_io::png(d, s, 600, 400).unwrap());
    }
    out
}

fn parts(name: &str, r: &mut Rig) -> Vec<(String, Vec<u8>)> {
    let dir = std::env::temp_dir().join(format!("bidcad-silent-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut out = Vec::new();
    for (format, file) in [("glb", "m.glb"), ("blender", "m.py"), ("obj", "m.obj"), ("stl", "m.stl")] {
        let path = dir.join(format).join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        r.run("export3d", json!({ "path": path.to_string_lossy(), "format": format, "textures": false }));
        let mut l: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().flatten().map(|e| e.path()).collect();
        l.sort();
        assert!(!l.is_empty(), "{format}");
        for p in l.into_iter().filter(|p| p.is_file()) {
            out.push((format!("{format}/{}", p.file_name().unwrap().to_string_lossy()), std::fs::read(&p).unwrap()));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    out
}

/// A DXF up to the objects no program draws.
fn drawn(dxf: &[u8]) -> String {
    let t = String::from_utf8_lossy(dxf).replace("\r\n", "\n");
    t.split_once("\nOBJECTS\n").map_or(t.clone(), |x| x.0.to_string())
}

#[test]
fn nothing_of_the_findings_and_questions_is_in_any_file() {
    // A house with much to say: a column in the air, a storey at the wrong height and out of
    // line, and one that is asked about.
    let mut l = houses::two();
    l[1].columns.push((v(3.0, 4.5), 0.3));
    let mut r = sheet(&l);
    r.run(FROM, json!({ "cameras": false }));
    r.run("model3d.storeys.set", json!({ "storey": 2, "floor": 3.3, "align": { "here": [20000, 0], "there": [700, 0] } }));
    r.run("model3d.update", json!({}));
    let was = doc(&r);
    let v = r.run("model3d.check", json!({}));
    assert!(v["findings"].as_array().unwrap().len() >= 3, "{:#}", v["findings"]);
    let asked = {
        let mut q = sheet(&crate::model3d_storeys::silent());
        q.run("model3d.storeys", json!({}))
    };
    assert!(Arc::ptr_eq(&was, &doc(&r)), "looking changes nothing");
    let id = v["findings"][0]["id"].as_str().unwrap();
    let gone = r.run("model3d.check.dismiss", json!({ "finding": id, "reason": format!("{MARK} the engineer saw it") }));
    let mut texts = said(&[&v, &asked, &gone]);
    assert!(texts.len() > 15, "{texts:?}");
    texts.push(MARK.into());

    // The same drawing without its storeys, decisions and dismissals.
    let full = doc(&r);
    let mut bare = (*full).clone();
    bare.scene3d.storeys = None;
    let mut b = Rig::new();
    b.run("new", json!({ "units": "metric" }));
    b.0.state_mut().unwrap().doc = Arc::new(bare.clone());
    let (with, without) = (files(&full), files(&bare));
    let (with3d, without3d) = (parts("with", &mut r), parts("without", &mut b));
    assert_eq!(with.len(), without.len());
    let all = || with.iter().chain(with3d.iter().map(|(n, b)| (n, b)));
    let mut seen = 0;
    for (name, bytes) in all() {
        seen += 1;
        for t in &texts {
            // (What was dismissed and why is BidCad's own record in the drawing files, never a text of the drawing.)
            if t == MARK && [".dxf", ".dwg", ".dwt"].iter().any(|e| name.ends_with(e)) {
                continue;
            }
            assert!(!has(bytes, t), "{name} has \"{t}\"");
        }
    }
    assert!(seen > 15, "{seen}");
    // Pictures and compressed files have no text to look for: they are the same to the last bit.
    for (name, a) in with.iter().filter(|(n, _)| [".png", ".svg", ".pdf"].iter().any(|e| n.ends_with(e))) {
        assert!(a == &without[name], "{name} is another picture");
    }
    for (a, b) in with3d.iter().zip(&without3d) {
        assert!(a.0 == b.0 && a.1 == b.1, "{} is another file", a.0);
    }
    // Drawings: layers, blocks, layouts and objects are the same.
    assert_eq!(drawn(&with["a.dxf"]), drawn(&without["a.dxf"]));
    for name in ["a.dxf", "a.dwg", "a.dwt"] {
        let back = bidcad_io::read(&with[name], name).unwrap();
        let layouts = back.layouts.iter().map(|l| format!("{} {:?}", l.name, l.entities));
        let mut t = format!("{:?}{:?}{:?}{:?}", back.model, back.layers, back.blocks, back.text_styles);
        t.extend(layouts);
        for x in &texts {
            assert!(!t.contains(x.as_str()), "{name}: \"{x}\" is in the drawing");
        }
        // It is kept, for whoever opens it in BidCad again.
        let d = &back.scene3d.storeys.as_ref().unwrap().dismissed;
        assert!(d.len() == 1 && d[0].reason.contains(MARK), "{name}: {d:?}");
    }
    // The scene every renderer draws.
    let scene = |d: &Drawing| format!("{:?}", bidcad_scene::build(d, &bidcad_scene::BuildOptions::default()).problems);
    assert_eq!(scene(&full), scene(&bare));
}
