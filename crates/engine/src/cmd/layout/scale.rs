//! Unit-aware viewport and plot scales.
//!
//! A scale is stored as paper units per model unit. Typed as a ratio (`"1:50"`, `"2:1"`), it is
//! a paper length to a model length in the same physical unit, so it is converted with the
//! model's insertion units (`INSUNITS`) and the sheet's paper units: 1:5000 in a drawing in
//! metres on a millimetre sheet is 0.2 mm of paper per metre. A plain number is taken as given
//! (paper units per model unit).

use bidcad_doc::Drawing;
use serde_json::Value;

/// A `scale` parameter as typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ScaleParam {
    /// Paper units per model unit, used as given.
    Factor(f64),
    /// Paper length : model length in one physical unit (`a / b`), the text as typed.
    Ratio(f64),
}

/// Parse a `scale` parameter: a positive number, `"a:b"` / `"a/b"`, or a number as text
/// (`"0.5"`, `"2x"`). `None` for anything else, zero, negative or non-finite.
pub(super) fn parse(v: &Value) -> Option<ScaleParam> {
    let ok = |s: f64| (s.is_finite() && s > 0.0).then_some(s);
    match v {
        Value::Number(n) => n.as_f64().and_then(ok).map(ScaleParam::Factor),
        Value::String(t) => {
            let t = t.trim();
            match t.split_once([':', '/']) {
                Some((a, b)) => {
                    let a: f64 = a.trim().parse().ok()?;
                    let b: f64 = b.trim().parse().ok()?;
                    ok(a / b).map(ScaleParam::Ratio)
                }
                None => t.trim_end_matches(['x', 'X']).parse().ok().and_then(ok).map(ScaleParam::Factor),
            }
        }
        _ => None,
    }
}

/// Millimetres per drawing unit for an `INSUNITS` code (DXF reference, header variable
/// `$INSUNITS`: 1 inches … 24 US survey miles). `None` for unitless (0) and unknown codes.
pub(super) fn insunits_mm(code: i64) -> Option<f64> {
    const SURVEY_FOOT_MM: f64 = 1_200_000.0 / 3937.0;
    Some(match code {
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.0,
        4 => 1.0,
        5 => 10.0,
        6 => 1000.0,
        7 => 1.0e6,
        8 => 25.4e-6,
        9 => 0.0254,
        10 => 914.4,
        11 => 1.0e-7,
        12 => 1.0e-6,
        13 => 1.0e-3,
        14 => 100.0,
        15 => 1.0e4,
        16 => 1.0e5,
        17 => 1.0e12,
        18 => 1.495_978_707e14,
        19 => 9.460_730_472_580_8e18,
        20 => 3.085_677_581_491_367e19,
        21 => SURVEY_FOOT_MM,
        22 => SURVEY_FOOT_MM / 12.0,
        23 => SURVEY_FOOT_MM * 3.0,
        24 => SURVEY_FOOT_MM * 5280.0,
        _ => return None,
    })
}

/// The name of an `INSUNITS` code's unit, for messages.
fn unit_name(code: i64) -> &'static str {
    match code {
        1 => "inches",
        2 => "feet",
        3 => "miles",
        4 => "millimetres",
        5 => "centimetres",
        6 => "metres",
        7 => "kilometres",
        8 => "microinches",
        9 => "mils",
        10 => "yards",
        11 => "angstroms",
        12 => "nanometres",
        13 => "microns",
        14 => "decimetres",
        15 => "decametres",
        16 => "hectometres",
        17 => "gigametres",
        18 => "astronomical units",
        19 => "light years",
        20 => "parsecs",
        21 => "US survey feet",
        22 => "US survey inches",
        23 => "US survey yards",
        24 => "US survey miles",
        _ => "no units",
    }
}

/// Metric (true) or imperial (false) system of an `INSUNITS` code with a length.
fn metric(code: i64) -> bool {
    matches!(code, 4..=7 | 11..=20)
}

fn paper_name(paper_unit_mm: f64) -> &'static str {
    if (paper_unit_mm - 1.0).abs() < 1e-9 { "millimetres" } else { "inches" }
}

/// `1:N` / `N:1` text of a physical ratio (paper length per model length).
fn ratio_text(r: f64) -> String {
    let fmt = |v: f64| {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if r >= 1.0 { format!("{}:1", fmt(r)) } else { format!("1:{}", fmt(1.0 / r)) }
}

/// The scale as paper units per model unit for a sheet whose paper unit is `paper_unit_mm`
/// millimetres, plus warnings for combinations that need a second look: a ratio in a drawing
/// without units (applied unit for unit), a ratio between a metric model and an inch sheet
/// (or the reverse), and a plain number where model and paper units differ (it is not
/// converted; the warning names the ratio it gives).
pub(super) fn resolve(param: ScaleParam, d: &Drawing, paper_unit_mm: f64) -> (f64, Vec<String>) {
    let code = d.header.i64("INSUNITS", 0);
    let model_mm = insunits_mm(code);
    let paper_mm = if paper_unit_mm.is_finite() && paper_unit_mm > 0.0 { paper_unit_mm } else { 1.0 };
    let mut warnings = Vec::new();
    let k = match (param, model_mm) {
        (ScaleParam::Factor(k), Some(mm)) => {
            if (mm - paper_mm).abs() > 1e-9 * mm.max(paper_mm) {
                warnings.push(format!(
                    "scale {k} is paper units per model unit and is used as given: with the model in {} and the sheet in {} that is {}; \
                     give a ratio such as \"1:50\" to have it converted",
                    unit_name(code),
                    paper_name(paper_mm),
                    ratio_text(k * paper_mm / mm)
                ));
            }
            k
        }
        (ScaleParam::Factor(k), None) => k,
        (ScaleParam::Ratio(r), Some(mm)) => {
            let mm_sheet = (paper_mm - 1.0).abs() < 1e-9;
            if metric(code) != mm_sheet {
                warnings.push(format!(
                    "the model is in {} and the sheet in {}: {} was converted between the two",
                    unit_name(code),
                    paper_name(paper_mm),
                    ratio_text(r)
                ));
            }
            r * mm / paper_mm
        }
        (ScaleParam::Ratio(r), None) => {
            warnings.push(format!(
                "the drawing has no units (INSUNITS {code}), so {} is applied unit for unit (paper {} to drawing units); \
                 set the drawing units (`units {{insunits}}`) for a scale that converts",
                ratio_text(r),
                paper_name(paper_mm)
            ));
            r
        }
    };
    (k, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn drawing(insunits: i64) -> Drawing {
        let mut d = Drawing::new_metric();
        d.header.set_i64("INSUNITS", insunits);
        d
    }

    #[test]
    fn ratios_convert_between_model_and_paper_units() {
        let r = parse(&json!("1:5000")).unwrap();
        // Metres on a millimetre sheet: 0.2 mm of paper per metre.
        let (k, w) = resolve(r, &drawing(6), 1.0);
        assert!((k - 0.2).abs() < 1e-12 && w.is_empty(), "{k} {w:?}");
        // Millimetres on millimetres: unchanged.
        assert!((resolve(parse(&json!("1:50")).unwrap(), &drawing(4), 1.0).0 - 0.02).abs() < 1e-15);
        // Inches on inches: unchanged; feet on inches: 12 inches per foot.
        assert!((resolve(parse(&json!("1:48")).unwrap(), &drawing(1), 25.4).0 - 1.0 / 48.0).abs() < 1e-15);
        assert!((resolve(parse(&json!("1:48")).unwrap(), &drawing(2), 25.4).0 - 0.25).abs() < 1e-12);
        // Centimetres, kilometres.
        assert!((resolve(parse(&json!("1:100")).unwrap(), &drawing(5), 1.0).0 - 0.1).abs() < 1e-12);
        assert!((resolve(parse(&json!("1:1000000")).unwrap(), &drawing(7), 1.0).0 - 1.0).abs() < 1e-12);
    }

    #[test]
    fn inconsistent_combinations_warn() {
        // Metres on an inch sheet: converted, with a warning.
        let (k, w) = resolve(parse(&json!("1:5000")).unwrap(), &drawing(6), 25.4);
        assert!((k - 1000.0 / 5000.0 / 25.4).abs() < 1e-12);
        assert!(w.len() == 1 && w[0].contains("metres") && w[0].contains("inches"), "{w:?}");
        // No units: unit for unit, with a warning.
        let (k, w) = resolve(parse(&json!("1:5000")).unwrap(), &drawing(0), 1.0);
        assert!((k - 1.0 / 5000.0).abs() < 1e-15);
        assert!(w.len() == 1 && w[0].contains("no units"), "{w:?}");
        // A number where units differ: used as given, the warning names the ratio.
        let (k, w) = resolve(parse(&json!(0.2)).unwrap(), &drawing(6), 1.0);
        assert!((k - 0.2).abs() < 1e-15);
        assert!(w.len() == 1 && w[0].contains("1:5000"), "{w:?}");
        // A number where units agree: no warning.
        assert!(resolve(parse(&json!(0.02)).unwrap(), &drawing(4), 1.0).1.is_empty());
    }

    #[test]
    fn hostile_scales_are_refused() {
        for v in [json!("0:0"), json!(-1), json!("1:0"), json!("a:b"), json!("1e400:1"), json!(null), json!([1]), json!(0)] {
            assert!(parse(&v).is_none(), "{v}");
        }
        assert_eq!(parse(&json!("2x")), Some(ScaleParam::Factor(2.0)));
        // Unknown INSUNITS codes are treated as no units; a junk paper unit as millimetres.
        let (k, _) = resolve(ScaleParam::Ratio(0.5), &drawing(99), f64::NAN);
        assert!((k - 0.5).abs() < 1e-15);
        assert!(insunits_mm(i64::MAX).is_none() && insunits_mm(-1).is_none());
        assert_eq!(ratio_text(0.0002), "1:5000");
        assert_eq!(ratio_text(2.0), "2:1");
    }
}
