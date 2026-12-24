//! Pictures that materials show ([`LayerKind3d::Picture`](super::LayerKind3d)): posters, screens,
//! signs, paintings. The drawing keeps the bytes of each file once, whoever shows it; copies of the
//! drawing and undo steps share them.

use std::fmt;
use std::sync::{Arc, OnceLock};

/// Most pictures of a drawing.
pub const MAX_PICTURES: usize = 64;
/// Most bytes of one, and of all together: they are saved with the drawing.
pub const MAX_PICTURE_BYTES: usize = 8 << 20;
pub const MAX_PICTURES_BYTES: usize = 32 << 20;

/// A picture of the drawing. Materials ask for it by its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture3d {
    pub name: String,
    pub file: Arc<PictureFile3d>,
}

/// The bytes of a PNG, JPEG or WebP file, and its pixels once somebody asked for them.
pub struct PictureFile3d {
    bytes: Vec<u8>,
    key: u64,
    pixels: OnceLock<Result<Arc<Pixels3d>, String>>,
}

impl PictureFile3d {
    pub fn new(bytes: Vec<u8>) -> PictureFile3d {
        // Two files are the same when their lengths and this number are.
        let mut key = bytes.len() as u64 ^ 0xcbf2_9ce4_8422_2325;
        let (words, rest) = bytes.as_chunks::<8>();
        let tail = rest.iter().fold(0u64, |a, b| a << 8 | u64::from(*b));
        for w in words.iter().map(|w| u64::from_le_bytes(*w)).chain([tail]) {
            key = (key ^ w).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            key ^= key >> 29;
        }
        PictureFile3d { bytes, key, pixels: OnceLock::new() }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// A number of its own.
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Its pixels, `read` from the bytes the first time; or why it has none.
    pub fn pixels(&self, read: impl FnOnce(&PictureFile3d) -> Result<Pixels3d, String>) -> Result<Arc<Pixels3d>, String> {
        self.pixels.get_or_init(|| read(self).map(Arc::new)).clone()
    }
}

impl PartialEq for PictureFile3d {
    fn eq(&self, o: &PictureFile3d) -> bool {
        self.key == o.key && self.bytes.len() == o.bytes.len()
    }
}

impl fmt::Debug for PictureFile3d {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PictureFile3d({} bytes, {:x})", self.bytes.len(), self.key)
    }
}

/// One size of a picture: rows from the top, of sRGB and opacity. The colour is light times opacity
/// already, so that nothing hidden shows at an edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureLevel3d {
    pub width: u32,
    pub height: u32,
    pub texels: Vec<[u8; 4]>,
}

/// A picture as the renderers use it, never empty.
#[derive(Clone)]
pub struct Pixels3d {
    /// Two pictures with the same number are the same.
    pub key: u64,
    /// The picture, then each time half as large, down to one pixel.
    pub levels: Vec<PictureLevel3d>,
    /// Its mean, linear light, black where nothing covers.
    pub mean: [f32; 3],
}

impl Pixels3d {
    pub fn width(&self) -> u32 {
        self.levels.first().map_or(1, |l| l.width.max(1))
    }
    pub fn height(&self) -> u32 {
        self.levels.first().map_or(1, |l| l.height.max(1))
    }
}

impl PartialEq for Pixels3d {
    fn eq(&self, o: &Pixels3d) -> bool {
        self.key == o.key
    }
}

impl fmt::Debug for Pixels3d {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Pixels3d({} x {}, {:x})", self.width(), self.height(), self.key)
    }
}

impl super::Layer3d {
    /// The picture this layer shows, unless it is of another kind or names none.
    pub fn picture_name(&self) -> Option<&str> {
        let name = self.picture.trim();
        (self.kind == super::LayerKind3d::Picture && !name.is_empty()).then_some(name)
    }
}

impl crate::Drawing {
    /// The picture called `name`, in any case.
    pub fn picture3d(&self, name: &str) -> Option<&Picture3d> {
        self.pictures3d.iter().find(|p| p.name.eq_ignore_ascii_case(name.trim()))
    }
}

/// Bytes of these pictures; one kept under two names counts once.
pub fn picture_bytes(list: &[Picture3d]) -> usize {
    let first = |(i, p): &(usize, &Picture3d)| !list.iter().take(*i).any(|o| o.file == p.file);
    list.iter().enumerate().filter(first).map(|(_, p)| p.file.bytes().len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_told_from_another_and_read_once() {
        let a = PictureFile3d::new(b"one picture".to_vec());
        assert_eq!(a, PictureFile3d::new(b"one picture".to_vec()));
        for other in [&b"one picturf"[..], b"one pictur", b"", b"\0", b"\0\0"] {
            assert_ne!(a, PictureFile3d::new(other.to_vec()));
        }
        assert_ne!(PictureFile3d::new(vec![0]), PictureFile3d::new(vec![0, 0]));
        let mut asked = 0;
        for _ in 0..2 {
            let r = a.pixels(|_| {
                asked += 1;
                Err("damaged".into())
            });
            assert_eq!(r, Err("damaged".into()));
        }
        assert_eq!(asked, 1);
    }

    #[test]
    fn the_same_bytes_under_two_names_count_once() {
        let mut d = crate::Drawing::new_metric();
        for (name, bytes) in [("a", vec![1u8; 100]), ("b", vec![1u8; 100]), ("c", vec![2u8; 50])] {
            d.pictures3d.push(Picture3d { name: name.into(), file: Arc::new(PictureFile3d::new(bytes)) });
        }
        assert_eq!(picture_bytes(&d.pictures3d), 150);
        assert_eq!(d.picture3d(" B ").map(|p| p.name.as_str()), Some("b"));
    }
}
