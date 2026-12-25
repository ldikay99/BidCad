//! `3d video`: the film of a tour of the drawing as an MP4 file, made without a window.

use std::io::{IsTerminal, Write as _};

use bidcad_engine::Session;
use serde_json::{Map, Value, json};

use crate::threed::{Failure, execute, failed, make_folder, open, say, usage};

pub const HELP: &str = "usage:
  bidcad-cli 3d video MODEL.dxf --out FILM.mp4|SHEET.png [--tour NAME | --make KIND] [--quality Q] [--size S] [--shape W:H]
    [--estimate] [--fps 24|30|60] [--from S] [--to S] [--device auto|card|processor] [--report json|text]

Makes the video of a camera tour of the drawing, or a sheet with three small pictures of each of its
shots and what is wrong with them: that takes a moment. Tours are kept in the drawing by commands
(see docs/3d-with-ai.md); --make makes one for this video alone.

options:
  --out FILM.mp4        the file; it appears when it is complete, and an old one is replaced then
  --out SHEET.png       a sheet with pictures of the tour instead
  --tour NAME           which tour; needed when the drawing has several
  --make KIND           flight (one take from outside through the house), film (shots with cuts), rooms,
                        orbit or build (it builds itself, then the flight); the drawing stays as it is
  --quality draft       to see the way of the camera: small, plain colours, seconds
  --quality fast        colours, materials and shadows, for most videos (default)
  --quality high        all that the 3D view can show
  --estimate            only say how long each quality takes on this computer, from a few images
                        really made, and what it leaves out; no --out
  --size S              720p, 1080p, 1440p, 4k or WIDTHxHEIGHT (default 1080p; draft 720p)
  --shape W:H           16:9, 9:16, 1:1, 4:3, 3:4, 4:5 or 21:9 (default 16:9)
  --fps N               images a second: 24, 30 or 60 (default 30)
  --from S, --to S      only this part of the tour, seconds
  --device D            what draws: auto (the graphics card, else the processor), card or processor
  --report json|text    what to print on standard output (default text)

Ctrl+C stops it and leaves no file. The program `ffmpeg` writes the file and must be installed; it uses
the video circuits of the graphics card where they work. BIDCAD_FFMPEG says where it is.

examples:
  bidcad-cli 3d video house.dxf --make flight --out house.mp4
  bidcad-cli 3d video house.dxf --tour Film --out look.png
  bidcad-cli 3d video house.dxf --tour \"Evening walk\" --out phone.mp4 --shape 9:16 --quality high
  bidcad-cli 3d video house.dxf --out look.mp4 --quality draft --from 10 --to 20";

/// Ready-made tours.
const MAKES: [&str; 5] = ["flight", "film", "rooms", "orbit", "build"];
const FLAGS: [&str; 11] = ["--make", "--out", "--tour", "--quality", "--size", "--shape", "--fps", "--from", "--to", "--device", "--report"];

#[derive(Debug, PartialEq)]
struct Asked {
    file: String,
    out: String,
    make: Option<String>,
    estimate: bool,
    json: bool,
    params: Map<String, Value>,
}

fn parse(args: &[String]) -> Result<Asked, Failure> {
    let (mut files, mut make, mut estimate, mut json, mut params) = (Vec::new(), None, false, false, Map::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if !a.starts_with("--") {
            files.push(a.clone());
            continue;
        }
        if a == "--estimate" {
            estimate = true;
            continue;
        }
        if !FLAGS.contains(&a.as_str()) {
            return Err(usage(format!("unknown option {a}"), HELP));
        }
        let v = it.next().filter(|v| !v.starts_with("--")).ok_or_else(|| usage(format!("{a} needs a value"), HELP))?;
        let key = a.trim_start_matches('-');
        match key {
            "report" => match v.as_str() {
                "json" => json = true,
                "text" => json = false,
                _ => return Err(usage(format!("--report is json or text, not `{v}`"), HELP)),
            },
            "make" if MAKES.contains(&v.as_str()) => make = Some(v.clone()),
            "make" => return Err(usage(format!("--make is one of {}, not `{v}`", MAKES.join(", ")), HELP)),
            "out" => {
                params.insert("path".into(), json!(v));
            }
            "fps" | "from" | "to" => {
                let n = v.parse::<f64>().ok().filter(|n| n.is_finite());
                params.insert(key.into(), json!(n.ok_or_else(|| usage(format!("{a} needs a number, not `{v}`"), HELP))?));
            }
            // Pixels, or a name.
            "size" => match v.split_once(['x', 'X']).map(|(w, h)| (w.parse::<u32>(), h.parse::<u32>())) {
                Some((Ok(w), Ok(h))) => {
                    params.insert("width".into(), json!(w));
                    params.insert("height".into(), json!(h));
                }
                _ => {
                    params.insert("size".into(), json!(v));
                }
            },
            _ => {
                params.insert(key.into(), json!(v));
            }
        }
    }
    let [file] = files.as_slice() else { return Err(usage("3d video needs one drawing", HELP)) };
    let out = params.get("path").and_then(Value::as_str).map(str::to_owned);
    if estimate && out.is_some() {
        return Err(usage("--estimate makes no file: leave out --out", HELP));
    }
    let out = if estimate { String::new() } else { out.ok_or_else(|| usage("3d video needs --out FILM.mp4", HELP))? };
    if make.is_some() && params.contains_key("tour") {
        return Err(usage("--make makes a tour of its own: leave out --tour", HELP));
    }
    Ok(Asked { file: file.clone(), out, make, estimate, json, params })
}

/// Stop a video that is being made when the program is told to end, so that no half file stays.
pub fn stop_with_the_program() {
    let end = || {
        bidcad_film::stop_all();
        std::process::exit(130);
    };
    // Where this is not possible the program ends as any other.
    let _ = ctrlc::set_handler(end);
}

/// The pictures of a tour, and what is wrong with it.
fn sheet(s: &mut Session, params: &Map<String, Value>, json: bool) -> Result<u8, Failure> {
    let v = execute(s, "model3d.tour.sheet", &Value::Object(params.clone()))?;
    if json {
        outln!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        return Ok(0);
    }
    outln!("{}", v["message"].as_str().unwrap_or_default());
    for shot in v["shots"].as_array().into_iter().flatten() {
        for f in shot["findings"].as_array().into_iter().flatten() {
            outln!("{}: {}", shot["shot"], f["message"].as_str().unwrap_or_default());
        }
    }
    outln!("Pictures: {}", v["path"].as_str().unwrap_or_default());
    Ok(0)
}

pub fn run(args: &[String]) -> Result<u8, Failure> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        outln!("{HELP}");
        return Ok(0);
    }
    let asked = parse(args)?;
    bidcad_film::install();
    stop_with_the_program();
    let mut s = Session::empty();
    open(&mut s, &asked.file)?;
    if !asked.estimate {
        make_folder(&asked.out)?;
    }
    let mut params = asked.params;
    if let Some(kind) = &asked.make {
        say(&format!("Making the {kind} ..."));
        let t = execute(&mut s, &format!("model3d.tour.{kind}"), &json!({}))?;
        say(t["message"].as_str().unwrap_or_default());
        params.insert("tour".into(), t["handle"].clone());
    }
    if asked.estimate {
        params.insert("estimate".into(), json!(true));
        let v = execute(&mut s, "model3d.tour.video", &Value::Object(params))?;
        if asked.json {
            outln!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            return Ok(0);
        }
        outln!("{}", v["message"].as_str().unwrap_or_default());
        for e in v["estimates"].as_array().into_iter().flatten() {
            outln!(
                "{}: about {} s. Left out: {}.",
                e["quality"].as_str().unwrap_or_default(),
                e["seconds"],
                e["without"].as_str().unwrap_or_default()
            );
        }
        return Ok(0);
    }
    if asked.out.to_ascii_lowercase().ends_with(".png") {
        params.retain(|k, _| matches!(k.as_str(), "path" | "tour" | "quality" | "shape"));
        return sheet(&mut s, &params, asked.json);
    }
    let terminal = std::io::stderr().is_terminal();
    let mut v = execute(&mut s, "model3d.tour.video", &Value::Object(params))?;
    let job = v["job"].clone();
    let mut shown = -1;
    let wait = if terminal { 0.25 } else { 1.0 };
    loop {
        let state = v["state"].as_str().unwrap_or_default();
        if !matches!(state, "preparing" | "making") {
            break;
        }
        let (done, images) = (v["done"].as_i64().unwrap_or(0), v["images"].as_i64().unwrap_or(1).max(1));
        // A log gets a line for each tenth.
        let step = if state == "preparing" { 0 } else { 1 + if terminal { done } else { done * 10 / images } };
        if step != shown {
            shown = step;
            let line = match (state, v["left"].as_f64()) {
                ("making", Some(left)) => format!("Image {done} of {images}, about {left:.0} s left"),
                ("making", None) => format!("Drawing with {}", v["drawnWith"].as_str().unwrap_or_default()),
                _ => "Making the model ready ...".into(),
            };
            let mut err = std::io::stderr();
            let _ = if terminal { write!(err, "\r\x1b[K{line}") } else { writeln!(err, "{line}") };
            let _ = err.flush();
        }
        v = execute(&mut s, "model3d.tour.video", &json!({ "job": job, "wait": wait }))?;
    }
    if terminal {
        say("");
    }
    if v["state"] != "done" {
        return Err(failed(v["message"].as_str().unwrap_or("the video was not made")));
    }
    if asked.json {
        outln!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    } else {
        outln!("{}", v["message"].as_str().unwrap_or_default());
        outln!("Drawn with {}.", v["drawnWith"].as_str().unwrap_or_default());
        outln!("Written with {}.", v["writtenWith"].as_str().unwrap_or_default());
        outln!("Left out in this quality: {}.", v["without"].as_str().unwrap_or_default());
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(a: &[&str]) -> Result<Asked, Failure> {
        parse(&a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_arguments_become_those_of_the_command() {
        let a =
            parsed(&["h.dxf", "--tour", "Walk", "--out", "a.mp4", "--size", "640x360", "--fps", "24", "--from", "1.5", "--report", "json"]).unwrap();
        assert_eq!((a.file.as_str(), a.out.as_str(), a.json), ("h.dxf", "a.mp4", true));
        assert_eq!(Value::Object(a.params), json!({"tour": "Walk", "path": "a.mp4", "width": 640, "height": 360, "fps": 24.0, "from": 1.5}));
        assert_eq!(parsed(&["h.dxf", "--out", "a.mp4", "--size", "4k"]).unwrap().params["size"], "4k");
        let a = parsed(&["h.dxf", "--estimate", "--make", "flight"]).unwrap();
        assert!(a.estimate && a.params.is_empty());
        for (a, say) in [
            (&["h.dxf"][..], "needs --out"),
            (&["--out", "a.mp4"], "one drawing"),
            (&["h.dxf", "--estimate", "--out", "a.mp4"], "leave out --out"),
            (&["h.dxf", "--out"], "--out needs a value"),
            (&["h.dxf", "--out", "a.mp4", "--fps", "many"], "needs a number"),
            (&["h.dxf", "--out", "a.mp4", "--speed", "2"], "unknown option --speed"),
            (&["h.dxf", "--out", "a.mp4", "--make", "magic"], "flight, film, rooms, orbit, build"),
            (&["h.dxf", "--out", "a.mp4", "--make", "film", "--tour", "Walk"], "leave out --tour"),
        ] {
            let e = parsed(a).unwrap_err();
            assert_eq!(e.code, 2);
            assert!(e.message.contains(say), "{}", e.message);
        }
    }
}
