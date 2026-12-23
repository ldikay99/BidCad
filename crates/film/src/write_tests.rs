use super::*;

pub(crate) const F: Format = Format { width: 160, height: 96, fps: 24 };

pub(crate) struct Scratch(pub std::path::PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!("bidcad-film-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Scratch(d)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An image with a bright bar at `x`.
pub(crate) fn image(x: usize) -> Vec<u8> {
    let mut v = vec![60_u8; F.bytes()];
    for row in v[..160 * 96].as_chunks_mut::<160>().0 {
        row[x..x + 16].fill(200);
    }
    v[160 * 96..].fill(128);
    v
}

/// The body of the box at the end of a path of names.
pub(crate) fn find<'a>(mut b: &'a [u8], path: &[&str]) -> &'a [u8] {
    for name in path {
        loop {
            let size = u32::from_be_bytes(b[..4].try_into().unwrap()) as usize;
            let (head, size) = if size == 1 { (16, u64::from_be_bytes(b[8..16].try_into().unwrap()) as usize) } else { (8, size) };
            if &b[4..8] == name.as_bytes() {
                b = &b[head..size];
                break;
            }
            b = &b[size..];
        }
    }
    b
}

pub(crate) fn number(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

#[test]
fn an_installed_encoder_writes_as_many_images() {
    let Some(w) = way("ffmpeg", F) else { return eprintln!("skipped: no encoder is installed") };
    let dir = Scratch::new("program");
    let path = dir.0.join("a.mp4");
    let mut c = command("ffmpeg", w, F);
    c.args(["-f", "mp4"]).arg(&path);
    let mut p = Box::new(Program::start(c, w).unwrap());
    for i in 0..36 {
        p.add(&image(i * 2)).unwrap();
    }
    p.finish().unwrap();
    let b = std::fs::read(&path).unwrap();
    let mdhd = find(&b, &["moov", "trak", "mdia", "mdhd"]);
    assert_eq!(f64::from(number(mdhd, 16)) / f64::from(number(mdhd, 12)), 1.5, "seconds");
    assert_eq!(number(find(&b, &["moov", "trak", "mdia", "minf", "stbl", "stsz"]), 8), 36);
}

#[test]
fn a_program_that_is_missing_or_fails_is_no_way() {
    assert!(way("bidcad-there-is-no-such-program", F).is_none());
    assert!(way("false", F).is_none());
}

#[test]
fn without_an_encoder_the_refusal_says_what_is_missing() {
    let dir = Scratch::new("missing");
    let path = dir.0.join("a.mp4");
    for program in [None, Some("bidcad-there-is-no-such-program")] {
        if cfg!(feature = "openh264") {
            assert!(absent(program).is_none() && open_with(program, &path, F).is_ok());
            continue;
        }
        for e in [absent(program).unwrap(), open_with(program, &path, F).err().unwrap()] {
            assert!(e.contains("ffmpeg") && e.contains("not installed") && e.contains(PROGRAM), "{e}");
        }
        assert!(!path.exists());
    }
}
