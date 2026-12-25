//! Every 3D command started like a menu item and answered as a person would: nothing ends in a
//! dead end, a raw error or a question that cannot be answered, and Enter takes the defaults.

use bidcad_doc::{OpeningKind, Shape3d};
use bidcad_geom::Vec2;
use serde_json::json;

use super::model3d::Rig;

/// A wall with a door around a floor, two boxes that overlap, outlines, a path, two cameras, a
/// tour, a level, a material and a closed outline with thickness.
fn drawing() -> Rig {
    let mut r = Rig::new();
    r.run("level.new", json!({ "name": "Ground", "elevation": 0, "height": 2700 }));
    r.run("material.new", json!({ "name": "Clay", "color": "#aa5533", "layers": ["dust", "wear"] }));
    let w = r.make(
        "wall",
        json!({ "points": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "close": true, "thickness": 100, "height": 2700, "side": "center" }),
    );
    r.run("door", json!({ "wall": w, "offset": 1000 }));
    r.run("box", json!({ "at": [6000, 0], "size": [500, 500, 500] }));
    r.run("box", json!({ "at": [6300, 300], "size": [500, 500, 500] }));
    let t = r.make("rectang", json!({ "p1": [10000, 0], "p2": [10500, 300] }));
    let h = bidcad_doc::Handle::parse_hex(&t).unwrap();
    r.0.doc_mut().unwrap().modify_entity(h, |e| e.common.thickness = 50.0).unwrap();
    r.run("circle", json!({ "center": [10250, 2000], "radius": 100 }));
    r.run("line", json!({ "points": [[12000, 0], [13000, 0]] }));
    r.run("camera", json!({ "from": [0, -3000, 1600], "to": [0, 0, 1600] }));
    r.run("camera", json!({ "from": [3500, 2500, 1600], "to": [0, 0, 1000] }));
    r.run("floor", json!({ "outline": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], "thickness": 200 }));
    r.run("model3d.tour.new", json!({ "stops": [{ "from": [20000, 0, 1600] }, { "from": [22000, 0, 1600] }] }));
    r.0.vfs
        .put(
            "part.stl",
            b"solid s\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 9 0 0\nvertex 0 9 0\nendloop\nendfacet\nendsolid s\n".to_vec(),
        )
        .unwrap();
    r.0.vfs.put("sign.png", crate::picture_files::png()).unwrap();
    r.run("picture.add", json!({ "name": "stamp", "data": crate::picture_files::PNG }));
    r.0.set_selection(Vec::new());
    r
}

/// `(command, lines typed at its prompts, whether the drawing changes)`; Enter answers the rest.
const TYPED: &[(&str, &[&str], bool)] = &[
    ("box", &["0,0", "100,100"], true),
    ("wedge", &["0,0", "100,100", "50"], true),
    ("cylinder", &["0,0"], true),
    ("cone", &["0,0", "topradius", "5", "20"], true),
    ("pyramid", &["5", "0,0"], true),
    ("sphere", &["0,0"], true),
    ("torus", &["0,0"], true),
    ("text3d", &["OPEN", "400", "", "0,0"], true),
    ("text3d", &["OPEN", "font", "Liberation Serif", "align", "left", "curve", "9000", "", "", "0,0"], true),
    ("extrude", &["10000,100", "", "250"], true),
    ("presspull", &["10100,100", "300"], true),
    ("revolve", &["10000,100", "", "9000,0", "9000,100"], true),
    ("sweep", &["10350,2000", "", "12500,0"], true),
    ("loft", &["10000,100", "10350,2000", ""], true),
    ("convtosolid", &["10000,100", ""], true),
    ("shell3d", &["6000,250", ""], true),
    ("slice", &["6000,100", "", "6100,-10", "6100,900"], true),
    ("slice", &["6000,100", "", "level", "200"], true),
    ("interfere", &["6000,100", "6800,700", ""], false),
    ("union", &["6000,100", "6800,700", ""], true),
    ("3dmove", &["6000,100", "", "0,0", "100,0", "20"], true),
    ("3drotate", &["6000,100", "", "x", "6000,0", "90"], true),
    ("3dscale", &["6000,100", "", "6000,0", "2"], true),
    ("3dalign", &["6000,100", "", "6000,0", "0,0", "6500,0", "0,500"], true),
    ("mirror3d", &["6000,100", "", "5000,0", "5000,10"], true),
    ("3darray", &["6000,100", ""], true),
    ("3darray", &["6000,100", "", "polar", "4", "0,0"], true),
    ("raise", &["6000,100", ""], true),
    ("lower", &["6000,100", ""], true),
    ("elevate", &["6000,100", "", "300"], true),
    ("placeon", &["6000,100", "", "6800,700"], true),
    ("wall", &["0,9000", "4000,9000"], true),
    ("floor", &["2000,1500"], true),
    ("building", &["outline", "30000,0", "42000,0", "42000,9000", "30000,9000", "close", "4", "ribbon"], true),
    ("ceiling", &["2000,1500"], true),
    ("roof", &["2000,1500"], true),
    ("roof", &["2000,1500", "flat"], true),
    ("stair", &["", "0,0", "0,100"], true),
    ("railing", &["0,9000", "4000,9000"], true),
    ("column", &["0,9000"], true),
    ("beam", &["0,9000", "4000,9000"], true),
    ("footing", &["0,9000", "4000,9000"], true),
    ("component", &["sofa", "2000,1500"], true),
    ("door", &["3000,0", "3000,100"], true),
    ("window", &["2000,3000"], true),
    ("opening", &["2000,3000"], true),
    ("opening.edit", &["1450,0", "width", "700"], true),
    ("opening.edit", &["1450,0", "move", "2500,0"], true),
    ("opening.edit", &["1450,0", "hinge", "y"], true),
    ("opening.remove", &["1450,0"], true),
    ("model3d.open", &["1450,0"], true),
    ("model3d.open", &["share", "0.4", "1450,0"], true),
    ("pipe", &["0,9000", "4000,9000"], true),
    ("duct", &["0,9000", "4000,9000"], true),
    ("cable", &["0,9000", "4000,9000"], true),
    ("light", &["spot", "2000,1500", "2000,2000"], true),
    ("light", &["", "2000,1500"], true),
    ("camera", &["0,9000", "2000,1500"], true),
    ("camera.edit", &["0,-3000", "", "500,0"], true),
    ("material.assign", &["6000,100", "", "Clay"], true),
    ("material.new", &["Slate", "90,90,95"], true),
    ("material.edit", &["Clay", "", "0.3"], true),
    ("material.delete", &["Clay"], true),
    ("material.layer.add", &["Clay", "moss", "0.4", ""], true),
    ("material.layer.set", &["Clay", "wear", "0.9"], true),
    ("material.layer.move", &["Clay", "dust", "1"], true),
    ("material.layer.remove", &["Clay", "dust"], true),
    ("material.describe", &["old wet brick with moss", "Garden wall"], true),
    ("material.describe", &["old wet brick with moss"], false),
    ("picture.add", &["sign.png", "", ""], true),
    ("picture.add", &["sign.png", "Cinema", "3"], true),
    ("picture.delete", &["stamp"], true),
    ("sun", &["direction", "180", "30"], true),
    ("sun", &["date", "2026-06-21"], true),
    ("scene.settings", &["800"], true),
    ("model3d.tour.rooms", &["Inside"], true),
    ("model3d.tour.orbit", &["20"], true),
    ("model3d.tour.cameras", &[], true),
    ("model3d.tour.new", &["Mine"], true),
    ("model3d.tour.edit", &["", "Longer", "20"], true),
    ("model3d.tour.edit", &["", "", "closed", "y"], true),
    ("model3d.tour.addstop", &["pause", "2"], true),
    ("model3d.tour.editstop", &["", "1", "8"], true),
    ("model3d.tour.editstop", &["", "1", "from", "20000,500"], true),
    ("model3d.tour.movestop", &["", "1", "2"], true),
    ("model3d.tour.deletestop", &["", "2"], true),
    ("model3d.tour.route", &[], true),
    ("model3d.tour.shot", &[], true),
    ("model3d.tour.film", &[], true),
    ("model3d.tour.flight", &["12", "Through"], true),
    ("model3d.tour.build", &["after", "orbit", "20", "Built"], true),
    ("model3d.tour.check", &[], false),
    ("model3d.tour.delete", &[], true),
    ("level", &["0"], true),
    ("level.new", &[""], true),
    ("level.edit", &["Ground", "First"], true),
    ("level.delete", &["Ground"], true),
    ("model3d.measure", &["6000,100", ""], false),
    ("model3d.schedule", &["doors", "0,-9000"], true),
    ("import3d", &["part.stl", "0,0"], true),
    ("view3d", &["y"], false),
    ("view3d.split", &["y"], false),
    ("view3d.mode", &["solid"], false),
    ("view3d.style", &["wireframe"], false),
    ("view3d.standard", &["top"], false),
    ("view3d.fit", &[], false),
    ("view3d.camera", &["0,-9000", "0,0"], false),
    ("view3d.fromcamera", &[], false),
    ("view3d.tocamera", &["South"], true),
    ("render.grade", &["warmer, a little more contrast"], true),
    ("render.look", &["cinema", "60"], true),
    ("3dorbit", &["45", "10"], false),
    ("model3d.views", &["s", "-1000,1500", "6000,1500", "0,9000"], true),
    ("model3d.views", &["elevations", "20000,0"], true),
];

#[test]
fn every_3d_command_answered_at_its_prompts_does_something() {
    let mut problems = Vec::new();
    for (id, lines, changes) in TYPED {
        let mut r = drawing();
        let before = r.0.state().unwrap().doc.clone();
        let steps = r.0.state().unwrap().undo.len();
        let from = r.0.log.len();
        let mut say = |m: String, r: &Rig| problems.push(format!("{id} {lines:?}: {m}\n    {}", r.0.log[from..].join("\n    ")));
        if let Err(e) = r.0.start(id) {
            say(format!("does not start: {e}"), &r);
            continue;
        }
        let mut failed = false;
        for l in *lines {
            if r.0.running.is_none() {
                say(format!("ended before `{l}`"), &r);
                failed = true;
                break;
            }
            r.0.preview(Vec2::new(123.0, 456.0));
            if let Err(e) = r.0.cmdline(l) {
                say(format!("`{l}`: {e}"), &r);
                failed = true;
                break;
            }
        }
        for _ in 0..12 {
            if r.0.running.is_none() || failed {
                break;
            }
            if let Err(e) = r.0.cmdline("") {
                say(format!("Enter: {e}"), &r);
                failed = true;
            }
        }
        if failed {
            continue;
        }
        if r.0.running.is_some() {
            say(format!("still asks: {}", r.0.prompt_text()), &r);
            r.0.cancel();
        }
        let changed = !std::sync::Arc::ptr_eq(&before, &r.0.state().unwrap().doc);
        if changed != *changes {
            say(format!("changed the drawing: {changed}"), &r);
        }
        let added = r.0.state().unwrap().undo.len() - steps;
        if added != usize::from(*changes) {
            say(format!("{added} undo steps"), &r);
        }
        if r.0.log[from..].iter().any(|l| l.contains("invalid parameters") || l.contains("internal error")) {
            say("a raw error".into(), &r);
        }
    }
    assert!(problems.is_empty(), "{} problems\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn every_3d_menu_command_is_typed_here() {
    // Exports and pictures, which write files, and a plan needs a drawing of one: they have tests of their own.
    let elsewhere = ["export3d", "render3d", "model3d.fromplan", "model3d.update", "model3d.follow", "model3d.plan.say"];
    let missing: Vec<&str> = bidcad_engine::cmd::command_specs()
        .iter()
        .filter(|c| c.menu.first() == Some(&"3D") && c.interactive.is_some())
        .map(|c| c.id)
        .filter(|id| !elsewhere.contains(id) && !TYPED.iter().any(|t| t.0 == *id))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn a_refused_answer_is_asked_again() {
    let mut r = drawing();
    // Not on a wall: said at once, and the same question is asked again.
    let said = |r: &mut Rig, t: &str| {
        r.line(t);
        r.0.log.last().cloned().unwrap_or_default()
    };
    let e = said(&mut r, "door 9000,9000");
    assert!(e.contains("There is no wall"), "{e}");
    assert!(r.0.prompt_text().contains("middle of the door"), "{}", r.0.prompt_text());
    let doors = |r: &mut Rig| r.run("opening.list", json!({}))["count"].as_u64().unwrap();
    assert_eq!(doors(&mut r), 1);
    r.0.start("door").unwrap();
    assert!(said(&mut r, "9000,9000").contains("There is no wall"));
    r.line("3000,0");
    r.line("");
    r.0.cancel();
    assert_eq!(doors(&mut r), 2);
    // A size that cannot be is refused and asked again.
    let e = said(&mut r, "sphere 0,0 -5");
    assert!(e.contains("greater than zero") && !e.contains("invalid parameters"), "{e}");
    assert!(r.0.running.is_some(), "{:?}", r.0.log);
    r.line("50");
    assert!(r.0.running.is_none(), "{:?}", r.0.log);
    // Undo inside a path takes back the last point.
    r.line("wall 0,9000 100,9000 100,9900 undo");
    r.line("");
    let bidcad_doc::Shape3d::Wall { path, .. } = r.last().shape else { panic!("{:?}", r.0.log) };
    assert_eq!(path.len(), 2);
}

#[test]
fn a_line_goes_on_after_a_choice() {
    use OpeningKind as K;
    let there = "3000,0 3000,1000";
    let whole = |kind: &str| vec![format!("door kind {kind} width 1800 {there}")];
    // The page ends a word at a space, but at a question for text it sends the rest of the line.
    let page = |rest: &str| vec!["door".to_string(), "kind".into(), rest.into()];
    let doors = [
        (whole("double"), K::DoubleDoor, 1800.0),
        (whole("DOUBLE"), K::DoubleDoor, 1800.0),
        (whole("Both ways"), K::SwingDoor, 1800.0),
        (whole("on the wall"), K::WallSlidingDoor, 1800.0),
        (page(&format!("double width 1800 {there}")), K::DoubleDoor, 1800.0),
        (page(&format!("both ways width 1800 {there}")), K::SwingDoor, 1800.0),
        (page(&format!("Both {there}")), K::SwingDoor, 900.0),
        (page(&format!("SLIDING {there}")), K::SlidingDoor, 900.0),
        // Without a width each kind has its own.
        (page(&format!("doubleDoor {there}")), K::DoubleDoor, 1600.0),
        (page(&format!("d {there}")), K::DoubleDoor, 1600.0),
        // A space behind the word is no second answer.
        ([page("garage "), vec![there.into()]].concat(), K::GarageDoor, 2700.0),
        // And no word at all is what is offered first.
        ([page(""), vec![there.into()]].concat(), K::Door, 900.0),
    ];
    for (lines, kind, width) in doors {
        let mut r = Rig::new();
        let w = r.make("wall", json!({ "points": [[0, 0], [6000, 0]], "thickness": 150, "height": 2700 }));
        lines.iter().for_each(|l| r.line(l));
        r.0.cancel();
        let Shape3d::Wall { openings, .. } = r.model(&w).shape else { panic!() };
        assert_eq!(openings.iter().map(|o| (o.kind, o.width)).collect::<Vec<_>>(), [(kind, width)], "{lines:?}: {:?}", r.0.log);
    }
    // What is no choice is told, nothing of the line is used, and the question stays.
    let mut r = Rig::new();
    let w = r.make("wall", json!({ "points": [[0, 0], [6000, 0]], "thickness": 150, "height": 2700 }));
    r.line("door");
    r.line("kind");
    let from = r.0.log.len();
    r.line(&format!("triple width 1800 {there}"));
    let told = r.0.log[from..].iter().filter(|l| l.contains("Choose one of: Single, Double")).count();
    assert_eq!(told, 1, "{:?}", &r.0.log[from..]);
    assert!(r.0.prompt_text().contains("Which kind of door?"), "{}", r.0.prompt_text());
    let Shape3d::Wall { openings, .. } = r.model(&w).shape else { panic!() };
    assert!(openings.is_empty());
}
