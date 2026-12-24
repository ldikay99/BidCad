//! Videos as jobs: each on a thread of its own, one at a time, so that a program can go on, ask how far
//! it is and stop it. The file gets its name when it is complete; before, and when a job is stopped or
//! fails, nothing with that name appears or changes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use bidcad_engine::cmd::{Sheet, Video, VideoMaker, VideoQuality, VideoStage, VideoState};

use crate::shoot::{STOPPED, Shooting};
use crate::write::{self, Encode, Format};

/// Jobs one can still ask about.
const KEPT: usize = 32;
/// Images between the card and the encoder.
const BETWEEN: usize = 3;
/// How long somebody who stops a job waits for its end.
const ENDS: Duration = Duration::from_secs(20);

struct Job {
    state: Mutex<VideoState>,
    changed: Condvar,
    stop: AtomicBool,
    began: Instant,
}

impl Job {
    fn lock(&self) -> MutexGuard<'_, VideoState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// The state, after waiting so long for the end.
    fn after(&self, wait: Duration) -> VideoState {
        let (mut s, _) = self.changed.wait_timeout_while(self.lock(), wait, |s| !s.stage.over()).unwrap_or_else(PoisonError::into_inner);
        if !s.stage.over() {
            s.elapsed = self.began.elapsed().as_secs_f64();
        }
        s.clone()
    }

    fn end(&self, r: Result<u64, String>) {
        let mut s = self.lock();
        s.elapsed = self.began.elapsed().as_secs_f64();
        s.left = None;
        match r {
            Ok(bytes) => (s.stage, s.bytes) = (VideoStage::Done, bytes),
            Err(_) if self.stopped() => s.stage = VideoStage::Stopped,
            Err(e) => (s.stage, s.error) = (VideoStage::Failed, e),
        }
        drop(s);
        self.changed.notify_all();
    }
}

/// The videos of this program.
pub(crate) struct Videos {
    jobs: Mutex<Vec<Arc<Job>>>,
}

pub(crate) static VIDEOS: Videos = Videos { jobs: Mutex::new(Vec::new()) };

/// Stop the video that is being made, if one is, and leave nothing of it: before a program ends.
pub fn stop_all() {
    let running: Vec<Arc<Job>> = VIDEOS.lock().iter().filter(|j| !j.lock().stage.over()).cloned().collect();
    for j in running {
        j.stop.store(true, Ordering::Relaxed);
        j.after(ENDS);
    }
}

/// A file that is not complete: gone unless it is kept.
struct Part(Option<PathBuf>);

impl Part {
    /// Beside the file it becomes, so that taking its place is one step.
    fn new(path: &Path, job: u64) -> Result<Part, String> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let part = path.with_file_name(format!(".{name}.{}-{job}.part", std::process::id()));
        if path.is_dir() {
            return Err(format!("{} is a folder", path.display()));
        }
        match std::fs::File::create(&part) {
            Ok(_) => Ok(Part(Some(part))),
            Err(e) => Err(format!("{} cannot be written: {e}", path.display())),
        }
    }

    fn path(&self) -> &Path {
        self.0.as_deref().unwrap_or(Path::new(""))
    }

    fn keep(mut self, path: &Path) -> Result<u64, String> {
        let no = |e: std::io::Error| format!("{} cannot be written: {e}", path.display());
        std::fs::rename(self.path(), path).map_err(no)?;
        self.0 = None;
        Ok(std::fs::metadata(path).map_err(no)?.len())
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Draw the images of these numbers and write them, both at once. `done` hears how many are written.
fn film(
    shooting: &mut Shooting,
    v: &Video,
    numbers: &(dyn Fn(u32) -> Option<u32> + Sync),
    mut writer: Box<dyn Encode>,
    stopped: &(dyn Fn() -> bool + Sync),
    done: &(dyn Fn(u32) + Sync),
) -> Result<(), String> {
    let (send, images) = mpsc::sync_channel::<Vec<u8>>(BETWEEN);
    std::thread::scope(|s| {
        let writing = s.spawn(move || -> Result<u32, String> {
            let mut n = 0_u32;
            for image in images {
                if stopped() {
                    return Err(STOPPED.into());
                }
                writer.add(&image)?;
                n += 1;
                done(n);
            }
            if stopped() { Err(STOPPED.into()) } else { writer.finish().map(|()| n) }
        });
        let mut wanted = 0_u32;
        let mut shoot = || -> Result<(), String> {
            let mut last = None;
            while let Some(i) = numbers(wanted) {
                if stopped() {
                    return Err(STOPPED.into());
                }
                if last.is_some_and(|l: u32| l.checked_add(1) != Some(i)) {
                    shooting.jump();
                }
                (last, wanted) = (Some(i), wanted + 1);
                if let Some(image) = shooting.shoot(v, i)?
                    && send.send(image).is_err()
                {
                    return Ok(());
                }
            }
            while let Some(image) = shooting.rest()? {
                if send.send(image).is_err() {
                    break;
                }
            }
            Ok(())
        };
        let shot = shoot();
        drop(send);
        let written = writing.join().unwrap_or_else(|_| Err("the encoder failed".into()));
        shot?;
        // An encoder never misses an image in silence.
        if written? == wanted { Ok(()) } else { Err("images were lost on their way to the file".into()) }
    })
}

/// A video is measured at so many places, with so many images one after the other: encoders take dozens before
/// they are at work, and a moment in which the computer does something else must not tell the time.
const PLACES: u32 = 4;
const RUN: u32 = 30;
/// Where images are slow, fewer tell as much: seconds after which no more are begun, and how many there are at least.
const LONG: f64 = 4.0;
const LEAST: u32 = 8;

/// The `k`th image of those that tell how long all of them take: short runs from all along the video.
fn sample(k: u32, count: u32) -> Option<u32> {
    let run = RUN.min(count);
    let places = (count / run.max(1)).clamp(1, PLACES);
    let first = |place: u32| u64::from(count) * (2 * u64::from(place) + 1) / (2 * u64::from(places));
    let place = k / run.max(1);
    (place < places && run > 0).then(|| u32::try_from(first(place)).unwrap_or(0).min(count - run) + k % run)
}

/// Seconds the video takes, from a few of its images written to nowhere.
fn measured(v: &Video) -> Result<f64, String> {
    let (never, count, began) = (|| false, v.images(), Instant::now());
    let mut shooting = Shooting::new(v, &never)?;
    let writer = write::scrap(Format { width: v.width, height: v.height, fps: v.fps })?;
    let (drawing, first, made) = (Instant::now(), Mutex::new(None), AtomicU32::new(0));
    let numbers = |k: u32| sample(k, count).filter(|_| k < LEAST || drawing.elapsed().as_secs_f64() < LONG);
    let done = |n: u32| {
        first.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(|| began.elapsed().as_secs_f64());
        made.store(n, Ordering::Relaxed);
    };
    film(&mut shooting, v, &numbers, writer, &never, &done)?;
    let all = began.elapsed().as_secs_f64();
    let first = first.into_inner().unwrap_or_else(PoisonError::into_inner).unwrap_or(all);
    Ok(whole((first, all), made.into_inner(), count))
}

/// Seconds for `count` images when the first was there after `first` seconds, and all that were made after `all`:
/// what comes before the first, such as the patterns and the programs of the card, every video takes once.
fn whole((first, all): (f64, f64), made: u32, count: u32) -> f64 {
    let each = if made > 1 { (all - first).max(0.0) / f64::from(made - 1) } else { all };
    first + each * f64::from(count.saturating_sub(1))
}

fn make(job: &Job, v: &Video, part: &Part) -> Result<(), String> {
    let stopped = || job.stopped();
    let mut shooting = Shooting::new(v, &stopped)?;
    job.lock().drawn = shooting.name();
    let writer = write::open(part.path(), Format { width: v.width, height: v.height, fps: v.fps })?;
    let count = v.images();
    {
        let mut s = job.lock();
        (s.written, s.stage) = (writer.name().into(), VideoStage::Making);
    }
    let began = Instant::now();
    let done = |n: u32| {
        let mut s = job.lock();
        s.done = n;
        s.left = Some(began.elapsed().as_secs_f64() / f64::from(n.max(1)) * f64::from(count.saturating_sub(n)));
    };
    film(&mut shooting, v, &|k| (k < count).then_some(k), writer, &stopped, &done)
}

impl Videos {
    fn lock(&self) -> MutexGuard<'_, Vec<Arc<Job>>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn found(&self, job: Option<u64>) -> Result<Arc<Job>, String> {
        let jobs = self.lock();
        let j = match job {
            None => jobs.last(),
            Some(n) => jobs.iter().find(|j| j.lock().job == n),
        };
        j.cloned().ok_or_else(|| match job {
            Some(n) if !jobs.is_empty() => format!("there is no video {n}: the last one is {}", jobs.last().map_or(0, |j| j.lock().job)),
            _ => "no video was asked for yet: give the `path` of one".into(),
        })
    }
}

/// Why this computer cannot make such a video.
fn refused(v: &Video) -> Option<String> {
    if v.quality == VideoQuality::Realistic {
        return Some("videos with real light are made by the 3D view for now: use `high` here".into());
    }
    write::missing()
}

impl VideoMaker for Videos {
    fn measure(&self, v: Video) -> Result<f64, String> {
        if let Some(why) = refused(&v) {
            return Err(why);
        }
        if let Some(n) = self.lock().last().map(|j| j.lock()).filter(|s| !s.stage.over()).map(|s| s.job) {
            return Err(format!("video {n} is being made: what another takes can be measured after it"));
        }
        measured(&v)
    }

    fn start(&self, v: Video) -> Result<VideoState, String> {
        if let Some(why) = refused(&v) {
            return Err(why);
        }
        let mut jobs = self.lock();
        let mut number = 1;
        if let Some(j) = jobs.last() {
            let s = j.lock();
            if !s.stage.over() {
                let (n, of) = (s.job, &s.name);
                return Err(format!("video {n} of \"{of}\" is being made: wait for it (`job`: {n}) or end it with `stop`"));
            }
            number = s.job + 1;
        }
        let part = Part::new(&v.path, number)?;
        let state = VideoState {
            job: number,
            name: v.name.clone(),
            path: std::path::absolute(&v.path).unwrap_or_else(|_| v.path.clone()),
            quality: v.quality,
            width: v.width,
            height: v.height,
            fps: v.fps,
            images: v.images(),
            ..VideoState::default()
        };
        let job = Arc::new(Job { state: Mutex::new(state.clone()), changed: Condvar::new(), stop: AtomicBool::new(false), began: Instant::now() });
        let own = Arc::clone(&job);
        let work = move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make(&own, &v, &part)));
            let r = r.unwrap_or_else(|_| Err("something went wrong inside: this is an error of BidCad".into()));
            // An unfinished file is gone before anybody hears of the end.
            own.end(match r {
                Ok(()) => part.keep(&v.path),
                Err(e) => {
                    drop(part);
                    Err(e)
                }
            });
        };
        std::thread::Builder::new().name("video".into()).spawn(work).map_err(|e| format!("no thread for the video: {e}"))?;
        if jobs.len() >= KEPT {
            jobs.remove(0);
        }
        jobs.push(job);
        Ok(state)
    }

    fn sheet(&self, s: Sheet) -> Result<Vec<u8>, String> {
        crate::sheet::sheet(&s)
    }

    fn look(&self, job: Option<u64>, wait: Duration) -> Result<VideoState, String> {
        Ok(self.found(job)?.after(wait))
    }

    fn stop(&self, job: Option<u64>) -> Result<VideoState, String> {
        let j = self.found(job)?;
        j.stop.store(true, Ordering::Relaxed);
        Ok(j.after(ENDS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_is_measured_by_images_from_all_of_it() {
        let of = |count| (0..).map_while(|k| sample(k, count)).collect::<Vec<_>>();
        let all = of(400);
        assert_eq!((all.len(), all.first(), all.get(30), all.last()), (120, Some(&50), Some(&150), Some(&379)));
        for count in 0..200 {
            let some = of(count);
            assert!(some.iter().all(|i| *i < count) && some.is_empty() == (count == 0), "{count}: {some:?}");
        }
        assert_eq!(of(u32::MAX).len(), 120);
    }

    #[test]
    fn what_a_video_takes_once_is_not_counted_for_every_image() {
        // Two seconds until the first image, and 50 ms for each of the others.
        assert!((whole((2.0, 7.95), 120, 1200) - 61.95).abs() < 1e-9);
        assert!((whole((2.0, 2.0), 1, 1) - 2.0).abs() < 1e-9);
        assert!([0, 1, 2].into_iter().all(|made| whole((1.0, 0.5), made, 100).is_finite()));
    }
}
