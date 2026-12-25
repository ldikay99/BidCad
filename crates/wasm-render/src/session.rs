//! One render in its workers, without anything of the browser.

use bidcad_doc::Grade3d;
use bidcad_raytrace::{
    Conductor, Developer, Error, Exposure, Options, Part, Renderer, Round, Source, Strips, Task, exterior_camera, interior_camera, scene_from_bytes,
};

/// Which camera to look through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// The scene's active camera, or an outside view when it has none.
    #[default]
    Active,
    Exterior,
    /// The longest view inside a room; the active camera when there is no room.
    Interior,
}

/// What to render; 0 for a size or number of samples takes the scene's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub seed: u32,
    pub view: View,
    pub fixed_exposure: bool,
    /// The finished picture will be denoised, so that fewer samples are enough.
    pub denoise: bool,
    /// Rows of the picture that are held at once, about; 0: all of them.
    pub held: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { width: 0, height: 0, samples: 0, seed: 1, view: View::Active, fixed_exposure: false, denoise: true, held: 0 }
    }
}

impl Settings {
    fn options(&self) -> Options {
        Options {
            width: self.width,
            height: self.height,
            samples: self.samples,
            seed: self.seed,
            exposure: if self.fixed_exposure { Exposure::Fixed } else { Exposure::Automatic },
            denoise: self.denoise,
            ..Options::default()
        }
    }
}

/// A scene made ready for the workers of one render.
pub struct Prepared {
    renderer: Renderer,
    /// Those asked for, with the scene's own where there were none: the workers need the same.
    pub settings: Settings,
}

impl Prepared {
    /// `scene` as the engine sends it. `done` hears the finished share now and then, 0 to 1.
    pub fn new(scene: Vec<u8>, s: &Settings, done: &mut dyn FnMut(f32)) -> Result<Prepared, Error> {
        let parsed = scene_from_bytes(&scene)?;
        drop(scene);
        let own = &parsed.settings;
        let or = |value: u32, own: u32| if value == 0 { own } else { value };
        let settings = Settings { width: or(s.width, own.width), height: or(s.height, own.height), samples: or(s.samples, own.samples), ..*s };
        let mut o = settings.options();
        o.camera = match s.view {
            View::Active => None,
            View::Exterior => Some(exterior_camera(&parsed, f64::from(o.width) / f64::from(o.height.max(1)))),
            View::Interior => interior_camera(&parsed).map(|mut c| {
                c.narrow(f64::from(o.width) / f64::from(o.height.max(1)), bidcad_scene::SAVED_SHAPE);
                c
            }),
        };
        Ok(Prepared { renderer: Renderer::prepare(&parsed, o, done)?, settings })
    }

    /// All of it, piece by piece.
    pub fn write(&self, out: &mut dyn FnMut(&[u8])) {
        self.renderer.write(out);
    }

    /// Bytes that `write` gives.
    pub fn len(&self) -> usize {
        let mut n = 0;
        self.write(&mut |b| n += b.len());
        n
    }

    pub fn is_empty(&self) -> bool {
        false
    }
}

/// A worker that traces, while there is something to trace.
pub struct Tracer(Option<Renderer>);

impl Tracer {
    pub fn open(prepared: &mut dyn Source, s: &Settings) -> Result<Tracer, Error> {
        Ok(Tracer(Some(Renderer::open(prepared, s.options())?)))
    }

    /// Take the light that came with a round.
    pub fn remember(&mut self, light: &[u8]) -> Result<(), Error> {
        self.0.as_mut().map_or(Ok(()), |r| r.remember(light))
    }

    /// Nothing will be traced any more, only noise removed: that memory serves better now.
    pub fn forget(&mut self) {
        self.0 = None;
    }

    /// `bytes` is taken, as the last tasks are large.
    pub fn work(&self, bytes: Vec<u8>) -> Result<Vec<u8>, Error> {
        let task = Task::from_bytes(&bytes)?;
        drop(bytes);
        let part = match (task.without_scene(), &self.0) {
            (Ok(part), _) => part,
            (Err(task), Some(r)) => r.work(task)?,
            (Err(_), None) => return Err(Error::Bytes("the scene is forgotten")),
        };
        Ok(part.to_bytes())
    }
}

/// The worker that says what to do and keeps the picture.
pub struct Picture {
    conductor: Conductor,
    round: Round,
    /// With a grade, of a picture made in parts.
    strips: Option<Strips>,
}

impl Picture {
    pub fn open(prepared: &mut dyn Source, s: &Settings) -> Result<Picture, Error> {
        let developer = Developer::open(prepared, s.options())?;
        let conductor = if s.held == 0 { Conductor::new(developer)? } else { Conductor::in_parts(developer, s.held)? };
        Ok(Picture { conductor, round: Round::default(), strips: None })
    }

    pub fn width(&self) -> u32 {
        self.conductor.developer().options().width
    }

    pub fn height(&self) -> u32 {
        self.conductor.developer().options().height
    }

    /// Go on to the next tasks, once all of the last ones are merged. How many: none when the
    /// picture is complete.
    pub fn next_round(&mut self) -> Result<usize, Error> {
        self.round = self.conductor.next_round()?;
        Ok(self.round.tasks.len())
    }

    /// Take no more samples: what is left to do once all tasks given out are merged.
    pub fn last_round(&mut self) -> Result<usize, Error> {
        self.round = self.conductor.last_round()?;
        Ok(self.round.tasks.len())
    }

    /// The round only removes noise.
    pub fn last(&self) -> bool {
        self.round.last
    }

    /// The tasks of the round are large, as those that remove noise are: take one when a worker is free.
    pub fn large(&self) -> bool {
        matches!(self.round.tasks.first(), Some(Task::Clean { .. }))
    }

    /// Rows that have begun or are done, of a picture made in parts; 0 for one in one piece.
    pub fn begun(&self) -> u32 {
        self.conductor.part().map_or(0, |p| p.end)
    }

    /// Rows that are done since this was asked last, 16 bytes a pixel, to be kept outside and given back when all
    /// are ([`Picture::settle`]): each once to `survey` where that is asked for, and then to `rows` and `develop`.
    pub fn finished(&mut self) -> Vec<u8> {
        self.conductor.finished()
    }

    /// The last round is merged: `finished` has the last rows, and all of them can become the picture.
    pub fn settle(&mut self) {
        self.conductor.settle();
    }

    /// Whether `survey` has to see all rows before `develop` does.
    pub fn surveys(&self) -> bool {
        Strips::surveys(self.conductor.developer().grade())
    }

    pub fn survey(&mut self, first: u32, raw: &[u8]) {
        let light = self.conductor.rows(first, raw);
        self.strips().survey(&light);
    }

    fn strips(&mut self) -> &mut Strips {
        let (w, h) = (self.width(), self.height());
        self.strips.get_or_insert_with(|| Strips::new(w, h, false))
    }

    /// The light of rows, as `kept` gives that of a whole picture.
    pub fn rows(&self, first: u32, raw: &[u8]) -> Vec<u8> {
        self.conductor.rows(first, raw)
    }

    /// The next rows of the picture, RGBA. With a grade a few come later, and the last with the last.
    pub fn develop(&mut self, first: u32, raw: &[u8]) -> Vec<u8> {
        if !self.conductor.graded() {
            return self.conductor.plain(first, raw);
        }
        let light = self.conductor.rows(first, raw);
        let grade = self.conductor.developer().grade().clone();
        self.strips().picture(&light, &grade, 0)
    }

    /// A task of the round, to send to any worker.
    pub fn task(&self, i: usize) -> Vec<u8> {
        self.round.tasks.get(i).map(|t| self.conductor.filled(t).to_bytes()).unwrap_or_default()
    }

    /// What part of the whole work it is.
    pub fn share(&self, i: usize) -> f32 {
        self.round.tasks.get(i).map_or(0.0, |t| self.conductor.share(t))
    }

    /// Samples that every pixel has once this task and all before it are merged.
    pub fn brings(&self, i: usize) -> u32 {
        match self.round.tasks.get(i) {
            Some(Task::Samples(j)) => j.samples.end,
            _ => 0,
        }
    }

    /// What every worker has to remember before it begins with the round.
    pub fn light(&mut self) -> Option<Vec<u8>> {
        self.round.light.take()
    }

    pub fn merge(&mut self, part: &[u8]) -> Result<(), Error> {
        self.conductor.merge(Part::from_bytes(part)?)
    }

    pub fn progress(&self) -> f32 {
        self.conductor.progress()
    }

    /// Its light, to be made into pictures with any grade (`Darkroom`): width, height, eight bytes a pixel.
    pub fn kept(&self, denoise: bool) -> (u32, u32, Vec<u8>) {
        let l = self.conductor.light(denoise);
        (l.width, l.height, l.bytes())
    }

    /// What is done with the light of the pictures from now on, as JSON.
    pub fn set_grade(&mut self, json: &str) {
        self.conductor.set_grade(Grade3d::read(json));
    }

    /// The picture so far as width, height and RGBA bytes: at first a small sketch of it.
    pub fn image(&self, denoise: bool) -> (u32, u32, Vec<u8>) {
        let i = self.conductor.image(denoise);
        (i.width, i.height, i.rgba)
    }
}
