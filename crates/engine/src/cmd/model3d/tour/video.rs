//! `model3d.tour.video`: the file of a tour. The images are drawn and written by the host
//! ([`set_video3d`]), as a job that goes on while other commands run: it can be asked how far it is, and
//! stopped. In the browser the page makes videos itself.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use bidcad_doc::{Drawing, EntityKind, Shape3d};
use bidcad_scene::tour::{Motion, Tracks};
use serde_json::{Map, Value, json};

use super::{per_metre, range, which};
use crate::cmd::model3d::{count_opt, flag, num_opt};
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::{Result, Session};

const CMD: &str = "model3d.tour.video";
/// Largest side and most pixels of an image.
const MAX_SIDE: u64 = 4096;
const MAX_PIXELS: u64 = 4096 * 2304;
/// Images of one video: an hour at 60 a second.
const MAX_IMAGES: u64 = 216_000;
/// Longest a call waits for the job, seconds: a client gives up on an answer that takes longer.
const MAX_WAIT: f64 = 50.0;

/// How a video looks and how long it takes, from the quickest to the best.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoQuality {
    Draft,
    #[default]
    Fast,
    High,
    Realistic,
}

impl VideoQuality {
    pub const ALL: [VideoQuality; 4] = [VideoQuality::Draft, VideoQuality::Fast, VideoQuality::High, VideoQuality::Realistic];

    /// The name in commands, for an AI and in the interface.
    pub fn name(self) -> &'static str {
        match self {
            VideoQuality::Draft => "draft",
            VideoQuality::Fast => "fast",
            VideoQuality::High => "high",
            VideoQuality::Realistic => "realistic",
        }
    }

    pub fn named(name: &str) -> Option<VideoQuality> {
        let n = name.trim();
        VideoQuality::ALL.into_iter().find(|q| q.name().eq_ignore_ascii_case(n))
    }

    pub fn about(self) -> &'static str {
        match self {
            VideoQuality::Draft => "to see the way of the camera, in seconds",
            VideoQuality::Fast => "colours, materials and shadows: for most videos",
            VideoQuality::High => "all that the 3D view can show",
            VideoQuality::Realistic => "every image with real light, as a finished picture: seconds to minutes for each",
        }
    }

    /// What is not in it.
    pub fn without(self) -> &'static str {
        match self {
            VideoQuality::Draft => "patterns of materials, shadows, reflections, soft light and the blur of lens and movement",
            VideoQuality::Fast => "dark corners, glow, motion blur, real reflections and light that comes back from walls",
            VideoQuality::High => "real reflections and light that comes back from walls",
            VideoQuality::Realistic => "nothing",
        }
    }

    /// Pixels of the shorter side when nobody says so.
    fn side(self) -> u64 {
        if self == VideoQuality::Draft { 720 } else { 1080 }
    }
}

/// What draws the images.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoDevice {
    /// The graphics card, and without one the processor.
    #[default]
    Auto,
    Card,
    Processor,
}

/// A video to make.
#[derive(Clone, Debug)]
pub struct Video {
    pub doc: Arc<Drawing>,
    /// Of the tour.
    pub name: String,
    pub motion: Motion,
    pub tracks: Tracks,
    /// The MP4 file it goes to.
    pub path: PathBuf,
    pub quality: VideoQuality,
    /// Even numbers.
    pub width: u32,
    pub height: u32,
    /// Images a second.
    pub fps: u32,
    /// The part of the tour, seconds.
    pub from: f64,
    pub to: f64,
    pub device: VideoDevice,
}

impl Video {
    pub fn images(&self) -> u32 {
        let n = ((self.to - self.from) * f64::from(self.fps)).round();
        if n >= 1.0 { n.min(MAX_IMAGES as f64) as u32 } else { 1 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoStage {
    /// The model is made ready.
    #[default]
    Preparing,
    Making,
    Done,
    Failed,
    Stopped,
}

impl VideoStage {
    pub fn name(self) -> &'static str {
        match self {
            VideoStage::Preparing => "preparing",
            VideoStage::Making => "making",
            VideoStage::Done => "done",
            VideoStage::Failed => "failed",
            VideoStage::Stopped => "stopped",
        }
    }
    pub fn over(self) -> bool {
        matches!(self, VideoStage::Done | VideoStage::Failed | VideoStage::Stopped)
    }
}

/// How far a video is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoState {
    pub job: u64,
    pub name: String,
    pub path: PathBuf,
    pub quality: VideoQuality,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub stage: VideoStage,
    pub images: u32,
    /// Images in the file.
    pub done: u32,
    /// Seconds since it was asked for, and those that are left from what the images took so far.
    pub elapsed: f64,
    pub left: Option<f64>,
    /// Of the finished file.
    pub bytes: u64,
    /// What draws the images, and what writes the file.
    pub drawn: String,
    pub written: String,
    pub error: String,
}

/// One image of a [`Sheet`].
#[derive(Clone, Debug, PartialEq)]
pub struct SheetImage {
    /// Seconds of the tour.
    pub time: f64,
    pub label: String,
    /// Something is wrong with its shot.
    pub wrong: bool,
}

/// Small images of a tour on one picture.
#[derive(Clone, Debug)]
pub struct Sheet {
    /// How they look, and the size of each; it has no file.
    pub video: Video,
    pub images: Vec<SheetImage>,
    pub columns: u32,
}

/// Makes videos beside everything else.
pub trait VideoMaker: Sync {
    fn start(&self, v: Video) -> std::result::Result<VideoState, String>;
    /// Seconds a video takes here, all of it, from a few of its images really made. It writes no file.
    fn measure(&self, v: Video) -> std::result::Result<f64, String>;
    /// The bytes of a PNG file.
    fn sheet(&self, sheet: Sheet) -> std::result::Result<Vec<u8>, String>;
    /// How far a job is; `None`: the last one. It waits so long for the job to end.
    fn look(&self, job: Option<u64>, wait: Duration) -> std::result::Result<VideoState, String>;
    /// End a job and leave nothing of its file.
    fn stop(&self, job: Option<u64>) -> std::result::Result<VideoState, String>;
}

static MAKER: OnceLock<&'static dyn VideoMaker> = OnceLock::new();

/// Install what makes videos here.
pub fn set_video3d(m: &'static dyn VideoMaker) {
    let _ = MAKER.set(m);
}

/// What makes videos here, or where they are made.
pub(super) fn maker(cmd: &str) -> Result<&'static dyn VideoMaker> {
    MAKER.get().copied().ok_or_else(|| {
        refused(
            cmd,
            "Videos are not made here by a command. Export the video in the Camera Tours palette of the 3D view, or use the command-line program (`3d video`).",
        )
    })
}

/// Width over height by its name.
const SHAPES: [(&str, u64, u64); 7] = [("16:9", 16, 9), ("9:16", 9, 16), ("1:1", 1, 1), ("4:3", 4, 3), ("3:4", 3, 4), ("4:5", 4, 5), ("21:9", 21, 9)];
const SIZES: [(&str, u64); 5] = [("720p", 720), ("1080p", 1080), ("1440p", 1440), ("2160p", 2160), ("4k", 2160)];

fn one_of(cmd: &str, key: &str, names: Vec<&str>) -> crate::EngineError {
    bad(cmd, format!("`{key}` must be one of: {}", names.join(", ")))
}

/// Width and height of `shape`, as they are said: 16 and 9.
pub(super) fn shape(cmd: &str, p: &Value) -> Result<(u64, u64)> {
    let Some(v) = p.get("shape").filter(|v| !v.is_null()) else { return Ok((16, 9)) };
    let t = v.as_str().map(|t| t.trim().replace(['x', '/'], ":")).unwrap_or_default();
    let found = SHAPES.iter().find(|s| s.0 == t).ok_or_else(|| one_of(cmd, "shape", SHAPES.iter().map(|s| s.0).collect()))?;
    Ok((found.1, found.2))
}

/// Pixels of the images: `size` and `shape`, or `width` and `height`.
fn size(p: &Value, quality: VideoQuality) -> Result<(u32, u32)> {
    let even = |v: u64| (v / 2 * 2).max(2);
    let given = |key: &str| p.get(key).filter(|v| !v.is_null());
    let (sw, sh) = shape(CMD, p)?;
    let side = match given("size") {
        None => quality.side(),
        Some(v) => {
            let t = v.as_str().map(|t| t.trim().to_ascii_lowercase()).unwrap_or_default();
            SIZES.iter().find(|s| s.0 == t).ok_or_else(|| one_of(CMD, "size", SIZES.iter().map(|s| s.0).collect()))?.1
        }
    };
    let (w, h) = (count_opt(CMD, p, "width", MAX_SIDE)?, count_opt(CMD, p, "height", MAX_SIDE)?);
    if w.or(h).is_some() && given("size").is_some() {
        return Err(bad(CMD, "Give `size`, or `width` and `height`, not both"));
    }
    let (w, h) = match (w, h) {
        (Some(w), Some(h)) => (w, h),
        // One side alone keeps the shape.
        (Some(w), None) => (w, w * sh / sw),
        (None, Some(h)) => (h * sw / sh, h),
        _ if sw >= sh => (side * sw / sh, side),
        _ => (side, side * sh / sw),
    };
    let (w, h) = (even(w), even(h));
    if w.min(h) < 64 {
        return Err(bad(CMD, "The images of a video are at least 64 pixels on a side"));
    }
    if w.max(h) > MAX_SIDE || w * h > MAX_PIXELS {
        return Err(bad(CMD, format!("Images of {w} x {h} pixels are too large: at most {MAX_SIDE} on a side and those of 4K in all")));
    }
    let small = |v: u64| u32::try_from(v).unwrap_or(2);
    Ok((small(w), small(h)))
}

/// The quality that is asked for, if one is.
fn quality(p: &Value) -> Result<Option<VideoQuality>> {
    let Some(v) = p.get("quality").filter(|v| !v.is_null()) else { return Ok(None) };
    v.as_str().and_then(VideoQuality::named).map(Some).ok_or_else(|| {
        let names = VideoQuality::ALL.map(VideoQuality::name);
        bad(CMD, format!("`quality` must be one of: {}", names.join(", ")))
    })
}

fn new_video(s: &Session, p: &Value) -> Result<Video> {
    let path = str_param(p, "path").map(str::trim).filter(|t| !t.is_empty());
    let path = path.ok_or_else(|| bad(CMD, "`path` (the .mp4 file to write) is required"))?;
    if !path.to_ascii_lowercase().ends_with(".mp4") {
        return Err(bad(CMD, "`path` must end in .mp4"));
    }
    video_of(s, p, quality(p)?.unwrap_or_default(), PathBuf::from(path))
}

fn video_of(s: &Session, p: &Value, quality: VideoQuality, path: PathBuf) -> Result<Video> {
    let device = match str_param(p, "device").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        None | Some("auto") => VideoDevice::Auto,
        Some("card") => VideoDevice::Card,
        Some("processor") => VideoDevice::Processor,
        _ => return Err(bad(CMD, "`device` must be one of: auto, card, processor")),
    };
    let fps = match num_opt(CMD, p, "fps")? {
        None => 30,
        Some(24.0) => 24,
        Some(30.0) => 30,
        Some(60.0) => 60,
        _ => return Err(bad(CMD, "`fps` must be 24, 30 or 60")),
    };
    let (width, height) = size(p, quality)?;
    let tour = which(CMD, s, p)?;
    let motion = tour.motion(1.0 / per_metre(s)).ok_or_else(|| refused(CMD, "That tour has no stop that can be used."))?;
    let end = motion.duration();
    let from = range(CMD, p, "from", 0.0, 1e6)?.unwrap_or(0.0);
    let to = range(CMD, p, "to", 0.0, 1e6)?.unwrap_or(end).min(end);
    if from >= to {
        return Err(bad(CMD, format!("There is nothing from {from} s to {to} s: \"{}\" lasts {end:.1} s", tour.model.name)));
    }
    if (to - from) * f64::from(fps) > MAX_IMAGES as f64 {
        return Err(refused(CMD, "This video would have too many images: use `from` and `to`, or fewer images a second."));
    }
    let doc = Arc::clone(&s.state()?.doc);
    let seen = |k: &Shape3d| !matches!(k, Shape3d::Camera { .. } | Shape3d::Light { .. } | Shape3d::Tour { .. });
    if !doc.model.iter().any(|e| matches!(&e.kind, EntityKind::Model3d(m) if seen(&m.shape))) {
        return Err(refused(CMD, "There is nothing to see: make 3D objects first."));
    }
    let tracks = Tracks::new(tour.tracks());
    Ok(Video { doc, name: tour.model.name, motion, tracks, path, quality, width, height, fps, from, to, device })
}

/// Seconds in words.
fn long(s: f64) -> String {
    let s = s.max(0.0).ceil() as u64;
    match s {
        0..90 => format!("{s} s"),
        90..5400 => format!("{} min", s.div_ceil(60)),
        _ => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

fn told(v: &VideoState) -> String {
    let (n, name) = (v.job, &v.name);
    let how = |at: &str| format!("Ask again with {{\"job\": {n}}}; {{\"job\": {n}, \"stop\": true}} ends it{at}");
    match v.stage {
        VideoStage::Preparing => format!("Video {n} of \"{name}\": the model is made ready. {}.", how("")),
        VideoStage::Making => {
            let left = v.left.map(|s| format!(", about {} left", long(s))).unwrap_or_default();
            format!("Video {n} of \"{name}\": {} of {} images{left}. {}.", v.done, v.images, how(" and leaves no file"))
        }
        VideoStage::Done => {
            let film = f64::from(v.images) / f64::from(v.fps.max(1));
            format!(
                "Video {n} of \"{name}\" is ready: {} ({:.1} s, {} x {}, {} images a second, {:.1} MB, made in {}).",
                v.path.display(),
                film,
                v.width,
                v.height,
                v.fps,
                v.bytes as f64 / 1e6,
                long(v.elapsed)
            )
        }
        VideoStage::Failed => format!("Video {n} of \"{name}\" was not made: {}", crate::as_sentence(&v.error)),
        VideoStage::Stopped => format!("Video {n} of \"{name}\" was stopped after {} of {} images. No file was left.", v.done, v.images),
    }
}

fn answer(v: &VideoState) -> Value {
    let tenth = |x: f64| (x * 10.0).round() / 10.0;
    let mut o = Map::new();
    o.insert("job".into(), json!(v.job));
    o.insert("state".into(), json!(v.stage.name()));
    o.insert("tour".into(), json!(v.name));
    o.insert("path".into(), json!(v.path.display().to_string()));
    o.insert("quality".into(), json!(v.quality.name()));
    o.insert("without".into(), json!(v.quality.without()));
    for (k, n) in [("width", v.width), ("height", v.height), ("fps", v.fps), ("images", v.images), ("done", v.done)] {
        o.insert(k.into(), json!(n));
    }
    o.insert("seconds".into(), json!(tenth(f64::from(v.images) / f64::from(v.fps.max(1)))));
    o.insert("elapsed".into(), json!(tenth(v.elapsed)));
    if let Some(l) = v.left {
        o.insert("left".into(), json!(tenth(l)));
    }
    if v.stage == VideoStage::Done {
        o.insert("bytes".into(), json!(v.bytes));
    }
    for (k, t) in [("drawnWith", &v.drawn), ("writtenWith", &v.written), ("error", &v.error)] {
        if !t.is_empty() {
            o.insert(k.into(), json!(t));
        }
    }
    o.insert("message".into(), json!(told(v)));
    Value::Object(o)
}

/// How long a video of each quality takes on this computer.
fn estimate(s: &Session, p: &Value) -> Result<Value> {
    let asked = match quality(p)? {
        Some(q) => vec![q],
        // Those that a command makes.
        None => vec![VideoQuality::Draft, VideoQuality::Fast, VideoQuality::High],
    };
    let videos = asked.into_iter().map(|q| video_of(s, p, q, PathBuf::new())).collect::<Result<Vec<_>>>()?;
    let maker = maker(CMD)?;
    let (mut all, mut told, mut name) = (Vec::new(), Vec::new(), String::new());
    for v in videos {
        let (q, images, width, height, fps) = (v.quality, v.images(), v.width, v.height, v.fps);
        name.clone_from(&v.name);
        let seconds = maker.measure(v).map_err(|e| refused(CMD, crate::as_sentence(&e)))?;
        told.push(format!("{} about {} ({width} x {height})", q.name(), long(seconds)));
        all.push(json!({
            "quality": q.name(), "seconds": seconds.max(0.0).ceil(), "images": images, "width": width, "height": height, "fps": fps,
            "about": q.about(), "without": q.without(),
        }));
    }
    let message = format!(
        "A video of \"{name}\" takes on this computer: {}. Measured with some images of each, with the computer as busy as it is now.",
        told.join(", ")
    );
    Ok(json!({ "tour": name, "estimates": all, "message": message }))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    if flag(CMD, p, "estimate", false)? {
        return estimate(s, p);
    }
    let job = count_opt(CMD, p, "job", u64::from(u32::MAX))?;
    let stop = flag(CMD, p, "stop", false)?;
    let wait = Duration::from_secs_f64(range(CMD, p, "wait", 0.0, MAX_WAIT)?.unwrap_or(0.0));
    let new = !stop && (p.get("path").is_some_and(|v| !v.is_null()) || job.is_none() && p.get("tour").is_some_and(|v| !v.is_null()));
    if new && job.is_some() {
        return Err(bad(CMD, "Give `job` to ask for a video that is being made, or `path` for a new one, not both"));
    }
    let video = if new { Some(new_video(s, p)?) } else { None };
    let maker = maker(CMD)?;
    let state = match video {
        Some(v) => maker.start(v).and_then(|first| if wait.is_zero() { Ok(first) } else { maker.look(Some(first.job), wait) }),
        None if stop => maker.stop(job),
        None => maker.look(job, wait),
    };
    Ok(answer(&state.map_err(|e| refused(CMD, crate::as_sentence(&e)))?))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Video of a Tour", run)
            .params("{tour?: name (needed when there are several), path: file.mp4, quality?: draft|fast|high|realistic (fast), size?: 720p|1080p|1440p|4k (1080p; draft 720p), shape?: 16:9|9:16|1:1|4:3|3:4|4:5|21:9, width?, height? (in place of size), fps?: 24|30|60 (30), from?, to? (seconds: a part of the tour), device?: auto|card|processor, wait? (seconds to wait for it, at most 50)} | {estimate: true, tour?, quality? (else draft, fast and high), size?, shape?, fps?, from?, to?} (how long it takes here, from a few images really made) \u{2192} {tour, estimates: [{quality, seconds, images, width, height, fps, about, without}], message} | {job?: number (the last one), wait?} (how far it is) | {job?, stop: true} (end it: no file is left) \u{2192} {job, state: preparing|making|done|failed|stopped, tour, path, quality, without (what this quality leaves out), width, height, fps, images, done, seconds (of film), elapsed, left?, bytes?, drawnWith, writtenWith, error?, message}. The video is made beside other commands, one at a time")
            .noundo(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_come_from_words_or_numbers() {
        let of = |p: Value| size(&p, VideoQuality::Fast).unwrap();
        assert_eq!(of(json!({})), (1920, 1080));
        assert_eq!(size(&json!({}), VideoQuality::Draft).unwrap(), (1280, 720));
        assert_eq!(of(json!({"shape": "9:16"})), (1080, 1920));
        assert_eq!(of(json!({"shape": "1:1", "size": "720p"})), (720, 720));
        assert_eq!(of(json!({"size": "4k"})), (3840, 2160));
        assert_eq!(of(json!({"width": 641})), (640, 360));
        assert_eq!(of(json!({"width": 640, "height": 480})), (640, 480));
        for p in [
            json!({"size": "8k"}),
            json!({"size": 1080}),
            json!({"shape": "round"}),
            json!({"width": 1e9}),
            json!({"width": 10}),
            json!({"size": "4k", "shape": "21:9"}),
            json!({"size": "720p", "width": 640}),
        ] {
            assert!(size(&p, VideoQuality::Fast).is_err(), "{p}");
        }
    }

    #[test]
    fn times_are_told_in_words() {
        assert_eq!([long(0.2), long(89.0), long(91.0), long(7500.0)], ["1 s", "89 s", "2 min", "2 h 5 min"]);
    }
}
