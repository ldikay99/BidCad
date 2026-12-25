//! The renderer behind `render3d`, shared by every host of this crate: the drawing becomes a
//! scene, the path tracer draws it and the picture comes back as PNG bytes.
//!
//! The engine does not trace light itself; it calls the hook installed here ([`install`]). Each
//! host chooses its [`RenderLimits`]: a request above them is refused with a message that says
//! what is allowed. A render runs on the calling thread (and its own worker threads) until it is
//! done, so an async host must call it from a blocking task. It stops when its
//! [`RenderWatch::cancel`] flag is set or when it takes longer than the limit.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use bidcad_engine::cmd::{Render3d, Rendered3d, Shot, set_render3d};
use bidcad_engine::doc::Drawing;
use bidcad_engine::geom::work;
use bidcad_scene::{SAVED_SHAPE, Scene, SceneCamera};

/// What one picture may cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderLimits {
    /// Largest side in pixels.
    pub max_side: u32,
    /// Most pixels in all.
    pub max_pixels: u64,
    /// Most light paths per pixel.
    pub max_samples: u32,
    /// Longest a render may run before it is stopped.
    pub max_time: Duration,
    /// Processor threads of one render.
    pub threads: usize,
}

/// Processor threads of the machine.
fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

impl RenderLimits {
    /// A person at their own machine (the command line): as large as `render3d` allows, leaving
    /// one core for everything else.
    pub fn local() -> Self {
        RenderLimits {
            max_side: 16_384,
            max_pixels: 150_000_000,
            max_samples: 4096,
            max_time: Duration::from_secs(48 * 3600),
            threads: cores().saturating_sub(1).max(1),
        }
    }

    /// An agent on the same machine: pictures to look at, and finals up to 4K.
    pub fn agent() -> Self {
        RenderLimits {
            max_side: 4096,
            max_pixels: 3840 * 2160,
            max_samples: 1024,
            max_time: Duration::from_secs(600),
            threads: cores().div_ceil(2).max(1),
        }
    }

    /// A shared server: small pictures on few threads.
    pub fn server() -> Self {
        RenderLimits { max_side: 2048, max_pixels: 1920 * 1080, max_samples: 256, max_time: Duration::from_secs(120), threads: cores().min(2) }
    }
}

/// Lets the caller of a command that renders, or works long in another way, stop it and follow it.
#[derive(Clone, Default)]
pub struct RenderWatch {
    /// Set it to stop the render.
    pub cancel: Option<Arc<AtomicBool>>,
    /// The finished share, 0 to 1, now and then.
    pub progress: Option<Arc<dyn Fn(f32) + Send + Sync>>,
    /// Stop at this moment at the latest.
    pub deadline: Option<Arc<RwLock<Option<Instant>>>>,
}

/// What the last render on this thread was.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderReport {
    /// Name of the camera used.
    pub camera: String,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub seconds: f64,
}

thread_local! {
    static WATCH: RefCell<RenderWatch> = RefCell::new(RenderWatch::default());
    static REPORT: RefCell<Option<RenderReport>> = const { RefCell::new(None) };
}

static LIMITS: RwLock<Option<RenderLimits>> = RwLock::new(None);

/// Install the renderer with these limits. The last call decides the limits.
pub fn install(limits: RenderLimits) {
    if let Ok(mut l) = LIMITS.write() {
        *l = Some(limits);
    }
    set_render3d(render);
}

/// Install the renderer, keeping limits already chosen.
pub(crate) fn ensure_installed() {
    set_render3d(render);
}

/// The limits in force.
pub fn limits() -> RenderLimits {
    LIMITS.read().ok().and_then(|l| *l).unwrap_or_else(RenderLimits::agent)
}

/// Run `f` with renders and long commands made on this thread watched by `watch`: a command that is stopped answers
/// that it was cancelled and changes nothing. Fields `watch` leaves empty keep those of an outer watch.
pub fn watched<R>(watch: RenderWatch, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<RenderWatch>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(w) = self.0.take() {
                WATCH.with(|c| *c.borrow_mut() = w);
            }
        }
    }
    let outer = WATCH.with(|c| c.borrow().clone());
    let inner = RenderWatch {
        cancel: watch.cancel.or_else(|| outer.cancel.clone()),
        progress: watch.progress.or_else(|| outer.progress.clone()),
        deadline: watch.deadline.or_else(|| outer.deadline.clone()),
    };
    let how = inner.clone();
    WATCH.with(|c| *c.borrow_mut() = inner);
    let _restore = Restore(Some(outer));
    let tell = move |share: f64| {
        if let Some(p) = &how.progress {
            p(share as f32);
        }
        let late = |d: &Arc<RwLock<Option<Instant>>>| d.read().is_ok_and(|d| d.is_some_and(|d| Instant::now() >= d));
        how.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) || how.deadline.as_ref().is_some_and(late)
    };
    work::watched(Rc::new(tell), f)
}

/// The report of the last render on this thread, once.
pub fn take_report() -> Option<RenderReport> {
    REPORT.with(|r| r.borrow_mut().take())
}

/// Refuse what costs more than the host allows.
fn check(what: &Render3d, l: &RenderLimits) -> Result<(), String> {
    if what.width.max(what.height) > l.max_side || u64::from(what.width) * u64::from(what.height) > l.max_pixels {
        let elsewhere = if l.max_pixels < RenderLimits::local().max_pixels {
            " The Render palette of the 3D view and the command-line program make larger ones."
        } else {
            ""
        };
        return Err(format!(
            "A picture of {} x {} is too large here: at most {} pixels on a side and {:.1} million pixels in all.{elsewhere}",
            what.width,
            what.height,
            l.max_side,
            l.max_pixels as f64 / 1e6
        ));
    }
    if what.samples > l.max_samples {
        return Err(format!("{} samples are too many here: at most {}.", what.samples, l.max_samples));
    }
    Ok(())
}

/// Where the picture is taken from. One narrower than the view of a camera is the middle of it.
fn camera(scene: &Scene, what: &Render3d) -> Result<SceneCamera, String> {
    let shape = f64::from(what.width) / f64::from(what.height.max(1));
    let mut c = match &what.shot {
        // The engine has seen to the shape.
        Shot::Camera(c) => return Ok(c.clone()),
        // Stands where all is in the picture, whatever its shape.
        Shot::Exterior => return Ok(bidcad_raytrace::exterior_camera(scene, shape)),
        Shot::Active if scene.cameras.is_empty() => return Ok(bidcad_raytrace::exterior_camera(scene, shape)),
        Shot::Active => bidcad_raytrace::active_camera(scene, shape),
        Shot::Interior => bidcad_raytrace::interior_camera(scene)
            .ok_or("There is no roofed room to stand in: give the building a ceiling or a roof, or use the view exterior or a camera.")?,
    };
    c.narrow(shape, SAVED_SHAPE);
    Ok(c)
}

/// The hook of `render3d`.
fn render(d: &Drawing, what: &Render3d) -> Result<Rendered3d, String> {
    let limits = limits();
    check(what, &limits)?;
    let start = Instant::now();
    let watch = WATCH.with(|c| c.borrow().clone());
    let mut scene = bidcad_scene::build(d, &bidcad_scene::BuildOptions::default());
    if let Some(stage) = what.built {
        bidcad_scene::tour::built(d, &mut scene, stage);
        if scene.nodes.is_empty() {
            return Err("Nothing of the model is there at that moment of the film yet.".into());
        }
    }
    scene.settings.grade.clone_from(&what.grade);
    scene.time = what.time;
    if scene.nodes.is_empty() {
        return Err("There is nothing to see: no visible 3D object could be built.".into());
    }
    let camera = camera(&scene, what)?;
    let name = if camera.name.is_empty() { "camera".to_string() } else { camera.name.clone() };
    let options = bidcad_raytrace::Options {
        width: what.width,
        height: what.height,
        samples: what.samples,
        camera: Some(camera),
        threads: limits.threads.max(1),
        ..bidcad_raytrace::Options::default()
    };
    let end = start.checked_add(limits.max_time);
    let cancelled = || watch.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed));
    let late = || {
        let now = Instant::now();
        let given = watch.deadline.as_ref().and_then(|d| d.read().ok().and_then(|d| *d));
        end.is_some_and(|e| now > e) || given.is_some_and(|e| now > e)
    };
    let progress = |share: f32| {
        if cancelled() || late() {
            return false;
        }
        if let Some(p) = &watch.progress {
            p(share);
        }
        true
    };
    let mut grade = what.grade.clone();
    let made = if what.automatic {
        bidcad_raytrace::render_light(Arc::new(scene), options, &progress).map(|light| {
            let mut room = bidcad_raytrace::Darkroom::new(light);
            grade = room.corrected(&grade);
            bidcad_raytrace::Image { width: what.width, height: what.height, rgba: room.picture(&grade, 0) }
        })
    } else {
        bidcad_raytrace::render(Arc::new(scene), options, &progress)
    };
    let image = made.map_err(|e| match e {
        bidcad_raytrace::Error::Cancelled if cancelled() => "The render was cancelled.".to_string(),
        bidcad_raytrace::Error::Cancelled => {
            format!("The render was stopped after {} seconds: use fewer samples or a smaller picture.", start.elapsed().as_secs())
        }
        e => e.to_string(),
    })?;
    let png = bidcad_io::model3d::Image { width: image.width, height: image.height, rgba: image.rgba }
        .to_png()
        .ok_or("The picture could not be written as a PNG.")?;
    REPORT.with(|r| {
        *r.borrow_mut() = Some(RenderReport {
            camera: name,
            width: what.width,
            height: what.height,
            samples: what.samples,
            seconds: start.elapsed().as_secs_f64(),
        });
    });
    Ok(Rendered3d { bytes: png, grade })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_above_the_limits_are_refused_with_what_is_allowed() {
        let l = RenderLimits::server();
        let ask = |width, height, samples| {
            check(&Render3d { shot: Shot::Active, width, height, samples, time: 0.0, built: None, grade: Default::default(), automatic: false }, &l)
        };
        assert_eq!(ask(960, 540, 64), Ok(()));
        assert!(ask(4000, 100, 1).unwrap_err().contains("2048"));
        assert!(ask(2048, 2048, 1).unwrap_err().contains("2.1 million"));
        assert!(ask(64, 64, 257).unwrap_err().contains("at most 256"));
    }

    #[test]
    fn an_upright_picture_is_the_middle_of_the_view() {
        let own = SceneCamera { handle: bidcad_engine::doc::Handle(7), ..bidcad_raytrace::exterior_camera(&Scene::default(), 1.0) };
        let whole = Scene { cameras: vec![own.clone()], ..Scene::default() };
        let of = |scene: &Scene, width, height| {
            let what =
                Render3d { shot: Shot::Active, width, height, samples: 1, time: 0.0, grade: Default::default(), automatic: false, built: None };
            camera(scene, &what).unwrap()
        };
        assert_eq!(of(&whole, 1920, 1080), own, "lying pictures are as they were");
        let up = of(&whole, 1080, 1920);
        let tall = |c: &SceneCamera, shape: f64| (c.fov / 2.0).tan() / shape;
        assert!((tall(&up, 9.0 / 16.0) - tall(&own, SAVED_SHAPE)).abs() < 1e-9, "as tall as the view at 4:3");
        // Without a camera the picture is taken from where all of the building is in it.
        assert_eq!(of(&Scene::default(), 1080, 1920), bidcad_raytrace::exterior_camera(&Scene::default(), 9.0 / 16.0));
    }

    #[test]
    fn an_inner_watch_keeps_what_the_outer_one_gave() {
        let stop = Arc::new(AtomicBool::new(true));
        watched(RenderWatch { cancel: Some(stop), ..Default::default() }, || {
            watched(RenderWatch { progress: Some(Arc::new(|_| {})), ..Default::default() }, || {
                WATCH.with(|w| assert!(w.borrow().cancel.is_some() && w.borrow().progress.is_some()));
            });
            WATCH.with(|w| assert!(w.borrow().progress.is_none()));
        });
        WATCH.with(|w| assert!(w.borrow().cancel.is_none()));
    }
}
