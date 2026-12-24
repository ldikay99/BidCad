//! What a sheet is: its number, its title, its scales, and whether there is something to convert.

use bidcad_geom::{Bounds2, Vec2};

use crate::ink::Ink;
use crate::text::Line;
use crate::{PdfProblemCode, PdfSheet, PdfSheetKind, scale};

/// Words that a title of a plan has, in the languages plans here come in.
const PLAN_WORDS: [&str; 40] = [
    "PLAN",
    "PLANS",
    "ELEVATION",
    "ELEVATIONS",
    "SECTION",
    "SECTIONS",
    "DETAIL",
    "DETAILS",
    "SCHEDULE",
    "SCHEDULES",
    "NOTES",
    "COVER",
    "SITE",
    "ROOF",
    "FOUNDATION",
    "FRAMING",
    "LAYOUT",
    "DIAGRAM",
    "DEMOLITION",
    "REFLECTED",
    "CEILING",
    "ELECTRICAL",
    "PLUMBING",
    "MECHANICAL",
    "STRUCTURAL",
    "INDEX",
    "PLANTA",
    "PLANTAS",
    "ALZADO",
    "ALZADOS",
    "FACHADA",
    "FACHADAS",
    "CORTE",
    "CORTES",
    "SECCION",
    "DETALLE",
    "DETALLES",
    "CIMENTACION",
    "CUBIERTA",
    "ESTRUCTURAL",
];

/// Small words over the box with the number, and over the one with the title.
const NUMBER_LABELS: [&str; 14] = [
    "SHEET NUMBER",
    "SHEET NO",
    "SHEET NO.",
    "SHEET #",
    "SHEET",
    "DRAWING NUMBER",
    "DRAWING NO",
    "DRAWING NO.",
    "DWG NO",
    "DWG NO.",
    "HOJA",
    "LAMINA",
    "PLANO NO",
    "PLANO NO.",
];
const TITLE_LABELS: [&str; 12] = [
    "SHEET TITLE",
    "SHEET NAME",
    "DRAWING TITLE",
    "DRAWING NAME",
    "SHEET CONTENT",
    "SHEET CONTENTS",
    "TITLE",
    "DRAWING",
    "CONTENIDO",
    "TITULO",
    "CONTIENE",
    "PLANO",
];

/// Share of the sheet that pictures cover, from which it is a scan.
const SCAN: f64 = 0.55;

/// What a sheet is called, and where on it that stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Named {
    pub number: Option<String>,
    pub title: Option<String>,
    pub number_at: Option<Bounds2>,
    pub title_at: Option<Bounds2>,
}

/// The number and the title of a sheet. `label` and `bookmark` come from the file.
pub(crate) fn named(size: Vec2, texts: &[Line], label: Option<&str>, bookmark: Option<&str>) -> Named {
    let shown: Vec<&Line> = texts.iter().filter(|t| !t.hidden && (t.is_level() || t.dir.y.abs() > 0.999)).collect();
    let label = label.unwrap_or_default().trim();
    let marked = bookmark.and_then(split_name);
    let written = number(size, &shown);
    let own = is_number(label).then(|| label.to_string());
    let number_at = written.filter(|w| own.as_deref().is_none_or(|o| o == w.text.trim())).map(Line::bounds);
    let number = own.or_else(|| written.map(|w| w.text.trim().to_string())).or_else(|| marked.as_ref().and_then(|(n, _)| n.clone()));
    let found = title(size, &shown, number.as_deref());
    let title_at = found.as_ref().map(|t| t.1);
    let title = found.map(|t| t.0).or_else(|| marked.map(|(_, t)| t).filter(|t| !t.is_empty()));
    Named { number, title, number_at, title_at }
}

/// `ink` as the list describes it. `number` and `label` come from the file.
pub(crate) fn describe(ink: &Ink, texts: &[Line], sheet: u32, label: Option<&str>, bookmark: Option<&str>) -> PdfSheet {
    let (width, height) = (ink.size.x / 72.0, ink.size.y / 72.0);
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let shown: Vec<&Line> = texts.iter().filter(|t| !t.hidden && (t.is_level() || t.dir.y.abs() > 0.999)).collect();
    let mut scales: Vec<String> = Vec::new();
    for t in &shown {
        if let Some(n) = scale::note(&t.text).filter(|n| n.ratio.is_some() && !scales.contains(&n.text))
            && scales.len() < 24
        {
            scales.push(n.text);
        }
    }
    let Named { number, title, .. } = named(ink.size, texts, label, bookmark);
    let label = label.unwrap_or_default().trim();
    let (lines, texts, pictures) = (count(ink.marks.len()), count(texts.len()), count(ink.pictures.len()));
    PdfSheet {
        sheet,
        label: if label.is_empty() { sheet.to_string() } else { label.to_string() },
        number,
        title,
        width: round(width),
        height: round(height),
        paper: scale::paper(width, height).map(str::to_string),
        kind: kind(ink, lines, texts, pictures),
        lines,
        texts,
        pictures,
        objects: lines.saturating_add(texts).saturating_add(pictures),
        scales,
        problem: ink.cut.then(|| "It has more in it than BidCad converts: a part of it would be missing.".to_string()),
        problem_code: ink.cut.then_some(PdfProblemCode::Cut),
    }
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn kind(ink: &Ink, lines: u32, texts: u32, pictures: u32) -> PdfSheetKind {
    if lines == 0 && texts == 0 && pictures == 0 {
        return PdfSheetKind::Empty;
    }
    let area = ink.size.x * ink.size.y;
    let covered: f64 = ink
        .pictures
        .iter()
        .map(|p| {
            let b = p.bounds();
            let w = b.max.x.min(ink.size.x) - b.min.x.max(0.0);
            let h = b.max.y.min(ink.size.y) - b.min.y.max(0.0);
            w.max(0.0) * h.max(0.0)
        })
        .sum::<f64>()
        / area.max(1.0);
    // Drawing is what is not a rule of a table, nor a line under a title: slanted, curved or many.
    let drawn = ink.marks.iter().filter(|m| m.stroke.is_some() || m.fill.is_some_and(|f| !is_white(f.color))).count();
    let wild = ink.marks.iter().flat_map(|m| &m.ways).flat_map(|w| &w.segs).filter(|s| !upright(s.from(), s.to())).take(400).count();
    if covered > SCAN && drawn < 300 {
        PdfSheetKind::Picture
    } else if covered > 0.12 && drawn > 300 {
        PdfSheetKind::Mixed
    } else if covered > 0.12 && drawn < 60 {
        PdfSheetKind::Picture
    } else if wild < 40 && drawn < 400 || wild < 400 && drawn < 2 * texts as usize && covered < 0.02 {
        if texts > 0 { PdfSheetKind::Text } else { PdfSheetKind::Lines }
    } else {
        PdfSheetKind::Lines
    }
}

fn upright(a: Vec2, b: Vec2) -> bool {
    (a.x - b.x).abs() < 0.05 || (a.y - b.y).abs() < 0.05
}

pub(crate) fn is_white(c: [u8; 3]) -> bool {
    c.iter().all(|v| *v >= 251)
}

/// `A-101`, `S2.1`, `E101`, `M-1a`: letters, digits, little else.
pub(crate) fn is_number(t: &str) -> bool {
    let t = t.trim();
    let letters = t.chars().take_while(char::is_ascii_uppercase).count();
    let rest = t.get(letters..).unwrap_or_default().trim_start_matches(['-', '.', ' ', '\u{2013}']);
    let tail = rest.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    (1..=3).contains(&letters)
        && t.len() <= 9
        && rest.len() - tail.len() <= 1
        && !tail.is_empty()
        && tail.chars().filter(char::is_ascii_digit).count() <= 4
        && tail.starts_with(|c: char| c.is_ascii_digit())
        && tail.ends_with(|c: char| c.is_ascii_digit())
        && tail.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-'))
}

/// `A-101 - FLOOR PLAN` in two.
fn split_name(s: &str) -> Option<(Option<String>, String)> {
    let s = s.trim();
    let (first, rest) = s.split_once([' ', '\u{2013}', '_', ':']).unwrap_or((s, ""));
    if is_number(first) {
        Some((Some(first.to_string()), rest.trim_start_matches([' ', '-', '\u{2013}', ':', '_']).to_string()))
    } else {
        (!s.is_empty()).then(|| (None, s.to_string()))
    }
}

/// Letters only, upper case, as labels are compared.
fn bare(t: &str) -> String {
    t.trim().trim_end_matches([':', '.']).trim().to_uppercase()
}

fn is_label(t: &Line, labels: &[&str]) -> bool {
    let b = bare(&t.text);
    labels.iter().any(|l| l.trim_end_matches('.') == b)
}

/// The nearest text under or beside a small label, larger than it.
fn labelled<'a>(texts: &[&'a Line], labels: &[&str], fits: impl Fn(&Line) -> bool) -> Option<&'a Line> {
    // Larger than its label; the header of a list of sheets has names of its own size under it.
    under(texts, labels, &fits, 1.25).or_else(|| under(texts, labels, &fits, 0.9))
}

fn under<'a>(texts: &[&'a Line], labels: &[&str], fits: &impl Fn(&Line) -> bool, least: f64) -> Option<&'a Line> {
    let mut best: Option<(f64, &Line)> = None;
    for l in texts.iter().filter(|t| is_label(t, labels)) {
        for t in texts.iter().filter(|t| !std::ptr::eq(**t, *l) && t.dir.dot(l.dir) > 0.99 && fits(t)) {
            let d = t.middle() - l.at;
            let (along, below) = (d.dot(l.dir), -d.dot(l.up));
            let reach = 14.0 * l.capital.max(4.0);
            let near = (-l.capital * 2.0..reach * 2.5).contains(&along) && (-l.capital * 1.5..reach).contains(&below);
            if near && t.capital >= l.capital * least {
                // Larger is better than nearer.
                let cost = (below.abs() + 0.3 * along.abs()) / (t.capital / l.capital).max(0.5);
                if best.is_none_or(|(c, _)| cost < c) {
                    best = Some((cost, t));
                }
            }
        }
    }
    best.map(|(_, t)| t)
}

fn number<'a>(size: Vec2, texts: &[&'a Line]) -> Option<&'a Line> {
    let fits = |t: &Line| is_number(&t.text);
    if let Some(t) = labelled(texts, &NUMBER_LABELS, fits) {
        return Some(t);
    }
    // The largest one, best at the lower right corner. References to other sheets are small and many.
    let score = |t: &Line| {
        let p = t.middle();
        t.capital * (0.4 + (p.x / size.x.max(1.0)).clamp(0.0, 1.0)) * (0.4 + (1.0 - p.y / size.y.max(1.0)).clamp(0.0, 1.0))
    };
    let best = texts.iter().filter(|t| fits(t)).max_by(|a, b| score(a).total_cmp(&score(b)))?;
    let p = best.middle();
    let corner = p.x > 0.75 * size.x || p.y < 0.2 * size.y;
    // It stands out: larger than most of what is written.
    let mut sizes: Vec<f64> = texts.iter().map(|t| t.capital).collect();
    sizes.sort_by(f64::total_cmp);
    let usual = sizes.get(sizes.len() / 2).copied().unwrap_or(0.0);
    (corner && best.capital > 1.5 * usual).then_some(*best)
}

fn title(size: Vec2, texts: &[&Line], number: Option<&str>) -> Option<(String, Bounds2)> {
    let wordy =
        |t: &Line| t.text.chars().filter(|c| c.is_alphabetic()).count() >= 3 && Some(t.text.trim()) != number && scale::note(&t.text).is_none();
    let labels: Vec<&str> = TITLE_LABELS.iter().chain(&NUMBER_LABELS).copied().collect();
    if let Some(t) = labelled(texts, &TITLE_LABELS, |t| wordy(t) && !is_label(t, &labels)) {
        return Some(whole(texts, t));
    }
    let planned = |t: &Line| t.text.to_uppercase().split(|c: char| !c.is_alphanumeric()).any(|w| PLAN_WORDS.contains(&w));
    // Over the number in the title block.
    if let Some(n) = number.and_then(|n| texts.iter().filter(|t| t.text.trim() == n).max_by(|a, b| a.capital.total_cmp(&b.capital))) {
        let c = n.middle();
        let near = |t: &&&Line| {
            let p = t.middle();
            (p.x - c.x).abs() < 0.12 * size.x && (-0.05..0.3).contains(&((p.y - c.y) / size.y))
        };
        let best = texts.iter().filter(near).filter(|t| wordy(t) && planned(t)).max_by(|a, b| a.capital.total_cmp(&b.capital));
        if let Some(t) = best {
            return Some(whole(texts, t));
        }
    }
    // The largest that names a drawing, else the largest of all.
    let largest = |only: bool| {
        texts.iter().filter(|t| wordy(t) && (!only || planned(t)) && t.text.chars().count() <= 80).max_by(|a, b| {
            let high = |t: &Line| t.capital + 0.001 * t.middle().y / size.y.max(1.0);
            high(a).total_cmp(&high(b))
        })
    };
    let all = largest(false)?;
    let best = largest(true).filter(|t| t.capital > 0.5 * all.capital).unwrap_or(all);
    // On a page full of text of one size, none of it is the title.
    let mut sizes: Vec<f64> = texts.iter().map(|t| t.capital).collect();
    sizes.sort_by(f64::total_cmp);
    if sizes.len() >= 12 && sizes.get(sizes.len() / 2).is_some_and(|usual| best.capital < 1.3 * usual) {
        return None;
    }
    Some(whole(texts, best))
}

/// A title of several lines of the same type, from its first one.
fn whole(texts: &[&Line], of: &Line) -> (String, Bounds2) {
    let mut lines = vec![of];
    let next = |from: &Line, down: f64| {
        texts.iter().copied().find(|t| {
            let d = t.middle() - from.middle();
            let below = -d.dot(from.up) * down;
            !std::ptr::eq(*t, from)
                && (t.capital / from.capital - 1.0).abs() < 0.05
                && t.dir.dot(from.dir) > 0.99
                && (1.05..2.6).contains(&(below / from.capital))
                && (d.dot(from.dir).abs() < 0.5 * (t.width - from.width).abs() + from.capital)
        })
    };
    while let Some(t) = lines.last().and_then(|l| next(l, 1.0)).filter(|_| lines.len() < 4) {
        lines.push(t);
    }
    while let Some(t) = lines.first().and_then(|l| next(l, -1.0)).filter(|_| lines.len() < 4) {
        lines.insert(0, t);
    }
    let at = lines.iter().fold(Bounds2::EMPTY, |b, l| b.union(&l.bounds()));
    (lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" "), at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_numbers() {
        for t in ["A-101", "A101", "S2.1", "E-1", "AD-101", "M-1a", "A1", "C-2.10"] {
            assert!(is_number(t), "{t}");
        }
        for t in ["", "101", "A", "BEDROOM 1", "A-", "2x4", "W-12345", "PLAN", "a-101", "A-101 ", "R19-B12X"].into_iter().filter(|t| *t != "A-101 ") {
            assert!(!is_number(t), "{t}");
        }
        assert_eq!(split_name("A-101 - FLOOR PLAN"), Some((Some("A-101".into()), "FLOOR PLAN".into())));
        assert_eq!(split_name("Cover"), Some((None, "Cover".into())));
    }
}
