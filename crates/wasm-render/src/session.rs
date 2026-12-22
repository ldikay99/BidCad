//! One render in one worker, without anything of the browser.

use std::sync::Arc;

use bidcad_raytrace::{Error, Exposure, Film, Options, Renderer, Tile, TileSamples, exterior_camera, interior_camera, scene_from_bytes};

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
}

impl Default for Settings {
    fn default() -> Self {
        Settings { width: 0, height: 0, samples: 0, seed: 1, view: View::Active, fixed_exposure: false }
    }
}

pub struct Session {
    renderer: Renderer,
    /// Made when the first tile is merged: workers that only render do not need it.
    film: Option<Film>,
}

impl Session {
    pub fn new(scene: &[u8], s: &Settings) -> Result<Session, Error> {
        let scene = scene_from_bytes(scene)?;
        let mut o = Options::from_scene(&scene);
        let or = |value: u32, own: u32| if value == 0 { own } else { value };
        (o.width, o.height, o.samples, o.seed) = (or(s.width, o.width), or(s.height, o.height), or(s.samples, o.samples), s.seed);
        o.exposure = if s.fixed_exposure { Exposure::Fixed } else { Exposure::Automatic };
        o.camera = match s.view {
            View::Active => None,
            View::Exterior => Some(exterior_camera(&scene, f64::from(o.width) / f64::from(o.height.max(1)))),
            View::Interior => interior_camera(&scene),
        };
        Ok(Session { renderer: Renderer::new(Arc::new(scene), o)?, film: None })
    }

    pub fn width(&self) -> u32 {
        self.renderer.options().width
    }

    pub fn height(&self) -> u32 {
        self.renderer.options().height
    }

    /// The whole render as a flat list of x, y, width, height, first sample, end sample.
    pub fn jobs(&self) -> Vec<u32> {
        self.renderer.jobs().into_iter().flat_map(|j| [j.tile.x, j.tile.y, j.tile.width, j.tile.height, j.samples.start, j.samples.end]).collect()
    }

    pub fn render_tile(&self, tile: Tile, first: u32, end: u32) -> Result<Vec<u8>, Error> {
        Ok(self.renderer.render_tile(tile, first..end)?.to_bytes())
    }

    pub fn merge(&mut self, part: &[u8]) -> Result<(), Error> {
        let part = TileSamples::from_bytes(part)?;
        let film = match &mut self.film {
            Some(f) => f,
            None => self.film.insert(Film::new(self.width(), self.height())?),
        };
        film.merge(&part)
    }

    /// Samples that every pixel has so far.
    pub fn samples(&self) -> u32 {
        self.film.as_ref().map_or(0, Film::samples)
    }

    /// The picture so far as RGBA bytes.
    pub fn image(&self, denoise: bool) -> Result<Vec<u8>, Error> {
        match &self.film {
            Some(f) => Ok(self.renderer.develop(f, denoise)?.rgba),
            None => Ok([0, 0, 0, 255].repeat(self.width() as usize * self.height() as usize)),
        }
    }

    /// Forget what was merged, to start over with the same scene.
    pub fn clear(&mut self) {
        self.film = None;
    }
}
