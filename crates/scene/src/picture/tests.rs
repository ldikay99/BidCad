//! Files of every kind, damaged ones, and where a picture lies.

use bidcad_doc::LayerKind3d;

use super::*;
use crate::layer::FAR;

/// 16 x 8 pixels, red on the left and blue on the right, in each format.
const JPEG: &[u8] = b"\
    \xff\xd8\xff\xe0\x00\x10JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00\xff\xdb\x00C\x00\x06\x04\x05\x06\x05\x04\x06\x06\
    \x05\x06\x07\x07\x06\x08\x0a\x10\x0a\x0a\x09\x09\x0a\x14\x0e\x0f\x0c\x10\x17\x14\x18\x18\x17\x14\x16\x16\x1a\x1d%\x1f\
    \x1a\x1b#\x1c\x16\x16\x20,\x20#&')*)\x19\x1f-0-(0%()(\xff\xdb\x00C\x01\x07\x07\x07\x0a\x08\x0a\x13\x0a\x0a\x13(\x1a\
    \x16\x1a((((((((((((((((((((((((((((((((((((((((((((((((((\xff\xc0\x00\x11\x08\x00\x08\x00\x10\x03\x01\x11\x00\x02\x11\
    \x01\x03\x11\x01\xff\xc4\x00\x14\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x06\xff\xc4\x00\
    \x14\x10\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xff\xc4\x00\x16\x01\x01\x01\x01\x00\x00\
    \x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x08\x06\x07\xff\xc4\x00\x14\x11\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\
    \x00\x00\x00\x00\x00\x00\x00\xff\xda\x00\x0c\x03\x01\x00\x02\x11\x03\x11\x00?\x00\x18\x98nC\xe4P\xce\xff\xd9";
const WEBP: &[u8] = b"\
    RIFF(\x00\x00\x00WEBPVP8L\x1b\x00\x00\x00/\x0f\xc0\x01\x00\x0fP\x8f\xbb\x98\xdf\xc3w\xfe\xa3\x82X0\x99\xbftg\x0a\x11\
    \xfd\x0f\x1d\x00";
const WEBP_LOSSY: &[u8] = b"\
    RIFF<\x00\x00\x00WEBPVP8\x200\x00\x00\x00\xd0\x01\x00\x9d\x01*\x10\x00\x08\x00\x01@&%\xa0\x02t\xba\x01\xf8\x00\x03\xb0\
    \x00\xfe\xf2\xc1\xff\xdb\xa5\xff\x90c\xee\xc0\x89\xbf\xd9\x8f\xff\x89\x04\xef\xf8\x90\xb8\x06\x00";

const RED: [u8; 3] = [230, 30, 30];
const BLUE: [u8; 3] = [20, 60, 220];

fn png(width: u32, height: u32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, width, height);
    e.set_color(color);
    e.write_header().unwrap().write_image_data(data).unwrap();
    out
}

fn halves(width: u32, height: u32) -> Vec<u8> {
    let data: Vec<u8> = (0..width * height).flat_map(|i| if i % width < width / 2 { RED } else { BLUE }).collect();
    png(width, height, png::ColorType::Rgb, &data)
}

fn pixels(bytes: &[u8]) -> Pixels3d {
    read(&PictureFile3d::new(bytes.to_vec())).unwrap()
}

fn close(a: [u8; 4], b: [u8; 3], room: u8) -> bool {
    a[3] == 255 && a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= room)
}

#[test]
fn every_format_gives_its_pixels() {
    let own = halves(16, 8);
    for (what, file) in [("PNG", own.as_slice()), ("JPEG", JPEG), ("WebP", WEBP), ("WebP", WEBP_LOSSY)] {
        assert_eq!(format(file), Some(what));
        let p = pixels(file);
        assert_eq!((p.width(), p.height()), (16, 8), "{what}");
        let row = &p.levels[0].texels[16 * 4..16 * 5];
        assert!(close(row[1], RED, 12) && close(row[14], BLUE, 12), "{what}: {row:?}");
    }
    let grey = pixels(&png(2, 1, png::ColorType::Grayscale, &[0, 200]));
    assert_eq!(grey.levels[0].texels, [[0, 0, 0, 255], [200, 200, 200, 255]]);
    let grey = pixels(&png(2, 1, png::ColorType::GrayscaleAlpha, &[200, 255, 90, 0]));
    assert_eq!(grey.levels[0].texels, [[200, 200, 200, 255], [0; 4]]);
}

#[test]
fn sizes_go_down_to_the_mean() {
    let p = pixels(&halves(2000, 500));
    let sizes: Vec<_> = p.levels.iter().map(|l| (l.width, l.height)).collect();
    assert_eq!(sizes[..3], [(1024, 256), (512, 128), (256, 64)]);
    assert_eq!(sizes[sizes.len() - 1], (1, 1));
    assert!(p.levels.iter().all(|l| l.texels.len() == (l.width * l.height) as usize));
    for k in 0..3 {
        let mean = (linear(RED[k]) + linear(BLUE[k])) / 2.0;
        assert!((p.mean[k] - mean).abs() < 0.01, "{k}: {} and {mean}", p.mean[k]);
    }
    assert_eq!(words(&p, 0).count(), p.levels.iter().map(|l| l.texels.len()).sum::<usize>());
    // What nobody sees does not colour what is seen.
    let edge = pixels(&png(2, 1, png::ColorType::Rgba, &[255, 255, 255, 255, 255, 0, 0, 0]));
    let [r, g, b, a] = edge.levels[1].texels[0];
    assert!(r == g && g == b && (127..=128).contains(&a), "{:?}", edge.levels[1]);
}

#[test]
fn damaged_and_enormous_files_are_told_in_words() {
    let own = halves(16, 8);
    let wrong = |b: &[u8]| read(&PictureFile3d::new(b.to_vec())).map(|p| (p.width(), p.height()));
    for b in [&b""[..], b"GIF89a", b"%PDF-1.7", &[0; 64]] {
        assert_eq!(wrong(b), Err("the file is not a PNG, JPEG or WebP picture".into()));
    }
    for file in [own.as_slice(), JPEG, WEBP, WEBP_LOSSY] {
        for n in 0..file.len() {
            // The end of a file may say nothing.
            if let Ok(size) = wrong(&file[..n]) {
                assert_eq!(size, (16, 8), "cut at {n}");
            }
        }
        assert!(wrong(&file[..file.len() / 3]).is_err());
        let mut h = 7u32;
        for i in 0..600 {
            let mut b = file.to_vec();
            for _ in 0..=i % 3 {
                h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (h >> 8) as usize % b.len();
                b[at] = if i % 5 == 0 { 0xff } else { b[at] ^ (1 << (h & 7)) };
            }
            if let Ok((w, h)) = wrong(&b) {
                assert!((1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h));
            }
        }
    }
    // A few bytes that say they are a wall of pixels.
    for (w, h) in [(60_000, 60_000), (16_385, 1), (16_000, 16_000)] {
        let mut b = Vec::new();
        let mut e = png::Encoder::new(&mut b, w, h);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_chunk(png::chunk::IDAT, &[0x78, 0x9c]).unwrap();
        let said = wrong(&b).unwrap_err();
        assert!(said.contains("too large"), "{said}");
    }
}

fn poster(l: Layer3d) -> Material3d {
    let file = png(2, 2, png::ColorType::Rgb, &[250, 0, 0, 0, 250, 0, 0, 0, 250, 250, 250, 0]);
    let layer = Layer3d { picture: "p".into(), pixels: Some(Arc::new(pixels(&file))), kind: LayerKind3d::Picture, ..l };
    Material3d { color: [0.5; 3], layers: vec![layer], ..Material3d::default() }
}

/// What is seen at a place: the brightest channel, or `None` for the material below.
fn seen(m: &Material3d, x: f32, y: f32) -> Option<&'static str> {
    let below = Surf::of(m);
    let s = Layers::new(m).dress(below, &Spot { uv: [x, y], size: 1e-4, ..Spot::default() });
    let c = s.color.map(|v| v > 0.4);
    match c {
        _ if s.color == below.color => None,
        [true, true, _] => Some("yellow"),
        [true, ..] => Some("red"),
        [_, true, _] => Some("green"),
        _ => Some("blue"),
    }
}

#[test]
fn a_picture_lies_upright_where_it_is_told() {
    let m = poster(Layer3d { size: Some([2.0, 1.0]), at: Some([10.0, 5.0]), ..Layer3d::default() });
    // Its first line is the upper one.
    let quarters = |m: &Material3d, x: f32, y: f32| [(0.5, 0.75), (1.5, 0.75), (0.5, 0.25), (1.5, 0.25)].map(|(a, b)| seen(m, x + a, y + b));
    let all = [Some("red"), Some("green"), Some("blue"), Some("yellow")];
    assert_eq!(quarters(&m, 10.0, 5.0), all);
    for (x, y) in [(9.9, 5.5), (12.1, 5.5), (11.0, 4.9), (11.0, 6.1)] {
        assert_eq!(seen(&m, x, y), None, "{x} {y}");
    }
    // The height comes from the picture when only the width is told.
    let m = poster(Layer3d { scale: Some(3.0), ..Layer3d::default() });
    assert_eq!((seen(&m, 0.7, 2.9), seen(&m, 0.7, 3.1)), (Some("red"), None));
    let m = poster(Layer3d { size: Some([2.0, 1.0]), repeat: true, ..Layer3d::default() });
    for (x, y) in [(0.0, 0.0), (-40.0, 7.0), (400.0, -31.0)] {
        assert_eq!(quarters(&m, x, y), all, "{x} {y}");
    }
    // A quarter turn to the left about its corner.
    let m = poster(Layer3d { size: Some([2.0, 1.0]), turn: Some(90.0), ..Layer3d::default() });
    assert_eq!((seen(&m, -0.75, 0.5), seen(&m, -0.75, 1.5), seen(&m, 0.5, 0.5)), (Some("red"), Some("green"), None));
}

#[test]
fn without_a_size_it_fills_what_it_is_on() {
    for (turn, corners) in [
        (0.0, ["red", "green", "blue", "yellow"]),
        (90.0, ["green", "yellow", "red", "blue"]),
        (180.0, ["yellow", "blue", "green", "red"]),
        (-90.0, ["blue", "red", "yellow", "green"]),
    ] {
        let mut m = poster(Layer3d { turn: Some(turn), ..Layer3d::default() });
        assert!(fits(&m));
        fit(&mut m, [3.0, 1.0], [7.0, 2.0]);
        assert!(!fits(&m));
        let at = [(3.05, 1.95), (6.95, 1.95), (3.05, 1.05), (6.95, 1.05)].map(|(x, y)| seen(&m, x, y));
        assert_eq!(at, corners.map(Some), "{turn}");
        assert_eq!((seen(&m, 2.9, 1.5), seen(&m, 5.0, 2.1)), (None, None), "{turn}");
    }
    let told = [
        Layer3d { size: Some([1.0; 2]), ..Layer3d::default() },
        Layer3d { scale: Some(1.0), ..Layer3d::default() },
        Layer3d { at: Some([0.0; 2]), ..Layer3d::default() },
        Layer3d { repeat: true, ..Layer3d::default() },
    ];
    assert!(told.into_iter().all(|l| !fits(&poster(l))));
}

#[test]
fn a_screen_shines_in_its_colours_and_lights_with_their_mean() {
    let m = poster(Layer3d { size: Some([2.0, 1.0]), glow: Some(4.0), ..Layer3d::default() });
    let (light, layers) = (layer::light(&m), Layers::new(&m));
    let at = |x: f32, y: f32, size: f32| {
        let s = layers.dress(Surf::of(&m), &Spot { uv: [x, y], size, ..Spot::default() });
        std::array::from_fn::<f32, 3, _>(|k| light[k] * s.glow[k])
    };
    let red = at(0.5, 0.75, 1e-4);
    assert!((red[0] - 4.0 * linear(250)).abs() < 0.05 && red[1] < 0.01 && red[2] < 0.01, "{red:?}");
    assert_eq!(at(5.0, 5.0, 1e-4), [0.0; 3], "around it there is no light");
    // Seen as one point it gives what all of it gives.
    let far = at(1.0, 0.5, FAR);
    let mean = shown(&m).unwrap().1.mean;
    assert!((0..3).all(|k| (light[k] - 4.0 * mean[k]).abs() < 1e-3), "{light:?}");
    assert!(far.iter().all(|v| v.is_finite() && *v >= 0.0));
    // A print gives none.
    assert_eq!(layer::light(&poster(Layer3d::default())), [0.0; 3]);
}

#[test]
fn a_print_is_the_picture_with_its_place() {
    let l = Layer3d { size: Some([2.0, 1.0]), at: Some([10.0, 5.0]), turn: Some(30.0), glow: Some(3.0), ..Layer3d::default() };
    let m = poster(l.clone());
    let p = print(&m, 64).unwrap();
    assert_eq!((p.width, p.height, p.repeat), (2 + 2 * MARGIN, 2 + 2 * MARGIN, false));
    assert_eq!(p.color.len(), (p.width * p.height * 4) as usize);
    let place = |x: f32, y: f32| p.place.map(|[a, b, c]| a * x + b * y + c);
    // From along and across the picture to the surface, and from there to the image.
    let (s, c) = 30f32.to_radians().sin_cos();
    let on = |x: f32, y: f32| place(10.0 + c * x - s * y, 5.0 + s * x + c * y);
    let near = |a: [f32; 2], b: [f32; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
    assert!(near(on(1.0, 0.5), [0.5, 0.5]), "{:?}", on(1.0, 0.5));
    let edge = MARGIN as f32 / p.width as f32;
    assert!(near(on(0.0, 0.0), [edge, edge]) && near(on(2.0, 1.0), [1.0 - edge, 1.0 - edge]), "{:?}", on(0.0, 0.0));
    let texel = |image: &[u8], x: u32, y: u32| image.as_chunks::<4>().0[(y * p.width + x) as usize];
    assert!(close(texel(&p.color, MARGIN, MARGIN), [250, 0, 0], 3), "{:?}", texel(&p.color, MARGIN, MARGIN));
    assert!(close(texel(&p.color, 0, 0), [128; 3], 3), "{:?}", texel(&p.color, 0, 0));
    let light = p.light.as_ref().unwrap();
    assert!(close(texel(light, MARGIN, MARGIN), [250, 0, 0], 3) && close(texel(light, 0, 0), [0; 3], 0));
    assert_eq!(p.strength, 3.0);
    // Over and over it has no margin; without a picture there is nothing to print.
    let p = print(&poster(Layer3d { repeat: true, glow: None, ..l }), 64).unwrap();
    assert!(p.repeat && p.width == 2 && p.light.is_none());
    assert_eq!(print(&Material3d::default(), 64), None);
}

#[test]
fn hostile_numbers_put_a_picture_somewhere_all_the_same() {
    let odd = [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e30, f32::MIN_POSITIVE];
    for (k, v) in odd.iter().enumerate() {
        let w = odd[(k + 1) % odd.len()];
        let mut l = Layer3d { size: Some([*v, w]), at: Some([w, *v]), turn: Some(*v), glow: Some(w), speed: Some(*v), ..Layer3d::default() };
        for repeat in [false, true] {
            l.repeat = repeat;
            let m = poster(l.clone());
            for uv in [[0.3, 0.2], [1e30, -1e30], [1e7, -1e7]] {
                let s = Layers::new(&m).dress(Surf::of(&m), &Spot { uv, size: w, time: 1e9, ..Spot::default() });
                assert!(s.color.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)), "{v} {w}: {s:?}");
            }
            assert!(layer::light(&m).iter().all(|v| v.is_finite()));
            assert!(print(&m, 8).is_some_and(|p| p.color.len() == (p.width * p.height * 4) as usize));
        }
        let mut m = poster(Layer3d { turn: Some(*v), ..Layer3d::default() });
        fit(&mut m, [*v, w], [w, *v]);
        assert!(Layers::new(&m).len() == 1);
    }
}
