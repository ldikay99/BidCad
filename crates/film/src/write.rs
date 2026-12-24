//! Writing the images to a file. An encoder that is installed on the computer is used when there is one:
//! it reaches the video circuits of the graphics card, which take no time from the processor. A program
//! built with the feature `openh264` has one inside for computers without.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread::JoinHandle;

/// The environment variable that says where the installed encoder is; `none`: use none that is installed.
pub const PROGRAM: &str = "BIDCAD_FFMPEG";
/// Bytes kept of what the program complains about.
const MAX_COMPLAINT: u64 = 16 << 10;

#[derive(Clone, Copy, Debug)]
pub struct Format {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Format {
    /// Bytes of an image: its brightness, and a quarter of it for each of two colours.
    pub(crate) fn bytes(self) -> usize {
        self.width as usize * self.height as usize * 3 / 2
    }

    /// Bits a second for encoders that are told no quality: ten million for 1080p at 30.
    pub(crate) fn rate(self) -> u32 {
        let pixels = f64::from(self.width) * f64::from(self.height) * f64::from(self.fps);
        (pixels * 0.16).clamp(400_000.0, 80e6) as u32
    }
}

/// Writes the images of a video, one after the other, to a file. Dropped before its end, everything it
/// began ends at once.
pub trait Encode: Send {
    /// For the person: what writes the file, and why.
    fn name(&self) -> &'static str;
    fn add(&mut self, image: &[u8]) -> Result<(), String>;
    /// The file is complete only after this.
    fn finish(self: Box<Self>) -> Result<(), String>;
}

/// One way to use the installed program.
struct Way {
    /// For the person: what writes the file, and why.
    name: &'static str,
    before: &'static [&'static str],
    filter: &'static str,
    codec: &'static str,
    options: &'static [&'static str],
    /// It keeps no quality by itself: tell it the bits.
    rated: bool,
}

const ON_CARD: &str = "the video circuits of the graphics card (the fastest here)";
const ON_PROCESSOR: &str = "the encoder installed on this computer, on the processor (the graphics card has none that works)";

const WAYS: &[Way] = &[
    Way {
        name: ON_CARD,
        before: &["-vaapi_device", "/dev/dri/renderD128"],
        filter: "format=nv12,hwupload",
        codec: "h264_vaapi",
        options: &["-rc_mode", "CQP", "-qp", "21", "-bf", "0"],
        rated: false,
    },
    Way { name: ON_CARD, before: &[], filter: "", codec: "h264_nvenc", options: &["-rc", "vbr", "-cq", "21", "-b:v", "0"], rated: false },
    Way { name: ON_CARD, before: &[], filter: "", codec: "h264_videotoolbox", options: &["-allow_sw", "0"], rated: true },
    Way { name: ON_CARD, before: &[], filter: "", codec: "h264_qsv", options: &["-global_quality", "21"], rated: false },
    Way { name: ON_CARD, before: &[], filter: "", codec: "h264_amf", options: &["-rc", "cqp", "-qp_i", "20", "-qp_p", "22"], rated: false },
    Way { name: ON_CARD, before: &[], filter: "", codec: "h264_mf", options: &["-hw_encoding", "1"], rated: true },
    Way { name: ON_PROCESSOR, before: &[], filter: "", codec: "libx264", options: &["-preset", "veryfast", "-crf", "19"], rated: false },
    Way { name: ON_PROCESSOR, before: &[], filter: "", codec: "libopenh264", options: &[], rated: true },
];

/// What is missing, and what to do about it.
const MISSING: &str = "videos are written by the program ffmpeg, which is not installed on this computer: install it, or say where it is \
                       in the environment variable BIDCAD_FFMPEG";

fn command(program: &str, way: &Way, f: Format) -> Command {
    let mut c = Command::new(program);
    c.args(["-hide_banner", "-loglevel", "error", "-y"]).args(way.before);
    c.args(["-f", "rawvideo", "-pix_fmt", "nv12", "-s", &format!("{}x{}", f.width, f.height), "-r", &f.fps.to_string(), "-i", "pipe:0"]);
    // The images say what their colours are, so that every player shows them alike.
    let mut filter = "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv".to_owned();
    if way.filter.is_empty() {
        filter.push_str(",format=yuv420p");
    } else {
        filter.push(',');
        filter.push_str(way.filter);
    }
    c.args(["-an", "-vf", &filter, "-c:v", way.codec]).args(way.options);
    c.args(["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-color_range", "tv"]);
    c.args(["-g", &(f.fps * 2).to_string()]);
    if way.rated {
        c.args(["-b:v", &f.rate().to_string()]);
    }
    c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    c
}

/// The installed program with one of its encoders.
struct Program {
    child: Child,
    input: Option<ChildStdin>,
    complaint: Option<JoinHandle<String>>,
    way: &'static Way,
}

impl Program {
    fn start(mut c: Command, way: &'static Way) -> std::io::Result<Program> {
        let mut child = c.spawn()?;
        let input = child.stdin.take();
        let complaint = child.stderr.take().map(|mut e| {
            std::thread::spawn(move || {
                let mut text = Vec::new();
                let _ = e.by_ref().take(MAX_COMPLAINT).read_to_end(&mut text);
                // It never waits for somebody to read the rest.
                let _ = std::io::copy(&mut e, &mut std::io::sink());
                String::from_utf8_lossy(&text).trim().to_owned()
            })
        });
        Ok(Program { child, input, complaint, way })
    }

    fn write(&mut self, image: &[u8]) -> Result<(), String> {
        let Some(i) = &mut self.input else { return Err("the encoder is closed".into()) };
        match i.write_all(image) {
            Ok(()) => Ok(()),
            // Why it closed is more than that it did.
            Err(e) => Err(self.end().err().unwrap_or_else(|| e.to_string())),
        }
    }

    fn end(&mut self) -> Result<(), String> {
        drop(self.input.take());
        let status = self.child.wait().map_err(|e| e.to_string())?;
        let said = self.complaint.take().and_then(|c| c.join().ok()).unwrap_or_default();
        if status.success() {
            return Ok(());
        }
        let why = said.lines().last().unwrap_or_default();
        Err(format!("the encoder installed on this computer stopped: {}", if why.is_empty() { "it does not say why" } else { why }))
    }
}

impl Encode for Program {
    fn name(&self) -> &'static str {
        self.way.name
    }
    fn add(&mut self, image: &[u8]) -> Result<(), String> {
        self.write(image)
    }
    fn finish(mut self: Box<Self>) -> Result<(), String> {
        self.end()
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        if self.input.take().is_some() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

/// Which encoder of the installed program works here with such images, tried with a few of them.
fn way(program: &str, f: Format) -> Option<&'static Way> {
    // Grey: brightness and colours in the middle.
    let image = vec![128_u8; f.bytes()];
    WAYS.iter().find_map(|w| {
        let mut c = command(program, w, f);
        c.args(["-f", "null", "-"]);
        // Without the program there is no way at all: the others fail as fast.
        let mut p = Program::start(c, w).ok()?;
        (0..3).try_for_each(|_| p.write(&image)).and_then(|()| p.end()).is_ok().then_some(w)
    })
}

/// The program that is installed, if one is wanted.
fn program() -> Option<String> {
    match std::env::var(PROGRAM) {
        Ok(p) if p.trim().eq_ignore_ascii_case("none") => None,
        Ok(p) if !p.trim().is_empty() => Some(p),
        _ => Some("ffmpeg".into()),
    }
}

/// Why no video can be written here, known at once: nobody waits for the images of one that has no writer.
pub fn missing() -> Option<String> {
    absent(program().as_deref())
}

fn absent(program: Option<&str>) -> Option<String> {
    if cfg!(feature = "openh264") {
        return None;
    }
    let runs = |p: &str| {
        let mut c = Command::new(p);
        c.arg("-version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        c.status().is_ok_and(|s| s.success())
    };
    (!program.is_some_and(runs)).then(|| MISSING.to_owned())
}

/// The best encoder there is here for such images.
pub fn open(path: &Path, f: Format) -> Result<Box<dyn Encode>, String> {
    open_with(program().as_deref(), path, f)
}

/// The same encoder with no file: to know how long it takes.
pub fn scrap(f: Format) -> Result<Box<dyn Encode>, String> {
    let program = program();
    if let Some(p) = program.as_deref()
        && let Some(w) = way(p, f)
    {
        let mut c = command(p, w, f);
        c.args(["-f", "null", "-"]);
        return Ok(Box::new(Program::start(c, w).map_err(|e| format!("the installed encoder does not start: {e}"))?));
    }
    Ok(Box::new(Nothing))
}

/// Where no program writes the file only the drawing is measured.
struct Nothing;

impl Encode for Nothing {
    fn name(&self) -> &'static str {
        ""
    }
    fn add(&mut self, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<(), String> {
        Ok(())
    }
}

fn open_with(program: Option<&str>, path: &Path, f: Format) -> Result<Box<dyn Encode>, String> {
    if let Some(p) = program
        && let Some(w) = way(p, f)
    {
        let mut c = command(p, w, f);
        // The table of contents first: a page can show the video while it loads.
        c.args(["-movflags", "+faststart", "-f", "mp4"]).arg(path);
        return match Program::start(c, w) {
            Ok(p) => Ok(Box::new(p)),
            Err(e) => Err(format!("the installed encoder does not start: {e}")),
        };
    }
    without_a_program(program, path, f)
}

#[cfg(feature = "openh264")]
fn without_a_program(_: Option<&str>, path: &Path, f: Format) -> Result<Box<dyn Encode>, String> {
    Ok(Box::new(crate::built_in::BuiltIn::open(path, f)?))
}

#[cfg(not(feature = "openh264"))]
fn without_a_program(program: Option<&str>, _: &Path, f: Format) -> Result<Box<dyn Encode>, String> {
    Err(absent(program).unwrap_or_else(|| {
        let (w, h) = (f.width, f.height);
        format!("the ffmpeg installed on this computer has no encoder that makes MP4 videos of {w} x {h} pixels: install a complete one, or choose another size")
    }))
}

#[cfg(test)]
#[path = "write_tests.rs"]
pub(crate) mod tests;
