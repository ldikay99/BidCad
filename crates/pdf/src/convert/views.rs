//! The views of a sheet: which drawing each scale note belongs to, and whether its dimensions agree.

use std::collections::BTreeMap;

use bidcad_geom::{Bounds2, Vec2};

use super::areas::{Thing, divide};
use super::dims::{self, Dim};
use super::parts::Found;
use super::{Item, Kind};
use crate::plan::{PlanDoubt, PlanView, Shape};
use crate::scale::{self, Note, Unit};
use crate::text::Line;
use crate::{PdfDoubtCode, PdfPart, PdfSure};

/// Points: things nearer than this belong together. Two views can be 15 points apart.
const CELL: f64 = 5.0;
/// Points: texts stand this far outside of the lines of their view.
const ROUND: f64 = 24.0;

struct Caption<'a> {
    note: Note,
    at: Bounds2,
    title: Option<&'a Line>,
}

/// Finds the views, gives every item its own, and says what is doubtful. The first view is the sheet's: the title
/// block and all that is in no other goes with it. With each doubt come the places of the texts it is about.
pub(crate) fn find(
    items: &mut [Item],
    texts: &[Line],
    size: Vec2,
    found: &Found,
    given: Option<&str>,
) -> (Vec<PlanView>, Vec<(PlanDoubt, Vec<Vec2>)>) {
    let mut captions = captions(texts, found);
    let mut whole = captions.is_empty();
    if whole {
        // What the title block says counts for all of the sheet, when it says one scale.
        let block = |t: &&Line| found.part_of(&t.bounds()) == Some(PdfPart::TitleBlock);
        let mut said = texts.iter().filter(block).filter_map(|t| scale::note(&t.text)).filter(|n| n.ratio.is_some());
        if let Some(note) = said.next().filter(|n| said.all(|o| o.ratio == n.ratio)) {
            captions.push(Caption { note, at: Bounds2::EMPTY, title: None });
        } else {
            whole = false;
        }
    }
    let clusters = clusters(items, size);
    // Which caption each group of things and each text belongs to.
    let words: Vec<usize> = items.iter().enumerate().filter(|(_, i)| i.kind == Kind::Text && i.part.is_none()).map(|(n, _)| n).collect();
    let (of, of_words) = if captions.len() > 1 {
        let of_word = |n: &usize| items.get(*n).map_or(Bounds2::EMPTY, |i| i.bounds);
        let things: Vec<(Bounds2, Thing)> = clusters
            .iter()
            .map(|c| (c.bounds, Thing::Group))
            .chain(words.iter().map(|n| (of_word(n), Thing::Word)))
            .chain(captions.iter().enumerate().map(|(n, c)| (c.at, Thing::Name(n))))
            .collect();
        let mut of = divide(&things, &found.parting, size);
        let of_words = of.split_off(clusters.len());
        (of, of_words)
    } else {
        // One caption has it all, and so has the scale of the title block.
        let own = (whole || !captions.is_empty()).then_some(0);
        (vec![own; clusters.len()], vec![own; words.len()])
    };
    let mut views: Vec<PlanView> = captions
        .iter()
        .enumerate()
        .map(|(n, c)| {
            let area = clusters.iter().zip(&of).filter(|(_, o)| **o == Some(n)).fold(c.at, |b, (c, _)| b.union(&c.bounds));
            // Its texts too, so that it finds room beside the others.
            let texts = words.iter().zip(&of_words).filter(|(_, o)| captions.len() > 1 && **o == Some(n));
            let area = texts.filter_map(|(i, _)| items.get(*i)).fold(area, |b, i| b.union(&i.bounds));
            let area = if area.is_empty() { Bounds2::new(Vec2::ZERO, size) } else { area };
            let title = c.title.map(|t| t.text.clone());
            PlanView { title, scale: Some(c.note.text.clone()), ratio: c.note.ratio.unwrap_or(1.0), area, ..PlanView::default() }
        })
        .collect();
    if views.is_empty() {
        let area = clusters.iter().fold(Bounds2::EMPTY, |b, c| b.union(&c.bounds));
        let area = if area.is_empty() { Bounds2::new(Vec2::ZERO, size) } else { area };
        views.push(PlanView { area, ..PlanView::default() });
    }
    // A length in a table or a note is of something else.
    let free: Vec<&Line> = texts.iter().filter(|t| found.part_of(&t.bounds()).is_none()).collect();
    let dims = dims::find(items, &free);
    let mut doubts = Vec::new();
    let given = given.and_then(scale::given);
    for (n, v) in views.iter_mut().enumerate() {
        let not_to_scale = captions.get(n).is_some_and(|c| c.note.ratio.is_none());
        let alone = captions.len() < 2;
        let own: Vec<&Dim> = dims.iter().filter(|d| alone || v.area.expand(ROUND).contains(d.at)).collect();
        judge(v, &own, given, not_to_scale, captions.is_empty(), &mut doubts);
    }
    // A page of tables or text has no scale: nothing to ask about.
    if clusters.is_empty() {
        doubts.clear();
    }
    // The largest first: the sheet goes with it.
    let weight = |v: &PlanView| v.area.width() * v.area.height();
    let main = (0..views.len()).max_by(|a, b| views.get(*a).map_or(0.0, weight).total_cmp(&views.get(*b).map_or(0.0, weight))).unwrap_or(0);
    // What stands in an area without a caption goes with the sheet.
    let homes = clusters.iter().zip(&of).flat_map(|(c, o)| c.items.iter().map(move |i| (i, o))).chain(words.iter().zip(&of_words));
    for (i, o) in homes {
        if let Some(i) = items.get_mut(*i) {
            i.view = u16::try_from(o.unwrap_or(main)).unwrap_or(0);
        }
    }
    if main != 0 {
        views.swap(0, main);
        let main = u16::try_from(main).unwrap_or(0);
        for i in items.iter_mut().filter(|i| i.part.is_none()) {
            i.view = if i.view == 0 {
                main
            } else if i.view == main {
                0
            } else {
                i.view
            };
        }
    }
    arrange(&mut views, size);
    (views, doubts)
}

/// Scale notes under drawings, with the title that each stands under.
fn captions<'a>(texts: &'a [Line], found: &Found) -> Vec<Caption<'a>> {
    let mut out: Vec<Caption<'a>> = Vec::new();
    for t in texts {
        let part = found.part_of(&t.bounds());
        let Some(note) = scale::note(&t.text).filter(|_| part.is_none()) else { continue };
        let title = texts
            .iter()
            .filter(|o| {
                let up = (o.at - t.at).dot(t.up) / t.em;
                let along = (o.at - t.at).dot(t.dir) / t.em;
                o.capital > 1.05 * t.capital
                    && o.dir.dot(t.dir) > 0.99
                    && (0.5..5.0).contains(&up)
                    && (-8.0..8.0).contains(&along)
                    && scale::note(&o.text).is_none()
            })
            .filter(|o| o.text.chars().filter(|c| c.is_alphabetic()).count() > 2)
            .min_by(|a, b| a.at.dist(t.at).total_cmp(&b.at.dist(t.at)));
        let at = title.map_or(t.bounds(), |o| t.bounds().union(&o.bounds()));
        out.push(Caption { note, at, title });
    }
    out
}

struct Cluster {
    bounds: Bounds2,
    items: Vec<usize>,
}

/// Groups of things that touch or nearly do.
fn clusters(items: &[Item], size: Vec2) -> Vec<Cluster> {
    let (w, h) = ((size.x / CELL).ceil().clamp(1.0, 4000.0) as usize, (size.y / CELL).ceil().clamp(1.0, 4000.0) as usize);
    let cell = |p: Vec2| ((p.x / CELL).clamp(0.0, w as f64 - 1.0) as usize, (p.y / CELL).clamp(0.0, h as f64 - 1.0) as usize);
    let mut of: Vec<usize> = (0..w * h).collect();
    let mut used = vec![false; w * h];
    fn root(of: &mut [usize], mut i: usize) -> usize {
        while let Some(up) = of.get(i).copied().filter(|u| *u != i) {
            let above = of.get(up).copied().unwrap_or(up);
            if let Some(o) = of.get_mut(i) {
                *o = above;
            }
            i = above;
        }
        i
    }
    let free = |i: &Item| i.part.is_none() && i.kind != Kind::Text && i.bounds.is_finite();
    let mut homes: Vec<(usize, usize)> = Vec::new();
    for (n, i) in items.iter().enumerate().filter(|(_, i)| free(i)) {
        let mut last: Option<usize> = None;
        let mut touch = |p: Vec2, of: &mut Vec<usize>| {
            let (x, y) = cell(p);
            let c = y * w + x;
            if let Some(u) = used.get_mut(c) {
                *u = true;
            }
            if let Some(l) = last {
                let (a, b) = (root(of, l), root(of, c));
                if let Some(o) = of.get_mut(a.max(b)) {
                    *o = a.min(b);
                }
            } else {
                homes.push((n, c));
            }
            last = Some(c);
        };
        for (a, b) in outline(&i.shape, &i.bounds) {
            let steps = (a.dist(b) / (0.5 * CELL)).ceil().clamp(1.0, 8000.0) as usize;
            (0..=steps).for_each(|k| touch(a.lerp(b, k as f64 / steps as f64), &mut of));
        }
    }
    // Cells side by side.
    for y in 0..h {
        for x in 0..w {
            let c = y * w + x;
            for (dx, dy) in [(1, 0), (0, 1), (1, 1), (usize::MAX, 1)] {
                let (Some(nx), ny) = (if dx == usize::MAX { x.checked_sub(1) } else { Some(x + dx) }, y + dy) else { continue };
                let d = ny * w + nx;
                if nx < w && ny < h && used.get(c) == Some(&true) && used.get(d) == Some(&true) {
                    let (a, b) = (root(&mut of, c), root(&mut of, d));
                    if let Some(o) = of.get_mut(a.max(b)) {
                        *o = a.min(b);
                    }
                }
            }
        }
    }
    let mut out: BTreeMap<usize, Cluster> = BTreeMap::new();
    for (n, c) in homes {
        let k = out.entry(root(&mut of, c)).or_insert(Cluster { bounds: Bounds2::EMPTY, items: Vec::new() });
        k.items.push(n);
        if let Some(i) = items.get(n) {
            k.bounds = k.bounds.union(&i.bounds);
        }
    }
    out.into_values().collect()
}

/// Lines that go where the shape is.
fn outline(s: &Shape, b: &Bounds2) -> Vec<(Vec2, Vec2)> {
    match s {
        Shape::Line(a, z) => vec![(*a, *z)],
        Shape::Poly { corners, closed } => {
            corners.iter().zip(corners.iter().skip(1).chain(corners.first().filter(|_| *closed))).map(|(a, b)| (a.0, b.0)).collect()
        }
        Shape::Curve(p) => p.iter().zip(p.iter().skip(1)).map(|(a, b)| (*a, *b)).collect(),
        _ => {
            let [p, q, r, s] = b.corners();
            vec![(p, q), (q, r), (r, s), (s, p)]
        }
    }
}

/// Compares what is written with what the dimensions say.
fn judge(v: &mut PlanView, dims: &[&Dim], given: Option<f64>, not_to_scale: bool, no_note: bool, doubts: &mut Vec<(PlanDoubt, Vec<Vec2>)>) {
    const BARE: [Unit; 3] = [Unit::Millimetres, Unit::Metres, Unit::Centimetres];
    let agrees = |d: &Dim, r: f64| BARE.iter().any(|u| (d.ratio(*u) / r - 1.0).abs() <= d.slack());
    let name = v.title.clone().map(|t| format!("\"{t}\"")).unwrap_or_else(|| "The sheet".into());
    let title = v.title.clone();
    let mut doubt = |code: PdfDoubtCode, message: String, values: &[(&str, String)], at: Vec<Vec2>| {
        let named = title.iter().map(|t| ("view", t.clone())).chain(values.iter().cloned());
        doubts.push((named.fold(PlanDoubt::new(code, message), |d, (k, v)| d.with(k, v)), at));
    };
    if let Some(r) = given {
        v.ratio = r;
        v.sure = PdfSure::Sure;
        v.scale = Some(scale::written(r));
        v.agree = dims.iter().filter(|d| agrees(d, r)).count() as u32;
        v.disagree = dims.iter().filter(|d| d.unit != Unit::None && !agrees(d, r)).count() as u32;
        return;
    }
    let vote = dims::vote(dims, &BARE);
    if no_note || not_to_scale {
        match vote {
            // A scale that no plan has needs more to be believed: a sheet that was printed to fit its paper.
            Some((r, n)) if n >= 3 && n * 2 >= dims.len() && (dims::near_usual(r).is_some() || n >= 6 && n * 5 >= dims.len() * 4) => {
                let r = dims::near_usual(r).unwrap_or(r);
                v.ratio = r;
                v.scale = Some(scale::written(r));
                v.sure = PdfSure::Likely;
                v.agree = n as u32;
                v.disagree = (dims.len() - n) as u32;
            }
            _ => {
                v.ratio = 1.0;
                v.sure = PdfSure::Unknown;
                let why = if not_to_scale { "says that it is not to scale" } else { "has no scale written on it, nor dimensions that tell one" };
                let code = if not_to_scale { PdfDoubtCode::NotToScale } else { PdfDoubtCode::ScaleMissing };
                doubt(
                    code,
                    format!("{name} {why}: it came in at its size on paper. Give two points and the length between them (PDF.SCALE)."),
                    &[],
                    Vec::new(),
                );
            }
        }
        return;
    }
    let good = dims.iter().filter(|d| agrees(d, v.ratio)).count();
    // Another number beside a line is not always its length: only those with a unit speak against it.
    let bad = dims.iter().filter(|d| d.unit != Unit::None && !agrees(d, v.ratio)).count();
    (v.agree, v.disagree) = (good as u32, bad as u32);
    // A number can be of another line than the one it stands at, or be a name ("8 in block" is 7 5/8): only when
    // most of them say one other scale is the written one in doubt.
    let other = vote.map(|(r, n)| (dims::near_usual(r).unwrap_or(r), n)).filter(|(r, n)| {
        let far = (r / v.ratio).max(v.ratio / r);
        let usual = dims::near_usual(*r).is_some() || *n >= 6 && *n * 5 >= dims.len() * 4;
        usual && far > 1.12 && *n >= 3 && *n > good && *n * 2 > dims.len()
    });
    v.sure = if other.is_some() {
        PdfSure::Doubtful
    } else if good >= 2 && good >= 2 * bad {
        PdfSure::Sure
    } else {
        PdfSure::Likely
    };
    if let Some((r, n)) = other {
        let written = v.scale.clone().unwrap_or_default();
        let values = [("count", n.to_string()), ("of", dims.len().to_string()), ("other", scale::written(r)), ("written", written.clone())];
        doubt(
            PdfDoubtCode::ScaleDiffers,
            format!(
                "{name} is written as {written}, but {n} of its {} dimensions say {}. Check it with two points and a length (PDF.SCALE).",
                dims.len(),
                scale::written(r)
            ),
            &values,
            dims.iter().filter(|d| !agrees(d, v.ratio)).map(|d| d.at).collect(),
        );
    }
}

/// Where each view goes when every one has its true size: the sheet as large as its main view makes it, smaller
/// views in their place, larger ones beside it.
fn arrange(views: &mut [PlanView], size: Vec2) {
    let Some(main) = views.first().cloned() else { return };
    let edge = 0.03 * size.x * main.factor();
    let mut right = size.x * main.factor() + edge;
    for v in views.iter_mut().skip(1) {
        if v.ratio <= main.ratio * 1.0001 {
            v.from = v.area.center();
            v.to = main.place(v.area.center());
        } else {
            v.from = v.area.min;
            v.to = Vec2::new(right, 0.0);
            right += v.area.width() * v.factor() + edge;
        }
    }
}
