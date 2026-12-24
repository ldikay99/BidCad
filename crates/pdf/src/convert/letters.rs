//! Letters that the file holds only as shapes: they are found and said, not guessed.

use bidcad_geom::Bounds2;

use super::{Item, Kind};
use crate::plan::{Plan, PlanDoubt, Shape};
use crate::{PdfDoubtCode, PdfPart};

/// Points: how high drawn letters are.
const HIGH: std::ops::Range<f64> = 2.5..40.0;
/// Fewer in a row are a symbol.
const LEAST: usize = 4;
/// With more real texts than this a sheet's thin lines are not looked at.
const TEXTS: usize = 20;

struct Candidate {
    item: usize,
    b: Bounds2,
    /// More than a simple polygon.
    rich: bool,
}

/// Gives shapes that stand in a row like letters their own part.
pub(crate) fn mark(items: &mut [Item], texts: usize) {
    let mut found = Vec::new();
    let mut c: Vec<Candidate> = Vec::new();
    for (item, i) in items.iter().enumerate() {
        let Shape::Fill(rings) = &i.shape else { continue };
        let corners: usize = rings.iter().map(Vec::len).sum();
        if HIGH.contains(&i.bounds.height()) && i.bounds.width() < 1.8 * i.bounds.height() && corners > 3 {
            c.push(Candidate { item, b: i.bounds, rich: corners > 8 || rings.len() > 1 });
        } else if HIGH.contains(&i.bounds.height()) && rings.len() >= LEAST && corners > 10 * rings.len() {
            // A whole word in one shape.
            found.push(item);
        }
    }
    found.extend(rows(c));
    if texts < TEXTS {
        found.extend(rows(strokes(items)));
    }
    for i in found {
        if let Some(i) = items.get_mut(i) {
            i.part = Some(PdfPart::DrawnLetters);
        }
    }
}

/// Small shapes of lines that touch each other, one candidate for all lines of each.
fn strokes(items: &[Item]) -> Vec<Candidate> {
    let small: Vec<(usize, Bounds2)> = items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.kind == Kind::Line && i.look.dash.is_none() && i.bounds.height() < 16.0 && i.bounds.width() < 16.0)
        .map(|(n, i)| (n, i.bounds))
        .collect();
    let tree = bidcad_geom::BoxTree::bulk_load(
        small.iter().enumerate().map(|(n, (_, b))| ([b.min.x, b.min.y], [b.max.x, b.max.y], u32::try_from(n).unwrap_or(u32::MAX))).collect(),
    );
    let mut met = vec![false; small.len()];
    let mut out = Vec::new();
    for n in 0..small.len() {
        let mut open = vec![n];
        let mut all = Vec::new();
        let mut b = Bounds2::EMPTY;
        while let Some(k) = open.pop() {
            let Some(m) = met.get_mut(k).filter(|m| !**m) else { continue };
            *m = true;
            let Some((item, k)) = small.get(k) else { continue };
            all.push(*item);
            b = b.union(k);
            let k = k.expand(0.15);
            tree.for_each_in([k.min.x, k.min.y], [k.max.x, k.max.y], &mut |k| open.push(k as usize));
        }
        if !all.is_empty() && all.len() <= 24 && HIGH.contains(&b.height()) && b.width() < 1.8 * b.height() {
            let rich = all.len() > 1;
            out.extend(all.into_iter().map(|item| Candidate { item, b, rich }));
        }
    }
    out
}

/// The items of candidates that stand in rows of the same height.
fn rows(mut c: Vec<Candidate>) -> Vec<usize> {
    c.sort_by(|a, b| (a.b.min.y / 2.0).round().total_cmp(&(b.b.min.y / 2.0).round()).then(a.b.min.x.total_cmp(&b.b.min.x)));
    let goes_on = |a: &Candidate, b: &Candidate| {
        let (h, k) = (a.b.height(), b.b.height());
        let gap = b.b.min.x - a.b.max.x;
        a.b == b.b || ((a.b.min.y - b.b.min.y).abs() < 0.15 * h.max(k) && h.max(k) < 1.5 * h.min(k) && (-0.2 * h..0.9 * h).contains(&gap))
    };
    let mut out = Vec::new();
    for row in c.chunk_by(goes_on) {
        let mut b: Vec<(Bounds2, bool)> = row.iter().map(|c| (c.b, c.rich)).collect();
        b.dedup_by(|a, b| a.0 == b.0);
        if b.len() >= LEAST && b.iter().filter(|c| c.1).count() * 2 >= b.len() {
            out.extend(row.iter().map(|c| c.item));
        }
    }
    out
}

pub(crate) fn doubt(plan: &mut Plan, items: &[Item]) {
    let of: Vec<u32> =
        items.iter().enumerate().filter(|(_, i)| i.part == Some(PdfPart::DrawnLetters)).filter_map(|(n, _)| u32::try_from(n).ok()).collect();
    if !of.is_empty() {
        let count = of.len();
        let message =
            format!("{count} shapes look like letters that the file only draws: they are on the layer \"PDF Drawn letters\" as shapes, not as text.");
        plan.doubts.push(PlanDoubt { objects: of, ..PlanDoubt::new(PdfDoubtCode::LettersDrawn, message).with("count", count) });
    }
}
