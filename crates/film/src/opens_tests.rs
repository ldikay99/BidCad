use bidcad_engine::Session;
use bidcad_engine::geom::Mat4;
use bidcad_scene::BuildOptions;
use bidcad_scene::tour::{Opens, Tracks};
use serde_json::json;

#[test]
fn a_door_opens_from_image_to_image() {
    let mut s = Session::new();
    s.execute("new", &json!({"metric": true})).unwrap();
    s.execute("wall", &json!({"points": [[0, 0], [5000, 0]], "thickness": 200, "height": 2700})).unwrap();
    let wall = s.doc().unwrap().model.iter().next().unwrap().handle;
    s.execute("door", &json!({"wall": wall.hex(), "offset": 1000, "width": 900, "height": 2100})).unwrap();
    let tracks = Tracks::new(&[bidcad_doc::Track3d {
        channel: bidcad_scene::tour::open_channel(wall, None),
        keys: [(0.0, 0.0), (2.0, 1.0)].map(|(time, value)| bidcad_doc::TrackKey3d { time, value, ..Default::default() }).to_vec(),
        ..Default::default()
    }]);
    let d = s.doc().unwrap();
    let mut scene = bidcad_scene::build(d, &BuildOptions { by_hand: tracks.by_hand(d, None), ..BuildOptions::default() });
    let before = scene.nodes.len();
    let opens = Opens::new(&mut scene, &tracks);
    assert_eq!((scene.nodes.len(), opens.nodes()), (before + 1, vec![before]), "the leaf is an object of its own");
    let at = |time: f64| opens.at(&tracks, time);
    let same = |a: &Mat4, b: &Mat4| a.m.iter().flatten().zip(b.m.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-9);
    let rest = scene.nodes[before].transform;
    assert!(at(0.0).len() == 1 && at(0.0)[0].0 == before && same(&at(0.0)[0].1, &rest), "closed as it is drawn");
    assert!(!same(&at(1.0)[0].1, &rest) && !same(&at(2.0)[0].1, &at(1.0)[0].1));
    // A tour that opens nothing leaves the scene alone.
    let n = scene.nodes.len();
    assert!(Opens::new(&mut scene, &Tracks::default()).at(&Tracks::default(), 1.0).is_empty() && scene.nodes.len() == n);
}
