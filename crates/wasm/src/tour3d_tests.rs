//! Tours in the 3D view behind the facade, natively.

use bidcad_protocol::{self as p, ErrorCode, ExtRequest, Request, ResultValue, Tour3dAction as A};
use serde_json::{Value, json};

use crate::Facade;

fn exec(f: &mut Facade, id: &str, params: Value) -> Value {
    let out = f.handle(1, Request::CmdExecute(p::CmdExecuteParams { id: id.into(), params }), None).response;
    match out.ok {
        Some(ResultValue::Json(v)) => v,
        other => panic!("{id}: {other:?} {:?}", out.err),
    }
}

fn ext(f: &mut Facade, r: ExtRequest) -> Result<(Value, Option<Vec<u8>>), p::ErrorInfo> {
    let out = f.handle_ext(1, r, None);
    match (out.response.ok, out.response.err) {
        (Some(ResultValue::Json(v)), None) => Ok((v, out.bytes)),
        (_, Some(e)) => Err(e),
        other => panic!("{other:?}"),
    }
}

fn tour(f: &mut Facade, q: p::Tour3dParams) -> p::Tour3dStatus {
    serde_json::from_value(ext(f, ExtRequest::View3dTour(q)).unwrap().0).unwrap()
}

fn act(action: A) -> p::Tour3dParams {
    p::Tour3dParams { action, ..Default::default() }
}

fn camera(f: &mut Facade) -> p::View3dStatus {
    serde_json::from_value(ext(f, ExtRequest::View3dInfo).unwrap().0).unwrap()
}

fn go(f: &mut Facade, now: f64) {
    f.frame(now);
    f.after_frame();
}

/// A tower in metres, the 3D view on, and a tour of four seconds past it.
fn facade() -> (Facade, String) {
    let mut f = Facade::default();
    f.renderer.draws3d = true;
    let size = p::ResizeEvent { width: 800.0, height: 450.0, dpr: 1.0 };
    assert!(f.handle(1, Request::InputResize(size), None).response.err.is_none());
    exec(&mut f, "setvar", json!({"name": "INSUNITS", "value": 6}));
    exec(&mut f, "box", json!({"at": [0, 5], "to": [2, 7], "height": 5}));
    let stops = json!([{ "from": [0, 0, 1.6], "to": [0, 5, 1.6], "seconds": 4 }, { "from": [4, 0, 1.6], "to": [0, 5, 1.6] }]);
    let v = exec(&mut f, "model3d.tour.new", json!({ "stops": stops }));
    exec(&mut f, "view3d", json!({"on": true}));
    go(&mut f, 1000.0);
    (f, v["handle"].as_str().unwrap().to_string())
}

#[test]
fn a_tour_plays_by_the_clock_and_stops_at_its_end() {
    let (mut f, h) = facade();
    let t = tour(&mut f, p::Tour3dParams { tour: Some(h.clone()), ..act(A::Play) });
    assert_eq!(t.tour, Some(p::Shown3dTour { handle: h, playing: true, duration: 4.0, look: p::TourLook::Camera, keys: vec![] }));
    assert!((camera(&mut f).camera.eye.x).abs() < 1e-9);
    assert!(f.wants_frame());
    // The first frame starts the clock, however long ago the last one was.
    go(&mut f, 90_000.0);
    assert_eq!(camera(&mut f).camera.tour_time, Some(0.0));
    for i in 1..=20 {
        go(&mut f, 90_000.0 + f64::from(i) * 100.0);
    }
    let c = camera(&mut f);
    assert!((c.camera.tour_time.unwrap() - 2.0).abs() < 1e-9 && (c.camera.eye.x - 2.0).abs() < 1e-6, "{c:?}");
    for i in 21..=60 {
        go(&mut f, 90_000.0 + f64::from(i) * 100.0);
    }
    let c = camera(&mut f);
    assert_eq!((c.camera.tour_time, c.view.tour.unwrap().playing), (Some(4.0), false));
    assert!((c.camera.eye.x - 4.0).abs() < 1e-9);
    // Again from the beginning, twice as fast and over and over.
    tour(&mut f, p::Tour3dParams { speed: Some(2.0), repeat: Some(true), ..act(A::Play) });
    for i in 0..=30 {
        go(&mut f, 200_000.0 + f64::from(i) * 100.0);
    }
    let t = tour(&mut f, act(A::Pause));
    assert!((t.time - 2.0).abs() < 1e-9 && !t.tour.unwrap().playing, "{}", t.time);
}

#[test]
fn a_tour_is_scrubbed_and_the_person_can_take_the_camera() {
    let (mut f, h) = facade();
    let t = tour(&mut f, p::Tour3dParams { tour: Some(h.clone()), time: Some(2.0), ..act(A::Seek) });
    assert_eq!(t.time, 2.0);
    let c = camera(&mut f).camera;
    assert!((c.eye.x - 2.0).abs() < 1e-6 && (c.target.x).abs() < 1e-6 && (c.target.y - 5.0).abs() < 1e-6);
    // Its way is drawn while it stands still, and only then.
    assert!(!f.view3d.view.path().is_empty());
    tour(&mut f, act(A::Play));
    go(&mut f, 4990.0);
    assert!(f.view3d.view.path().is_empty());
    go(&mut f, 5000.0);
    ext(&mut f, ExtRequest::View3dTurn(p::Turn3dParams { azimuth: 1.0, elevation: 0.2, smooth: false })).unwrap();
    go(&mut f, 5100.0);
    assert!(!camera(&mut f).view.tour.unwrap().playing);
    // A stop is changed: the tour in the view follows; deleted, it is gone.
    exec(&mut f, "model3d.tour.editstop", json!({ "stop": 1, "seconds": 1 }));
    go(&mut f, 5200.0);
    let c = camera(&mut f);
    assert_eq!((c.view.tour.unwrap().duration, c.camera.tour_time), (1.0, Some(1.0)));
    exec(&mut f, "model3d.tour.delete", json!({}));
    go(&mut f, 5300.0);
    assert_eq!(camera(&mut f).view.tour, None);
    assert!(f.view3d.view.path().is_empty());
}

#[test]
fn a_recording_becomes_a_tour() {
    let (mut f, _) = facade();
    assert!(tour(&mut f, act(A::Record)).recording);
    for i in 0..=60 {
        let now = 50_000.0 + f64::from(i) * 16.0;
        ext(&mut f, ExtRequest::View3dTurn(p::Turn3dParams { azimuth: f64::from(i) * 0.01, elevation: 0.2, smooth: false })).unwrap();
        go(&mut f, now);
    }
    let t = tour(&mut f, act(A::Keep));
    assert!(!t.recording && t.samples.len() == 61, "{}", t.samples.len());
    assert_eq!((t.samples[0][0], t.samples[60][0]), (0.0, 0.96));
    let v = exec(&mut f, "model3d.tour.record", json!({ "metres": true, "samples": t.samples }));
    assert!(v["count"].as_u64().unwrap() < 8, "{v:#}");
    assert_eq!(ext(&mut f, ExtRequest::View3dTour(act(A::Keep))).unwrap_err().code, ErrorCode::BadParams);
}

#[test]
fn the_cameras_of_a_video_are_exact() {
    let (mut f, h) = facade();
    for (fps, frames) in [(24.0, 96), (30.0, 120), (60.0, 240)] {
        let (v, bytes) = ext(&mut f, ExtRequest::View3dFilm(p::Film3dParams { tour: h.clone(), fps, shape: 16.0 / 9.0 })).unwrap();
        let file: p::Film3dFile = serde_json::from_value(v).unwrap();
        let bytes = bytes.unwrap();
        assert_eq!((file.frames, file.seconds, bytes.len()), (frames, 4.0, frames as usize * p::FILM_NUMBERS * 8));
        let at = |i: usize, k: usize| f64::from_le_bytes(bytes[(i * p::FILM_NUMBERS + k) * 8..][..8].try_into().unwrap());
        assert_eq!((at(0, 0), at(0, 1), at(0, 2)), (0.0, 0.0, 1.6));
        assert!((at(frames as usize / 2, 0) - 2.0).abs() < 1e-9);
        assert!(file.layers.iter().any(|l| l.0 == "0") && !file.sun_moves);
        // Only the first image begins a shot.
        assert_eq!((at(0, 13), at(1, 13), at(1, 10)), (1.0, 0.0, 0.0));
    }
    // A vertical picture sees less across.
    let fov = |f: &mut Facade, shape: f64| {
        let b = ext(f, ExtRequest::View3dFilm(p::Film3dParams { tour: h.clone(), fps: 1.0, shape })).unwrap().1.unwrap();
        f64::from_le_bytes(b[48..56].try_into().unwrap())
    };
    assert!(fov(&mut f, 0.5625) < fov(&mut f, 1.7) * 0.7);
    for bad in [
        p::Film3dParams { tour: h.clone(), fps: 0.0, shape: 1.0 },
        p::Film3dParams { tour: h.clone(), fps: 30.0, shape: f64::NAN },
        p::Film3dParams { tour: "ZZ".into(), fps: 30.0, shape: 1.0 },
        p::Film3dParams { tour: "FFFF".into(), fps: 30.0, shape: 1.0 },
    ] {
        assert_eq!(ext(&mut f, ExtRequest::View3dFilm(bad)).unwrap_err().code, ErrorCode::BadParams);
    }
    let q = p::Scene3dParams { moment: Some(p::Tour3dMoment { tour: h.clone(), time: 2.0 }), shape: Some(1.777), ..Default::default() };
    let (v, bytes) = ext(&mut f, ExtRequest::View3dScene(q)).unwrap();
    assert_eq!(v["camera"], json!("Tour 1"));
    assert!(!bytes.unwrap().is_empty());
}

#[test]
fn nonsense_is_refused() {
    let (mut f, h) = facade();
    for q in [
        act(A::Play),
        act(A::Keep),
        p::Tour3dParams { tour: Some("0".into()), ..act(A::Show) },
        p::Tour3dParams { tour: Some("not a handle".into()), ..act(A::Show) },
        p::Tour3dParams { tour: Some(h.clone()), time: Some(f64::NAN), ..act(A::Seek) },
        p::Tour3dParams { tour: Some(h.clone()), speed: Some(-1.0), ..act(A::Play) },
    ] {
        assert_eq!(ext(&mut f, ExtRequest::View3dTour(q)).unwrap_err().code, ErrorCode::BadParams);
    }
    exec(&mut f, "view3d", json!({"on": false}));
    assert_eq!(ext(&mut f, ExtRequest::View3dTour(p::Tour3dParams { tour: Some(h), ..act(A::Play) })).unwrap_err().code, ErrorCode::BadParams);
    tour(&mut f, act(A::Close));
}

#[test]
fn a_tour_plays_beside_the_plan() {
    let (mut f, h) = facade();
    tour(&mut f, p::Tour3dParams { tour: Some(h.clone()), ..act(A::Play) });
    go(&mut f, 10_000.0);
    go(&mut f, 10_200.0);
    // The other half opens and closes while it plays, and the way goes on where it was.
    exec(&mut f, "view3d.split", json!({"on": true, "active": "plan"}));
    for i in 3..=10 {
        go(&mut f, 10_000.0 + f64::from(i) * 100.0);
    }
    let c = camera(&mut f);
    assert!(c.view.split.as_ref().is_some_and(|s| s.shown), "{:?}", c.view.split);
    assert!(c.view.tour.is_some_and(|t| t.playing));
    assert!((c.camera.tour_time.unwrap() - 1.0).abs() < 1e-9, "{:?}", c.camera.tour_time);
    let along = c.camera.eye.x;
    assert!(along > 0.2 && (c.camera.eye.z - 1.6).abs() < 1e-9, "{:?}", c.camera.eye);
    // The plan is not drawn again for a camera that moves in the other half, unless it shows there.
    ext(&mut f, ExtRequest::View3dOptions(p::View3dOptions { cameras: p::Cameras3d::None, path: false, ..Default::default() })).unwrap();
    go(&mut f, 11_000.0);
    let plan = f.renderer.frames2d;
    let model = f.renderer.frames3d;
    for i in 11..=20 {
        go(&mut f, 10_000.0 + f64::from(i) * 100.0);
    }
    assert!(f.renderer.frames3d >= model + 10, "{} {model}", f.renderer.frames3d);
    assert!(f.renderer.frames2d <= plan + 1, "{} {plan}", f.renderer.frames2d);
    exec(&mut f, "view3d", json!({"on": true}));
    for i in 21..=60 {
        go(&mut f, 10_000.0 + f64::from(i) * 100.0);
    }
    let c = camera(&mut f);
    assert!(c.view.split.is_none(), "{:?}", c.view.split);
    assert_eq!(c.camera.tour_time, Some(4.0));
    assert!((c.camera.eye.x - 4.0).abs() < 1e-9);
    // Scrubbing works from the plan's half as well.
    exec(&mut f, "view3d.split", json!({"on": true, "active": "plan"}));
    let t = tour(&mut f, p::Tour3dParams { tour: Some(h), time: Some(2.0), ..act(A::Seek) });
    assert!((t.time - 2.0).abs() < 1e-9);
    go(&mut f, 20_000.0);
    assert!((camera(&mut f).camera.eye.x - 2.0).abs() < 1e-6);
}

/// Two shots: along the tower from the left, and one from above that leans.
fn cut(f: &mut Facade, h: &str) {
    let changes = json!([
        { "do": "add", "time": 6, "position": [0, -8, 6], "target": [0, 5, 1], "cut": true, "roll": 10 },
        { "do": "add", "time": 9, "position": [4, -8, 6], "target": [0, 5, 1], "roll": 10 },
        { "do": "track", "channel": "sunAltitude", "keys": [{ "time": 0, "value": 10, "ease": "linear" }, { "time": 9, "value": 70 }] },
        { "do": "track", "channel": "exposure", "keys": [{ "time": 0, "value": 1 }] },
    ]);
    exec(f, "model3d.tour.change", json!({ "tour": h, "changes": changes }));
}

#[test]
fn shots_lean_and_have_their_own_light() {
    let (mut f, h) = facade();
    let before = f.view3d.view.scene().settings.clone();
    cut(&mut f, &h);
    let seek = |f: &mut Facade, t: f64| {
        tour(f, p::Tour3dParams { tour: Some(h.clone()), time: Some(t), ..act(A::Seek) });
        go(f, 1000.0 + t);
        (f.view3d.view.camera().eye(), f.view3d.view.camera().roll().to_degrees(), f.view3d.view.scene().settings.clone())
    };
    let (eye, roll, light) = seek(&mut f, 5.99);
    assert!((eye.x - 4.0).abs() < 1e-6 && roll.abs() < 1e-9, "{eye:?} {roll}");
    assert_eq!(light.exposure, 1.0);
    let (eye, roll, light) = seek(&mut f, 6.0);
    assert!((eye.y + 8.0).abs() < 1e-6 && (roll - 10.0).abs() < 1e-6, "{eye:?} {roll}");
    assert!((light.sun_altitude.to_degrees() - 50.0).abs() < 1e-6, "{}", light.sun_altitude.to_degrees());
    // A picture of a moment and a video have the same light.
    let film = |f: &mut Facade| {
        let (v, b) = ext(f, ExtRequest::View3dFilm(p::Film3dParams { tour: h.clone(), fps: 10.0, shape: 1.5 })).unwrap();
        let v: p::Film3dFile = serde_json::from_value(v).unwrap();
        let all: Vec<f64> = b.unwrap().chunks(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
        (v, all.chunks(p::FILM_NUMBERS).map(<[f64]>::to_vec).collect::<Vec<_>>())
    };
    let (file, list) = film(&mut f);
    assert!(file.sun_moves && list.len() == 90);
    let shots: Vec<usize> = (0..90).filter(|i| list[*i][13] == 1.0).collect();
    assert_eq!(shots, [0, 60]);
    assert!((list[60][7].to_degrees() - 10.0).abs() < 1e-6 && (list[60][11].to_degrees() - 50.0).abs() < 1e-6 && list[60][10] == 1.0);
    // Closed, the day of the drawing is back.
    tour(&mut f, act(A::Close));
    go(&mut f, 3000.0);
    let s = &f.view3d.view.scene().settings;
    assert_eq!((s.exposure, s.sun_altitude, s.sun_azimuth), (before.exposure, before.sun_altitude, before.sun_azimuth));
}

#[test]
fn a_part_plays_over_and_over() {
    let (mut f, h) = facade();
    let q = p::Tour3dParams { tour: Some(h), from: Some(1.0), to: Some(2.0), repeat: Some(true), ..act(A::Play) };
    assert_eq!(tour(&mut f, q).time, 1.0);
    let mut seen = Vec::new();
    for i in 0..=25 {
        go(&mut f, 5000.0 + f64::from(i) * 100.0);
        seen.push(f.view3d.tours.time().unwrap());
    }
    assert!(seen.iter().all(|t| (1.0..=2.0).contains(t)), "{seen:?}");
    assert!((seen[25] - 1.5).abs() < 1e-6, "{seen:?}");
    // Without a part it is all of it again.
    let t = tour(&mut f, p::Tour3dParams { repeat: Some(false), ..act(A::Play) });
    assert!(t.tour.unwrap().playing);
    for i in 0..=30 {
        go(&mut f, 90_000.0 + f64::from(i) * 100.0);
    }
    assert_eq!(f.view3d.tours.time(), Some(4.0));
}

#[test]
fn changes_are_seen_before_they_are_made() {
    let (mut f, h) = facade();
    tour(&mut f, p::Tour3dParams { tour: Some(h.clone()), time: Some(4.0), ..act(A::Seek) });
    let changes = json!([{ "do": "set", "keys": [2], "position": [9, 0, 3] }]);
    let see = |f: &mut Facade, v: Option<p::TourPreview>| tour(f, p::Tour3dParams { preview: Some(v), ..act(A::Show) });
    see(&mut f, Some(p::TourPreview { changes: changes.clone() }));
    assert!((camera(&mut f).camera.eye.x - 9.0).abs() < 1e-6);
    let keys = exec(&mut f, "model3d.tour.keys", json!({ "tour": h }));
    assert_eq!(keys["keys"][1]["position"], json!([4.0, 0.0, 1.6]));
    // Nonsense changes nothing of what is seen.
    let bad = p::Tour3dParams { preview: Some(Some(p::TourPreview { changes: json!([{ "do": "fly" }]) })), ..act(A::Show) };
    assert_eq!(ext(&mut f, ExtRequest::View3dTour(bad)).unwrap_err().code, ErrorCode::BadParams);
    assert!((camera(&mut f).camera.eye.x - 9.0).abs() < 1e-6);
    see(&mut f, None);
    assert!((camera(&mut f).camera.eye.x - 4.0).abs() < 1e-6);
    // Made, the preview is over by itself.
    see(&mut f, Some(p::TourPreview { changes: changes.clone() }));
    exec(&mut f, "model3d.tour.change", json!({ "tour": h, "changes": changes }));
    go(&mut f, 2000.0);
    see(&mut f, None);
    assert!((camera(&mut f).camera.eye.x - 9.0).abs() < 1e-6);
}

#[test]
fn a_free_look_leaves_the_view_alone() {
    let (mut f, h) = facade();
    let was = camera(&mut f).camera.eye;
    let t = tour(&mut f, p::Tour3dParams { tour: Some(h), look: Some(p::TourLook::Free), ..act(A::Play) });
    assert_eq!(t.tour.unwrap().look, p::TourLook::Free);
    for i in 0..=10 {
        go(&mut f, 5000.0 + f64::from(i) * 100.0);
    }
    assert_eq!(camera(&mut f).camera.eye, was);
    assert!((f.view3d.tours.time().unwrap() - 1.0).abs() < 1e-6);
    let one = f.view3d.view.marks().clone();
    // The person moves the view: it goes on.
    ext(&mut f, ExtRequest::View3dTurn(p::Turn3dParams { azimuth: 1.0, elevation: 0.2, smooth: false })).unwrap();
    go(&mut f, 6100.0);
    assert!(f.view3d.tours.running() && !f.view3d.view.path().is_empty());
    assert!(f.view3d.view.marks() != &one, "the camera is seen to move");
    tour(&mut f, p::Tour3dParams { look: Some(p::TourLook::Camera), ..act(A::Seek) });
    assert!(f.view3d.on_tour());
}

/// The tower and a wall with a double door, which opens in the tour between 1 and 2 seconds.
fn opening() -> (Facade, String, String) {
    let (mut f, h) = facade();
    let w = exec(&mut f, "wall", json!({"points": [[-6, 4], [-1, 4]], "thickness": 0.2, "height": 2.7}))["handle"].as_str().unwrap().to_string();
    exec(&mut f, "door", json!({"wall": w, "offset": 1.0, "width": 1.6, "height": 2.1, "kind": "doubleDoor"}));
    let keys = json!([{ "time": 1, "value": 0, "ease": "linear" }, { "time": 2, "value": 1 }]);
    exec(&mut f, "model3d.tour.change", json!({"tour": h, "changes": [{ "do": "track", "channel": "open", "object": w, "keys": keys }]}));
    go(&mut f, 1100.0);
    (f, h, w)
}

#[test]
fn a_tour_opens_doors_in_the_view_and_leaves_the_drawing() {
    let (mut f, h, _) = opening();
    let doc = std::sync::Arc::clone(&f.session.state().unwrap().doc);
    let at = |f: &mut Facade, time: f64, now: f64| {
        tour(f, p::Tour3dParams { tour: Some(h.clone()), time: Some(time), ..act(A::Seek) });
        go(f, now);
        go(f, now + 16.0);
        f.view3d.hands.now()
    };
    assert_eq!(at(&mut f, 0.5, 1200.0), [0.0, 0.0]);
    let half = at(&mut f, 1.5, 1300.0);
    assert!(half.iter().all(|s| (s - 0.5).abs() < 0.02), "{half:?}");
    assert_eq!(at(&mut f, 3.0, 1400.0), [1.0, 1.0]);
    assert_eq!(at(&mut f, 0.0, 1500.0), [0.0, 0.0], "and back");
    assert_eq!(at(&mut f, 3.0, 1600.0), [1.0, 1.0]);
    // Whoever closes the tour sees the drawing again, which nobody changed.
    tour(&mut f, act(A::Close));
    go(&mut f, 1700.0);
    go(&mut f, 1716.0);
    assert_eq!(f.view3d.hands.now(), [0.0, 0.0]);
    assert!(std::sync::Arc::ptr_eq(&doc, &f.session.state().unwrap().doc));
}

#[test]
fn a_film_says_when_something_moves_and_its_scene_can_open() {
    let (mut f, h, _) = opening();
    let (v, b) = ext(&mut f, ExtRequest::View3dFilm(p::Film3dParams { tour: h.clone(), fps: 10.0, shape: 1.5 })).unwrap();
    let file: p::Film3dFile = serde_json::from_value(v).unwrap();
    assert!(file.opens && file.tracks.contains("open:") && !file.sun_moves);
    let all: Vec<f64> = b.unwrap().chunks(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
    let moved: Vec<usize> = all.chunks(p::FILM_NUMBERS).enumerate().filter(|(_, q)| q[14] == 1.0).map(|q| q.0).collect();
    assert!(moved.iter().all(|i| (10..=20).contains(i)) && moved.len() >= 9, "{moved:?}");
    // For a picture of one moment everything is as open as then; for a whole film it still can move.
    let scene = |f: &mut Facade, time: f64, film: bool| {
        let q =
            p::Scene3dParams { moment: Some(p::Tour3dMoment { tour: h.clone(), time }), shape: Some(1.5), film: Some(film), ..Default::default() };
        let (_, b) = ext(f, ExtRequest::View3dScene(q)).unwrap();
        bidcad_raytrace::scene_from_bytes(&b.unwrap()).unwrap()
    };
    let shares = |s: &bidcad_scene::Scene| s.meshes.iter().flat_map(|m| m.movers.iter().map(|m| m.share)).collect::<Vec<_>>();
    assert_eq!(shares(&scene(&mut f, 3.0, false)), [1.0, 1.0]);
    let s = scene(&mut f, 3.0, true);
    assert_eq!(shares(&s), [0.0, 0.0]);
    assert_eq!(s.meshes.iter().map(|m| m.pieces.len()).sum::<usize>(), 2);
}

/// The tower, and a tour in which its plan is drawn until second 1 and it is built from 1 to 3.
fn building() -> (Facade, String) {
    let (mut f, h) = facade();
    let keys = |a: f64, b: f64| json!([{ "time": a, "value": 0, "ease": "linear" }, { "time": b, "value": 1 }]);
    let changes = json!([
        { "do": "track", "channel": "plan", "keys": keys(0.0, 1.0) },
        { "do": "track", "channel": "build", "keys": keys(1.0, 3.0) },
    ]);
    exec(&mut f, "model3d.tour.change", json!({"tour": h, "changes": changes}));
    go(&mut f, 1100.0);
    (f, h)
}

#[test]
fn a_tour_builds_the_model_in_the_view_and_leaves_the_drawing() {
    use bidcad_scene::tour::Stand;
    let (mut f, h) = building();
    let doc = std::sync::Arc::clone(&f.session.state().unwrap().doc);
    let objects = |f: &mut Facade| camera(f).view.objects;
    assert_eq!((f.view3d.view.stands().len(), objects(&mut f)), (0, 1), "nothing is built before the tour is in the view");
    let mut now = 1200.0;
    let mut at = |f: &mut Facade, time: f64| {
        tour(f, p::Tour3dParams { tour: Some(h.clone()), time: Some(time), ..act(A::Seek) });
        for _ in 0..4 {
            go(f, now);
            now += 16.0;
        }
        let all = f.view3d.view.stands();
        let count = |which: fn(&Stand) -> bool| all.iter().filter(|s| which(s)).count();
        (all.len(), count(|s| *s == Stand::Gone), count(|s| matches!(s, Stand::UpTo(_))), count(|s| matches!(s, Stand::At(_))))
    };
    // The tower and the lines of its plan, of which none is there at first.
    let (all, gone, ..) = at(&mut f, 0.0);
    assert!(all >= 5 && gone == all, "{all} {gone}");
    // One of them after the other, and then the plan is there before the tower is.
    let (mut early, mut some) = (all, 0);
    for time in [0.05, 0.1, 0.15, 0.2, 0.25] {
        let (_, gone, cut, drawn) = at(&mut f, time);
        assert!(gone <= early && cut == 0, "{time}: {gone} {cut}");
        (early, some) = (gone, some + drawn);
    }
    assert!(some > 0 && early < all, "{some} {early}");
    let (_, gone, cut, drawn) = at(&mut f, 1.0);
    assert_eq!((gone, cut, drawn), (1, 0, 0));
    let (_, _, cut, _) = at(&mut f, 1.4);
    assert_eq!(cut, 1, "it is on its way up");
    // The lines are none of the objects of the drawing.
    assert_eq!(objects(&mut f), 1);
    let (_, gone, cut, _) = at(&mut f, 4.0);
    assert_eq!((gone, cut), (all - 1, 0), "it stands, and the lines are gone");
    // Whoever closes the tour sees the drawing again, which nobody changed.
    tour(&mut f, act(A::Close));
    for _ in 0..4 {
        go(&mut f, 3000.0);
    }
    assert!(f.view3d.view.stands().iter().all(|s| *s == Stand::There), "{:?}", f.view3d.view.stands());
    assert_eq!(f.view3d.view.scene().nodes.len(), 1);
    assert!(std::sync::Arc::ptr_eq(&doc, &f.session.state().unwrap().doc));
}

#[test]
fn a_film_is_built_as_the_view_is() {
    let (mut f, h) = building();
    let (v, b) = ext(&mut f, ExtRequest::View3dFilm(p::Film3dParams { tour: h.clone(), fps: 10.0, shape: 1.5 })).unwrap();
    let file: p::Film3dFile = serde_json::from_value(v).unwrap();
    assert!(file.opens && file.tracks.contains("build") && file.tracks.contains("plan"), "{}", file.tracks);
    let all: Vec<f64> = b.unwrap().chunks(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
    let moved: Vec<usize> = all.chunks(p::FILM_NUMBERS).enumerate().filter(|(_, q)| q[14] > 0.0).map(|q| q.0).collect();
    assert_eq!((moved.first(), moved.last()), (Some(&1), Some(&30)), "{moved:?}");
    // From the image on in which all of it stands a scene without what builds it will do.
    let stands: Vec<usize> = all.chunks(p::FILM_NUMBERS).enumerate().filter(|(_, q)| q[14] == 2.0).map(|q| q.0).collect();
    assert_eq!(stands, [30]);
    let scene = |f: &mut Facade, time: f64, film: bool| {
        let q =
            p::Scene3dParams { moment: Some(p::Tour3dMoment { tour: h.clone(), time }), shape: Some(1.5), film: Some(film), ..Default::default() };
        let (_, b) = ext(f, ExtRequest::View3dScene(q)).unwrap();
        bidcad_raytrace::scene_from_bytes(&b.unwrap()).unwrap()
    };
    // The scene of a whole film has everything and its lines; that of one moment what is there then.
    let whole = scene(&mut f, 0.0, true).nodes.len();
    assert!(whole >= 5);
    assert_eq!(scene(&mut f, 0.0, false).nodes.len(), 0);
    assert_eq!(scene(&mut f, 1.0, false).nodes.len(), whole - 1);
    assert_eq!(scene(&mut f, 4.0, false).nodes.len(), 1);
    // The tower is the highest of all.
    let top = |s: &bidcad_scene::Scene| {
        let of = |n: &bidcad_scene::Node| {
            let at = |p: &[f32; 3]| n.transform.apply(bidcad_engine::geom::Vec3::new(p[0].into(), p[1].into(), p[2].into())).z;
            let m = &s.meshes[n.mesh as usize];
            m.indices.iter().map(|i| at(&m.positions[*i as usize])).fold(0.0, f64::max)
        };
        s.nodes.iter().map(of).fold(0.0, f64::max)
    };
    let (half, all) = (top(&scene(&mut f, 1.6, false)), top(&scene(&mut f, 4.0, false)));
    assert!(half > 0.2 && half < all - 0.2, "{half} {all}");
}

#[test]
fn a_tour_goes_on_without_what_was_erased() {
    let (mut f, h, w) = opening();
    f.handle(1, Request::SelectionSet(p::HandlesParams { handles: vec![w] }), None);
    exec(&mut f, "erase", json!({}));
    go(&mut f, 1200.0);
    let t = tour(&mut f, p::Tour3dParams { tour: Some(h.clone()), time: Some(3.0), ..act(A::Seek) });
    go(&mut f, 1300.0);
    assert!(t.tour.is_some() && f.view3d.hands.now().is_empty());
    let (v, _) = ext(&mut f, ExtRequest::View3dFilm(p::Film3dParams { tour: h, fps: 10.0, shape: 1.5 })).unwrap();
    assert!(!serde_json::from_value::<p::Film3dFile>(v).unwrap().opens);
}

#[test]
fn who_steps_out_on_the_way_sees_it_from_beside() {
    let (mut f, _) = facade();
    // Straight at the tower: all of the way lies in the picture of its first key.
    let stops = json!([{ "from": [0, -20, 1.6], "to": [0, 5, 1.6], "seconds": 4 }, { "from": [0, 0, 1.6], "to": [0, 5, 1.6] }]);
    let h = exec(&mut f, "model3d.tour.new", json!({ "stops": stops }))["handle"].as_str().unwrap().to_string();
    tour(&mut f, p::Tour3dParams { tour: Some(h), time: Some(0.0), ..act(A::Seek) });
    go(&mut f, 2000.0);
    let on = camera(&mut f).camera.eye;
    assert!((on.y + 20.0).abs() < 1e-6, "{on:?}");
    tour(&mut f, p::Tour3dParams { look: Some(p::TourLook::Free), still: Some(true), ..act(A::Show) });
    go(&mut f, 3000.0);
    let out = camera(&mut f).camera.eye;
    assert!(out.z > 5.0, "{out:?}");
}
