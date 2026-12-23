//! What the worker tells the main thread before and during work that takes long.
//!
//! The worker has one thread: while it reads a file or evaluates a scene it answers nothing. A
//! message posted before such work starts reaches the page at once, so it can say what is going on
//! while the worker is busy. Nothing is posted for the rest of the time.

use bidcad_protocol::{Loading, LoadingStage, PointerKind, Request, map};

/// Least time between two messages about how far the 3D view is, which may come with every frame, ms.
const EVERY_MS: f64 = 100.0;

/// Who hears of it: the worker posts a message, tests keep a list.
pub(crate) type Sink = Box<dyn Fn(Option<Loading>)>;

#[derive(Default)]
pub(crate) struct Progress {
    pub sink: Option<Sink>,
    now: Option<Loading>,
    at: f64,
}

impl Progress {
    /// `done` of `total` parts of the work are ready; `total` 0: nobody knows how many there are.
    pub fn say(&mut self, stage: LoadingStage, done: usize, total: usize) {
        let new = Loading { stage, done: map::to_u32(done), total: map::to_u32(total) };
        let clock = crate::render::now();
        let same = self.in_frames() && self.now.is_some_and(|n| n.stage == stage && n.total == new.total);
        if self.now == Some(new) || (same && clock > 0.0 && clock - self.at < EVERY_MS) {
            return;
        }
        (self.now, self.at) = (Some(new), clock);
        if let Some(f) = &self.sink {
            f(self.now);
        }
    }

    /// Nothing is on its way any more.
    pub fn done(&mut self) {
        if self.now.take().is_some()
            && let Some(f) = &self.sink
        {
            f(None);
        }
    }

    pub fn stage(&self) -> Option<LoadingStage> {
        self.now.map(|n| n.stage)
    }

    /// Whether the frames of the 3D view bring it to an end, not an answer.
    pub fn in_frames(&self) -> bool {
        use LoadingStage as L;
        matches!(self.stage(), Some(L::Scene | L::Plants | L::Details))
    }
}

/// The work a request starts, when it is of the kind that may take long. `running`: the command
/// that waits for an answer; the file it imports is read when named, and again when placed.
pub(crate) fn stage_of(request: &Request, running: Option<&str>) -> Option<LoadingStage> {
    match request {
        Request::DocOpen(_) => Some(LoadingStage::Reading),
        Request::DocSave(_) => Some(LoadingStage::Saving),
        Request::CmdExecute(q) => match q.id.as_str() {
            "model3d.fromplan" if q.params.get("preview").and_then(serde_json::Value::as_bool) != Some(true) => Some(LoadingStage::FromPlan),
            "import3d" => Some(LoadingStage::Importing),
            "export3d" => Some(LoadingStage::Exporting),
            "model3d.tour.shot" | "model3d.tour.film" => Some(LoadingStage::Filming),
            _ => None,
        },
        Request::CmdInput(_) if running == Some("import3d") => Some(LoadingStage::Importing),
        // Its last answer starts the search, and the others are answered before anybody reads of it.
        Request::CmdInput(_) if matches!(running, Some("model3d.tour.shot" | "model3d.tour.film")) => Some(LoadingStage::Filming),
        Request::InputPointer(e) if running == Some("import3d") && e.button == 0 && matches!(e.kind, PointerKind::Down | PointerKind::Up) => {
            Some(LoadingStage::Importing)
        }
        _ => None,
    }
}
