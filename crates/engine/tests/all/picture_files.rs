//! Pictures in a drawing: the commands that bring them in, materials and documents that show them.

use bidcad_doc::{LayerKind3d, MAX_PICTURE_BYTES, MAX_PICTURES};
use bidcad_io::base64;
use bidcad_scene::{BuildOptions, Scene, build};
use serde_json::{Value, json};

use crate::model3d::Rig;

/// A PNG of 4 x 2 pixels, red on the left and blue on the right.
pub const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAGUlEQVR42mN8JifHwMCgJ7ePgYGBiQEJAAAuagIw7PJWfwAAAABJRU5ErkJggg==";

pub fn png() -> Vec<u8> {
    base64::decode(PNG).unwrap()
}

fn scene(r: &Rig) -> Scene {
    build(r.0.doc().unwrap(), &BuildOptions::default())
}

#[test]
fn a_picture_comes_in_with_a_material_and_goes_again() {
    let mut r = Rig::new();
    r.0.vfs.put("posters/The show.png", png()).unwrap();
    let v = r.run("picture.add", json!({ "path": "posters/The show.png" }));
    assert_eq!((&v["picture"]["name"], &v["material"], &v["replaced"]), (&json!("The show"), &json!("The show"), &json!(false)));
    assert_eq!((&v["picture"]["format"], &v["picture"]["shownAs"], &v["picture"]["bytes"]), (&json!("PNG"), &json!([4, 2]), &json!(png().len())));
    let d = r.0.doc().unwrap();
    let m = &d.materials3d[0];
    assert_eq!((m.layers.len(), m.layers[0].kind, m.layers[0].picture_name()), (1, LayerKind3d::Picture, Some("The show")));
    // The bytes themselves, as a page has them; the same ones are kept once.
    let v = r.run("picture.add", json!({ "name": "advert", "data": format!("data:image/png;base64,{PNG}"), "glow": 3 }));
    assert_eq!(v["picture"]["materials"], json!(["advert"]));
    let v = r.run("picture.add", json!({ "name": "alone", "data": PNG, "material": false }));
    assert_eq!((&v["material"], &v["picture"]["materials"]), (&json!(null), &json!([])));
    let v = r.run("picture.list", json!({}));
    assert_eq!((v["pictures"].as_array().unwrap().len(), &v["bytes"]), (3, &json!(png().len())));
    let d = r.0.doc().unwrap();
    assert!(std::sync::Arc::ptr_eq(&d.pictures3d[0].file, &d.pictures3d[2].file));
    assert_eq!(d.materials3d[1].layers[0].glow, Some(3.0));
    // The same name again takes its place, and the material stays.
    let v = r.run("picture.add", json!({ "name": "ADVERT", "data": PNG, "glow": 8 }));
    assert_eq!((&v["replaced"], &v["material"]), (&json!(true), &json!(null)));
    let d = r.0.doc().unwrap();
    assert_eq!((d.pictures3d.len(), d.materials3d.len(), d.materials3d[1].layers[0].glow), (3, 2, Some(8.0)));
    let v = r.run("picture.delete", json!({ "name": "the show" }));
    assert_eq!(v["changed"], 1);
    let d = r.0.doc().unwrap();
    assert!(d.pictures3d.len() == 2 && d.materials3d[0].layers.is_empty() && d.materials3d[1].layers.len() == 1);
    r.0.undo().unwrap();
    assert_eq!(r.0.doc().unwrap().materials3d[0].layers.len(), 1);
}

#[test]
fn what_is_no_picture_is_refused_in_words() {
    let mut r = Rig::new();
    let torn = base64::encode(&png()[..40]);
    for (p, word) in [
        (json!({}), "path"),
        (json!({ "path": "nowhere.png" }), "nowhere.png"),
        (json!({ "data": "%%%" }), "base64"),
        (json!({ "data": base64::encode(b"GIF89a and more") }), "not a PNG"),
        (json!({ "data": torn }), "damaged"),
        (json!({ "data": "A".repeat(MAX_PICTURE_BYTES / 3 * 4 + 100) }), "Make it smaller"),
        (json!({ "data": PNG, "glow": -1 }), "glow"),
        (json!({ "data": PNG, "glow": "much" }), "glow"),
        (json!({ "data": PNG, "material": "yes" }), "material"),
        (json!({ "data": PNG, "name": "x".repeat(81) }), "name"),
        (json!({ "data": PNG, "name": "two\nlines" }), "name"),
        (json!({ "data": PNG, "name": "Screen" }), "another name"),
    ] {
        let said = r.refused("picture.add", p);
        assert!(said.contains(word), "{word}: {said}");
    }
    // The library has a material of that name; alone the picture may have it.
    r.run("picture.add", json!({ "data": PNG, "name": "Screen", "material": false }));
    assert!(r.0.doc().unwrap().materials3d.is_empty());
    assert!(r.refused("picture.delete", json!({ "name": "poster" })).contains("picture.list"));
    r.refused("picture.delete", json!({}));
}

#[test]
fn a_drawing_has_a_limit_of_pictures_and_of_bytes() {
    let mut r = Rig::new();
    for i in 0..MAX_PICTURES {
        r.run("picture.add", json!({ "name": format!("p{i}"), "data": PNG, "material": false }));
    }
    assert!(r.refused("picture.add", json!({ "name": "more", "data": PNG })).contains("at most 64"));
    r.run("picture.add", json!({ "name": "p7", "data": PNG }));
    // What follows the picture in a file is no matter, but it is saved with it.
    let mut r = Rig::new();
    for i in 0..5u8 {
        let mut big = png();
        big.resize(7 << 20, i);
        r.0.vfs.put(&format!("big{i}.png"), big).unwrap();
        let p = json!({ "path": format!("big{i}.png") });
        if i < 4 {
            r.run("picture.add", p);
        } else {
            assert!(r.refused("picture.add", p).contains("32.0 MB"));
        }
    }
}

#[test]
fn layers_show_pictures_of_the_drawing_only() {
    let mut r = Rig::new();
    r.run("picture.add", json!({ "name": "poster", "data": PNG }));
    let v = r.run(
        "material.new",
        json!({ "name": "Wall", "like": "brick", "layers": ["moss", { "kind": "picture", "picture": "Poster", "size": [2, 1], "at": [1, 0.5], "turn": 10 }] }),
    );
    let l = &v["material"]["layers"][1];
    assert_eq!((&l["size"], &l["at"], &l["turn"]), (&json!([2.0, 1.0]), &json!([1.0, 0.5]), &json!(10.0)));
    // A width alone; `at` is a corner here, and a place in the list with a number.
    let v = r.run("material.layer.set", json!({ "name": "Wall", "layer": "picture", "size": 3, "repeat": true, "at": [0, 0] }));
    let l = &v["material"]["layers"][1];
    assert_eq!((&l["scale"], l.get("size"), &l["repeat"], &l["at"]), (&json!(3.0), None, &json!(true), &json!([0.0, 0.0])));
    r.run("material.new", json!({ "name": "Plain" }));
    let v = r.run("material.layer.add", json!({ "name": "Plain", "kind": "picture", "picture": "poster", "at": [4, 5] }));
    assert_eq!(v["material"]["layers"][0]["at"], json!([4.0, 5.0]));
    for (p, word) in [
        (json!({ "kind": "picture" }), "picture"),
        (json!({ "kind": "picture", "picture": "nowhere" }), "picture.add"),
        (json!({ "kind": "picture", "picture": 5 }), "picture"),
        (json!({ "kind": "picture", "picture": "poster" }), "one picture"),
        (json!({ "kind": "moss", "picture": "poster" }), "only for layers"),
        (json!({ "kind": "moss", "glow": 3 }), "only for layers"),
    ] {
        let said = r.refused("material.layer.add", with(&p, "name", "Wall"));
        assert!(said.contains(word), "{word}: {said}");
    }
    for p in [
        json!({ "size": [1] }),
        json!({ "size": [0, 1] }),
        json!({ "size": "large" }),
        json!({ "size": -2 }),
        json!({ "at": [1, "x"] }),
        json!({ "at": [1e300, 0] }),
        json!({ "turn": 1e9 }),
        json!({ "glow": -1 }),
        json!({ "repeat": "yes" }),
        json!({ "picture": "nowhere" }),
    ] {
        r.refused("material.layer.set", with(&with(&p, "name", "Wall"), "layer", 1));
    }
}

#[test]
fn a_document_brings_pictures_and_hangs_them_up() {
    let mut r = Rig::new();
    r.0.vfs.put("advert.png", png()).unwrap();
    let doc = json!({
        "units": "m",
        "pictures": [{ "name": "poster", "data": PNG }, { "path": "advert.png", "glow": 3 }],
        "furniture": [
            { "id": "board", "component": "picture", "at": [2, 0], "facing": "south", "above": 1.2, "width": 1.5, "height": 1, "material": "poster" },
            { "id": "tv", "component": "tv.unit", "at": [5, 0], "facing": "south", "parts": { "screen": "advert" } },
        ],
    });
    let v = r.run("model3d.apply", json!({ "document": doc }));
    assert_eq!(v["problems"].as_array().map_or(0, Vec::len), 0, "{v}");
    let s = scene(&r);
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    let sizes: Vec<[f32; 2]> = s.materials.iter().flat_map(|m| &m.layers).filter(|l| l.pixels.is_some()).filter_map(|l| l.size).collect();
    assert_eq!(sizes.len(), 2, "each fills what it is on");
    assert!(sizes.iter().any(|[w, h]| (*w - 1.464).abs() < 0.01 && (*h - 0.964).abs() < 0.01), "{sizes:?}");
    // Read back it names the pictures the drawing has, and may be applied again.
    let out = r.run("model3d.read", json!({}));
    let read = if out["document"].is_object() { out["document"].clone() } else { out };
    assert_eq!(read["pictures"], json!([{ "name": "poster" }, { "name": "advert" }]));
    let v = r.run("model3d.apply", json!({ "document": read }));
    assert_eq!(v["problems"].as_array().map_or(0, Vec::len), 0, "{v}");
    assert_eq!(r.0.doc().unwrap().pictures3d.len(), 2);
    // Elsewhere a name is not enough, and one that fails does not stop the rest.
    let mut other = Rig::new();
    let doc = json!({ "pictures": [{ "name": "poster" }, { "name": "good", "data": PNG }, { "name": "bad", "data": "AAAA" }, 5] });
    let v = other.run("model3d.apply", json!({ "document": doc }));
    let text = v["problems"].to_string();
    assert!(["pictures[0]", "pictures[2]", "pictures[3]"].iter().all(|p| text.contains(p)) && !text.contains("pictures[1]"), "{text}");
    assert_eq!(other.0.doc().unwrap().pictures3d.len(), 1);
}

#[test]
fn exports_carry_the_picture() {
    let mut r = Rig::new();
    r.run("picture.add", json!({ "name": "poster", "data": PNG, "glow": 2 }));
    r.run("model3d.apply", json!({ "document": { "furniture": [{ "id": "b", "component": "picture", "at": [0, 0], "material": "poster" }] } }));
    let v = r.run("export3d", json!({ "format": "obj" }));
    let files = v["files"].to_string();
    assert!(files.contains("poster_color.png") && files.contains("poster_light.png"), "{}", &files[..files.len().min(600)]);
    let v = r.run("export3d", json!({ "format": "glb" }));
    let bytes = base64::decode(v["files"][0]["data"].as_str().or(v["data"].as_str()).unwrap()).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("\"emissiveTexture\"") && text.contains("33071"));
}

/// `v` with one more field.
fn with(v: &Value, key: &str, x: impl Into<Value>) -> Value {
    let mut v = v.clone();
    v[key] = x.into();
    v
}
