//! Layers of materials: the commands, the building document, materials from words.

use bidcad_doc::{LAYER_KINDS, LayerKind3d, MAX_LAYERS};
use serde_json::{Value, json};

use crate::model3d::Rig;

fn kinds(v: &Value) -> Vec<&str> {
    v["material"]["layers"].as_array().map(|l| l.iter().filter_map(|l| l["kind"].as_str()).collect()).unwrap_or_default()
}

#[test]
fn layers_are_added_changed_moved_and_removed() {
    let mut r = Rig::new();
    // A material of the library becomes the drawing's own when it is changed.
    let v = r.run("material.layer.add", json!({ "name": "brick", "kind": "moss", "amount": 0.4 }));
    assert_eq!((kinds(&v), &v["layer"]), (vec!["moss"], &json!(0)));
    r.run("material.layer.add", json!({ "name": "brick", "kind": "wet", "mask": { "by": "ground", "from": 1, "to": 0 } }));
    let v = r.run("material.layer.add", json!({ "name": "brick", "kind": "stains", "at": 0 }));
    assert_eq!(kinds(&v), ["stains", "moss", "wet"]);
    let v = r.run("material.layer.set", json!({ "name": "brick", "layer": "moss", "amount": 0.9, "color": "#336622", "seed": 4 }));
    let moss = &v["material"]["layers"][1];
    assert_eq!((&v["layer"], &moss["seed"]), (&json!(1), &json!(4)));
    assert!((moss["amount"].as_f64().unwrap() - 0.9).abs() < 1e-6);
    // Null goes back to what the kind has by itself.
    let v = r.run("material.layer.set", json!({ "name": "brick", "layer": 1, "amount": null, "color": null }));
    assert_eq!(v["material"]["layers"][1], json!({ "kind": "moss", "seed": 4 }));
    let v = r.run("material.layer.move", json!({ "name": "brick", "layer": "wet", "to": 0 }));
    assert_eq!(kinds(&v), ["wet", "stains", "moss"]);
    let v = r.run("material.layer.remove", json!({ "name": "brick", "layer": 1 }));
    assert_eq!(kinds(&v), ["wet", "moss"]);
    // Each is a step of its own.
    r.0.undo().unwrap();
    let own =
        |r: &Rig| r.0.doc().unwrap().materials3d.iter().find(|m| m.name == "brick").map(|m| m.layers.iter().map(|l| l.kind).collect::<Vec<_>>());
    assert_eq!(own(&r).unwrap(), [LayerKind3d::Wet, LayerKind3d::Stains, LayerKind3d::Moss]);
    (0..6).for_each(|_| r.0.undo().map(|_| ()).unwrap());
    assert_eq!(own(&r), None, "nothing is left of it");
}

#[test]
fn what_cannot_be_a_layer_is_refused() {
    let mut r = Rig::new();
    r.run("material.new", json!({ "name": "Wall", "layers": ["dust", { "kind": "moss", "scale": 0.2 }] }));
    for p in [
        json!({ "name": "Wall" }),
        json!({ "name": "Wall", "kind": "lava" }),
        json!({ "name": "Nowhere", "kind": "moss" }),
        json!({ "name": "Wall", "kind": "moss", "amount": 1.5 }),
        json!({ "name": "Wall", "kind": "moss", "amount": "much" }),
        json!({ "name": "Wall", "kind": "moss", "scale": 0 }),
        json!({ "name": "Wall", "kind": "moss", "scale": 1e300 }),
        json!({ "name": "Wall", "kind": "moss", "seed": -1 }),
        json!({ "name": "Wall", "kind": "moss", "colour": "red" }),
        json!({ "name": "Wall", "kind": "moss", "mask": "sideways" }),
        json!({ "name": "Wall", "kind": "moss", "mask": { "by": "height", "from": "low" } }),
        json!({ "name": "Wall", "kind": "moss", "mask": { "by": "height", "from": 1e300 } }),
        json!({ "name": "Wall", "kind": "moss", "at": "top" }),
        json!({ "name": "Wall", "kind": "moss", "at": 0.5 }),
    ] {
        r.refused("material.layer.add", p);
    }
    assert!(r.refused("material.layer.set", json!({ "name": "Wall", "layer": 7, "amount": 0.2 })).contains("0 dust, 1 moss"));
    r.refused("material.layer.move", json!({ "name": "Wall", "layer": 0 }));
    r.refused("material.layer.remove", json!({ "name": "Wall", "layer": "snow" }));
    for _ in 2..MAX_LAYERS {
        r.run("material.layer.add", json!({ "name": "Wall", "kind": "scratches" }));
    }
    assert!(r.refused("material.layer.add", json!({ "name": "Wall", "kind": "wet" })).contains("at most 6"));
    r.refused("material.edit", json!({ "name": "Wall", "layers": vec![json!("dust"); 7] }));
    r.refused("material.edit", json!({ "name": "Wall", "sheen": 2 }));
}

#[test]
fn a_building_document_keeps_its_layers() {
    let mut r = Rig::new();
    let doc = json!({
        "materials": [
            { "name": "old brick", "like": "brick", "layers": [{ "kind": "moss", "amount": 0.5, "mask": { "by": "ground", "from": 1.5, "to": 0 } }, "wet"] },
            { "name": "cloth", "color": [0.5, 0.1, 0.1], "sheen": 0.8, "thin": 0.2 },
        ],
        "objects": [{ "shape": { "type": "box", "size": [1, 1, 1] }, "material": "old brick" }],
    });
    let v = r.run("model3d.apply", json!({ "document": doc }));
    assert_eq!(v["problems"], json!([]));
    let out = r.run("model3d.read", json!({}));
    let find =
        |v: &Value, n: &str| v["materials"].as_array().unwrap().iter().find(|m| m["name"] == n).cloned().unwrap_or_else(|| panic!("no {n} in {v}"));
    let doc = if out["document"].is_object() { out["document"].clone() } else { out };
    let brick = find(&doc, "old brick");
    assert_eq!(brick["layers"][0]["kind"], "moss");
    assert_eq!(brick["layers"][0]["mask"]["by"], "ground");
    assert_eq!(brick["layers"][1]["kind"], "wet");
    let before = r.0.doc().unwrap().materials3d.clone();
    let mut again = Rig::new();
    again.run("model3d.apply", json!({ "document": doc }));
    let after = again.0.doc().unwrap().materials3d.clone();
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert_eq!((&a.name, &a.layers, a.sheen, a.thin), (&b.name, &b.layers, b.sheen, b.thin));
    }
}

#[test]
fn a_steady_sign_is_kept_said_and_advised() {
    let mut r = Rig::new();
    let doc = json!({
        "materials": [
            { "name": "shop", "color": [0.1, 0.2, 0.9], "emission": [0.05, 0.2, 1.0], "emissionStrength": 9 },
            { "name": "bulb", "color": [1, 1, 1], "emission": [1.0, 0.7, 0.4], "emissionStrength": 9 },
        ],
        "objects": [
            { "shape": { "type": "box", "size": [2, 0.1, 0.5] }, "material": "shop" },
            { "shape": { "type": "box", "size": [0.1, 0.1, 0.1] }, "at": [5, 0, 0], "material": "bulb" },
        ],
    });
    let v = r.run("model3d.apply", json!({ "document": doc }));
    assert_eq!(v["problems"], json!([]));
    let v = r.run("model3d.check", json!({}));
    let signs: Vec<&Value> = v["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == "sign-white").collect();
    assert_eq!(signs.len(), 1, "the lamp stays a lamp: {v:#}");
    assert_eq!((&signs[0]["params"]["material"], signs[0]["handles"].as_array().unwrap().len()), (&json!("shop"), 1));
    let fix = signs[0]["command"].clone();
    r.run(fix["id"].as_str().unwrap(), fix["params"].clone());
    assert!(!r.run("model3d.check", json!({})).to_string().contains("\"kind\":\"sign-white\""), "corrected");

    // Reading and applying the document keeps an amount of nothing.
    let out = r.run("model3d.read", json!({}));
    let doc = if out["document"].is_object() { out["document"].clone() } else { out };
    let mut again = Rig::new();
    again.run("model3d.apply", json!({ "document": doc }));
    let shop = again.0.doc().unwrap().materials3d.iter().find(|m| m.name == "shop").cloned().unwrap();
    assert_eq!((shop.layers.len(), shop.layers[0].amount), (1, Some(0.0)));

    let v = r.run("material.describe", json!({ "text": "blue sign" }));
    assert_eq!((&v["material"]["layers"], &v["unknown"]), (&json!([{ "kind": "glow", "amount": 0.0 }]), &json!([])), "{v}");
    let light = v["material"]["emission"].as_array().unwrap();
    assert!(light[2].as_f64() > light[0].as_f64(), "{v}");
    assert_eq!(kinds(&r.run("material.describe", json!({ "text": "wooden sign" }))), Vec::<&str>::new(), "wood does not shine");
}

#[test]
fn words_become_layers() {
    let mut r = Rig::new();
    let say = |r: &mut Rig, t: &str| r.run("material.describe", json!({ "text": t }));
    let v = say(&mut r, "old wet brick with moss");
    let k = kinds(&v);
    assert!(["moss", "wet", "wear"].iter().all(|n| k.contains(n)), "{v}");
    assert!(k.iter().position(|n| *n == "wet") > k.iter().position(|n| *n == "moss"), "water lies over moss: {v}");
    assert_eq!(v["material"]["pattern"], "bricks");
    assert_eq!((&v["unknown"], &v["inDrawing"]), (&json!([]), &json!(false)));
    assert!(r.0.doc().unwrap().materials3d.is_empty(), "only looked at");
    assert_eq!(say(&mut r, "old wet brick with moss"), v, "the same words, the same material");
    let amount = |v: &Value, kind: &str| {
        v["material"]["layers"].as_array().unwrap().iter().find(|l| l["kind"] == kind).and_then(|l| l["amount"].as_f64()).unwrap()
    };
    let (little, much) = (say(&mut r, "a little rusty steel"), say(&mut r, "very rusty steel"));
    assert!(amount(&little, "stains") < amount(&much, "stains"));
    assert_eq!(say(&mut r, "stone with snow")["understood"], json!(["stone", "snow"]));
    assert_eq!(say(&mut r, "a blorple wall")["unknown"], json!(["blorple"]));
    let v = r.run("material.describe", json!({ "text": "dusty red car paint", "name": "Old car" }));
    assert_eq!(v["inDrawing"], true);
    assert_eq!(r.0.doc().unwrap().materials3d[0].name, "Old car");
    r.refused("material.describe", json!({}));
    for t in ["", "  ", "\u{0}", "🧱 brique", &"old ".repeat(5000)] {
        let _ = r.0.execute("material.describe", &json!({ "text": t }));
    }
}

#[test]
fn every_kind_is_told_with_its_ranges() {
    let mut r = Rig::new();
    r.run("picture.add", json!({ "name": "poster", "data": crate::picture_files::PNG }));
    let v = r.run("material.layer.kinds", json!({}));
    assert_eq!(v["kinds"].as_array().unwrap().len(), LAYER_KINDS.len());
    for k in v["kinds"].as_array().unwrap() {
        let (s, lo, hi) = (k["scale"].as_f64().unwrap(), k["scaleFrom"].as_f64().unwrap(), k["scaleTo"].as_f64().unwrap());
        assert!(lo <= s && s <= hi && !k["about"].as_str().unwrap().is_empty(), "{k}");
        // What the list says can be given back as a layer.
        let mut layer = json!({ "kind": k["kind"], "scale": s, "amount": k["amount"] });
        if k["kind"] == "picture" {
            layer["picture"] = json!("poster");
        }
        r.run("material.new", json!({ "name": k["kind"], "layers": [layer] }));
    }
    let help = r.run("model3d.help", json!({ "topic": "materials" })).to_string();
    assert!(LAYER_KINDS.iter().all(|k| help.contains(k.name)), "the help lists every kind");
}
