//! `model3d.tour.video`: what is asked of the program that makes videos, and what is told of it. The
//! images themselves are tested where they are made (`crates/film`).

use std::sync::Mutex;
use std::time::Duration;

use bidcad_engine::cmd::{Video, VideoMaker, VideoQuality, VideoStage, VideoState, set_video3d};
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
