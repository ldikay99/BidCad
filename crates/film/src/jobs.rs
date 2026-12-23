//! Videos as jobs: each on a thread of its own, one at a time, so that a program can go on, ask how far
//! it is and stop it. The file gets its name when it is complete; before, and when a job is stopped or
//! fails, nothing with that name appears or changes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use bidcad_engine::cmd::{Video, VideoMaker, VideoQuality, VideoStage, VideoState};

use crate::shoot::{STOPPED, Shooting};
use crate::write::{self, Format};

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

fn make(job: &Job, v: &Video, part: &Part) -> Result<(), String> {
    let stopped = || job.stopped();
    let mut shooting = Shooting::new(v, &stopped)?;
    job.lock().drawn = shooting.name();
    let mut writer = write::open(part.path(), Format { width: v.width, height: v.height, fps: v.fps })?;
    let count = v.images();
    {
        let mut s = job.lock();
        (s.written, s.stage) = (writer.name().into(), VideoStage::Making);
    }
    let began = Instant::now();
    let (send, images) = mpsc::sync_channel::<Vec<u8>>(BETWEEN);
    std::thread::scope(|s| {
        let writing = s.spawn(move || -> Result<(), String> {
            let mut done = 0_u32;
            for image in images {
                if job.stopped() {
                    return Err(STOPPED.into());
                }
                writer.add(&image)?;
                done += 1;
                let mut s = job.lock();
                s.done = done;
                s.left = Some(began.elapsed().as_secs_f64() / f64::from(done) * f64::from(count - done.min(count)));
            }
            if job.stopped() || done != count { Err(STOPPED.into()) } else { writer.finish() }
        });
        let mut shoot = || -> Result<(), String> {
            for i in 0..count {
                if job.stopped() {
                    return Err(STOPPED.into());
                }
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
        shot.and(written)
    })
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

impl VideoMaker for Videos {
    fn start(&self, v: Video) -> Result<VideoState, String> {
        if v.quality == VideoQuality::Realistic {
            return Err("videos with real light are made by the 3D view for now: use `high` here".into());
        }
        if let Some(why) = write::missing() {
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

    fn look(&self, job: Option<u64>, wait: Duration) -> Result<VideoState, String> {
        Ok(self.found(job)?.after(wait))
    }

    fn stop(&self, job: Option<u64>) -> Result<VideoState, String> {
        let j = self.found(job)?;
        j.stop.store(true, Ordering::Relaxed);
        Ok(j.after(ENDS))
    }
}
