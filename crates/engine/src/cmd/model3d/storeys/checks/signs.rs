//! Bright things in one colour without a `glow` layer: pictures show them white.

use bidcad_doc::{EntityKind, LayerKind3d, Material3d, Model3d};
use bidcad_geom::Vec3;
use serde_json::json;

use super::super::super::{catalogue, plan as seen};
use super::{Finding, House, Severity};

/// Light from here on burns out to white, whatever its colour.
const BRIGHT: f32 = 3.0;

/// It shines brightly in a colour, as a sign does. Warm light, from a candle to a white lamp, is a
/// lamp, which may be white to look at.
fn burns(m: &Material3d) -> bool {
    let [r, g, b] = m.emission;
    let most = r.max(g).max(b);
    let warm = r >= g && g >= b && g >= 0.35 * r;
    let steady = m.layers.iter().any(|l| l.on && matches!(l.kind, LayerKind3d::Glow | LayerKind3d::Screen));
    most * m.emission_strength >= BRIGHT && r.min(g).min(b) < 0.4 * most && !warm && !steady
}

pub(super) fn check(h: &House, out: &mut Vec<Finding>) {
    let own = |m: &&Material3d| catalogue::library_materials().iter().any(|l| l.name == m.name && l.emission == m.emission);
    for m in h.d.materials3d.iter().filter(|m| burns(m)).filter(|m| !own(m)) {
        let is = |t: &str| t.eq_ignore_ascii_case(&m.name);
        let uses = |x: &Model3d| is(&x.material) || x.parts.values().any(|v| is(v));
        let of = h.d.model.iter().filter_map(|e| if let EntityKind::Model3d(x) = &e.kind { uses(x).then_some((e.handle, &**x)) } else { None });
        let used: Vec<_> = of.take(200).collect();
        let Some((_, first)) = used.first() else { continue };
        let (lo, hi) = seen::box_of(first);
        let at = (lo + hi) * 0.5;
        let at = if at.x.is_finite() && at.y.is_finite() && at.z.is_finite() { at } else { Vec3::ZERO };
        let f = Finding::new(
            "sign-white",
            Severity::Warning,
            at,
            format!("The light of \"{}\" is so bright that pictures show it white and not in its colour.", m.name),
            "If it is a sign, give it a `glow` layer with amount 0: it keeps its colour and lights as before. Dismiss this if it is a lamp.",
        );
        let f = f
            .says("sign-white", json!({ "material": m.name }))
            .fix("material.layer.add", json!({ "name": m.name, "kind": "glow", "amount": 0 }))
            .because(m.name.clone(), format!("{:?} {}", m.emission, m.emission_strength));
        out.push(Finding { handles: used.iter().map(|u| u.0).collect(), ..f });
    }
}
