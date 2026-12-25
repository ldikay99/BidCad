//! `model3d.tour.sheet`: a tour at a glance before its video is made. One picture with three small images
//! of every shot, each with its time, and what is wrong with a shot.

use std::path::PathBuf;
use std::sync::Arc;

use bidcad_scene::tour::{Fault, FaultKind, Motion, Tracks, review};
use serde_json::{Map, Value, json};

use super::video::{VideoDevice, VideoQuality, maker, shape};
use super::{Model, findings, per_metre, round, which};
use crate::cmd::{CommandSpec, Sheet, SheetImage, Video, bad, exchange, file, refused, str_param};
use crate::{Result, Session};

const CMD: &str = "model3d.tour.sheet";
/// Images of one sheet, most.
const MAX_IMAGES: usize = 72;
/// A shot longer than this gets more than three images where there is room, seconds.
const LONG: f64 = 4.0;

/// Which shots: all, or the numbers of `shots`.
fn chosen(p: &Value, count: usize) -> Result<Vec<usize>> {
    let Some(v) = p.get("shots").filter(|v| !v.is_null()) else { return Ok((0..count).collect()) };
    let list = v.as_array().map_or_else(|| std::slice::from_ref(v), Vec::as_slice);
    let one = |v: &Value| v.as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| (1..=count).contains(n)).map(|n| n - 1);
    let all: Option<Vec<usize>> = list.iter().map(one).collect();
    all.filter(|l| !l.is_empty()).ok_or_else(|| bad(CMD, format!("`shots` must be numbers from 1 to {count}: this tour has so many shots")))
}

/// Columns, width and height of so many images of a shape. Few shots in large images, many in small
/// ones; three images are a shot, and two shots stand side by side where there is room.
fn arrange(count: usize, (across, down): (u64, u64)) -> (u32, u32, u32) {
    let few = count <= 18;
    let side = if few { 480 } else { 320 };
    let part = |a: u64, b: u64| u32::try_from(side * a / b.max(1) / 2 * 2).unwrap_or(2).max(64);
    let side = u32::try_from(side).unwrap_or(480);
    if across < down { (6, part(across, down), side) } else { (if few { 3 } else { 6 }, side, part(down, across)) }
}

fn fault_json(f: &Fault, name: &str, stops: (usize, usize)) -> Value {
    let at = format!("at {:.1} s", f.time);
    let (a, b) = stops;
    let of = if name.is_empty() { String::new() } else { format!(" (\"{name}\")") };
    let (kind, message, suggestion) = match f.kind {
        FaultKind::FacesWall => (
            "facesWall",
            format!("The camera looks at a bare wall{of} {at}."),
            format!("Look elsewhere: change the target of stops {a} to {b}, or take another shot (model3d.tour.shot)."),
        ),
        FaultKind::TooClose => {
            ("tooClose", format!("Something{of} is right before the camera {at}."), format!("Move stops {a} to {b} away from it."))
        }
        FaultKind::Nothing => ("nothing", format!("There is only sky to see {at}."), format!("Lower the target of stops {a} to {b}.")),
        FaultKind::Empty => (
            "empty",
            format!("There is little to see from {:.1} s to {:.1} s: only grass, a wall or the sky.", f.time, f.time + f.amount),
            format!("Turn the camera to the model or the garden there (stops {a} to {b}), or let the shot end before."),
        ),
        FaultKind::TooFast => {
            ("tooFast", format!("The camera goes too fast {at}: {:.1} metres a second.", f.amount), format!("Give stops {a} to {b} more seconds."))
        }
        FaultKind::TurnsFast => (
            "turnsFast",
            format!("The camera turns too fast {at}: {:.0} degrees a second.", f.amount.to_degrees()),
            format!("Give stops {a} to {b} more seconds, or turn less."),
        ),
    };
    json!({ "kind": kind, "seconds": round(f.time), "object": f.handle.map(|h| h.hex()), "message": message, "suggestion": suggestion })
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_param(p, "path").map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
    if path.as_ref().is_some_and(|t| !t.to_ascii_lowercase().ends_with(".png")) {
        return Err(bad(CMD, "`path` must end in .png"));
    }
    let quality = match p.get("quality").filter(|v| !v.is_null()) {
        None => VideoQuality::Fast,
        Some(v) => v.as_str().and_then(VideoQuality::named).ok_or_else(|| bad(CMD, "`quality` must be draft, fast or high"))?,
    };
    let shape = shape(CMD, p)?;
    let t = which(CMD, s, p)?;
    let per = per_metre(s);
    let motion = t.motion(1.0 / per).ok_or_else(|| refused(CMD, "That tour has no stop that can be used."))?;
    let spans = motion.shots();
    let wanted = chosen(p, spans.len())?;
    let maker = maker(CMD)?;

    // What is wrong with each.
    let model = Model::new(CMD, s, None)?;
    let through = findings(&t, &motion, &model.solids, per);
    let faults = review(&motion, &model.solids, &bidcad_scene::tour::rooms(s.doc()?));
    let doc = Arc::clone(&s.state()?.doc);
    let name_of = |h: Option<bidcad_doc::Handle>| match h.and_then(|h| doc.entity(h)).map(|e| &e.kind) {
        Some(bidcad_doc::EntityKind::Model3d(m)) => m.name.clone(),
        _ => String::new(),
    };
    let count = wanted.len();
    let rows = |seconds: f64| ((seconds / LONG).ceil() as usize).clamp(1, (4 / count.max(1)).max(1));
    let (mut images, mut shots, mut wrong, mut left) = (Vec::new(), Vec::new(), 0, 0);
    for n in wanted {
        let Some(span) = spans.get(n) else { continue };
        let long = span.to - span.from;
        let each = 3 * rows(long);
        if images.len() + each > MAX_IMAGES {
            left += 1;
            continue;
        }
        let stops = (span.first + 1, span.last + 1);
        let inside = |f: &&Value| {
            let first = f["stretch"][0].as_u64().and_then(|v| usize::try_from(v).ok()).unwrap_or(0);
            (stops.0..=stops.1).contains(&first)
        };
        let mut list: Vec<Value> = through.iter().filter(inside).cloned().collect();
        list.extend(faults.iter().filter(|f| f.shot == n).map(|f| fault_json(f, &name_of(f.handle), stops)));
        wrong += usize::from(!list.is_empty());
        let name = t.stops().get(span.first).map(|s| s.name.clone()).unwrap_or_default();
        let times: Vec<f64> = (0..each).map(|i| span.from + long * (0.08 + 0.84 * i as f64 / (each - 1) as f64)).collect();
        for (i, time) in times.iter().enumerate() {
            let head = if i == 0 {
                format!("{}  {}  ", n + 1, name.chars().take(if shape.0 < shape.1 { 10 } else { 28 }).collect::<String>())
            } else {
                String::new()
            };
            images.push(SheetImage { time: *time, label: format!("{head}{time:.1} s"), wrong: !list.is_empty() });
        }
        shots.push(json!({
            "shot": n + 1, "name": name, "from": round(span.from), "to": round(span.to), "stops": [stops.0, stops.1],
            "pictures": times.into_iter().map(round).collect::<Vec<_>>(), "findings": list,
        }));
    }
    let (columns, width, height) = arrange(images.len(), shape);
    let video = Video {
        doc: Arc::clone(&doc),
        name: t.model.name.clone(),
        tracks: Tracks::new(t.tracks()),
        from: 0.0,
        to: Motion::duration(&motion),
        motion,
        path: PathBuf::new(),
        quality,
        width,
        height,
        fps: 30,
        device: VideoDevice::Auto,
    };
    let made = maker.sheet(Sheet { video, images, columns }).map_err(|e| refused(CMD, crate::as_sentence(&e)))?;
    let mut text = match wrong {
        0 => format!("{} shots of \"{}\". Nothing is wrong with them.", shots.len(), t.model.name),
        n => format!("{} shots of \"{}\". {n} of them have something wrong: their captions are red.", shots.len(), t.model.name),
    };
    if left > 0 {
        text.push_str(&format!(" {left} more did not fit: ask for them with `shots`."));
    }
    let mut o = Map::new();
    o.insert("tour".into(), json!(t.model.name));
    o.insert("ok".into(), json!(wrong == 0));
    o.insert("shots".into(), json!(shots));
    o.insert("message".into(), json!(text));
    match path {
        Some(path) => {
            exchange::write_file(CMD, &path, &made)?;
            o.insert("path".into(), json!(path));
        }
        None => {
            o.insert("mime".into(), json!("image/png"));
            o.insert("data".into(), json!(file::base64_encode(&made)));
        }
    }
    Ok(Value::Object(o))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Pictures of a Tour", run)
            .params("{tour?: name (needed when there are several), shots?: [numbers] (all), quality?: draft|fast|high (fast), shape?: 16:9|9:16|1:1|4:3|3:4|4:5|21:9 (that of the video), path?: file.png} \u{2192} {ok, shots: [{shot, name, from, to, stops: [first, last], pictures: [seconds], findings: [{kind: crosses|inside|shutDoor|facesWall|tooClose|nothing|empty|tooFast|turnsFast, seconds, object?, message, suggestion, fix?}]}], message, path or data (base64 PNG)}. Three small images of every shot with their times, to look at a tour before its video is made")
            .noundo(),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_images_of_a_sheet_have_the_shape_of_the_video() {
        assert_eq!(super::arrange(12, (16, 9)), (3, 480, 270));
        assert_eq!(super::arrange(30, (16, 9)), (6, 320, 180));
        assert_eq!(super::arrange(12, (9, 16)), (6, 270, 480));
        assert_eq!(super::arrange(72, (4, 5)), (6, 256, 320));
        assert_eq!(super::arrange(3, (1, 1)), (3, 480, 480));
    }
}
