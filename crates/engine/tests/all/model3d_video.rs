//! `model3d.tour.video`: what is asked of the program that makes videos, and what is told of it. The
//! images themselves are tested where they are made (`crates/film`).

use std::sync::Mutex;
use std::time::Duration;

use bidcad_engine::cmd::{Sheet, Video, VideoMaker, VideoQuality, VideoStage, VideoState, set_video3d};
use serde_json::{Value, json};

use crate::model3d::Rig;

/// Says that every video is being made, and remembers what was asked.
pub struct Promises(Mutex<Vec<(Video, VideoState)>>);

pub static PROMISES: Promises = Promises(Mutex::new(Vec::new()));

impl Promises {
    fn change(&self, job: Option<u64>, f: impl FnOnce(&mut VideoState)) -> Result<VideoState, String> {
        let mut all = self.0.lock().unwrap();
        let n = job.unwrap_or(all.len() as u64) as usize;
        let s = n.checked_sub(1).and_then(|i| all.get_mut(i)).ok_or("there is no such video")?;
        f(&mut s.1);
        Ok(s.1.clone())
    }

    fn last(&self) -> Video {
        self.0.lock().unwrap().last().unwrap().0.clone()
    }
}

impl VideoMaker for Promises {
    fn start(&self, v: Video) -> Result<VideoState, String> {
        let mut all = self.0.lock().unwrap();
        let state = VideoState {
            job: all.len() as u64 + 1,
            name: v.name.clone(),
            path: v.path.clone(),
            quality: v.quality,
            width: v.width,
            height: v.height,
            fps: v.fps,
            images: v.images(),
            ..VideoState::default()
        };
        all.push((v, state.clone()));
        Ok(state)
    }
    fn measure(&self, v: Video) -> Result<f64, String> {
        Ok(f64::from(v.images()) * f64::from(v.height) / 1e4)
    }
    fn sheet(&self, s: Sheet) -> Result<Vec<u8>, String> {
        Ok(s.images.iter().map(|i| format!("{}|{}\n", i.label, i.wrong)).collect::<String>().into_bytes())
    }
    fn look(&self, job: Option<u64>, _: Duration) -> Result<VideoState, String> {
        self.change(job, |s| (s.stage, s.done, s.left) = (VideoStage::Making, 60, Some(100.0)))
    }
    fn stop(&self, job: Option<u64>) -> Result<VideoState, String> {
        self.change(job, |s| s.stage = VideoStage::Stopped)
    }
}

const CMD: &str = "model3d.tour.video";

/// A wall and two tours of 4 and 6 seconds.
fn rig() -> Rig {
    set_video3d(&PROMISES);
    let mut r = Rig::new();
    r.run("wall", json!({ "points": [[0, 4000], [5000, 4000]], "height": 2700 }));
    for (name, seconds) in [("Walk", 4), ("Evening", 6)] {
        let stops =
            json!([{ "from": [0, 0, 1600], "to": [0, 4000, 1600], "seconds": seconds }, { "from": [5000, 0, 1600], "to": [5000, 4000, 1600] }]);
        r.run("model3d.tour.new", json!({ "name": name, "check": false, "stops": stops }));
    }
    r
}

fn refusal(r: &mut Rig, p: Value) -> String {
    r.refused(CMD, p)
}

#[test]
fn a_video_is_asked_for_in_a_few_words() {
    let mut r = rig();
    let v = r.run(CMD, json!({ "tour": "walk", "path": "a.mp4" }));
    assert_eq!((v["job"].as_u64(), v["state"].as_str(), v["quality"].as_str()), (Some(1), Some("preparing"), Some("fast")));
    assert_eq!((v["width"].as_u64(), v["height"].as_u64(), v["fps"].as_u64(), v["images"].as_u64()), (Some(1920), Some(1080), Some(30), Some(120)));
    assert_eq!(v["seconds"].as_f64(), Some(4.0));
    assert!(v["without"].as_str().unwrap().contains("reflections"), "{v}");

    let v = r.run(CMD, json!({ "job": 1 }));
    let told = v["message"].as_str().unwrap();
    assert!(told.contains("60 of 120 images, about 2 min left") && told.contains("{\"job\": 1, \"stop\": true}"), "{told}");
    let v = r.run(CMD, json!({ "stop": true }));
    assert!(v["message"].as_str().unwrap().contains("No file was left"), "{v}");

    // A part of it, upright, as a draft.
    let p = json!({ "tour": "Evening", "path": "b.MP4", "quality": "Draft", "shape": "9:16", "fps": 24, "from": 1.5, "to": 99 });
    let v = r.run(CMD, p);
    assert_eq!((v["width"].as_u64(), v["height"].as_u64(), v["images"].as_u64()), (Some(720), Some(1280), Some(108)));
    let last = PROMISES.last();
    assert_eq!((last.quality, last.from, last.to), (VideoQuality::Draft, 1.5, 6.0));
    assert!((last.motion.duration() - 6.0).abs() < 1e-9);
    // The tour is in metres.
    assert!((last.motion.at(6.0).eye.x - 5.0).abs() < 1e-6);
}

#[test]
fn how_long_it_takes_is_told_for_each_quality() {
    let mut r = rig();
    let v = r.run(CMD, json!({ "tour": "Walk", "estimate": true }));
    let all = v["estimates"].as_array().unwrap();
    let of = |k: &str| all.iter().map(|e| e[k].clone()).collect::<Vec<_>>();
    assert_eq!((of("quality"), of("seconds")), (vec![json!("draft"), json!("fast"), json!("high")], vec![json!(9.0), json!(13.0), json!(13.0)]));
    assert!(
        all[0]["without"].as_str().unwrap().contains("shadows") && v["message"].as_str().unwrap().contains("draft about 9 s (1280 x 720)"),
        "{v}"
    );
    // One of them, for the video one has in mind.
    let v = r.run(CMD, json!({ "tour": "Walk", "estimate": true, "quality": "fast", "size": "4k", "fps": 60 }));
    assert_eq!((v["estimates"].as_array().unwrap().len(), v["estimates"][0]["images"].as_u64()), (1, Some(240)));
    for (p, says) in [
        (json!({ "estimate": true }), "Walk"),
        (json!({ "estimate": "yes" }), "`estimate`"),
        (json!({ "tour": "Walk", "estimate": true, "quality": 3 }), "draft, fast, high, realistic"),
    ] {
        let e = refusal(&mut r, p.clone());
        assert!(e.contains(says), "{p}: {e}");
    }
}

#[test]
fn what_cannot_be_made_says_what_can() {
    let mut r = rig();
    let e = refusal(&mut r, json!({ "tour": "Morning", "path": "a.mp4" }));
    assert!(e.contains("Morning") && e.contains("Walk") && e.contains("Evening"), "{e}");
    for (p, says) in [
        (json!({ "path": "a.mp4" }), "Walk"),
        (json!({ "tour": "Walk" }), "`path`"),
        (json!({ "tour": "Walk", "path": "a.avi" }), ".mp4"),
        (json!({ "tour": "Walk", "path": "a.mp4", "quality": "best" }), "draft, fast, high, realistic"),
        (json!({ "tour": "Walk", "path": "a.mp4", "fps": 25 }), "24, 30 or 60"),
        (json!({ "tour": "Walk", "path": "a.mp4", "from": 4 }), "lasts 4.0 s"),
        (json!({ "tour": "Walk", "path": "a.mp4", "job": 1 }), "not both"),
        (json!({ "job": 0 }), "`job`"),
        (json!({ "wait": 1000 }), "`wait`"),
    ] {
        let e = refusal(&mut r, p.clone());
        assert!(e.contains(says), "{p}: {e}");
    }
    let mut bare = Rig::new();
    let stops = json!([{ "from": [0, 0, 1600], "to": [0, 4000, 1600] }, { "from": [900, 0, 1600], "to": [0, 4000, 1600] }]);
    bare.run("model3d.tour.new", json!({ "name": "Nothing", "check": false, "stops": stops }));
    let e = refusal(&mut bare, json!({ "path": "a.mp4" }));
    assert!(e.contains("nothing to see"), "{e}");
}

#[test]
fn without_a_program_that_makes_videos_one_is_told_where_they_are_made() {
    let mut r = Rig::new();
    let e = refusal(&mut r, json!({}));
    assert!(e.contains("Camera Tours") && e.contains("3d video"), "{e}");
}

#[test]
fn a_sheet_has_three_images_of_every_shot_and_says_what_is_wrong_with_it() {
    set_video3d(&PROMISES);
    let mut r = Rig::new();
    r.run("wall", json!({ "points": [[-3000, 4000], [8000, 4000]], "height": 2700 }));
    let stops = json!([
        { "time": 0, "from": [0, -6000, 1600], "to": [0, 4000, 1600], "name": "Garden" },
        { "time": 4, "from": [1000, -6000, 1600], "to": [1000, 4000, 1600] },
        { "time": 4, "from": [0, 3000, 1300], "to": [0, 4000, 1300], "cut": true, "name": "Wall" },
        { "time": 8, "from": [100, 3000, 1300], "to": [100, 4000, 1300] },
        { "time": 8, "from": [0, 0, 1600], "to": [0, 4000, 1600], "cut": true },
        { "time": 10, "from": [0, 9000, 1600], "to": [0, 10000, 1600] },
    ]);
    r.run("model3d.tour.new", json!({ "name": "Film", "check": false, "stops": stops }));
    let v = r.run("model3d.tour.sheet", json!({}));
    let text = bidcad_engine::cmd::file::base64_decode(v["data"].as_str().unwrap()).unwrap();
    let text = String::from_utf8(text).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 9, "{text}");
    assert_eq!((lines[0], lines[1]), ("1  Garden  0.3 s|false", "2.0 s|false"));
    assert!(lines[3].starts_with("2  Wall  ") && lines[3].ends_with("|true"), "{text}");
    let kinds = |i: usize| v["shots"][i]["findings"].as_array().unwrap().iter().map(|f| f["kind"].as_str().unwrap()).collect::<Vec<_>>();
    assert!(kinds(1).contains(&"facesWall") && kinds(2).contains(&"crosses"), "{v}");
    assert_eq!((v["ok"].as_bool(), v["shots"][1]["stops"].clone()), (Some(false), json!([3, 4])));
    // Only one of them, as often as fits: it is short.
    let v = r.run("model3d.tour.sheet", json!({ "shots": [1] }));
    assert_eq!((v["ok"].as_bool(), v["shots"].as_array().unwrap().len()), (Some(true), 1));
    let e = r.refused("model3d.tour.sheet", json!({ "shots": [4] }));
    assert!(e.contains("from 1 to 3"), "{e}");
}
