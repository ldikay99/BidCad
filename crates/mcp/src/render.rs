//! The renderer behind `render3d`, shared by every host of this crate: the drawing becomes a
//! scene, the path tracer draws it and the picture comes back as PNG bytes.
//!
//! The engine does not trace light itself; it calls the hook installed here ([`install`]). Each
//! host chooses its [`RenderLimits`]: a request above them is refused with a message that says
//! what is allowed. A render runs on the calling thread (and its own worker threads) until it is
//! done, so an async host must call it from a blocking task. It stops when its
//! [`RenderWatch::cancel`] flag is set or when it takes longer than the limit.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use bidcad_engine::cmd::{Render3d, Shot, set_render3d};
use bidcad_engine::doc::{Category3d, Drawing};
use bidcad_engine::geom::{Mat4, Vec3};
use bidcad_scene::{Scene, SceneMesh};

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
            max_side: 8192,
            max_pixels: 40_000_000,
            max_samples: 4096,
            max_time: Duration::from_secs(6 * 3600),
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

/// Lets the caller of a command that renders stop it and follow it.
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

/// Run `f` with renders made on this thread watched by `watch`. Fields `watch` leaves empty keep
/// those of an outer watch.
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
    WATCH.with(|c| *c.borrow_mut() = inner);
    let _restore = Restore(Some(outer));
    f()
}

/// The report of the last render on this thread, once.
pub fn take_report() -> Option<RenderReport> {
    REPORT.with(|r| r.borrow_mut().take())
}

/// Refuse what costs more than the host allows.
fn check(what: &Render3d, l: &RenderLimits) -> Result<(), String> {
    if what.width.max(what.height) > l.max_side || u64::from(what.width) * u64::from(what.height) > l.max_pixels {
        return Err(format!(
            "A picture of {} x {} is too large here: at most {} pixels on a side and {:.1} million pixels in all.",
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

/// Height above which a plant is a tree rather than something that stands in a room, metres.
const TREE_HEIGHT: f64 = 2.0;

/// The scene a place to stand in a room is looked for in: without terrain, vehicles and trees,
/// whose foliage would pass for a ceiling and put the camera in the garden.
fn without_outdoors(scene: &Scene) -> Scene {
    let tall = |mesh: &SceneMesh, transform: &Mat4| {
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &mesh.positions {
            let [x, y, z] = p.map(f64::from);
            let z = transform.apply(Vec3::new(x, y, z)).z;
            (low, high) = (low.min(z), high.max(z));
        }
        high - low > TREE_HEIGHT
    };
    let mut indoors = scene.clone();
    indoors.nodes.retain(|n| match n.category {
        Category3d::Site | Category3d::Vehicle => false,
        Category3d::Vegetation => scene.meshes.get(n.mesh as usize).is_some_and(|m| !tall(m, &n.transform)),
        _ => true,
    });
    indoors
}

/// The hook of `render3d`.
fn render(d: &Drawing, what: &Render3d) -> Result<Vec<u8>, String> {
    let limits = limits();
    check(what, &limits)?;
    let start = Instant::now();
    let watch = WATCH.with(|c| c.borrow().clone());
    let scene = bidcad_scene::build(d, &bidcad_scene::BuildOptions::default());
    if scene.nodes.is_empty() {
        return Err("There is nothing to see: no visible 3D object could be built.".into());
    }
    let aspect = f64::from(what.width) / f64::from(what.height.max(1));
    let camera = match &what.shot {
        Shot::Active => bidcad_raytrace::active_camera(&scene, aspect),
        Shot::Exterior => bidcad_raytrace::exterior_camera(&scene, aspect),
        Shot::Interior => bidcad_raytrace::interior_camera(&without_outdoors(&scene))
            .ok_or("There is no roofed room to stand in: give the building a ceiling or a roof, or use the view exterior or a camera.")?,
        Shot::Camera(c) => c.clone(),
    };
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
    let image = bidcad_raytrace::render(Arc::new(scene), options, &progress).map_err(|e| match e {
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
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_above_the_limits_are_refused_with_what_is_allowed() {
        let l = RenderLimits::server();
        let ask = |width, height, samples| check(&Render3d { shot: Shot::Active, width, height, samples }, &l);
        assert_eq!(ask(960, 540, 64), Ok(()));
        assert!(ask(4000, 100, 1).unwrap_err().contains("2048"));
        assert!(ask(2048, 2048, 1).unwrap_err().contains("2.1 million"));
        assert!(ask(64, 64, 257).unwrap_err().contains("at most 256"));
    }

    #[test]
    fn trees_are_not_taken_for_a_ceiling() {
        let mut s = bidcad_engine::Session::new();
        s.execute("new", &serde_json::json!({"metric": true})).unwrap();
        let document = serde_json::json!({"units": "m", "furniture": [
            {"id": "tree", "component": "tree", "center": [1, 1]},
            {"id": "pot", "component": "plant.indoor", "center": [3, 1]},
            {"id": "sofa", "component": "sofa", "center": [5, 1]}
        ]});
        let r = s.execute("model3d.apply", &serde_json::json!({"document": document})).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        let scene = bidcad_scene::build(s.doc().unwrap(), &bidcad_scene::BuildOptions::default());
        let indoors = without_outdoors(&scene);
        let count = |scene: &Scene, c: Category3d| scene.nodes.iter().filter(|n| n.category == c).count();
        assert!(count(&indoors, Category3d::Vegetation) < count(&scene, Category3d::Vegetation));
        assert!(count(&indoors, Category3d::Vegetation) > 0, "the plant of the room stays");
        assert_eq!(count(&indoors, Category3d::Furniture), count(&scene, Category3d::Furniture));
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
