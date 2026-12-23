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
    assert_eq!(t.tour, Some(p::Shown3dTour { handle: h, playing: true, duration: 4.0 }));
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
    assert!(!f.view3d.view.path().stops.is_empty());
    tour(&mut f, act(A::Play));
    assert!(f.view3d.view.path().line.is_empty());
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
    assert!(f.view3d.view.path().stops.is_empty());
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
        assert_eq!((file.frames, file.seconds, bytes.len()), (frames, 4.0, frames as usize * 56));
        let at = |i: usize, k: usize| f64::from_le_bytes(bytes[(i * 7 + k) * 8..][..8].try_into().unwrap());
        assert_eq!((at(0, 0), at(0, 1), at(0, 2)), (0.0, 0.0, 1.6));
        assert!((at(frames as usize / 2, 0) - 2.0).abs() < 1e-9);
        assert!(file.layers.iter().any(|l| l.0 == "0"));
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
    // The plan is not drawn again for a camera that moves in the other half.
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
