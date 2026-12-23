//! Letters in space: the outlines of the font with their holes, straight or along a round front.

use std::collections::HashSet;
use std::sync::OnceLock;

use bidcad_doc::*;
use bidcad_fonts::ttf;
use bidcad_geom::{Polyline, Vec2, Vec3};
use bidcad_mesh::TriMesh;
use bidcad_scene::{BuildOptions, Cache, build_with, letter_plan, solid};

use crate::help::*;

const SANS: &[u8] = include_bytes!("../../../../apps/web/public/fonts/LiberationSans-Regular.ttf");
const FONT: &str = "Letters Of Tests";

fn font() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| ttf::register(FONT, SANS.to_vec()).unwrap());
}

fn letters(text: &str) -> Shape3d {
    font();
    Shape3d::Text {
        text: text.into(),
        font: FONT.into(),
        bold: false,
        italic: false,
        height: 1.0,
        depth: 0.2,
        spacing: 1.0,
        align: TextAlign3d::Center,
        radius: 0.0,
    }
}
fn with(mut s: Shape3d, f: impl FnOnce(&mut f64, &mut f64, &mut TextAlign3d, &mut f64)) -> Shape3d {
    if let Shape3d::Text { depth, spacing, align, radius, .. } = &mut s {
        f(depth, spacing, align, radius);
    }
    s
}
fn made(s: &Shape3d) -> TriMesh {
    solid(&metres(), &model(s.clone())).unwrap()
}
fn reach(m: &TriMesh) -> (Vec3, Vec3) {
    m.bounds().unwrap()
}
/// Corners less edges plus triangles: 2 for every letter part, less 2 for every hole.
fn euler(m: &TriMesh) -> i64 {
    let edges: HashSet<(u32, u32)> = m.tris.iter().flat_map(|[a, b, c]| [(*a, *b), (*b, *c), (*c, *a)]).map(|(a, b)| (a.min(b), a.max(b))).collect();
    let corners: HashSet<u32> = m.tris.iter().flatten().copied().collect();
    corners.len() as i64 - edges.len() as i64 + m.tris.len() as i64
}

#[test]
fn letters_keep_their_holes_and_their_dots() {
    for (text, parts) in [("I", 2), ("O", 0), ("B", -2), ("8", -2), ("i", 4), ("%", 2), ("BOB", -4), ("\u{c5}", -2)] {
        assert_eq!(euler(&made(&letters(text))), parts, "{text}");
    }
    // Capital letters are as high as asked, their backs in one plane and their fronts in another.
    let (lo, hi) = reach(&made(&letters("HEIH")));
    assert!(lo.z.abs() < 0.02 && (hi.z - 1.0).abs() < 0.02, "{lo:?} {hi:?}");
    assert!(lo.y.abs() < 1e-9 && (hi.y - 0.2).abs() < 1e-9);
    assert!((lo.x + hi.x).abs() < 1e-6, "in the middle");
    // Curves are as fine as those of any other shape.
    let o = made(&letters("O"));
    assert!(o.tris.len() > 100 && o.tris.len() < 800, "{}", o.tris.len());
}

#[test]
fn a_text_is_read_from_its_front() {
    // The foot of an L points to the right of the reader: to -X, seen from +Y.
    let (l, r) = (made(&letters("L")), reach(&made(&letters("L"))));
    let foot: Vec<f64> = l.points.iter().filter(|p| p.z < 1e-6).map(|p| p.x).collect();
    let top: Vec<f64> = l.points.iter().filter(|p| p.z > r.1.z - 1e-6).map(|p| p.x).collect();
    let low = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(low(&foot) < low(&top) - 0.2);
    let at = |align| reach(&made(&with(letters("HI"), |_, _, a, _| *a = align)));
    assert!(at(TextAlign3d::Left).1.x.abs() < 1e-6 && at(TextAlign3d::Right).0.x.abs() < 1e-6);
    // Lines stand on each other, each in the middle, and the last at the foot.
    let two = reach(&made(&letters("H\r\nHHH")));
    assert!((two.1.z - 2.6).abs() < 0.03 && two.0.z.abs() < 0.02);
    // More space, wider.
    let width = |s: Shape3d| reach(&made(&s)).1.x - reach(&made(&s)).0.x;
    assert!(width(with(letters("HHH"), |_, s, _, _| *s = 1.5)) > width(letters("HHH")) * 1.3);
}

#[test]
fn letters_follow_a_round_front() {
    let text = "HHHHHHHHH";
    let flat = made(&letters(text));
    let round = made(&with(letters(text), |_, _, _, r| *r = 3.0));
    assert!((flat.volume() - round.volume()).abs() < 1e-6 && euler(&round) == 18);
    let far = |m: &TriMesh, r: f64| {
        m.points.iter().map(|p| p.xy().dist(Vec2::new(0.0, -r))).fold((f64::INFINITY, 0.0f64), |(a, b), d| (a.min(d), b.max(d)))
    };
    // Straight letters in front of a cylinder of 3 m touch it with their middle: of an H, 1144 wide
    // and 1409 high in the font, the nearest corners are inside its stems and the farthest outside.
    let (near, away) = far(&round, 3.0);
    let half = 0.5 * 1144.0 / 1409.0;
    assert!(near > 3.0 && near < 3.0f64.hypot(half) - 1e-3 && (away - 3.2f64.hypot(half)).abs() < 1e-3, "{near} {away}");
    // Inside a round room no corner goes into the wall.
    let (near, away) = far(&made(&with(letters(text), |_, _, _, r| *r = -3.0)), -3.0);
    assert!(away < 3.0 + 1e-9 && away > 2.99 && near > 2.7, "{near} {away}");
    // The plan is the band they stand in.
    for r in [0.0, 3.0, -3.0] {
        let shape = with(letters(text), |_, _, _, x| *x = r);
        let (band, z) = letter_plan(&shape, 1.0).unwrap();
        let b = Polyline { vertices: band, closed: true }.bounds().expand(0.12);
        let m = made(&shape);
        assert!(m.points.iter().all(|p| b.contains(p.xy())), "{r}");
        assert!(z[0].abs() < 0.03 && (z[1] - 1.0).abs() < 0.03, "{z:?}");
    }
}

#[test]
fn texts_that_cannot_be_made_say_why() {
    font();
    let bad = |s: Shape3d| solid(&metres(), &model(s)).unwrap_err();
    assert!(bad(with(letters("AROUND THE WORLD"), |_, _, _, r| *r = 0.5)).contains("longer than the circle"));
    assert!(bad(with(letters("A"), |d, _, _, r| (*d, *r) = (2.0, -1.0))).contains("deeper"));
    assert!(bad(letters("  \u{7}\n ")).contains("no shapes"));
    assert!(bad(letters(&"x".repeat(100_000))).contains("at most 1000"));
    for v in [f64::NAN, f64::INFINITY, 0.0, -1.0, 1e300] {
        assert!(!bad(with(letters("A"), |d, _, _, _| *d = v)).is_empty());
        assert!(!bad(with(letters("A"), |_, s, _, _| *s = v)).is_empty());
    }
    // Control characters are left out, and a font nobody has is replaced and said so.
    assert_eq!(made(&letters("A\u{0}\u{1b}B")).tris.len(), made(&letters("AB")).tris.len());
    let mut other = letters("AO");
    if let Shape3d::Text { font, .. } = &mut other {
        *font = "no such font anywhere".into();
    }
    let mut d = metres();
    put(&mut d, model(other));
    let s = build_with(&d, &BuildOptions::default(), None);
    assert!(s.nodes.len() == 1 && s.problems.iter().any(|(_, p)| p.contains("is not here")), "{:?}", s.problems);
    assert!(part_area(&s, "front") > 0.5 && part_area(&s, "sides") > 0.5);
}

#[test]
fn letters_are_made_again_when_their_font_arrives() {
    let mut late = letters("OOO");
    if let Shape3d::Text { font, .. } = &mut late {
        *font = "Late Font Of Tests".into();
    }
    let mut d = metres();
    put(&mut d, model(late));
    let mut cache = Cache::default();
    let mut volume = || check(&build_with(&d, &BuildOptions::default(), Some(&mut cache)));
    let before = volume();
    ttf::register("Late Font Of Tests", SANS.to_vec()).unwrap();
    assert!((before - volume()).abs() > 0.01);
}
