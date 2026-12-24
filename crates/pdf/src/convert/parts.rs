//! What on a sheet is not the drawing itself: its frame and title block, tables, legends and notes.

use bidcad_geom::{Bounds2, BoxTree, Vec2};

use super::{Item, Kind, straight};
use crate::PdfPart;
use crate::about::Named;
use crate::scale;
use crate::text::Line;

const LEGENDS: [&str; 10] = ["LEGEND", "LEGENDS", "SYMBOLS", "SYMBOL", "ABBREVIATIONS", "LEYENDA", "SIMBOLOGIA", "SIMBOLOGÍA", "KEY", "CONVENCIONES"];
const NOTES: [&str; 8] = ["NOTES", "NOTE", "KEYNOTES", "NOTAS", "NOTA", "SPECIFICATIONS", "REMARKS", "OBSERVACIONES"];
const TABLES: [&str; 6] = ["SCHEDULE", "SCHEDULES", "TABLE", "CUADRO", "TABLA", "PLANILLA"];

/// Headings of a sheet that are looked at, and lines that part it: no plan has more.
const HEADS: usize = 128;
const EDGES: usize = 128;
/// Points: a line that parts the sheet can end this far before the frame.
const NEAR: f64 = 13.0;

/// Areas of the sheet that were understood.
#[derive(Clone, Debug, Default)]
pub(crate) struct Found {
    pub areas: Vec<(PdfPart, Bounds2)>,
    /// Lines that part the sheet.
    pub parting: Vec<(Vec2, Vec2)>,
}

impl Found {
    pub fn part_of(&self, b: &Bounds2) -> Option<PdfPart> {
        self.areas.iter().find(|(_, a)| a.contains_box(b)).map(|(p, _)| *p)
    }
}

/// Marks every item with the part it belongs to.
pub(crate) fn mark(items: &mut [Item], texts: &[Line], size: Vec2, names: &Named) -> Found {
    let mut found = Found::default();
    let long = long_lines(items, size);
    if let Some(b) = title_block(&long, size, names) {
        found.areas.push((PdfPart::TitleBlock, b));
    }
    let tables = tables(items, texts, size);
    found.areas.extend(tables.iter().map(|b| (PdfPart::Tables, *b)));
    for i in items.iter_mut().filter(|i| i.part.is_none()) {
        i.part = match i.kind {
            Kind::Picture => Some(PdfPart::Pictures),
            _ if is_frame(i, size) => Some(PdfPart::TitleBlock),
            _ => found.part_of(&i.bounds),
        };
    }
    found.parting = dividers(items, size);
    columns(items, texts, size, &mut found);
    for i in items.iter_mut().filter(|i| i.part.is_none()) {
        i.part = found.part_of(&i.bounds);
    }
    found
}

/// Lines that part the sheet into areas: they go from the frame to the title block, or to another of them.
fn dividers(items: &mut [Item], size: Vec2) -> Vec<(Vec2, Vec2)> {
    let long = |i: &Item| -> Vec<(Vec2, Vec2)> {
        let level = |a: Vec2, b: Vec2| (a.y - b.y).abs() < 0.3 && (a.x - b.x).abs() > 0.1 * size.x;
        let upright = |a: Vec2, b: Vec2| (a.x - b.x).abs() < 0.3 && (a.y - b.y).abs() > 0.1 * size.y;
        if i.kind != Kind::Line || i.look.dash.is_some() {
            return Vec::new();
        }
        straight(&i.shape).into_iter().filter(|(a, b)| level(*a, *b) || upright(*a, *b)).collect()
    };
    let mut edges: Vec<(Vec2, Vec2)> = items.iter().filter(|i| i.part == Some(PdfPart::TitleBlock)).flat_map(long).take(EDGES).collect();
    let known = edges.len();
    // One can end at another: a few times over, as a sheet is parted.
    for _ in 0..4 {
        let on = |p: Vec2| edges.iter().any(|(a, b)| Bounds2::from_points([*a, *b]).expand(NEAR).contains(p));
        let mut more = Vec::new();
        for i in items.iter_mut().filter(|i| i.part.is_none()) {
            if let [(a, b)] = long(i).as_slice()
                && straight(&i.shape).len() == 1
                && on(*a)
                && on(*b)
            {
                more.push((*a, *b));
                i.part = Some(PdfPart::TitleBlock);
            }
        }
        if more.is_empty() {
            break;
        }
        edges.extend(more);
        edges.truncate(2 * EDGES);
    }
    edges.split_off(known)
}

/// A line along the edge of the paper, or a rectangle around all of it.
fn is_frame(i: &Item, size: Vec2) -> bool {
    if i.kind != Kind::Line {
        return false;
    }
    let (b, w, h) = (&i.bounds, size.x, size.y);
    let (near_x, near_y) = (|x: f64| x < 0.07 * w || x > 0.93 * w, |y: f64| y < 0.07 * h || y > 0.93 * h);
    match straight(&i.shape).len() {
        0 => false,
        1 => {
            let level = b.height() < 0.5 && b.width() > 0.6 * w && near_y(b.min.y);
            let upright = b.width() < 0.5 && b.height() > 0.6 * h && near_x(b.min.x);
            level || upright
        }
        _ => b.width() > 0.8 * w && b.height() > 0.8 * h,
    }
}

/// Level (y, from, to) and upright (x, from, to) lines that go over a good part of the sheet.
struct Long {
    level: Vec<(f64, f64, f64)>,
    upright: Vec<(f64, f64, f64)>,
}

fn long_lines(items: &[Item], size: Vec2) -> Long {
    let mut l = Long { level: Vec::new(), upright: Vec::new() };
    for (a, b) in items.iter().filter(|i| i.kind == Kind::Line).flat_map(|i| straight(&i.shape)) {
        if (a.y - b.y).abs() < 0.3 && (a.x - b.x).abs() > 0.1 * size.x {
            l.level.push((a.y, a.x.min(b.x), a.x.max(b.x)));
        } else if (a.x - b.x).abs() < 0.3 && (a.y - b.y).abs() > 0.1 * size.y {
            l.upright.push((a.x, a.y.min(b.y), a.y.max(b.y)));
        }
    }
    l
}

/// The strip or box with the number and the title.
fn title_block(long: &Long, size: Vec2, names: &Named) -> Option<Bounds2> {
    let at = match (names.number_at, names.title_at) {
        (Some(a), Some(b)) => {
            // A title far from the number is over a drawing or on a cover.
            let u = a.union(&b);
            if u.width() < 0.3 * size.x || u.height() < 0.12 * size.y { u } else { a }
        }
        (Some(a), None) => a,
        _ => return None,
    };
    // A strip along the right edge: the nearest long line on the left of both.
    let right = long
        .upright
        .iter()
        .filter(|(x, from, to)| *x < at.min.x && *x > 0.6 * size.x && to - from > 0.6 * size.y)
        .map(|l| l.0)
        .max_by(f64::total_cmp);
    let low =
        long.level.iter().filter(|(y, from, to)| *y > at.max.y && *y < 0.4 * size.y && to - from > 0.6 * size.x).map(|l| l.0).min_by(f64::total_cmp);
    if let Some(x) = right {
        return Some(Bounds2::new(Vec2::new(x - 0.5, -1.0), size + Vec2::new(1.0, 1.0)));
    }
    if let Some(y) = low {
        return Some(Bounds2::new(Vec2::new(-1.0, -1.0), Vec2::new(size.x + 1.0, y + 0.5)));
    }
    // A box in the corner: the lines around, whatever their length.
    let x = long.upright.iter().filter(|(x, a, b)| *x < at.min.x && *a < at.center().y && *b > at.center().y).map(|l| l.0).max_by(f64::total_cmp)?;
    let y = long.level.iter().filter(|(y, a, b)| *y > at.max.y && *a < at.center().x && *b > at.center().x).map(|l| l.0).min_by(f64::total_cmp)?;
    let corner = x > 0.5 * size.x && y < 0.5 * size.y;
    corner.then(|| Bounds2::new(Vec2::new(x - 0.5, -1.0), Vec2::new(size.x + 1.0, y + 0.5)))
}

/// Grids of level and upright lines with texts in their cells.
fn tables(items: &[Item], texts: &[Line], size: Vec2) -> Vec<Bounds2> {
    let lines: Vec<(Vec2, Vec2)> = items
        .iter()
        .filter(|i| i.kind == Kind::Line && i.look.dash.is_none())
        .flat_map(|i| straight(&i.shape))
        .filter(|(a, b)| ((a.x - b.x).abs() < 0.2 || (a.y - b.y).abs() < 0.2) && (5.0..0.75 * size.x.max(size.y)).contains(&a.dist(*b)))
        .collect();
    let boxed = |(a, b): &(Vec2, Vec2)| Bounds2::from_points([*a, *b]).expand(0.6);
    let item = |(i, l): (usize, &(Vec2, Vec2))| {
        let b = boxed(l);
        ([b.min.x, b.min.y], [b.max.x, b.max.y], u32::try_from(i).unwrap_or(u32::MAX))
    };
    let tree = BoxTree::bulk_load(lines.iter().enumerate().map(item).collect());
    let mut met = vec![false; lines.len()];
    let mut out: Vec<Bounds2> = Vec::new();
    for i in 0..lines.len() {
        if met.get(i).copied().unwrap_or(true) {
            continue;
        }
        let mut open = vec![i];
        let mut all = Vec::new();
        while let Some(j) = open.pop() {
            let Some(m) = met.get_mut(j).filter(|m| !**m) else { continue };
            *m = true;
            let Some(l) = lines.get(j) else { continue };
            all.push(*l);
            let b = boxed(l);
            tree.for_each_in([b.min.x, b.min.y], [b.max.x, b.max.y], &mut |k| open.push(k as usize));
        }
        let b = Bounds2::from_points(all.iter().flat_map(|l| [l.0, l.1]));
        if b.width() < 40.0 || b.height() < 20.0 || b.width() > 0.9 * size.x {
            continue;
        }
        let levels = places(all.iter().filter(|l| (l.0.y - l.1.y).abs() < 0.2).map(|l| (l.0.y, (l.0.x - l.1.x).abs())), 0.4 * b.width());
        let uprights = places(all.iter().filter(|l| (l.0.x - l.1.x).abs() < 0.2).map(|l| (l.0.x, (l.0.y - l.1.y).abs())), 0.3 * b.height());
        if levels.len() < 4 || uprights.len() < 3 {
            continue;
        }
        let inside: Vec<&Line> = texts.iter().filter(|t| b.contains(t.middle())).collect();
        let rows = levels.len() - 1;
        // Most rows say something, in more than one column; and rows are about as high as text.
        let with = levels.iter().zip(levels.iter().skip(1)).filter(|(a, z)| inside.iter().any(|t| t.middle().y > **a && t.middle().y < **z)).count();
        let columns =
            uprights.iter().zip(uprights.iter().skip(1)).filter(|(a, z)| inside.iter().any(|t| t.middle().x > **a && t.middle().x < **z)).count();
        // Something else in it than its own lines means that it is a drawing.
        let wild = items
            .iter()
            .filter(|i| {
                i.kind == Kind::Line
                    && b.contains_box(&i.bounds)
                    && straight(&i.shape).iter().any(|(a, b)| (a.x - b.x).abs() > 1.0 && (a.y - b.y).abs() > 1.0)
            })
            .count();
        if with * 10 >= rows * 6 && columns >= 2 && inside.len() >= rows && wild < 4 + inside.len() / 4 {
            out.push(b.expand(1.0));
        }
    }
    // Its name stands over it. A caption of a drawing over it is none, nor what stands beside its scale.
    let notes: Vec<&Line> = texts.iter().filter(|t| scale::note(&t.text).is_some()).collect();
    let caption = |t: &Line| notes.iter().any(|n| (n.at.y - t.at.y).abs() < 4.0 * n.em && (n.at.x - t.at.x).abs() < 40.0 * n.em);
    for b in &mut out {
        let name = texts.iter().filter(|t| {
            let up = (t.at.y - b.max.y) / t.em;
            // A word of the drawing over it can be as near, but not in its middle nor at its corner.
            let named = heading(t) == Some(PdfPart::Tables);
            let placed = (t.at.x - b.min.x).abs() < t.em || (t.middle().x - b.center().x).abs() < t.em;
            let near = if named { (-0.1..3.0).contains(&up) } else { (-0.1..1.2).contains(&up) && placed && t.capital > 6.0 && !caption(t) };
            near && t.is_level() && t.at.x > b.min.x - 2.0 * t.em && t.end().x < b.max.x + 2.0 * t.em
        });
        if let Some(t) = name.min_by(|a, c| a.at.y.total_cmp(&c.at.y)) {
            *b = b.union(&t.bounds());
        }
    }
    out
}

/// Different places among lines, those with less than `least` in all left out.
fn places(lines: impl Iterator<Item = (f64, f64)>, least: f64) -> Vec<f64> {
    let mut l: Vec<(f64, f64)> = lines.collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    l.chunk_by(|a, b| b.0 - a.0 < 0.8).filter(|c| c.iter().map(|l| l.1).sum::<f64>() >= least).filter_map(|c| c.first()).map(|l| l.0).collect()
}

fn heading(t: &Line) -> Option<PdfPart> {
    let up = t.text.to_uppercase();
    if t.text.chars().count() > 48 || !t.is_level() || scale::note(&t.text).is_some() {
        return None;
    }
    let mut words = up.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let count = words.clone().count();
    let has = |of: &[&str]| words.clone().any(|w| of.contains(&w));
    // A sentence that speaks of a note is none.
    if count > 6 {
        return None;
    }
    let part = if has(&LEGENDS) {
        PdfPart::Legends
    } else if has(&TABLES) {
        PdfPart::Tables
    } else if has(&NOTES) {
        PdfPart::Notes
    } else {
        return None;
    };
    // Headings are in capitals.
    let small = t.text.chars().filter(|c| c.is_lowercase()).count();
    (small == 0 || words.next().is_some() && count <= 3).then_some(part)
}

/// The number in front of a line of a list: `1.` or `1)`.
fn list_number(t: &Line) -> Option<u32> {
    let first = t.text.split_whitespace().next()?;
    first.strip_suffix(['.', ')']).filter(|n| n.len() <= 2)?.parse().ok()
}

/// Names in capitals over a numbered list, whatever they say.
fn over_lists(texts: &[Line]) -> Vec<&Line> {
    let level = || texts.iter().filter(|t| t.is_level());
    let mut out: Vec<&Line> = Vec::new();
    for one in level().filter(|t| list_number(t) == Some(1)).take(HEADS) {
        let second = level().any(|t| {
            let down = one.at.y - t.at.y;
            (t.at.x - one.at.x).abs() < one.em && down > 0.5 * one.em && down < 8.0 * one.em && list_number(t) == Some(2)
        });
        let name = level().filter(|t| {
            let up = t.at.y - one.at.y;
            let near = up > 0.5 * one.em && up < 3.5 * t.em && (t.at.x - one.at.x).abs() < 2.0 * t.em && t.em >= one.em;
            near && t.text.chars().filter(|c| c.is_alphabetic()).count() > 3
                && !t.text.chars().any(char::is_lowercase)
                && t.text.split_whitespace().count() <= 6
                && scale::note(&t.text).is_none()
        });
        if second && let Some(t) = name.min_by(|a, b| a.at.y.total_cmp(&b.at.y)) {
            out.push(t);
        }
    }
    out
}

/// What stands under a heading, down to the next one or to a gap.
fn columns(items: &[Item], texts: &[Line], size: Vec2, found: &mut Found) {
    let lists = over_lists(texts).into_iter().filter(|t| heading(t).is_none()).map(|t| (t, PdfPart::Notes));
    let heads: Vec<(&Line, PdfPart)> = texts
        .iter()
        .filter_map(|t| heading(t).map(|p| (t, p)))
        .chain(lists)
        .filter(|(t, _)| found.part_of(&t.bounds()).is_none())
        .take(HEADS)
        .collect();
    let names: Vec<Bounds2> = heads.iter().map(|(h, _)| h.bounds()).collect();
    let small = |i: &&Item| i.bounds.width() < 0.3 * size.x && i.bounds.height() < 0.25 * size.y;
    // From the top down, so that a column is gone through once.
    let mut under: Vec<&Item> = items.iter().filter(small).filter(|i| !names.iter().any(|n| n.intersects(&i.bounds))).collect();
    under.sort_by(|a, b| b.bounds.max.y.total_cmp(&a.bounds.max.y));
    for (h, part) in &heads {
        let mut b = h.bounds();
        // What is behind a line that parts the sheet is of something else.
        let behind = |i: &Item| {
            let c = i.bounds.center();
            found.parting.iter().any(|(p, q)| (p.x - q.x).abs() < 0.3 && c.y > p.y.min(q.y) && c.y < p.y.max(q.y) && (c.x < p.x) != (h.at.x < p.x))
        };
        // Smaller than its heading, never larger.
        let pieces: Vec<&Item> = under
            .iter()
            .copied()
            .filter(|i| i.bounds.max.y < h.at.y && i.bounds.min.x > h.at.x - 4.0 * h.em && i.bounds.min.x < h.at.x + 0.3 * size.x)
            .collect();
        let pieces: Vec<&Item> = pieces.into_iter().filter(|i| !behind(i)).collect();
        let floor = heads
            .iter()
            .filter(|(o, _)| o.at.y < h.at.y - h.em && o.at.x < h.at.x + 0.12 * size.x && o.end().x > h.at.x - 2.0 * h.em)
            .map(|(o, _)| o.bounds().max.y)
            .fold(f64::NEG_INFINITY, f64::max);
        let reach = (3.0 * h.em).max(16.0);
        let mut words = 0;
        let mut lines = 0;
        let mut taken = vec![false; pieces.len()];
        for _ in 0..32 {
            let mut grown = false;
            for (i, t) in pieces.iter().zip(&mut taken) {
                let gap = b.min.y - i.bounds.max.y;
                let beside = i.bounds.min.x - b.max.x;
                if *t || gap > reach || beside > 4.0 * h.em || i.bounds.min.y < floor {
                    continue;
                }
                *t = true;
                grown = true;
                b = b.union(&i.bounds);
                if i.kind == Kind::Text { words += 1 } else { lines += 1 }
            }
            if !grown {
                break;
            }
        }
        // It ran into a drawing.
        let drawing = lines > 12 + if *part == PdfPart::Legends { 40 * words } else { 3 * words };
        if words == 0 || drawing || b.width() > 0.45 * size.x {
            continue;
        }
        found.areas.push((*part, b.expand(1.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::Look;
    use crate::ink::{Ink, NO_LAYER};
    use crate::plan::Shape;
    use crate::text::{lines, tests::write};

    fn line(a: (f64, f64), b: (f64, f64)) -> Item {
        Item::new(Shape::Line(Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)), Kind::Line, Look::plain([0; 3], 0), NO_LAYER)
    }
    fn with_texts(items: &mut Vec<Item>, texts: &[(&str, f64, f64, f64)]) -> Vec<Line> {
        let mut ink = Ink::default();
        for (t, x, y, em) in texts {
            write(&mut ink, t, Vec2::new(*x, *y), *em, 0.0);
        }
        let l = lines(&ink);
        items.extend(l.iter().map(|l| {
            let s = Shape::Text { at: l.at, text: l.text.clone(), height: l.capital, width: l.width, turn: 0.0, font: 0 };
            Item::new(s, Kind::Text, Look::plain([0; 3], 0), NO_LAYER)
        }));
        l
    }

    #[test]
    fn a_sheet_is_taken_apart() {
        let size = Vec2::new(2592.0, 1728.0);
        // Frame, title strip, a plan line, a table of 4 rows, notes and a legend.
        let mut i = vec![line((40.0, 40.0), (2550.0, 40.0)), line((2200.0, 40.0), (2200.0, 1690.0)), line((300.0, 300.0), (900.0, 1200.0))];
        i.extend((0..5).map(|r| line((1300.0, 1200.0 + 20.0 * f64::from(r)), (1500.0, 1200.0 + 20.0 * f64::from(r)))));
        i.extend((0..3).map(|c| line((1300.0 + 100.0 * f64::from(c), 1200.0), (1300.0 + 100.0 * f64::from(c), 1280.0))));
        i.push(line((1800.0, 578.0), (1840.0, 578.0)));
        let mut w: Vec<(String, f64, f64, f64)> = Vec::new();
        for r in 0..4 {
            w.push((format!("W{r}"), 1310.0, 1206.0 + 20.0 * f64::from(r), 9.0));
            w.push(("4'-0\"".into(), 1410.0, 1206.0 + 20.0 * f64::from(r), 9.0));
        }
        let w: Vec<(&str, f64, f64, f64)> = w.iter().map(|(t, x, y, e)| (t.as_str(), *x, *y, *e)).collect();
        let more = [
            ("WINDOW SCHEDULE", 1300.0, 1290.0, 14.0),
            ("GENERAL NOTES", 1800.0, 900.0, 14.0),
            ("Check all sizes.", 1800.0, 880.0, 9.0),
            ("Then build.", 1800.0, 868.0, 9.0),
            ("LEGEND", 1800.0, 600.0, 14.0),
            ("Hidden wall", 1850.0, 575.0, 9.0),
            ("BEDROOM", 600.0, 700.0, 9.0),
            ("A-101", 2300.0, 100.0, 60.0),
        ];
        let texts = with_texts(&mut i, &[w.as_slice(), &more].concat());
        let number_at = texts.iter().find(|t| t.text == "A-101").map(Line::bounds);
        mark(&mut i, &texts, size, &Named { number: Some("A-101".into()), number_at, ..Named::default() });
        let part = |t: &str| i.iter().find(|i| matches!(&i.shape, Shape::Text { text, .. } if text == t)).unwrap().part;
        assert_eq!(part("A-101"), Some(PdfPart::TitleBlock));
        assert_eq!([part("W2"), part("WINDOW SCHEDULE")], [Some(PdfPart::Tables); 2]);
        assert_eq!([part("GENERAL NOTES"), part("Then build.")], [Some(PdfPart::Notes); 2]);
        assert_eq!(part("Hidden wall"), Some(PdfPart::Legends));
        assert_eq!(part("BEDROOM"), None);
        assert_eq!([i[0].part, i[1].part, i[2].part], [Some(PdfPart::TitleBlock), Some(PdfPart::TitleBlock), None]);
        assert_eq!(i[3].part, Some(PdfPart::Tables));
    }

    #[test]
    fn lines_that_part_the_sheet_and_numbered_lists_are_not_the_drawing() {
        let size = Vec2::new(2592.0, 1728.0);
        let mut i = vec![
            // The frame, the title strip, a line from one to the other, and one from there up to the frame.
            line((40.0, 40.0), (2550.0, 40.0)),
            line((40.0, 1690.0), (2550.0, 1690.0)),
            line((40.0, 40.0), (40.0, 1690.0)),
            line((2200.0, 40.0), (2200.0, 1690.0)),
            line((1700.0, 511.0), (1700.0, 1679.0)),
            line((40.0, 500.0), (2200.0, 500.0)),
            // Walls, and a long line that meets the frame at one end only.
            line((200.0, 700.0), (1500.0, 700.0)),
            line((40.0, 900.0), (1500.0, 900.0)),
            // A ground line that ends near the frame and near the title block.
            line((68.0, 1100.0), (2172.0, 1100.0)),
        ];
        let texts = with_texts(
            &mut i,
            &[
                ("RELATED SHEETS", 1750.0, 460.0, 14.0),
                ("1.", 1750.0, 436.0, 9.0),
                ("Doors and windows, A-601.", 1790.0, 436.0, 9.0),
                ("2.", 1750.0, 424.0, 9.0),
                ("Plumbing, P-101.", 1790.0, 424.0, 9.0),
                ("BEDROOM", 600.0, 800.0, 9.0),
                ("A-101", 2300.0, 100.0, 60.0),
            ],
        );
        let number_at = texts.iter().find(|t| t.text == "A-101").map(Line::bounds);
        mark(&mut i, &texts, size, &Named { number: Some("A-101".into()), number_at, ..Named::default() });
        assert!(i[..6].iter().all(|i| i.part == Some(PdfPart::TitleBlock)));
        assert_eq!([i[6].part, i[7].part, i[8].part], [None; 3]);
        let part = |t: &str| i.iter().find(|i| matches!(&i.shape, Shape::Text { text, .. } if text == t)).unwrap().part;
        assert_eq!([part("RELATED SHEETS"), part("1."), part("Plumbing, P-101.")], [Some(PdfPart::Notes); 3]);
        assert_eq!(part("BEDROOM"), None);
    }

    /// The post of a drawing right beside the line behind which a column of keys stands.
    #[test]
    fn a_column_ends_at_the_line_that_parts_the_sheet() {
        let size = Vec2::new(2592.0, 1728.0);
        let mut i = vec![
            line((40.0, 40.0), (2550.0, 40.0)),
            line((40.0, 1690.0), (2550.0, 1690.0)),
            line((1700.0, 40.0), (1700.0, 1690.0)),
            line((1680.0, 600.0), (1680.0, 760.0)),
            line((1720.0, 740.0), (1760.0, 740.0)),
        ];
        let texts = with_texts(&mut i, &[("KEY PLAN", 1715.0, 780.0, 14.0), ("FRONT, STREET", 1770.0, 736.0, 9.0)]);
        mark(&mut i, &texts, size, &Named::default());
        assert_eq!([i[2].part, i[3].part, i[4].part], [Some(PdfPart::TitleBlock), None, Some(PdfPart::Legends)]);
    }
}
