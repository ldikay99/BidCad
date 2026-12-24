//! An open PDF file.

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use hayro::hayro_interpret::{Context, InterpreterCache, InterpreterSettings, interpret_page};
use hayro::kurbo::{Affine, Rect};
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};
use hayro_syntax::object::{Number, ObjectIdentifier};
use hayro_syntax::page::Page;
use hayro_syntax::{DecryptionError, LoadPdfError, Pdf};

use crate::ink::{Collector, Ink};
use crate::weigh::{Scales, Weight, lists_fit, weigh};
use crate::{PdfError, PdfProblemCode, PdfProgress, PdfSheet, PdfSheetKind, PdfSheets, PdfStage, Result, about, catalog, text};
use crate::{PdfImportOptions, PdfPart, convert, plan::Plan};

/// What is read at most.
pub mod limits {
    /// Bytes of a file: 512 MB, and half of it in the browser, where memory is short.
    pub const FILE: usize = if cfg!(target_arch = "wasm32") { 256 << 20 } else { 512 << 20 };
    /// Sheets that are listed.
    pub const SHEETS: usize = 2_000;
    /// Instructions of one sheet, repeated ones counted every time.
    pub const OPERATORS: u64 = 30_000_000;
    /// Bytes that the content of one sheet, or one picture, unpacks to.
    pub const UNPACKED: u64 = 512 << 20;
    /// Less than this is never a danger.
    pub const HARMLESS: u64 = 16 << 20;
    /// Pixels of one picture: a sheet of 36 x 48 inches scanned at 400 dots an inch.
    pub const PIXELS: u64 = 300_000_000;
    /// Forms inside forms.
    pub const NESTING: usize = 24;
    pub const GLYPHS: usize = 1_024;
    /// Points of lines and letters kept of one sheet.
    pub const PIECES: usize = 8_000_000;
    pub const LAYERS: usize = 2_000;
    /// Letters of a name.
    pub const NAME: usize = 200;
    /// Pixels along the longer side of a small picture.
    pub const PICTURE_SIDE: u32 = 4_096;
    /// Points of a sheet's side: 14 400 is what the format allows, much more is a mistake.
    pub const SIDE: f64 = 1.0e6;
}

/// A picture of a sheet: four bytes a pixel, red, green, blue and full cover, on white.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// An open PDF file. It keeps the bytes; sheets are read when they are asked for.
pub struct Document {
    pdf: Pdf,
    labels: OnceLock<Vec<Option<String>>>,
    bookmarks: OnceLock<HashMap<ObjectIdentifier, String>>,
    scales: RefCell<Scales>,
}

/// Hears how far it is; `false` stops.
pub type Watch<'a> = &'a mut dyn FnMut(PdfProgress) -> bool;

/// A fault of the reader fails what was asked for and nothing else. In the browser a fault ends the module, which
/// is why it runs in a worker of its own.
fn guarded<T>(f: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(f)).ok()
}

impl Document {
    /// Open a file. `password`: of a protected one.
    pub fn open(bytes: Vec<u8>, password: Option<&str>) -> Result<Document> {
        let mb = |n: usize| n.div_ceil(1 << 20);
        if bytes.len() > limits::FILE {
            return Err(PdfError::TooLarge(mb(bytes.len()), mb(limits::FILE)));
        }
        // The mark can stand after a little rubbish.
        if !bytes.get(..bytes.len().min(2048)).unwrap_or_default().windows(5).any(|w| w == b"%PDF-") {
            return Err(PdfError::NotPdf);
        }
        if !lists_fit(&bytes) {
            return Err(PdfError::Damaged);
        }
        let pdf = guarded(|| Pdf::new_with_password(bytes, password.unwrap_or_default())).ok_or(PdfError::Damaged)?.map_err(|e| match e {
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) if password.is_some_and(|p| !p.is_empty()) => PdfError::WrongPassword,
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) => PdfError::Password,
            LoadPdfError::Decryption(_) => PdfError::Protection,
            LoadPdfError::Invalid => PdfError::Damaged,
        })?;
        let d = Document { pdf, labels: OnceLock::new(), bookmarks: OnceLock::new(), scales: RefCell::default() };
        if d.count() == 0 { Err(PdfError::Damaged) } else { Ok(d) }
    }

    /// Sheets in the file.
    pub fn count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// The title the file gives itself.
    pub fn title(&self) -> Option<String> {
        self.pdf.metadata().title.as_deref().map(catalog::text).filter(|t| !t.is_empty())
    }

    /// Its layers, in its own order.
    pub fn layers(&self) -> Vec<String> {
        guarded(|| catalog::layers(&self.pdf)).unwrap_or_default()
    }

    /// The list without its sheets.
    pub fn summary(&self) -> PdfSheets {
        PdfSheets { title: self.title(), count: u32::try_from(self.count()).unwrap_or(u32::MAX), sheets: Vec::new(), layers: self.layers() }
    }

    /// All sheets (at most [`limits::SHEETS`]), described. A sheet that cannot be read says so in its `problem`.
    pub fn sheets(&self, watch: Watch<'_>) -> Result<PdfSheets> {
        let mut out = self.summary();
        let of = out.count.min(limits::SHEETS as u32);
        for sheet in 1..=of {
            let mut at = PdfProgress { stage: PdfStage::Looking, sheet, done: sheet - 1, of, fraction: 0.0 };
            if !watch(at) {
                return Err(PdfError::Stopped);
            }
            out.sheets.push(self.sheet(sheet, &mut |fraction| {
                at.fraction = fraction;
                watch(at)
            })?);
        }
        Ok(out)
    }

    /// One sheet, described.
    pub fn sheet(&self, sheet: u32, go_on: &mut dyn FnMut(f64) -> bool) -> Result<PdfSheet> {
        let page = self.page(sheet)?;
        let label = self.label(sheet);
        match self.ink(sheet, false, go_on) {
            Ok(ink) => Ok(about::describe(&ink, &text::lines(&ink), sheet, label, self.bookmark(page))),
            Err(PdfError::Stopped) => Err(PdfError::Stopped),
            Err(e) => {
                let (w, h) = size(page);
                let why = match e {
                    PdfError::Sheet { why, .. } => format!("It cannot be read: {why}."),
                    e => e.to_string(),
                };
                let label = label.map_or_else(|| sheet.to_string(), str::to_string);
                let paper = crate::scale::paper(w / 72.0, h / 72.0).map(str::to_string);
                Ok(PdfSheet {
                    sheet,
                    label,
                    width: w / 72.0,
                    height: h / 72.0,
                    paper,
                    kind: PdfSheetKind::Empty,
                    problem: Some(why),
                    problem_code: Some(PdfProblemCode::Unreadable),
                    ..PdfSheet::default()
                })
            }
        }
    }

    /// A small picture of a sheet, its longer side `side` pixels.
    pub fn picture(&self, sheet: u32, side: u32) -> Result<Pixels> {
        let page = self.page(sheet)?;
        self.weigh(sheet, page)?;
        let side = f64::from(side.clamp(16, limits::PICTURE_SIDE));
        let (w, h) = (f64::from(page.render_dimensions().0), f64::from(page.render_dimensions().1));
        let k = side / w.max(h).max(1.0);
        let px = |v: f64| (v * k).round().clamp(1.0, side) as u16;
        let (pw, ph) = (px(w), px(h));
        let t =
            Affine::scale_non_uniform(f64::from(pw) / w.max(1.0), f64::from(ph) / h.max(1.0)) * Affine::new(page.initial_transform(true).as_coeffs());
        let pixels = guarded(|| {
            let mut ctx = RenderContext::new(pw, ph);
            render_into(page, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &mut ctx, t);
            ctx.flush();
            let mut out = Pixmap::new(pw, ph);
            let white = hayro::vello_cpu::color::palette::css::WHITE;
            ctx.render_with(&mut out, &mut Resources::default(), RasterizerSettings { target_init: TargetInit::Clear(white), ..Default::default() });
            // White paper lies under all of it, so every pixel is covered.
            out.data().iter().flat_map(|p| [p.r, p.g, p.b, 255]).collect::<Vec<u8>>()
        })
        .ok_or_else(|| fault(sheet))?;
        Ok(Pixels { width: u32::from(pw), height: u32::from(ph), rgba: pixels })
    }

    /// What the file calls the sheet.
    fn label(&self, sheet: u32) -> Option<&str> {
        let all = self.labels.get_or_init(|| guarded(|| catalog::labels(&self.pdf, self.count())).unwrap_or_default());
        all.get((sheet as usize).checked_sub(1)?).and_then(Option::as_deref)
    }

    /// The bookmark that leads to it.
    fn bookmark(&self, page: &Page<'_>) -> Option<&str> {
        let all = self.bookmarks.get_or_init(|| guarded(|| catalog::bookmarks(&self.pdf)).unwrap_or_default());
        page.raw().obj_id().and_then(|i| all.get(&i)).map(String::as_str)
    }

    pub(crate) fn page(&self, sheet: u32) -> Result<&Page<'_>> {
        let i = (sheet as usize).checked_sub(1);
        i.and_then(|i| self.pdf.pages().get(i)).ok_or_else(|| PdfError::NoSheet { sheet, count: self.count() })
    }

    fn weigh(&self, sheet: u32, page: &Page<'_>) -> Result<Weight> {
        let (w, h) = page.render_dimensions();
        if !(f64::from(w) <= limits::SIDE && f64::from(h) <= limits::SIDE) {
            return Err(PdfError::Sheet { sheet, why: "its paper is larger than any paper".into() });
        }
        let Ok(mut scales) = self.scales.try_borrow_mut() else { return Ok(Weight::default()) };
        guarded(|| weigh(page, &mut scales)).ok_or_else(|| fault(sheet))?.map_err(|why| PdfError::Sheet { sheet, why })
    }

    /// Everything a sheet draws, the pixels of its pictures when `pixels`. `go_on` hears the share that is done.
    pub(crate) fn ink(&self, sheet: u32, pixels: bool, go_on: &mut dyn FnMut(f64) -> bool) -> Result<Ink> {
        let page = self.page(sheet)?;
        let weight = self.weigh(sheet, page)?;
        let (w, h) = (f64::from(page.render_dimensions().0), f64::from(page.render_dimensions().1));
        // Points from the lower left corner, up.
        let down = Affine::new(page.initial_transform(true).as_coeffs());
        let k = user_unit(page);
        let t = Affine::new([k, 0.0, 0.0, -k, 0.0, h * k]) * down;
        let whole = weight.operators.max(1) as f64;
        let mut ask = |n: usize| go_on((n as f64 / whole).min(1.0));
        let mut collector = Collector::new(w * k, h * k, &mut ask);
        collector.keep_pixels = pixels;
        guarded(|| {
            let cache = InterpreterCache::new();
            let mut state = Context::new(t, Rect::new(0.0, 0.0, w * k, h * k), &cache, page.xref(), InterpreterSettings::default());
            interpret_page(page, &mut state, &mut collector);
        })
        .ok_or_else(|| fault(sheet))?;
        if collector.ink.stopped { Err(PdfError::Stopped) } else { Ok(collector.ink) }
    }
}

impl Document {
    /// Sheets as plans, one after the other. Those that cannot be read fail all of them.
    pub fn convert(&self, options: &PdfImportOptions, watch: Watch<'_>) -> Result<Vec<Plan>> {
        let of = u32::try_from(options.sheets.len()).unwrap_or(u32::MAX);
        let mut out = Vec::new();
        for (done, sheet) in options.sheets.iter().enumerate() {
            let mut at = PdfProgress { stage: PdfStage::Converting, sheet: *sheet, done: done as u32, of, fraction: 0.0 };
            if !watch(at) {
                return Err(PdfError::Stopped);
            }
            out.push(self.plan(*sheet, options, &mut |fraction| {
                at.fraction = fraction;
                watch(at)
            })?);
        }
        Ok(out)
    }

    /// One sheet as a plan.
    pub fn plan(&self, sheet: u32, options: &PdfImportOptions, go_on: &mut dyn FnMut(f64) -> bool) -> Result<Plan> {
        let page = self.page(sheet)?;
        let mut ink = self.ink(sheet, !options.leave_out.contains(&PdfPart::Pictures), &mut |f| go_on(0.4 * f))?;
        guarded(|| {
            let texts = text::lines(&ink);
            let names = about::named(ink.size, &texts, self.label(sheet), self.bookmark(page));
            convert::convert(&mut ink, texts, sheet, names, options, &mut |f| go_on(0.4 + 0.6 * f))
        })
        .ok_or_else(|| fault(sheet))?
        .ok_or(PdfError::Stopped)
    }
}

fn fault(sheet: u32) -> PdfError {
    PdfError::Sheet { sheet, why: "something in it is damaged".into() }
}

/// Points of paper in one unit of the sheet: more than 1 on sheets larger than the format once allowed.
fn user_unit(page: &Page<'_>) -> f64 {
    page.raw().get::<Number>("UserUnit").map(|n| n.as_f64()).filter(|k| (0.01..=1000.0).contains(k)).unwrap_or(1.0)
}

/// Width and height, points.
fn size(page: &Page<'_>) -> (f64, f64) {
    let (w, h) = page.render_dimensions();
    let k = user_unit(page);
    (f64::from(w) * k, f64::from(h) * k)
}
