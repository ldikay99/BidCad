//! What is near the things on the handle, as faces they keep to; and the numbers people type.

use std::collections::HashSet;

use bidcad_engine::doc::{Category3d, Drawing, EntityKind, Handle, Model3d, Shape3d};
use bidcad_engine::geom::{Vec2, Vec3};
use bidcad_engine::{outline, wallpath, xf};
use bidcad_render_gpu::handle::Faces;

/// More things than this in the hand count as one box.
const MOST_APART: usize = 40;

/// The faces of an object, metres.
pub(crate) fn add(out: &mut Faces, m: &Model3d, metres: f64) {
    let whole = outline::box_of(m);
    let (lo, hi) = (whole.0 * metres, whole.1 * metres);
    if !(lo.is_finite() && hi.is_finite()) {
        return;
    }
    let z = (lo.z, hi.z);
    match (&m.shape, m.category) {
        (Shape3d::Camera { .. } | Shape3d::Tour { .. } | Shape3d::Light { .. }, _) => {}
        (Shape3d::Wall { path, closed, side, thickness, .. }, _) if outline::upright(&m.placement) => {
            let (l, r) = wallpath::faces(*side, *thickness);
            let at = |p: Vec2| m.placement.apply(p.to3(0.0)).xy() * metres;
            let n = path.len();
            for i in 0..if *closed { n } else { n.saturating_sub(1) } {
                let (Some(p), Some(q)) = (path.get(i), path.get((i + 1) % n.max(1))) else { continue };
                let d = q.p - p.p;
                // A round stretch has no face to keep to.
                if p.bulge != 0.0 || d.len() < 1e-9 {
                    continue;
                }
                let left = Vec2::new(-d.y, d.x) * (1.0 / d.len());
                let (a, b, c) = (at(p.p + left * l), at(q.p + left * l), at(p.p + left * r));
                let (along, across) = (b - a, c - a);
                let middle = (b + c) * 0.5;
                out.block(middle, along * (1.0 / along.len().max(1e-12)), Vec2::new(along.len() / 2.0, across.len() / 2.0), z);
            }
        }
        (_, Category3d::Floor | Category3d::Ceiling | Category3d::Roof | Category3d::Site) => out.slab(lo.xy(), hi.xy(), z),
        _ => {
            let own = outline::local_box(&m.shape, 0).filter(|_| outline::upright(&m.placement));
            let [x, y, ..] = xf::axes(&m.placement);
            match own {
                Some((a, b)) if x.xy().len() > 1e-12 && y.xy().len() > 1e-12 => {
                    let middle = m.placement.apply((a + b) * 0.5).xy() * metres;
                    let half = Vec2::new((b.x - a.x) * x.len(), (b.y - a.y) * y.len()) * (metres / 2.0);
                    out.block(middle, x.xy() * (1.0 / x.xy().len()), half, z);
                }
                _ => out.block((lo.xy() + hi.xy()) * 0.5, Vec2::new(1.0, 0.0), (hi.xy() - lo.xy()) * 0.5, z),
            }
        }
    }
}

/// The faces of what is in the hand, and those of everything else that is seen but `skip`, that comes along.
pub(crate) fn faces(doc: &Drawing, hand: &[Handle], skip: &[Handle], metres: f64) -> (Faces, Faces) {
    let set: HashSet<Handle> = hand.iter().copied().collect();
    let (mut mine, mut others) = (Faces::default(), Faces::default());
    let mut around: Option<(Vec3, Vec3)> = None;
    for e in doc.model.iter() {
        let EntityKind::Model3d(m) = &e.kind else { continue };
        if !set.contains(&e.handle) {
            if doc.is_visible(e) && !skip.contains(&e.handle) {
                add(&mut others, m, metres);
            }
        } else if set.len() <= MOST_APART {
            add(&mut mine, m, metres);
        } else {
            let b = outline::box_of(m);
            around = Some(around.map_or(b, |a| crate::handles3d::joined(a, b)));
        }
    }
    if let Some((lo, hi)) = around.map(|(a, b)| (a * metres, b * metres)) {
        mine.block((lo.xy() + hi.xy()) * 0.5, Vec2::new(1.0, 0.0), (hi.xy() - lo.xy()) * 0.5, (lo.z, hi.z));
    }
    (mine, others)
}

/// Units people write after a length, in metres.
const UNITS: [(&str, f64); 7] = [("mm", 0.001), ("cm", 0.01), ("km", 1000.0), ("ft", 0.3048), ("in", 0.0254), ("m", 1.0), ("\"", 0.0254)];

/// A length as it is typed, drawing units (`metres` in one): `1.5`, `30 cm`, `5'6"`.
pub(crate) fn length(text: &str, metres: f64) -> Option<f64> {
    let t = text.trim().to_lowercase();
    if t.contains('\'') {
        // Feet and inches come in inches.
        return bidcad_engine::units::parse_distance(&t).map(|v| v * 0.0254 / metres).filter(|v| v.is_finite());
    }
    for (unit, size) in UNITS {
        if let Some(n) = t.strip_suffix(unit) {
            return bidcad_engine::units::parse_distance(n).map(|v| v * size / metres).filter(|v| v.is_finite());
        }
    }
    bidcad_engine::units::parse_distance(&t).filter(|v| v.is_finite())
}

/// What was typed for a part: one number, or two for a plane; `None` when it cannot be read.
pub(crate) fn numbers(text: &str, metres: f64, plane: bool, angle: bool) -> Option<Vec<f64>> {
    let t = text.trim();
    if angle {
        let n = t.trim_end_matches(['\u{b0}', 'd', 'D']).trim().replace(',', ".");
        return n.parse::<f64>().ok().filter(|v| v.is_finite() && v.abs() <= 36_000.0).map(|v| vec![v]);
    }
    if plane {
        let parts: Vec<&str> = t.split([',', ';']).collect();
        return match parts.as_slice() {
            [a] => Some(vec![length(a, metres)?]),
            [a, b] => Some(vec![length(a, metres)?, length(b, metres)?]),
            _ => None,
        };
    }
    // One number has no use for a comma but as a decimal point.
    length(&t.replace(',', "."), metres).map(|v| vec![v])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_the_way_they_are_typed() {
        let one = |t: &str, k: f64| numbers(t, k, false, false).map(|v| v.first().copied().unwrap_or(f64::NAN));
        assert_eq!((one("1.25", 1.0), one("1,25", 1.0), one("-3", 0.001), one("+.5", 1.0)), (Some(1.25), Some(1.25), Some(-3.0), Some(0.5)));
        assert_eq!((one("30cm", 1.0), one("30 cm", 0.001), one("1.5 m", 0.001)), (Some(0.3), Some(300.0), Some(1500.0)));
        let near = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < 1e-9);
        assert!(
            near(one("5'6\"", 0.0254), 66.0) && near(one("5'6\"", 1.0), 1.6764) && near(one("12\"", 0.3048), 1.0) && near(one("2ft", 0.0254), 24.0)
        );
        for bad in ["", "-", "abc", "1.2.3", "1e999", "m", "'"] {
            assert_eq!(one(bad, 1.0), None, "{bad}");
        }
        assert_eq!(numbers("1.5, -2", 1.0, true, false), Some(vec![1.5, -2.0]));
        assert_eq!((numbers("2", 1.0, true, false), numbers("1,2,3", 1.0, true, false)), (Some(vec![2.0]), None));
        assert_eq!((numbers("45\u{b0}", 1.0, false, true), numbers("22,5", 1.0, false, true)), (Some(vec![45.0]), Some(vec![22.5])));
    }
}
