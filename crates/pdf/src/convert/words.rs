//! Lines of text to texts of a drawing: stacked fractions back in their line, and paragraphs.

use bidcad_geom::{Bounds2, BoxTree, Vec2};

use crate::plan::Shape;
use crate::text::Line;

/// One text or a paragraph.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Words {
    /// The first is the uppermost.
    pub lines: Vec<Line>,
}

impl Words {
    pub fn bounds(&self) -> Bounds2 {
        self.lines.iter().fold(Bounds2::EMPTY, |b, l| b.union(&l.bounds()))
    }

    pub fn shape(&self, font: u16) -> Option<Shape> {
        let first = self.lines.first()?;
        let turn = first.dir.angle();
        if let [l] = self.lines.as_slice() {
            return Some(Shape::Text { at: l.at, text: l.text.clone(), height: l.capital, width: l.width, turn, font });
        }
        let left = self.lines.iter().map(|l| (l.at - first.at).dot(first.dir)).fold(0.0, f64::min);
        let right = self.lines.iter().map(|l| (l.end() - first.at).dot(first.dir)).fold(0.0, f64::max);
        let down = self.lines.last().map_or(0.0, |l| -(l.at - first.at).dot(first.up));
        Some(Shape::Words {
            at: first.at + first.dir * left + first.up * first.capital,
            lines: self.lines.iter().map(|l| l.text.clone()).collect(),
            height: first.capital,
            width: right - left,
            spacing: down / (self.lines.len() - 1) as f64,
            turn,
            font,
        })
    }
}

fn boxes(lines: &[Line]) -> BoxTree {
    let item = |(i, l): (usize, &Line)| {
        let b = l.bounds();
        ([b.min.x, b.min.y], [b.max.x, b.max.y], u32::try_from(i).unwrap_or(u32::MAX))
    };
    BoxTree::bulk_load(lines.iter().enumerate().filter(|(_, l)| l.bounds().is_finite()).map(item).collect())
}

fn near<'a>(t: &BoxTree, lines: &'a [Line], b: &Bounds2) -> Vec<(usize, &'a Line)> {
    let mut found = Vec::new();
    t.for_each_in([b.min.x, b.min.y], [b.max.x, b.max.y], &mut |i| found.push(i as usize));
    found.sort_unstable();
    found.into_iter().filter_map(|i| lines.get(i).map(|l| (i, l))).collect()
}

fn digits(l: &Line) -> bool {
    (1..=3).contains(&l.text.len()) && l.text.bytes().all(|b| b.is_ascii_digit())
}

/// Where in the text of `l` the space is that a stacked fraction of the size of `n` stands in.
fn gap_at(l: &Line, n: &Line, middle: Vec2) -> Option<usize> {
    let off = middle - l.at;
    let (along, high) = (off.dot(l.dir), off.dot(l.up) / l.capital.max(1e-9));
    if l.em <= 1.2 * n.em || l.dir.dot(n.dir) <= 0.999 || !(0.0..1.0).contains(&high) || !(0.0..l.width).contains(&along) {
        return None;
    }
    // Letters are about as wide as each other: near enough to tell one space from the next.
    let count = l.text.chars().count() as f64;
    let off = |i: usize| ((i as f64 + 0.5) / count * l.width - along).abs();
    let spaces = l.text.char_indices().enumerate().filter(|(_, (_, c))| *c == ' ').map(|(i, (at, _))| (off(i), at));
    spaces.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|s| s.0 < 1.6 * l.em).map(|s| s.1)
}

/// `6` with a small `1` over a small `2` behind it is `6 1/2`.
pub(crate) fn fractions(mut lines: Vec<Line>) -> Vec<Line> {
    let t = boxes(&lines);
    let mut gone = vec![false; lines.len()];
    for i in 0..lines.len() {
        let Some(n) = lines.get(i).filter(|l| digits(l)).cloned() else { continue };
        if gone.get(i).copied().unwrap_or(true) {
            continue;
        }
        let around = near(&t, &lines, &n.bounds().expand(2.5 * n.em));
        // Under it, one more of the same size.
        let under = around.iter().find(|(j, d)| {
            let off = d.middle() - n.middle();
            *j != i && digits(d) && (d.em / n.em - 1.0).abs() < 0.05 && d.dir.dot(n.dir) > 0.999 && off.dot(n.dir).abs() < 0.35 * n.em && {
                let below = -off.dot(n.up) / n.em;
                (0.7..1.6).contains(&below)
            }
        });
        let Some((j, d)) = under else { continue };
        let middle = n.middle().mid(d.middle());
        // And the text before them, larger, at half their height.
        let before = around.iter().find(|(k, b)| {
            let off = middle - b.end();
            *k != i && k != j && b.em > 1.2 * n.em && b.dir.dot(n.dir) > 0.999 && (-0.1..1.2).contains(&(off.dot(b.dir) / b.em)) && {
                let high = off.dot(b.up) / b.capital;
                (0.0..1.0).contains(&high)
            }
        });
        let Some((k, _)) = before else {
            // Or in the gap that a larger line leaves for it.
            let gap = around.iter().filter(|(k, _)| *k != i && k != j).find_map(|(k, b)| Some((*k, gap_at(b, &n, middle)?)));
            let (j, part) = (*j, format!(" {}/{}", n.text, d.text));
            if let Some((b, at)) = gap.and_then(|(k, at)| Some((lines.get_mut(k)?, at))) {
                let mark = b.text.get(at + 1..).is_some_and(|t| t.starts_with(['"', '\'', '\u{201d}']));
                b.text.replace_range(at..at + 1, &if mark { part } else { part + " " });
                for m in [i, j] {
                    if let Some(g) = gone.get_mut(m) {
                        *g = true;
                    }
                }
            }
            continue;
        };
        let (j, k, part) = (*j, *k, format!(" {}/{}", n.text, d.text));
        let end = n.end().dot(n.dir).max(d.end().dot(n.dir));
        // What goes on behind them: the inch mark.
        let after = around.iter().find(|(m, a)| {
            let gap = a.at.dot(a.dir) - end;
            ![i, j, k].contains(m)
                && a.text.starts_with(['"', '\'', '\u{201d}'])
                && a.dir.dot(n.dir) > 0.999
                && (-0.3..0.8).contains(&(gap / n.em))
                && {
                    let high = (a.at - middle).dot(a.up).abs() / a.em;
                    high < 1.0
                }
        });
        let tail = after.map(|(m, a)| (*m, a.text.clone(), a.end().dot(n.dir)));
        let reach = tail.as_ref().map_or(end, |t| t.2.max(end));
        if let Some(b) = lines.get_mut(k) {
            b.text.push_str(&part);
            if let Some((_, t, _)) = &tail {
                b.text.push_str(t);
            }
            b.width = b.width.max(reach - b.at.dot(b.dir));
        }
        for m in [Some(i), Some(j), tail.map(|t| t.0)].into_iter().flatten() {
            if let Some(g) = gone.get_mut(m) {
                *g = true;
            }
        }
    }
    let mut keep = gone.iter().map(|g| !*g);
    lines.retain(|_| keep.next().unwrap_or(true));
    lines
}

/// Lines under each other that belong together. `ruled`: whether a line is drawn between two points.
pub(crate) fn paragraphs(lines: Vec<Line>, ruled: &dyn Fn(Vec2, Vec2) -> bool) -> Vec<Words> {
    let t = boxes(&lines);
    // Another text on the same line: a table without lines, or the number of a note.
    let mates: Vec<bool> = lines
        .iter()
        .map(|l| {
            let wide = Bounds2::from_points([l.at - l.dir * (12.0 * l.em), l.end() + l.dir * (12.0 * l.em), l.middle()]);
            near(&t, &lines, &wide).iter().any(|(_, o)| {
                let off = o.at - l.at;
                !std::ptr::eq(*o, l) && o.dir.dot(l.dir) > 0.999 && off.dot(l.up).abs() < 0.2 * l.em && off.dot(l.dir).abs() > 0.5 * l.em
            })
        })
        .collect();
    let mut next: Vec<Option<usize>> = vec![None; lines.len()];
    let mut held = vec![false; lines.len()];
    for (i, l) in lines.iter().enumerate() {
        if l.hidden {
            continue;
        }
        let low = l.at - l.up * (2.0 * l.em);
        let below = Bounds2::from_points([low, low + l.dir * l.em, l.at + l.dir * l.em]);
        let mut best: Option<(f64, usize)> = None;
        for (j, o) in near(&t, &lines, &below) {
            let off = o.at - l.at;
            let (along, down) = (off.dot(l.dir) / l.em, -off.dot(l.up) / l.em);
            let same = o.font == l.font && o.color == l.color && o.layer == l.layer && (o.em / l.em - 1.0).abs() < 0.03 && o.dir.dot(l.dir) > 0.9998;
            if j != i && same && !o.hidden && along.abs() < 0.25 && (0.95..1.95).contains(&down) && best.is_none_or(|(d, _)| down < d) {
                best = Some((down, j));
            }
        }
        if let Some((_, j)) = best
            && let (Some(n), Some(h), Some(o)) = (next.get_mut(i), held.get_mut(j), lines.get(j))
            && !*h
            && !ruled(l.at + l.dir * l.em * 0.5, o.at + o.dir * o.em * 0.5)
        {
            *n = Some(j);
            *h = true;
        }
    }
    let mut out = Vec::new();
    for i in 0..lines.len() {
        if held.get(i).copied().unwrap_or(true) {
            continue;
        }
        let mut row = vec![i];
        let mut j = i;
        while let Some(n) = next.get(j).copied().flatten() {
            row.push(n);
            j = n;
        }
        let paired = row.iter().filter(|i| mates.get(**i).copied().unwrap_or(false)).count();
        let table = row.len() > 1 && paired * 10 > row.len() * 6;
        // The distance must stay the same.
        let mut part: Vec<Line> = Vec::new();
        let mut step = 0.0;
        for l in row.iter().filter_map(|i| lines.get(*i)) {
            let down = part.last().map_or(0.0, |p| p.at.dist(l.at));
            if table || (part.len() > 1 && (down - step).abs() > 0.08 * step) {
                out.extend((!part.is_empty()).then(|| Words { lines: std::mem::take(&mut part) }));
            } else if part.len() == 1 {
                step = down;
            }
            part.push(l.clone());
        }
        out.extend((!part.is_empty()).then_some(Words { lines: part }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::Ink;
    use crate::text::{lines, tests::write};

    fn of(texts: &[(&str, f64, f64, f64)]) -> Vec<Line> {
        let mut ink = Ink::default();
        for (t, x, y, em) in texts {
            write(&mut ink, t, Vec2::new(*x, *y), *em, 0.0);
        }
        lines(&ink)
    }

    #[test]
    fn stacked_fractions_go_back_into_their_line() {
        let got = fractions(of(&[("12'-6", 0.0, 0.0, 10.0), ("1", 27.0, 5.0, 6.0), ("2", 27.0, -2.0, 6.0), ("\"", 31.0, 0.0, 10.0)]));
        assert_eq!(got.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["12'-6 1/2\""]);
        // Two numbers under each other are just that.
        assert_eq!(fractions(of(&[("1", 0.0, 5.0, 6.0), ("2", 0.0, -2.0, 6.0)])).len(), 2);
    }

    #[test]
    fn notes_are_a_paragraph_and_a_table_is_not() {
        let no = |_: Vec2, _: Vec2| false;
        let notes = of(&[
            ("All walls are", 10.0, 100.0, 10.0),
            ("of concrete", 10.0, 86.0, 10.0),
            ("blocks.", 10.0, 72.0, 10.0),
            ("Title", 10.0, 130.0, 10.0),
        ]);
        let got = paragraphs(notes.clone(), &no);
        assert_eq!(got.iter().map(|w| w.lines.len()).collect::<Vec<_>>(), [1, 3]);
        let Some(Shape::Words { at, spacing, lines, .. }) = got[1].shape(0) else { panic!() };
        assert!(at.near(Vec2::new(10.0, 107.0), 1e-9) && (spacing - 14.0).abs() < 1e-9 && lines[2] == "blocks.");
        assert_eq!(paragraphs(notes, &|_, _| true).len(), 4);
        let table = of(&[("W1", 0.0, 0.0, 10.0), ("4'-0\"", 40.0, 0.0, 10.0), ("W2", 0.0, -15.0, 10.0), ("5'-0\"", 40.0, -15.0, 10.0)]);
        assert_eq!(paragraphs(table, &no).len(), 4);
    }
}
