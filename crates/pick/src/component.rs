//! The sizes of library components, which stand in the drawing as an id and parameters.

use std::collections::BTreeMap;

use bidcad_geom::Vec3;
use bidcad_scene::components::{Component, catalogue};

/// The parameters that set the size of a component: along its back, from back to front, and up.
pub const SIDES: [&str; 3] = ["w", "d", "h"];

/// The library component called `id`, in any case.
pub fn find(id: &str) -> Option<&'static Component> {
    catalogue().iter().find(|c| c.id.eq_ignore_ascii_case(id.trim()))
}

/// Every parameter of a component in drawing units (`per_metre` of them in a metre): the ones
/// given, and the listed default for the rest.
pub fn complete_params(id: &str, given: &BTreeMap<String, f64>, per_metre: f64) -> BTreeMap<String, f64> {
    let mut all: BTreeMap<String, f64> = find(id)
        .map(|c| c.params.iter().map(|(k, v)| ((*k).to_string(), if Component::is_length(k) { v * per_metre } else { *v })).collect())
        .unwrap_or_default();
    all.extend(given.iter().map(|(k, v)| (k.clone(), *v)));
    all
}

/// Components that hang down from their insertion point instead of standing on it.
pub fn hangs(id: &str) -> bool {
    matches!(
        id,
        "lamp.pendant"
            | "lamp.chandelier"
            | "lamp.ceiling"
            | "lamp.downlight"
            | "lamp.linear"
            | "diffuser.supply"
            | "grille.return"
            | "fan.exhaust"
            | "smoke.alarm"
    )
}

/// Width, depth and height a component takes with these parameters. The commands store every
/// size, so the fallback (the listed size, in metres) only shows for objects made elsewhere.
pub fn size(id: &str, params: &BTreeMap<String, f64>) -> Vec3 {
    let made = find(id);
    let side = |key: &str| {
        let given = params.get(key).copied().filter(|v| v.is_finite() && *v > 0.0);
        given.or_else(|| made.and_then(|c| c.default(key))).unwrap_or(0.5)
    };
    Vec3::new(side("w"), side("d"), side("h"))
}
