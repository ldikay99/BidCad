//! What the worker tells the main thread before and during work that takes long.
//!
//! The worker has one thread: while it reads a file or evaluates a scene it answers nothing. A
//! message posted before such work starts reaches the page at once, so it can say what is going on
//! while the worker is busy. Nothing is posted for the rest of the time.
//!
//! A command that takes long says how far it is on the way ([`work`]). The page can stop it then, though the worker
//! reads no messages: it writes the number of the work into memory that both see ([`Progress::stopped_by`]).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use bidcad_engine::geom::work;
use bidcad_protocol::{Loading, LoadingStage, PointerKind, Request, map};

/// Least time between two messages about how far the same work is, which may come with every frame, ms.
const EVERY_MS: f64 = 100.0;
/// The whole of a command's work, when it says how much of it is done.
const WHOLE: u32 = 100;

/// Who hears of it: the worker posts a message, tests keep a list.
pub(crate) type Sink = Box<dyn Fn(Option<Loading>)>;
/// The number in the memory shared with the page.
pub(crate) type Flag = Box<dyn Fn() -> u32>;

#[derive(Default)]
pub(crate) struct Progress {
    told: Rc<Told>,
}

/// Shared with the work that is under way.
#[derive(Default)]
struct Told {
    sink: RefCell<Option<Sink>>,
    /// The page writes the number of the work into it that it wants to end; none where threads share no memory.
    flag: RefCell<Option<Flag>>,
    now: Cell<Option<Loading>>,
    at: Cell<f64>,
    /// The number of the last work that could be stopped: an answer to an old one stops nothing.
    turn: Cell<u32>,
}

impl Told {
    fn say(&self, new: Loading) {
        let now = self.now.get();
        if now == Some(new) {
            return;
        }
        let clock = crate::render::now();
        let same = now.is_some_and(|n| (n.stage, n.total, n.stop) == (new.stage, new.total, new.stop));
        if same && clock > 0.0 && clock - self.at.get() < EVERY_MS {
            return;
        }
        self.now.set(Some(new));
        self.at.set(clock);
        self.tell(Some(new));
    }

    fn tell(&self, what: Option<Loading>) {
        if let Some(f) = self.sink.borrow().as_ref() {
            f(what);
        }
    }
}

impl Progress {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn listen(&self, sink: Sink) {
        self.told.sink.replace(Some(sink));
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn stopped_by(&self, flag: Flag) {
        self.told.flag.replace(Some(flag));
    }

    /// `done` of `total` parts of the work are ready; `total` 0: nobody knows how many there are.
    pub fn say(&self, stage: LoadingStage, done: usize, total: usize) {
        self.told.say(Loading { stage, done: map::to_u32(done), total: map::to_u32(total), stop: None });
    }

    /// Hears how far the commands of a request are and asks the page whether to go on. Nothing is told before one that
    /// takes long says how far it is.
    pub fn watch(&self, stage: Option<LoadingStage>) -> work::Tell {
        let told = Rc::clone(&self.told);
        let turn = told.turn.get().wrapping_add(1).max(1);
        told.turn.set(turn);
        Rc::new(move |share| {
            let flag = told.flag.borrow().as_ref().map(|read| read());
            let done = (share * f64::from(WHOLE)) as u32;
            told.say(Loading { stage: stage.unwrap_or(LoadingStage::Working), done, total: WHOLE, stop: flag.map(|_| turn) });
            flag == Some(turn)
        })
    }

    /// Nothing is on its way any more.
    pub fn done(&self) {
        if self.told.now.take().is_some() {
            self.told.tell(None);
        }
    }

    pub fn stage(&self) -> Option<LoadingStage> {
        self.told.now.get().map(|n| n.stage)
    }

    /// Whether the frames of the 3D view bring it to an end, not an answer.
    pub fn in_frames(&self) -> bool {
        use LoadingStage as L;
        matches!(self.stage(), Some(L::Scene | L::Plants | L::Details))
    }
}

/// The commands that look for the ways and places of a camera.
const FILMING: [&str; 6] =
    ["model3d.tour.shot", "model3d.tour.film", "model3d.tour.build", "model3d.tour.flight", "model3d.tour.orbit", "model3d.tour.rooms"];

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
            id if FILMING.contains(&id) => Some(LoadingStage::Filming),
            _ => None,
        },
        Request::CmdInput(_) if running == Some("import3d") => Some(LoadingStage::Importing),
        // Its last answer starts the search, and the others are answered before anybody reads of it.
        Request::CmdInput(_) if running.is_some_and(|id| FILMING.contains(&id)) => Some(LoadingStage::Filming),
        Request::InputPointer(e) if running == Some("import3d") && e.button == 0 && matches!(e.kind, PointerKind::Down | PointerKind::Up) => {
            Some(LoadingStage::Importing)
        }
        _ => None,
    }
}
