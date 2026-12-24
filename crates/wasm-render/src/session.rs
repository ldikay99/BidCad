//! One render in its workers, without anything of the browser.

use bidcad_doc::Grade3d;
use bidcad_raytrace::{
    Conductor, Developer, Error, Exposure, Options, Part, Renderer, Round, Source, Task, exterior_camera, interior_camera, scene_from_bytes,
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
}

impl Default for Settings {
    fn default() -> Self {
        Settings { width: 0, height: 0, samples: 0, seed: 1, view: View::Active, fixed_exposure: false, denoise: true }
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
}

impl Picture {
    pub fn open(prepared: &mut dyn Source, s: &Settings) -> Result<Picture, Error> {
        let conductor = Conductor::new(Developer::open(prepared, s.options())?)?;
        Ok(Picture { conductor, round: Round::default() })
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

    /// A task of the round, to send to any worker. Those of the last round are large: take one when a
    /// worker is free.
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
