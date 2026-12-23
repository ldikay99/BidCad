//! The encoder inside the program, on the processor: only with the feature `openh264`.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use openh264::OpenH264API;
use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, Profile, RateControlMode, UsageType, VuiConfig};
use openh264::formats::YUVSource;

use crate::mp4::Mp4;
use crate::write::{Encode, Format};

const BUILT_IN: &str = "the encoder built into BidCad, on the processor (no other is installed)";

pub struct BuiltIn {
    encoder: Encoder,
    file: Mp4<BufWriter<File>>,
    format: Format,
    /// The two colours, each in a plane of its own.
    blue: Vec<u8>,
    red: Vec<u8>,
}

/// An image as the encoder takes it.
struct Planes<'a> {
    format: Format,
    bright: &'a [u8],
    blue: &'a [u8],
    red: &'a [u8],
}

impl YUVSource for Planes<'_> {
    fn dimensions(&self) -> (usize, usize) {
        (self.format.width as usize, self.format.height as usize)
    }
    fn strides(&self) -> (usize, usize, usize) {
        let w = self.format.width as usize;
        (w, w / 2, w / 2)
    }
    fn y(&self) -> &[u8] {
        self.bright
    }
    fn u(&self) -> &[u8] {
        self.blue
    }
    fn v(&self) -> &[u8] {
        self.red
    }
}

impl BuiltIn {
    pub fn open(path: &Path, f: Format) -> Result<BuiltIn, String> {
        if f.width.max(f.height) > 3840 || f.width.min(f.height) > 2160 {
            return Err("the built-in encoder makes images of at most 3840 x 2160 pixels: choose a smaller size".into());
        }
        let config = EncoderConfig::new()
            // The only kind of pictures from a camera that its library takes.
            .usage_type(UsageType::CameraVideoRealTime)
            .rate_control_mode(RateControlMode::Quality)
            .bitrate(BitRate::from_bps(f.rate()))
            .max_frame_rate(FrameRate::from_hz(f.fps as f32))
            .intra_frame_period(IntraFramePeriod::from_num_frames(f.fps * 2))
            .skip_frames(false)
            .background_detection(false)
            .profile(Profile::High)
            .vui(VuiConfig::bt709());
        let encoder = Encoder::with_api_config(OpenH264API::from_source(), config).map_err(|e| format!("the encoder does not start: {e}"))?;
        let no = |e: std::io::Error| format!("{} cannot be written: {e}", path.display());
        let file = Mp4::new(BufWriter::new(File::create(path).map_err(no)?), f.width, f.height, f.fps).map_err(no)?;
        Ok(BuiltIn { encoder, file, format: f, blue: Vec::new(), red: Vec::new() })
    }
}

impl Encode for BuiltIn {
    fn name(&self) -> &'static str {
        BUILT_IN
    }

    fn finish(self: Box<Self>) -> Result<(), String> {
        self.file.finish().map(drop).map_err(|e| format!("the file cannot be written: {e}"))
    }

    fn add(&mut self, image: &[u8]) -> Result<(), String> {
        let pixels = self.format.width as usize * self.format.height as usize;
        let (Some(bright), Some(colours), true) = (image.get(..pixels), image.get(pixels..), image.len() == self.format.bytes()) else {
            return Err("an image has the wrong size".into());
        };
        self.blue.clear();
        self.red.clear();
        for [b, r] in colours.as_chunks::<2>().0 {
            self.blue.push(*b);
            self.red.push(*r);
        }
        let planes = Planes { format: self.format, bright, blue: &self.blue, red: &self.red };
        let stream = self.encoder.encode(&planes).map_err(|e| format!("the encoder failed: {e}"))?.to_vec();
        if stream.is_empty() {
            return Err("the encoder gave no image".into());
        }
        self.file.add(&stream).map_err(|e| format!("the file cannot be written: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use openh264::decoder::Decoder;

    use super::*;
    use crate::write::tests::{F, Scratch, find, image, number};

    #[test]
    fn the_built_in_encoder_writes_a_video_that_can_be_read_again() {
        let dir = Scratch::new("built-in");
        let path = dir.0.join("a.mp4");
        let mut w = Box::new(BuiltIn::open(&path, F).unwrap());
        for i in 0..60 {
            w.add(&image(i * 2)).unwrap();
        }
        assert!(w.add(&[0; 7]).is_err(), "an image of another size is refused");
        w.finish().unwrap();
        let b = std::fs::read(&path).unwrap();
        let mdhd = find(&b, &["moov", "trak", "mdia", "mdhd"]);
        assert_eq!(f64::from(number(mdhd, 16)) / f64::from(number(mdhd, 12)), 2.5, "seconds");
        let table = ["moov", "trak", "mdia", "minf", "stbl"];
        let of = |name: &'static str| find(&b, &[&table[..], &[name]].concat());
        let sizes = of("stsz");
        assert_eq!(number(sizes, 8), 60);
        assert!(number(of("stss"), 4) >= 2, "one can jump to the middle");
        assert_eq!(number(of("stss"), 8), 1);

        // As a player reads it: the parameter sets, then image after image from where the tables say.
        let entry = find(&of("stsd")[8..], &["avc1"]);
        assert_eq!((entry[24..26].to_vec(), entry[26..28].to_vec()), (160_u16.to_be_bytes().to_vec(), 96_u16.to_be_bytes().to_vec()));
        let avcc = find(&entry[78..], &["avcC"]);
        let sps = &avcc[8..8 + usize::from(avcc[7])];
        let pps = &avcc[8 + sps.len() + 3..][..usize::from(avcc[8 + sps.len() + 2])];
        let mut decoder = Decoder::new().unwrap();
        let start = [0, 0, 0, 1];
        decoder.decode(&[&start[..], sps, &start, pps].concat()).unwrap();
        let mut at = number(of("stco"), 8) as usize;
        let mut seen = 0;
        for i in 0..60 {
            let size = number(sizes, 12 + i * 4) as usize;
            let (mut rest, mut stream) = (&b[at..at + size], Vec::new());
            while !rest.is_empty() {
                let n = number(rest, 0) as usize;
                stream.extend_from_slice(&start);
                stream.extend_from_slice(&rest[4..4 + n]);
                rest = &rest[4 + n..];
            }
            at += size;
            let shown = decoder.decode(&stream).unwrap();
            if let Some(p) = shown {
                let y = p.y();
                let row = p.strides().0 * 48;
                assert!(y[row + i * 2 + 8] > 180, "the bar of image {i} is where it was");
                assert!(y[row + (i * 2 + 80) % 160] < 80);
                seen += 1;
            }
        }
        assert_eq!(seen, 60);
    }
}
