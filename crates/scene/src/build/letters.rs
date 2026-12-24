//! Letters that stand in space: signs over shops, names on roofs, numbers on a wall.
//!
//! In its own coordinates a text is read from +Y, the side a cupboard is used from: its back lies
//! in the plane y = 0, it runs from +X to -X and the baseline of its last line is z = 0.

use bidcad_doc::{MAX_TEXT3D, Shape3d, TEXT3D_FONT, TextAlign3d};
use bidcad_fonts::{TextFont, font_resolution, shape_line, text_width, ttf};
use bidcad_geom::{Mat4, PolyVertex, TAU, Vec2};
use bidcad_mesh::{Outline, TriMesh};

use super::body::{Body, Finish, Part, text as said};
use super::shape::Eval;
use super::{Res, path};

/// From one baseline to the next, in heights of a capital letter.
const LINE: f64 = 1.6;
/// Width of the strokes of a font that is only lines, in heights.
const STROKE: f64 = 0.11;

/// One letter as it is laid out on a straight line: its loops, `u` to the right of who reads and
/// `v` up from the baseline of the last line.
struct Letter {
    loops: Vec<Vec<Vec2>>,
    lo: Vec2,
    hi: Vec2,
}

struct Definition<'a> {
    text: &'a str,
    font: TextFont,
    /// Why it looks unlike its font.
    note: Option<String>,
    height: f64,
    depth: f64,
    spacing: f64,
    align: TextAlign3d,
    radius: f64,
}

/// The sizes of a text, `k` metres to a unit.
fn read(shape: &Shape3d, k: f64) -> Res<Definition<'_>> {
    let Shape3d::Text { text, font, bold, italic, height, depth, spacing, align, radius } = shape else { return Err("It is not a text.".into()) };
    if !(spacing.is_finite() && (0.2..=10.0).contains(spacing)) {
        return Err("The spacing of the letters must be a number from 0.2 to 10; 1 is normal.".into());
    }
    let round = radius * k;
    if !bidcad_geom::in_range(round) {
        return Err("The radius must be a number: 0 for a straight text.".into());
    }
    let name = if font.trim().is_empty() { TEXT3D_FONT } else { font.trim() };
    let r = font_resolution(name);
    Ok(Definition {
        text,
        font: TextFont::styled(name, *bold, *italic),
        note: (!r.found).then(|| format!("The font \"{name}\" is not here: {} draws the text.", r.drawn_with)),
        height: path::length(*height, k, "height")?,
        depth: path::length(*depth, k, "depth")?,
        spacing: *spacing,
        align: *align,
        radius: if round.abs() < 1e-9 { 0.0 } else { round },
    })
}

/// Every letter with a shape, laid out.
fn letters(d: &Definition, tol: f64) -> Res<Vec<Letter>> {
    if d.text.chars().take(MAX_TEXT3D + 1).count() > MAX_TEXT3D {
        return Err(format!("A text in space has at most {MAX_TEXT3D} characters."));
    }
    let clean = |l: &str| -> String { l.chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|c| !c.is_control()).collect() };
    let lines: Vec<String> = d.text.trim().replace("\r\n", "\n").split(['\n', '\r']).map(clean).collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let v = d.height * LINE * (lines.len() - 1 - i) as f64;
        let mut row = set(d, line, tol);
        row.retain(|l| l.lo.x <= l.hi.x);
        // Aligned by what is seen, not by the white around the first and the last letter.
        let (from, to) = row.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), l| (a.min(l.lo.x), b.max(l.hi.x)));
        let start = match d.align {
            TextAlign3d::Left => from,
            TextAlign3d::Center => from.midpoint(to),
            TextAlign3d::Right => to,
        };
        let by = Vec2::new(-start, v);
        for l in &mut row {
            l.loops.iter_mut().flatten().for_each(|p| *p += by);
            (l.lo, l.hi) = (l.lo + by, l.hi + by);
        }
        out.append(&mut row);
    }
    if out.is_empty() {
        return Err("The font has no shapes for this text.".into());
    }
    Ok(out)
}

fn letter(loops: Vec<Vec<Vec2>>) -> Letter {
    let far = Vec2::new(f64::INFINITY, f64::INFINITY);
    let (lo, hi) = loops.iter().flatten().fold((far, -far), |(a, b), p| (a.min(*p), b.max(*p)));
    Letter { loops, lo, hi }
}

/// One line from u = 0.
fn set(d: &Definition, line: &str, tol: f64) -> Vec<Letter> {
    let h = d.height;
    if d.font.is_outline() {
        let s = shape_line(&d.font, line, h, 1.0, 0.0);
        let shift = |loops: &mut Vec<Vec<Vec2>>, from: f64| {
            let by = from * (d.spacing - 1.0);
            loops.iter_mut().flatten().for_each(|p| p.x += by);
        };
        // Characters no outline font has come as strokes.
        let drawn = s.strokes.iter().map(|l| {
            let mut loops = marker(l, h * STROKE * 0.5);
            shift(&mut loops, l.first().map_or(0.0, |p| p.x));
            letter(loops)
        });
        return s
            .glyphs
            .into_iter()
            .enumerate()
            .map(|(i, flat)| {
                let known = s.text.iter().find(|t| t.outline == i);
                let mut loops = match known {
                    // The outline of the font itself, as fine as asked for.
                    Some(t) => {
                        let em = t.x.len().max(t.y.len()).max(1e-12);
                        let at = |p: Vec2| t.origin + t.x * (p.x / 1000.0) + t.y * (p.y / 1000.0);
                        ttf::glyph_outline(&t.face, t.gid, tol * 1000.0 / em).into_iter().map(|l| l.into_iter().map(at).collect()).collect()
                    }
                    None => flat,
                };
                shift(&mut loops, known.map_or(0.0, |t| t.origin.x));
                letter(loops)
            })
            .chain(drawn)
            .collect();
    }
    // Fonts that are only lines: letter by letter, each line as wide as a marker draws it.
    let width = |s: &str| text_width(&d.font, s, h, 1.0);
    let mut u = 0.0;
    let mut out = Vec::new();
    for c in line.chars() {
        let one = c.to_string();
        let s = shape_line(&d.font, &one, h, 1.0, 0.0);
        let mut loops: Vec<Vec<Vec2>> = s.glyphs.into_iter().flatten().collect();
        loops.extend(s.strokes.iter().flat_map(|l| marker(l, h * STROKE * 0.5)));
        loops.iter_mut().flatten().for_each(|p| p.x += u);
        out.push(letter(loops));
        // What a second one adds is the way to the next letter.
        u += (width(&format!("{c}{c}")) - width(&one)) * d.spacing;
    }
    out
}

/// What a round marker of radius `r` covers along a line: loops that overlap.
fn marker(line: &[Vec2], r: f64) -> Vec<Vec<Vec2>> {
    const SIDES: u32 = 12;
    let dot = |p: &Vec2| (0..SIDES).map(|i| *p + Vec2::from_angle(TAU * f64::from(i) / f64::from(SIDES)) * r).collect::<Vec<_>>();
    let bar = |w: &[Vec2]| {
        let [a, b] = w else { return None };
        let side = (*b - *a).normalized().perp() * r;
        (side != Vec2::ZERO).then(|| vec![*a - side, *b - side, *b + side, *a + side])
    };
    line.iter().map(dot).chain(line.windows(2).filter_map(bar)).collect()
}

/// Where the letter stands: turned to the reader and, on a round front, along it.
fn stand(d: &Definition, l: &Letter) -> Mat4 {
    let (u, half) = (l.lo.x.midpoint(l.hi.x), (l.hi.x - l.lo.x) * 0.5);
    let r = d.radius;
    let (at, turn) = if r == 0.0 {
        (Vec2::new(-u, 0.0), 0.0)
    } else {
        // Inside a round front the ends of a straight letter would go into the wall.
        let lift = if r < 0.0 { -r - (r * r - half * half).max(0.0).sqrt() } else { 0.0 };
        let a = u / r;
        (Vec2::new(-(r + lift) * a.sin(), (r + lift) * a.cos() - r), a)
    };
    let (s, c) = turn.sin_cos();
    // u runs along -X, v goes up and the depth of the letter towards the reader.
    let m = [[-c, 0.0, -s, at.x + c * u], [-s, 0.0, c, at.y + s * u], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    Mat4 { m }
}

/// The text must fit once around its circle, and in it.
fn fits(d: &Definition, all: &[Letter]) -> Res<()> {
    if d.radius < 0.0 && d.depth >= -d.radius {
        return Err("The letters are deeper than the round front they stand in: use a larger radius or a smaller depth.".into());
    }
    let reach = all.iter().map(|l| l.lo.x.abs().max(l.hi.x.abs())).fold(0.0, f64::max);
    let room = std::f64::consts::PI * d.radius.abs() * if d.align == TextAlign3d::Center { 1.0 } else { 2.0 };
    if d.radius != 0.0 && reach > room {
        return Err("The text is longer than the circle it goes around: use a larger radius or smaller letters.".into());
    }
    Ok(())
}

pub(super) fn evaluate(shape: &Shape3d, e: &Eval) -> Res<Body> {
    let d = read(shape, e.k)?;
    // Small letters need finer curves than walls do.
    let tol = e.tol.min(d.height * 0.004);
    let all = letters(&d, tol)?;
    fits(&d, &all)?;
    let mut body = Body::default();
    let (front, sides) = (body.part(Part::new("front", Finish::Object)), body.part(Part::new("sides", Finish::Object)));
    for l in &all {
        let m = stand(&d, l);
        for o in Outline::regions(&l.loops).map_err(said)? {
            let mut solid = bidcad_mesh::extrude(&o, d.depth, 0.0).map_err(said)?;
            let face: Vec<bool> =
                solid.tris.iter().map(|t| t.iter().all(|i| solid.points.get(*i as usize).is_some_and(|p| p.z > d.depth * 0.5))).collect();
            solid.part.iter_mut().zip(face).for_each(|(p, f)| *p = if f { front } else { sides });
            solid.transform(&m).map_err(said)?;
            body.solids.push(solid);
        }
    }
    if body.is_empty() {
        return Err("The font has no shapes for this text.".into());
    }
    body.notes.extend(d.note);
    Ok(body)
}

/// A short word for a sign: letters 1 high and 1 deep around x = 0, as [`evaluate`] lays them out, whose
/// faces are part 1 and all else part 0; and how wide it is. For letters of a building, of which there are
/// many and that are seen from the street, `tol` is coarse.
pub(super) fn word(text: &str, tol: f64) -> Res<(TriMesh, f64)> {
    let font = TextFont::styled(TEXT3D_FONT, true, false);
    let d = Definition { text, font, note: None, height: 1.0, depth: 1.0, spacing: 1.06, align: TextAlign3d::Center, radius: 0.0 };
    let mut out = TriMesh::default();
    let mut wide = 0.0f64;
    for l in &letters(&d, tol)? {
        wide = wide.max(l.lo.x.abs().max(l.hi.x.abs()) * 2.0);
        for o in Outline::regions(&l.loops).map_err(said)? {
            let mut solid = bidcad_mesh::extrude(&o, 1.0, 0.0).map_err(said)?;
            let n = out.points.len() as u32;
            let face = |t: &[u32; 3]| t.iter().all(|i| solid.points.get(*i as usize).is_some_and(|p| p.z > 0.5));
            out.part.extend(solid.tris.iter().map(|t| u16::from(face(t))));
            out.tris.extend(solid.tris.iter().map(|t| t.map(|i| i + n)));
            solid.transform(&stand(&d, l)).map_err(said)?;
            out.points.append(&mut solid.points);
        }
    }
    Ok((out, wide))
}

/// The band a text covers in the plan and the lowest and highest point of its letters, with a unit
/// of the definition `k` long.
pub fn letter_plan(shape: &Shape3d, k: f64) -> Result<(Vec<PolyVertex>, [f64; 2]), String> {
    let d = read(shape, k)?;
    let all = letters(&d, d.height * 0.05)?;
    fits(&d, &all)?;
    let far = Vec2::new(f64::INFINITY, f64::INFINITY);
    let (lo, hi) = all.iter().fold((far, -far), |(a, b), l| (a.min(l.lo), b.max(l.hi)));
    let (r, w) = (d.radius, d.depth);
    let corners = if r == 0.0 {
        [(-hi.x, 0.0), (-lo.x, 0.0), (-lo.x, w), (-hi.x, w)].map(|(x, y)| PolyVertex::new(Vec2::new(x, y)))
    } else {
        // Along the front and back again, one arc each.
        let bend = (((hi.x - lo.x) / r).abs().min(6.2) * 0.25).tan().copysign(r);
        let at = |u: f64, w: f64, bulge: f64| {
            let (s, c) = (u / r).sin_cos();
            PolyVertex::with_bulge(Vec2::new(-(r + w) * s, (r + w) * c - r), bulge)
        };
        [at(hi.x, 0.0, -bend), at(lo.x, 0.0, 0.0), at(lo.x, w, bend), at(hi.x, w, 0.0)]
    };
    Ok((corners.to_vec(), [lo.y, hi.y]))
}
