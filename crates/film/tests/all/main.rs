//! Videos made from a drawing to the file, on whatever draws here: skipped where nothing does.

use std::path::{Path, PathBuf};

use bidcad_engine::Session;
use bidcad_render_gpu::view3d::{Device3d, Offscreen, View3d};
use bidcad_render_gpu::{Canvas, Rgba};
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!("bidcad-film-all-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Scratch(d)
    }
    fn files(&self) -> Vec<String> {
        std::fs::read_dir(&self.0).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn draws() -> bool {
    let found = Offscreen::open((64, 64), Device3d::Auto);
    if let Err(e) = &found {
        eprintln!("skipped: {e}");
    }
    found.is_ok()
}

/// Without a program that writes them there are no videos.
fn encodes() -> bool {
    let found = cfg!(feature = "openh264") || std::process::Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success());
    if !found {
        eprintln!("skipped: ffmpeg is not installed");
    }
    found
}

/// A room of brick with a tour of two shots, 1 second each.
fn room() -> Session {
    bidcad_film::install();
    let mut s = Session::new();
    let mut run = |id: &str, p: Value| s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
    run("new", json!({ "metric": true }));
    let walls = json!([[0, 0], [5000, 0], [5000, 4000], [0, 4000], [0, 0]]);
    run("wall", json!({ "points": walls, "height": 2700, "material": "wall.brick" }));
    let stops = json!([
        { "time": 0, "from": [-3000, -6000, 1600], "to": [2500, 0, 1300] },
        { "time": 1, "from": [-2000, -6000, 1600], "to": [2500, 0, 1300] },
        { "time": 1, "from": [1000, 1000, 1600], "to": [4000, 3000, 1300], "cut": true },
        { "time": 2, "from": [1500, 1000, 1600], "to": [4000, 3000, 1300] },
    ]);
    run("model3d.tour.new", json!({ "name": "Two shots", "check": false, "stops": stops }));
    s
}

fn video(s: &mut Session, p: Value) -> Result<Value, String> {
    s.execute("model3d.tour.video", &p).map_err(|e| e.to_string())
}

fn at(b: &[u8], i: usize) -> u32 {
    u32::from_be_bytes(b[i..i + 4].try_into().unwrap())
}

/// Images and seconds that the tables of an MP4 file tell.
fn told(path: &Path) -> (u32, f64) {
    let b = std::fs::read(path).unwrap();
    // The names of these boxes, at the end of the file or at its beginning.
    let find = |name: &[u8]| b.windows(4).position(|w| w == name).unwrap() + 4;
    let (sizes, time) = (find(b"stsz"), find(b"mdhd"));
    (at(&b, sizes + 8), f64::from(at(&b, time + 16)) / f64::from(at(&b, time + 12)))
}

fn made(quality: &str) {
    if !draws() || !encodes() {
        return;
    }
    let (dir, mut s) = (Scratch::new(quality), room());
    let path = dir.0.join("room.mp4");
    let v = video(&mut s, json!({ "path": path.to_str(), "quality": quality, "width": 320, "height": 180, "fps": 24, "wait": 50 })).unwrap();
    assert_eq!(v["state"], "done", "{v}");
    assert_eq!((v["images"].as_u64(), v["done"].as_u64()), (Some(48), Some(48)));
    assert_eq!(told(&path), (48, 2.0));
    assert_eq!(v["bytes"].as_u64(), Some(std::fs::metadata(&path).unwrap().len()));
    assert_eq!(dir.files(), ["room.mp4"], "nothing else is left");
}

#[test]
fn a_draft_has_the_images_and_the_length_of_the_tour() {
    made("draft");
}

#[test]
fn a_fast_video_has_the_images_and_the_length_of_the_tour() {
    made("fast");
}

#[test]
fn a_video_with_all_the_view_has_the_images_and_the_length_of_the_tour() {
    made("high");
}

#[test]
fn how_long_a_video_takes_is_known_from_a_few_images() {
    if !draws() || !encodes() {
        return;
    }
    let mut s = room();
    let of = |s: &mut Session, fps: u32| {
        let v = video(s, json!({ "estimate": true, "quality": "draft", "width": 320, "height": 180, "fps": fps }));
        v.map(|v| v["estimates"][0]["seconds"].as_f64().unwrap())
    };
    // Beside another test one waits for the end of its video.
    let seconds = (0..200).find_map(|_| match of(&mut s, 24) {
        Ok(n) => Some(n),
        Err(e) => {
            assert!(e.contains("is being made"), "{e}");
            std::thread::sleep(std::time::Duration::from_millis(200));
            None
        }
    });
    assert!(seconds.is_some_and(|n| (1.0..600.0).contains(&n)), "{seconds:?}");
}

#[test]
fn a_video_that_is_stopped_leaves_nothing_and_the_old_file() {
    if !draws() || !encodes() {
        return;
    }
    let (dir, mut s) = (Scratch::new("stop"), room());
    let path = dir.0.join("room.mp4");
    std::fs::write(&path, "the old one").unwrap();
    let v = video(&mut s, json!({ "path": path.to_str(), "size": "4k", "fps": 60 })).unwrap();
    let job = v["job"].clone();
    let other = video(&mut s, json!({ "path": dir.0.join("other.mp4").to_str() })).unwrap_err();
    assert!(other.contains("is being made") && other.contains(&format!("{job}")), "{other}");
    let v = video(&mut s, json!({ "job": job, "stop": true })).unwrap();
    assert_eq!(v["state"], "stopped", "{v}");
    assert_eq!(dir.files(), ["room.mp4"]);
    assert_eq!(std::fs::read(&path).unwrap(), b"the old one");
    // Another one may begin at once.
    let v = video(&mut s, json!({ "path": path.to_str(), "width": 128, "height": 72, "to": 0.5, "wait": 50 })).unwrap();
    assert_eq!((v["state"].as_str(), v["images"].as_u64()), (Some("done"), Some(15)), "{v}");
}

#[test]
fn a_place_that_cannot_be_written_is_told_at_once() {
    if !encodes() {
        return;
    }
    let (dir, mut s) = (Scratch::new("place"), room());
    let e = video(&mut s, json!({ "path": dir.0.join("none/room.mp4").to_str() })).unwrap_err();
    assert!(e.contains("cannot be written"), "{e}");
    let e = video(&mut s, json!({ "job": 77 })).unwrap_err();
    assert!(e.contains("No video"), "{e}");
}

/// The planes of a video say the colours of the picture (BT.709, limited range).
#[test]
fn the_images_have_the_colours_of_the_picture() {
    let Ok(mut o) = Offscreen::open((64, 48), Device3d::Auto) else { return eprintln!("skipped") };
    let mut view = View3d::new();
    view.resize(Canvas::new(64.0, 48.0, 1.0));
    let sky = Rgba::rgb(200, 80, 40);
    let look = bidcad_render_gpu::view3d::Look3d { top: sky, bottom: sky, ..view.look() };
    view.set_look(look);
    view.mark_dirty();
    o.draw(&mut view).unwrap();
    let rgba = o.picture().unwrap();
    assert_eq!(rgba.len(), 64 * 48 * 4);
    assert!(o.shoot().unwrap().is_none(), "it is on its way");
    let planes = o.next_shot().unwrap().unwrap();
    assert!(o.next_shot().unwrap().is_none());
    assert_eq!(planes.len(), 64 * 48 * 3 / 2);
    // A point near the top, where there is only sky.
    let i = (4 * 64 + 20) * 4;
    let [r, g, b] = [0, 1, 2].map(|k| f64::from(rgba[i + k]) / 255.0);
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let want = [16.0 + 219.0 * y, 128.0 + 224.0 * (b - y) / 1.8556, 128.0 + 224.0 * (r - y) / 1.5748];
    let c = 64 * 48 + 2 * 64 + 20;
    for (got, want) in [planes[4 * 64 + 20], planes[c], planes[c + 1]].into_iter().zip(want) {
        assert!((f64::from(got) - want).abs() < 2.0, "{got} for {want}");
    }
}

#[test]
fn a_tour_is_seen_at_a_glance() {
    if !draws() {
        return;
    }
    let mut s = room();
    let v = s.execute("model3d.tour.sheet", &json!({})).unwrap();
    assert_eq!(v["shots"].as_array().unwrap().len(), 2);
    let b = bidcad_engine::cmd::file::base64_decode(v["data"].as_str().unwrap()).unwrap();
    assert_eq!(&b[..8], b"\x89PNG\r\n\x1a\n");
    // Three images of 480 x 270 in two rows, with their captions.
    assert_eq!((at(&b, 16), at(&b, 20)), (3 * 488 + 8, 2 * (270 + 24 + 8) + 8));
}
