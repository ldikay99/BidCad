//! PDF.IMPORT turns sheets of a PDF file into objects of the drawing; PDF.SCALE corrects the size of one that is in.

use bidcad_doc::{Drawing, Group};
use bidcad_geom::{Bounds2, Mat3, Vec2};
use bidcad_pdf::plan::{self, Plan};
use bidcad_pdf::{PdfImportOptions, PdfRefusalCode};
use serde_json::{Value, json};

use super::super::file::base64_decode;
use super::super::model3d::measure::Unit;
use super::super::*;
use super::{place, places, reader, source};
use crate::{Result, Session};

// ---------- PDF.IMPORT ----------

pub(super) fn run_import(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "pdf.import";
    let options = options(cmd, p)?;
    let at = match p.get("place") {
        None | Some(Value::Null) => None,
        Some(v) => {
            Some(point_value(v).ok_or_else(|| bad(cmd, "`place` must be a point [x, y]: where the lower left corner of the first sheet goes"))?)
        }
    };
    s.doc()?;
    // In the browser the module beside the engine has read the sheets already.
    let mut plans = match str_param(p, "plan") {
        Some(t) => {
            let packed = s.vfs.read(t, super::MAX_BYTES).map_err(|e| bad(cmd, e.to_string()))?;
            plan::unpack(&packed).map_err(|e| bad(cmd, e))?
        }
        None => {
            if options.sheets.is_empty() {
                return Err(bad(cmd, "`sheets` (their places in the file, 1 is the first) is required: PDF.SHEETS lists them"));
            }
            let r = reader(cmd)?;
            (r.convert)(source(s, cmd, p)?, &options).map_err(|e| refused(cmd, e))?
        }
    };
    if plans.is_empty() {
        return Err(refused(cmd, "There is no sheet to import.").because(PdfRefusalCode::NoSheetToImport.code()));
    }
    pictures(s, cmd, p, &mut plans)?;
    let done = place::place(s, &plans, at)?;
    serde_json::to_value(done).map_err(|e| refused(cmd, e.to_string()))
}

fn options(cmd: &str, p: &Value) -> Result<PdfImportOptions> {
    let mut o = serde_json::Map::new();
    for key in ["scale", "layers", "leaveOut", "separate", "password"] {
        if let Some(v) = p.get(key).filter(|v| !v.is_null()) {
            // `scale: 50` as well as `scale: "1:50"`.
            let v = if key == "scale" && v.is_number() { json!(v.to_string()) } else { v.clone() };
            o.insert(key.into(), v);
        }
    }
    o.insert("sheets".into(), json!(places(cmd, p)?));
    let o: PdfImportOptions = serde_json::from_value(Value::Object(o)).map_err(|e| bad(cmd, format!("the options are not right: {e}")))?;
    if o.sheets.len() > plan::SHEETS {
        return Err(bad(cmd, format!("at most {} sheets at once", plan::SHEETS)).because(PdfRefusalCode::TooManySheets.code()));
    }
    if let Some(t) = &o.scale
        && bidcad_pdf::scale_given(t).is_none()
    {
        return Err(bad(cmd, "`scale` must be like \"1/4\\\" = 1'-0\\\"\", \"1:50\" or 50 (1: the size on paper)"));
    }
    Ok(o)
}

/// Pictures of a sheet become files that the drawing points to: beside it, or beside the PDF when it has no
/// place yet. No file that is there is written over.
fn pictures(s: &Session, cmd: &str, p: &Value, plans: &mut [Plan]) -> Result<()> {
    if plans.iter().all(|q| q.pictures.is_empty()) {
        return Ok(());
    }
    let split = |t: &str| t.rsplit_once(['/', '\\']).map_or((String::new(), t.to_string()), |(a, b)| (format!("{a}/"), b.to_string()));
    let (beside, file) = split(str_param(p, "path").or_else(|| str_param(p, "source")).or_else(|| str_param(p, "name")).unwrap_or("plan.pdf"));
    let folder = s.state()?.path.as_deref().map_or(beside, |d| split(d).0);
    let stem = file.rsplit_once('.').map_or(file.as_str(), |f| f.0);
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || "-_".contains(c) { c } else { '-' }).take(80).collect();
    for q in plans {
        for (n, picture) in q.pictures.iter_mut().enumerate() {
            let Some(png) = base64_decode(&picture.png) else { continue };
            let name = format!("{folder}{stem}-sheet{}-{}", q.sheet, n + 1);
            let free = std::iter::once(format!("{name}.png")).chain((2..1000).map(|k| format!("{name}-{k}.png"))).find(|f| !s.vfs.is_file(f));
            picture.path = free
                .ok_or_else(|| refused(cmd, "There are too many pictures of this sheet already.").because(PdfRefusalCode::TooManyPictures.code()))?;
            picture.png = String::new();
            let kept = s.vfs.write(&picture.path, png);
            kept.map_err(|e| {
                refused(cmd, format!("A picture of the sheet could not be kept: {e}. Leave pictures out (leaveOut: [\"pictures\"])."))
                    .because(PdfRefusalCode::PictureNotKept.code())
            })?;
        }
    }
    Ok(())
}

// ---------- PDF.SCALE ----------

pub(super) fn run_scale(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "pdf.scale";
    let wrong = || bad(cmd, "`points` must be two different points [[x1, y1], [x2, y2]] on the sheet");
    let points: Vec<Vec2> = p.get("points").and_then(Value::as_array).ok_or_else(wrong)?.iter().filter_map(point_value).collect();
    let [a, b] = points.as_slice() else { return Err(wrong()) };
    let per_metre = 1.0 / bidcad_scene::metres_per_unit(s.doc()?).max(1e-12);
    let unit = Unit::named("drawing", per_metre).ok_or_else(|| refused(cmd, "The unit of the drawing is not known."))?;
    let length = p.get("length").and_then(|v| unit.read(v)).filter(|l| *l > 0.0);
    let length = length.ok_or_else(|| bad(cmd, "`length` is required: a number in drawing units, or with its unit: \"12'-6\\\"\", \"3.5 m\""))?;
    let drawn = a.dist(*b);
    if drawn <= 0.0 || !drawn.is_finite() {
        return Err(wrong());
    }
    let k = length / drawn;
    if !(1e-6..=1e6).contains(&k) {
        return Err(refused(cmd, "The length and the distance between the points are too far apart to be a scale.")
            .because(PdfRefusalCode::ScaleTooFar.code()));
    }
    let group = sheet_at(s.doc()?, cmd, str_param(p, "name"), &points)?;
    let (name, members) = (group.name.clone(), group.members.clone());
    let m = Mat3::scale_about(*a, k);
    let d = s.doc_mut()?;
    let mut n = 0;
    for h in members {
        let done = d.modify_entity(h, |e| {
            e.kind.transform(&m);
            e.common.ltscale *= k;
        });
        n += usize::from(done.is_ok());
    }
    let said =
        format!("\"{name}\" is {} as large now: {n} objects.", if k > 1.0 { format!("{:.4} times", k) } else { format!("{:.2} %", k * 100.0) });
    Ok(json!({ "name": name, "factor": k, "objects": n, "message": said }))
}

/// The sheet or the view called `name`, else the smallest one that has all of `points`.
fn sheet_at<'a>(d: &'a Drawing, cmd: &str, name: Option<&str>, points: &[Vec2]) -> Result<&'a Group> {
    let ours: Vec<&Group> = d.groups.iter().filter(|g| place::is_ours(g)).collect();
    if ours.is_empty() {
        return Err(refused(cmd, "There is no sheet of a PDF file in this drawing.").because(PdfRefusalCode::ScaleNoSheet.code()));
    }
    let names = || ours.iter().map(|g| g.name.as_str()).take(20).collect::<Vec<_>>().join(", ");
    if let Some(n) = name.map(str::trim).filter(|n| !n.is_empty()) {
        let found = ours.iter().find(|g| g.name.eq_ignore_ascii_case(n)).copied();
        return found.ok_or_else(|| {
            refused(cmd, format!("There is no sheet \"{n}\" of a PDF file. There are: {}.", names())).because(PdfRefusalCode::ScaleUnknownName.code())
        });
    }
    let area = |g: &Group| g.members.iter().filter_map(|h| d.entity(*h)).fold(Bounds2::EMPTY, |b, e| b.union(&bidcad_doc::entity_bounds(d, e, 0)));
    let around = ours.iter().map(|g| (*g, area(g))).filter(|(_, b)| {
        let b = b.expand(0.01 * b.width().max(b.height()));
        points.iter().all(|p| b.contains(*p))
    });
    let best = around.min_by(|(_, a), (_, b)| (a.width() * a.height()).total_cmp(&(b.width() * b.height())));
    best.map(|b| b.0).ok_or_else(|| {
        refused(cmd, format!("The points are on no sheet of a PDF file. Give its `name`: {}.", names())).because(PdfRefusalCode::ScaleOffSheet.code())
    })
}
