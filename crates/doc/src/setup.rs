//! New-drawing setup: the unit system and the drawing scale a blank drawing starts with.
//!
//! One unit system per drawing, never mixed: a metric drawing is drawn in millimetres
//! (`INSUNITS` 4, `MEASUREMENT` 1) and every annotation default (text height, dimension and
//! multileader sizes, table text, linetype and hatch pattern lengths) is in millimetres too; an
//! imperial drawing is drawn in inches (`INSUNITS` 1, `MEASUREMENT` 0) with inch-sized
//! annotation. The drawing scale (1:50, 2:1…) then multiplies every annotation size, so text and
//! arrows plot at their nominal size on paper.

use crate::{DimStyle, Drawing, HVal};

/// The unit system of a new drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Units {
    /// Inches (`INSUNITS` 1), inch-sized annotation.
    #[default]
    Imperial,
    /// Millimetres (`INSUNITS` 4), millimetre-sized annotation.
    Metric,
}

/// The largest drawing scale factor a setup takes (1:100000).
pub const MAX_DRAWING_SCALE: f64 = 1.0e5;
/// The smallest drawing scale factor a setup takes (1000:1).
pub const MIN_DRAWING_SCALE: f64 = 1.0e-3;

/// How a blank drawing starts: its units and its drawing scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub units: Units,
    /// Drawing units per paper unit: 50 for 1:50, 0.5 for 2:1. Annotation sizes are multiplied
    /// by it. Outside [`MIN_DRAWING_SCALE`]..=[`MAX_DRAWING_SCALE`] (or not finite) it counts as 1.
    pub scale: f64,
}

impl Default for Setup {
    fn default() -> Self {
        Setup { units: Units::Imperial, scale: 1.0 }
    }
}

impl Setup {
    /// A 1:1 drawing in `units`.
    pub fn units(units: Units) -> Self {
        Setup { units, scale: 1.0 }
    }

    /// The scale factor actually applied: `scale` when it is a usable factor, else 1.
    pub fn factor(&self) -> f64 {
        if self.scale.is_finite() && (MIN_DRAWING_SCALE..=MAX_DRAWING_SCALE).contains(&self.scale) { self.scale } else { 1.0 }
    }
}

impl Drawing {
    /// A blank drawing set up for `setup`: the standard tables in its units, annotation sized
    /// for its drawing scale, and drawing limits that hold the default sheet at that scale.
    pub fn with_setup(setup: Setup) -> Self {
        let mut d = match setup.units {
            Units::Imperial => Drawing::new_imperial(),
            Units::Metric => Drawing::new_metric(),
        };
        // The Standard dimension style in the drawing's units, with two decimals. (The bare
        // tables keep the file-format defaults readers start from: inch sizes, DIMDEC 4.)
        let standard = match setup.units {
            Units::Imperial => DimStyle::imperial(),
            Units::Metric => DimStyle::metric(),
        };
        match d.dim_styles.iter_mut().find(|s| s.name.eq_ignore_ascii_case("Standard")) {
            Some(s) => *s = standard,
            None => d.dim_styles.insert(0, standard),
        }
        if setup.units == Units::Metric {
            // Millimetre drawings: lengths shown with two decimals (as the dimension styles show
            // them), and a 10 mm snap and grid instead of the half-inch ones.
            d.header.set_i64("LUPREC", 2);
            for name in ["SNAPUNIT", "GRIDUNIT"] {
                d.header.set(name, HVal::Point(crate::geom::Vec3::new(10.0, 10.0, 0.0)));
            }
        }
        d.apply_drawing_scale(setup.factor());
        d
    }

    /// The unit system the header says the drawing uses (`MEASUREMENT` 1 = metric).
    pub fn units(&self) -> Units {
        if self.header.i64("MEASUREMENT", 0) == 1 { Units::Metric } else { Units::Imperial }
    }

    /// Multiply the annotation defaults of a blank drawing by the drawing scale `k`: DIMSCALE of
    /// every dimension style, text height, multileader and table sizes, linetype and hatch
    /// pattern scale, snap and grid spacing and the drawing limits; and make the annotation scale
    /// (CANNOSCALE) the list entry for `k` when there is one.
    fn apply_drawing_scale(&mut self, k: f64) {
        if !k.is_finite() || k <= 0.0 || k == 1.0 {
            return;
        }
        let h = &mut self.header;
        h.set_f64("DIMSCALE", k);
        h.set_f64("LTSCALE", k);
        h.set_f64("HPSCALE", k);
        let text = h.f64("TEXTSIZE", 0.2);
        h.set_f64("TEXTSIZE", text * k);
        for name in ["LIMMAX", "SNAPUNIT", "GRIDUNIT"] {
            if let Some(p) = h.point(name) {
                h.set(name, HVal::Point(p * k));
            }
        }
        for st in &mut self.dim_styles {
            st.scale = k;
        }
        for st in &mut self.mleader_styles {
            st.arrow_size *= k;
            st.text_height *= k;
            st.landing_gap *= k;
            st.dogleg *= k;
        }
        for st in &mut self.table_styles {
            st.text_height *= k;
            st.margin *= k;
        }
        let ratio = |s: &crate::AnnoScale| (s.paper_units > 0.0).then(|| s.drawing_units / s.paper_units);
        if let Some(s) = self.scales.iter().find(|s| ratio(s).is_some_and(|r| (r - k).abs() <= 1e-9 * k)) {
            let name = s.name.clone();
            self.header.set_str("CANNOSCALE", &name);
        }
    }
}
