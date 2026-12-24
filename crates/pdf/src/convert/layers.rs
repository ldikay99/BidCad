//! A layer for every object: the file's own, else one by color and weight with a name that says so.

use std::collections::HashMap;

use super::{Item, Kind, Look, on_layer};
use crate::ink::Tint;
use crate::plan::{Plan, PlanLayer, PlanObject, PlanStyle};
use crate::{PdfLayers, PdfPart};

/// Most layers by color and weight: a drawing with more colors than this has shades of a few.
const MOST: usize = 64;

pub(crate) fn part_name(p: PdfPart) -> &'static str {
    match p {
        PdfPart::TitleBlock => "PDF Title block",
        PdfPart::Notes => "PDF Notes",
        PdfPart::Tables => "PDF Tables",
        PdfPart::Legends => "PDF Legends",
        PdfPart::Pictures => "PDF Pictures",
        PdfPart::Fills => "PDF Fills",
        PdfPart::DrawnLetters => "PDF Drawn letters",
    }
}

/// Fills in the layers and the objects of `plan`, one object for each item.
pub(crate) fn give(plan: &mut Plan, items: &[Item], names: &[String], how: PdfLayers) {
    let own = how == PdfLayers::Auto && items.iter().filter(|i| on_layer(i)).count() * 2 > items.iter().filter(|i| i.part.is_none()).count();
    let shades = items
        .iter()
        .filter(|i| i.part.is_none())
        .map(|i| (i.kind, tone(i.look.color), weight(&i.look)))
        .collect::<std::collections::HashSet<_>>()
        .len()
        > MOST;
    let name = |i: &Item| -> String {
        if let Some(p) = i.part {
            return part_name(p).to_string();
        }
        if how == PdfLayers::One {
            return "PDF".to_string();
        }
        if own && on_layer(i) {
            return names.get(usize::from(i.layer)).cloned().unwrap_or_else(|| "PDF".into());
        }
        let color = tone(i.look.color);
        match i.kind {
            Kind::Line if shades => format!("PDF {color}"),
            Kind::Line => format!("PDF {color} {}", weight(&i.look)),
            Kind::Fill => format!("PDF Fill {}", color.to_lowercase()),
            Kind::Text if color == "Black" => "PDF Text".to_string(),
            Kind::Text => format!("PDF Text {}", color.to_lowercase()),
            Kind::Picture => part_name(PdfPart::Pictures).to_string(),
        }
    };
    // The look that most of a layer has is the layer's; the others say theirs.
    let mut of: HashMap<String, (usize, HashMap<Look, usize>, Option<PdfPart>)> = HashMap::new();
    let mine: Vec<String> = items.iter().map(name).collect();
    for (i, n) in items.iter().zip(&mine) {
        let next = of.len();
        let l = of.entry(n.clone()).or_insert_with(|| (next, HashMap::new(), i.part));
        *l.1.entry(Look { clear: 0, ..i.look }).or_default() += if i.kind == Kind::Line { 2 } else { 1 };
    }
    let mut list: Vec<(String, usize, Look, Option<PdfPart>)> = of
        .into_iter()
        .map(|(n, (at, looks, part))| {
            let look = looks
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
                .map_or(Look { color: [0; 3], width: 0, dash: None, clear: 0 }, |l| l.0);
            (n, at, look, part)
        })
        .collect();
    list.sort_by_key(|l| l.1);
    let index: HashMap<&str, (u16, Look)> =
        list.iter().enumerate().map(|(n, l)| (l.0.as_str(), (u16::try_from(n).unwrap_or(u16::MAX), l.2))).collect();
    plan.objects = items
        .iter()
        .zip(&mine)
        .map(|(i, n)| {
            let (layer, look) = index.get(n.as_str()).copied().unwrap_or((0, i.look));
            let line = i.kind == Kind::Line;
            let dash = match i.look.dash {
                _ if !line || i.look.dash == look.dash => PlanStyle::Layer,
                Some(d) => PlanStyle::Dash(d),
                None => PlanStyle::Solid,
            };
            PlanObject {
                layer,
                view: i.view,
                color: (i.look.color != look.color && i.kind != Kind::Picture).then_some(i.look.color),
                weight: (line && i.look.width != look.width).then_some(i.look.points()),
                dash,
                clear: u16::from(i.look.clear.min(90)),
                shape: i.shape.clone(),
            }
        })
        .collect();
    plan.layers = list
        .iter()
        .map(|(n, _, look, part)| PlanLayer {
            name: n.clone(),
            color: look.color,
            weight: (look.width > 0).then(|| look.points()),
            dash: look.dash,
            part: *part,
        })
        .collect();
}

/// Widths of lines as drawings have them, hundredths of a millimeter.
const WIDTHS: [u32; 24] = [0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211];

fn weight(l: &Look) -> String {
    let mm = l.points() * 25.4 / 72.0 * 100.0;
    let w = WIDTHS.iter().min_by(|a, b| (f64::from(**a) - mm).abs().total_cmp(&(f64::from(**b) - mm).abs())).copied().unwrap_or(25);
    format!("{}.{:02} mm", w / 100, w % 100)
}

/// The name of a color as people say it.
fn tone(c: Tint) -> String {
    let [r, g, b] = c.map(|v| f64::from(v) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let light = (max + min) / 2.0;
    let rich = max - min;
    if max < 0.12 {
        return "Black".into();
    }
    if rich < 0.09 {
        return match light {
            l if l > 0.97 => "White".into(),
            l => format!("Gray {}%", ((1.0 - l) * 10.0).round() * 10.0),
        };
    }
    let turn = if max == r {
        ((g - b) / rich).rem_euclid(6.0)
    } else if max == g {
        (b - r) / rich + 2.0
    } else {
        (r - g) / rich + 4.0
    } * 60.0;
    let name = match turn {
        t if !(15.0..345.0).contains(&t) => "Red",
        t if t < 45.0 && light < 0.4 => "Brown",
        t if t < 45.0 => "Orange",
        t if t < 70.0 => "Yellow",
        t if t < 160.0 => "Green",
        t if t < 200.0 => "Cyan",
        t if t < 255.0 => "Blue",
        t if t < 290.0 => "Violet",
        _ => "Magenta",
    };
    if name != "Brown" && light < 0.3 {
        format!("Dark {}", name.to_lowercase())
    } else if light > 0.78 {
        format!("Light {}", name.to_lowercase())
    } else {
        name.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_weights_have_names() {
        let t = [[0, 0, 0], [255, 0, 0], [0, 0, 128], [128, 128, 128], [139, 69, 19], [255, 200, 200], [255, 255, 255]].map(tone);
        assert_eq!(t, ["Black", "Red", "Dark blue", "Gray 50%", "Brown", "Light red", "White"]);
        let w = |width| weight(&Look { color: [0; 3], width, dash: None, clear: 0 });
        assert_eq!([w(0), w(720), w(1417)], ["0.00 mm", "0.25 mm", "0.50 mm"]);
    }
}
