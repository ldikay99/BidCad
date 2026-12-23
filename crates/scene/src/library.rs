//! The built-in materials, by name. A material of the drawing with the same name wins.

use std::sync::LazyLock;

use bidcad_doc::{Drawing, Material3d, Pattern3d};

struct Row {
    name: &'static str,
    color: [f32; 3],
    color2: [f32; 3],
    roughness: f32,
    metallic: f32,
    opacity: f32,
    transmission: f32,
    ior: f32,
    clearcoat: f32,
    emission: [f32; 3],
    emission_strength: f32,
    pattern: Pattern3d,
    pattern_size: [f32; 2],
    bump: f32,
}

const fn base(name: &'static str, color: [f32; 3], roughness: f32) -> Row {
    Row {
        name,
        color,
        color2: color,
        roughness,
        metallic: 0.0,
        opacity: 1.0,
        transmission: 0.0,
        ior: 1.45,
        clearcoat: 0.0,
        emission: [0.0; 3],
        emission_strength: 0.0,
        pattern: Pattern3d::None,
        pattern_size: [1.0, 1.0],
        bump: 0.0,
    }
}

impl Row {
    fn material(&self) -> Material3d {
        Material3d {
            name: self.name.into(),
            color: self.color,
            color2: self.color2,
            roughness: self.roughness,
            metallic: self.metallic,
            opacity: self.opacity,
            transmission: self.transmission,
            ior: self.ior,
            clearcoat: self.clearcoat,
            emission: self.emission,
            emission_strength: self.emission_strength,
            pattern: self.pattern,
            pattern_size: self.pattern_size,
            bump: self.bump,
            ..Material3d::default()
        }
    }
}

/// The materials with layers, made once.
static LOOKS: LazyLock<Vec<Material3d>> = LazyLock::new(crate::looks::looks);

/// Every built-in material, grouped by kind; the ones with layers come last.
pub fn materials() -> Vec<Material3d> {
    LIBRARY.iter().map(Row::material).chain(LOOKS.iter().cloned()).collect()
}

/// The built-in material without layers of this name.
pub(crate) fn plain(name: &str) -> Option<Material3d> {
    LIBRARY.iter().find(|r| r.name == name).map(Row::material)
}

/// The built-in material with this name.
pub fn builtin(name: &str) -> Option<Material3d> {
    plain(name).or_else(|| LOOKS.iter().find(|m| m.name == name).cloned())
}

/// A material by name: the drawing's own first, then the built-in one.
pub fn material(d: &Drawing, name: &str) -> Option<Material3d> {
    d.materials3d.iter().find(|m| m.name == name).cloned().or_else(|| builtin(name))
}

#[rustfmt::skip]
static LIBRARY: &[Row] = &[
    // Paint and plaster
    base("paint.white", [0.9, 0.89, 0.87], 0.7),
    base("paint.warm", [0.88, 0.84, 0.77], 0.7),
    base("paint.grey", [0.62, 0.63, 0.63], 0.7),
    base("paint.dark", [0.16, 0.17, 0.18], 0.6),
    base("paint.blue", [0.36, 0.47, 0.56], 0.7),
    base("paint.green", [0.47, 0.54, 0.45], 0.7),
    base("paint.terracotta", [0.67, 0.39, 0.28], 0.7),
    Row { color2: [0.8, 0.78, 0.74], pattern: Pattern3d::Plaster, pattern_size: [1.2, 1.2], bump: 0.15, ..base("plaster", [0.87, 0.85, 0.81], 0.85) },
    Row { color2: [0.82, 0.81, 0.78], pattern: Pattern3d::Plaster, pattern_size: [0.8, 0.8], bump: 0.3, ..base("render.white", [0.89, 0.88, 0.85], 0.9) },
    // Wood
    Row { color2: [0.52, 0.37, 0.22], pattern: Pattern3d::WoodGrain, pattern_size: [0.6, 2.4], bump: 0.1, ..base("wood.oak", [0.66, 0.5, 0.33], 0.45) },
    Row { color2: [0.24, 0.14, 0.09], pattern: Pattern3d::WoodGrain, pattern_size: [0.6, 2.4], bump: 0.1, ..base("wood.walnut", [0.36, 0.23, 0.15], 0.42) },
    Row { color2: [0.69, 0.57, 0.41], pattern: Pattern3d::WoodGrain, pattern_size: [0.6, 2.4], bump: 0.1, ..base("wood.light", [0.8, 0.69, 0.53], 0.5) },
    Row { color2: [0.1, 0.07, 0.05], pattern: Pattern3d::WoodGrain, pattern_size: [0.6, 2.4], bump: 0.1, ..base("wood.dark", [0.16, 0.11, 0.08], 0.4) },
    Row { color2: [0.45, 0.3, 0.18], pattern: Pattern3d::WoodGrain, pattern_size: [0.4, 2.4], bump: 0.2, ..base("wood.teak", [0.6, 0.42, 0.27], 0.6) },
    Row { color2: [0.42, 0.24, 0.14], pattern: Pattern3d::WoodPlanks, pattern_size: [0.12, 2.4], bump: 0.3, ..base("wood.cedar", [0.55, 0.33, 0.2], 0.6) },
    Row { color2: [0.52, 0.38, 0.25], clearcoat: 0.15, pattern: Pattern3d::WoodPlanks, pattern_size: [0.18, 1.8], bump: 0.15, ..base("floor.oak", [0.68, 0.53, 0.37], 0.38) },
    Row { color2: [0.26, 0.16, 0.1], clearcoat: 0.15, pattern: Pattern3d::WoodPlanks, pattern_size: [0.16, 1.8], bump: 0.15, ..base("floor.walnut", [0.38, 0.25, 0.17], 0.35) },
    Row { color2: [0.66, 0.56, 0.43], clearcoat: 0.1, pattern: Pattern3d::WoodPlanks, pattern_size: [0.2, 2.0], bump: 0.15, ..base("floor.pale", [0.79, 0.7, 0.57], 0.42) },
    Row { color2: [0.38, 0.26, 0.17], pattern: Pattern3d::WoodPlanks, pattern_size: [0.14, 2.4], bump: 0.5, ..base("decking", [0.5, 0.36, 0.25], 0.65) },
    // Tile, stone and concrete
    Row { color2: [0.74, 0.74, 0.72], clearcoat: 0.3, pattern: Pattern3d::Tiles, pattern_size: [0.3, 0.6], bump: 0.2, ..base("tile.white", [0.9, 0.9, 0.88], 0.18) },
    Row { color2: [0.78, 0.78, 0.76], clearcoat: 0.5, pattern: Pattern3d::Tiles, pattern_size: [0.2, 0.1], bump: 0.35, ..base("tile.metro", [0.92, 0.92, 0.9], 0.12) },
    Row { color2: [0.4, 0.4, 0.39], pattern: Pattern3d::Tiles, pattern_size: [0.6, 0.6], bump: 0.2, ..base("tile.grey", [0.55, 0.55, 0.54], 0.35) },
    Row { color2: [0.56, 0.52, 0.46], pattern: Pattern3d::Tiles, pattern_size: [0.6, 0.6], bump: 0.25, ..base("tile.stone", [0.72, 0.67, 0.59], 0.5) },
    Row { color2: [0.12, 0.12, 0.13], pattern: Pattern3d::Tiles, pattern_size: [0.3, 0.6], bump: 0.2, ..base("tile.dark", [0.18, 0.19, 0.2], 0.3) },
    Row { color2: [0.86, 0.92, 0.92], clearcoat: 0.4, pattern: Pattern3d::Tiles, pattern_size: [0.05, 0.05], bump: 0.15, ..base("tile.pool", [0.5, 0.74, 0.8], 0.15) },
    Row { color2: [0.7, 0.7, 0.66], clearcoat: 0.5, pattern: Pattern3d::Tiles, pattern_size: [0.07, 0.2], bump: 0.3, ..base("tile.green", [0.24, 0.38, 0.32], 0.15) },
    Row { color2: [0.62, 0.61, 0.6], clearcoat: 0.4, pattern: Pattern3d::Marble, pattern_size: [1.6, 1.6], bump: 0.0, ..base("marble.white", [0.92, 0.91, 0.89], 0.12) },
    Row { color2: [0.62, 0.6, 0.57], clearcoat: 0.4, pattern: Pattern3d::Marble, pattern_size: [1.6, 1.6], bump: 0.0, ..base("marble.black", [0.08, 0.08, 0.09], 0.12) },
    Row { color2: [0.44, 0.43, 0.42], clearcoat: 0.3, pattern: Pattern3d::Concrete, pattern_size: [0.25, 0.25], bump: 0.0, ..base("granite", [0.27, 0.27, 0.28], 0.2) },
    Row { color2: [0.8, 0.79, 0.76], clearcoat: 0.2, pattern: Pattern3d::Concrete, pattern_size: [0.4, 0.4], bump: 0.0, ..base("quartz", [0.88, 0.87, 0.84], 0.2) },
    Row { color2: [0.5, 0.49, 0.47], pattern: Pattern3d::Concrete, pattern_size: [1.5, 1.5], bump: 0.25, ..base("concrete", [0.6, 0.59, 0.57], 0.8) },
    Row { color2: [0.27, 0.27, 0.27], pattern: Pattern3d::Concrete, pattern_size: [1.5, 1.5], bump: 0.25, ..base("concrete.dark", [0.34, 0.34, 0.34], 0.75) },
    Row { color2: [0.7, 0.66, 0.6], pattern: Pattern3d::Bricks, pattern_size: [0.225, 0.075], bump: 0.7, ..base("brick", [0.55, 0.28, 0.2], 0.9) },
    Row { color2: [0.74, 0.72, 0.68], pattern: Pattern3d::Bricks, pattern_size: [0.225, 0.075], bump: 0.7, ..base("brick.white", [0.86, 0.84, 0.8], 0.85) },
    Row { color2: [0.45, 0.43, 0.4], pattern: Pattern3d::Tiles, pattern_size: [0.6, 0.6], bump: 0.4, ..base("paving", [0.62, 0.6, 0.56], 0.85) },
    // Roof
    Row { color2: [0.14, 0.14, 0.15], pattern: Pattern3d::Bricks, pattern_size: [0.3, 0.14], bump: 0.6, ..base("roof.shingle", [0.23, 0.23, 0.24], 0.95) },
    Row { color2: [0.42, 0.2, 0.13], pattern: Pattern3d::Bricks, pattern_size: [0.25, 0.35], bump: 0.9, ..base("roof.clay", [0.6, 0.3, 0.2], 0.85) },
    Row { metallic: 0.8, ..base("roof.metal", [0.3, 0.32, 0.34], 0.4) },
    Row { color2: [0.68, 0.68, 0.67], pattern: Pattern3d::Concrete, pattern_size: [2.0, 2.0], bump: 0.1, ..base("roof.membrane", [0.74, 0.74, 0.73], 0.9) },
    // Metal
    Row { color2: [0.62, 0.63, 0.64], metallic: 1.0, pattern: Pattern3d::Brushed, pattern_size: [0.3, 0.3], bump: 0.05, ..base("steel", [0.72, 0.73, 0.74], 0.28) },
    Row { metallic: 1.0, ..base("chrome", [0.88, 0.88, 0.89], 0.06) },
    Row { metallic: 1.0, ..base("aluminium", [0.77, 0.78, 0.79], 0.35) },
    Row { metallic: 0.6, ..base("metal.black", [0.05, 0.05, 0.055], 0.4) },
    Row { metallic: 0.1, ..base("metal.white", [0.88, 0.88, 0.87], 0.35) },
    Row { metallic: 1.0, ..base("brass", [0.8, 0.61, 0.3], 0.22) },
    Row { metallic: 1.0, ..base("copper", [0.78, 0.45, 0.31], 0.3) },
    Row { color2: [0.56, 0.58, 0.59], metallic: 1.0, pattern: Pattern3d::Concrete, pattern_size: [0.2, 0.2], bump: 0.0, ..base("galvanized", [0.66, 0.68, 0.69], 0.45) },
    // Glass and mirror
    Row { transmission: 1.0, ior: 1.5, ..base("glass", [0.97, 0.99, 0.98], 0.01) },
    Row { transmission: 1.0, ior: 1.5, ..base("glass.frosted", [0.95, 0.97, 0.96], 0.35) },
    Row { transmission: 0.6, ior: 1.5, ..base("glass.dark", [0.1, 0.11, 0.12], 0.03) },
    // Windows from outside: what is behind them is not there, so they are not seen through.
    Row { ior: 1.6, clearcoat: 1.0, ..base("glass.facade", [0.035, 0.05, 0.06], 0.04) },
    Row { metallic: 1.0, ..base("mirror", [0.95, 0.95, 0.95], 0.01) },
    Row { clearcoat: 0.6, ..base("screen", [0.02, 0.02, 0.025], 0.08) },
    // Ceramic, lacquer and plastic
    Row { ior: 1.5, clearcoat: 0.6, ..base("ceramic", [0.93, 0.93, 0.92], 0.08) },
    Row { clearcoat: 0.4, ..base("lacquer.white", [0.91, 0.91, 0.89], 0.22) },
    Row { clearcoat: 0.4, ..base("lacquer.grey", [0.45, 0.46, 0.46], 0.25) },
    Row { clearcoat: 0.4, ..base("lacquer.dark", [0.1, 0.11, 0.12], 0.25) },
    Row { clearcoat: 0.3, ..base("lacquer.green", [0.22, 0.31, 0.26], 0.28) },
    Row { clearcoat: 0.6, ..base("lacquer.yellow", [0.93, 0.6, 0.05], 0.22) },
    base("plastic.white", [0.9, 0.9, 0.89], 0.4),
    base("plastic.black", [0.05, 0.05, 0.05], 0.4),
    base("plastic.grey", [0.5, 0.5, 0.5], 0.45),
    Row { clearcoat: 0.8, ..base("plastic.red", [0.55, 0.05, 0.04], 0.15) },
    base("rubber", [0.04, 0.04, 0.04], 0.85),
    // Fabric and leather
    Row { color2: [0.8, 0.79, 0.75], pattern: Pattern3d::Fabric, pattern_size: [0.02, 0.02], bump: 0.2, ..base("fabric.white", [0.88, 0.87, 0.83], 0.95) },
    Row { color2: [0.71, 0.65, 0.55], pattern: Pattern3d::Fabric, pattern_size: [0.02, 0.02], bump: 0.3, ..base("fabric.cream", [0.8, 0.74, 0.64], 0.95) },
    Row { color2: [0.37, 0.38, 0.39], pattern: Pattern3d::Fabric, pattern_size: [0.02, 0.02], bump: 0.3, ..base("fabric.grey", [0.46, 0.47, 0.48], 0.95) },
    Row { color2: [0.1, 0.11, 0.12], pattern: Pattern3d::Fabric, pattern_size: [0.02, 0.02], bump: 0.3, ..base("fabric.dark", [0.15, 0.16, 0.18], 0.95) },
    Row { color2: [0.14, 0.22, 0.33], pattern: Pattern3d::Fabric, pattern_size: [0.02, 0.02], bump: 0.3, ..base("fabric.blue", [0.2, 0.3, 0.42], 0.95) },
    Row { color2: [0.21, 0.28, 0.21], pattern: Pattern3d::Fabric, pattern_size: [0.02, 0.02], bump: 0.3, ..base("fabric.green", [0.29, 0.37, 0.29], 0.95) },
    Row { color2: [0.5, 0.24, 0.14], pattern: Pattern3d::Fabric, pattern_size: [0.02, 0.02], bump: 0.3, ..base("fabric.rust", [0.62, 0.32, 0.19], 0.95) },
    Row { clearcoat: 0.15, ..base("leather.brown", [0.38, 0.21, 0.12], 0.42) },
    Row { clearcoat: 0.15, ..base("leather.black", [0.05, 0.05, 0.05], 0.4) },
    // Outdoors
    Row { color2: [0.29, 0.40, 0.13], pattern: Pattern3d::Grass, pattern_size: [1.2, 1.2], bump: 0.6, ..base("grass", [0.46, 0.55, 0.23], 0.95) },
    Row { color2: [0.42, 0.4, 0.36], pattern: Pattern3d::Gravel, pattern_size: [0.4, 0.4], bump: 0.8, ..base("gravel", [0.6, 0.57, 0.52], 0.95) },
    Row { color2: [0.16, 0.11, 0.07], pattern: Pattern3d::Gravel, pattern_size: [0.5, 0.5], bump: 0.6, ..base("soil", [0.24, 0.17, 0.11], 1.0) },
    Row { color2: [0.18, 0.18, 0.18], pattern: Pattern3d::Gravel, pattern_size: [0.15, 0.15], bump: 0.3, ..base("asphalt", [0.12, 0.12, 0.125], 0.92) },
    Row { color2: [0.42, 0.7, 0.76], transmission: 0.9, ior: 1.33, pattern: Pattern3d::Water, pattern_size: [1.5, 1.5], bump: 0.3, ..base("water", [0.55, 0.8, 0.84], 0.03) },
    Row { color2: [0.19, 0.13, 0.09], pattern: Pattern3d::WoodGrain, pattern_size: [0.2, 0.8], bump: 0.8, ..base("bark", [0.3, 0.22, 0.16], 0.95) },
    base("leaf", [0.17, 0.33, 0.09], 0.6),
    base("leaf.dark", [0.09, 0.2, 0.07], 0.6),
    base("leaf.dry", [0.6, 0.52, 0.3], 0.8),
    // People and vehicles
    base("hair", [0.13, 0.09, 0.07], 0.7),
    base("skin", [0.72, 0.51, 0.4], 0.55),
    Row { metallic: 0.5, clearcoat: 1.0, ..base("paint.car", [0.55, 0.57, 0.6], 0.25) },
    // Light sources
    Row { emission: [1.0, 0.8, 0.55], emission_strength: 6.0, ..base("lamp.warm", [1.0, 0.93, 0.82], 0.5) },
    Row { emission: [1.0, 0.92, 0.8], emission_strength: 6.0, ..base("lamp.neutral", [1.0, 0.98, 0.94], 0.5) },
    Row { emission: [1.0, 0.52, 0.1], emission_strength: 2.2, ..base("flame", [0.9, 0.5, 0.15], 0.9) },
    Row { emission: [1.0, 0.82, 0.62], emission_strength: 1.1, ..base("lamp.shade", [0.93, 0.89, 0.82], 0.9) },
    // Rooms behind their windows: warm, the cool white of an office, and behind a curtain.
    Row { emission: [1.0, 0.76, 0.46], emission_strength: 0.9, ..base("window.lit", [0.5, 0.42, 0.32], 0.1) },
    Row { emission: [0.86, 0.94, 1.0], emission_strength: 0.7, ..base("window.lit.cool", [0.42, 0.46, 0.5], 0.1) },
    Row { emission: [1.0, 0.68, 0.4], emission_strength: 0.3, ..base("window.lit.dim", [0.4, 0.33, 0.26], 0.3) },
    // Boxes over shops.
    Row { emission: [0.9, 0.06, 0.05], emission_strength: 0.5, ..base("sign.red", [0.7, 0.07, 0.06], 0.3) },
    Row { emission: [0.06, 0.25, 0.85], emission_strength: 0.6, ..base("sign.blue", [0.07, 0.2, 0.62], 0.3) },
    Row { emission: [1.0, 0.55, 0.06], emission_strength: 0.5, ..base("sign.amber", [0.88, 0.5, 0.08], 0.3) },
    Row { emission: [0.05, 0.6, 0.25], emission_strength: 0.5, ..base("sign.green", [0.06, 0.42, 0.2], 0.3) },
    Row { emission: [1.0, 0.04, 0.015], emission_strength: 2.0, ..base("lamp.red", [0.45, 0.02, 0.015], 0.3) },
    // Weaker than a signal, which is seen in full sun: at night a stronger red burns white.
    Row { emission: [1.0, 0.02, 0.008], emission_strength: 0.07, ..base("lamp.rear", [0.45, 0.015, 0.012], 0.3) },
    Row { emission: [1.0, 0.38, 0.02], emission_strength: 2.5, ..base("lamp.amber", [0.6, 0.25, 0.02], 0.3) },
    Row { emission: [0.03, 1.0, 0.42], emission_strength: 2.5, ..base("lamp.green", [0.03, 0.4, 0.2], 0.3) },
    // Services
    base("pipe.cold", [0.1, 0.35, 0.75], 0.4),
    base("pipe.hot", [0.8, 0.16, 0.12], 0.4),
    base("pipe.drain", [0.42, 0.43, 0.44], 0.5),
    base("pipe.vent", [0.86, 0.86, 0.84], 0.5),
    base("pipe.gas", [0.92, 0.72, 0.1], 0.4),
    Row { metallic: 0.3, ..base("duct.supply", [0.45, 0.65, 0.8], 0.45) },
    Row { metallic: 0.3, ..base("duct.return", [0.8, 0.6, 0.45], 0.45) },
    Row { metallic: 0.3, ..base("duct.exhaust", [0.6, 0.6, 0.52], 0.45) },
    base("cable.power", [0.93, 0.45, 0.1], 0.6),
    base("cable.data", [0.3, 0.62, 0.3], 0.6),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_values_are_in_range() {
        let mut seen = std::collections::BTreeSet::new();
        for m in materials() {
            assert!(seen.insert(m.name.clone()), "{} is listed twice", m.name);
            let unit = [m.roughness, m.metallic, m.opacity, m.transmission, m.clearcoat, m.bump];
            assert!(m.color.iter().chain(&m.color2).chain(&unit).all(|v| (0.0..=1.0).contains(v)), "{} is out of range", m.name);
            assert!((1.0..=2.5).contains(&m.ior) && m.pattern_size.iter().all(|s| *s > 0.0), "{} is out of range", m.name);
        }
        assert!(builtin(&bidcad_doc::Scene3d::default().ground_material).is_some());
    }

    #[test]
    fn a_material_of_the_drawing_wins() {
        let mut d = Drawing::default();
        assert_eq!(material(&d, "glass").map(|m| m.transmission), Some(1.0));
        d.materials3d.push(Material3d { name: "glass".into(), transmission: 0.25, ..Material3d::default() });
        assert_eq!(material(&d, "glass").map(|m| m.transmission), Some(0.25));
        assert_eq!(material(&d, "no such material"), None);
    }
}
