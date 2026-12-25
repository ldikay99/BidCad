//! Histories of drawings for docs/architecture/storage-figures.md: drives the engine through whole working
//! sessions the way the browser does (the same facade, the same records, the same snapshots) and keeps what
//! would be sent to the server.
//!
//! ```text
//! history make SESSION DIR [--steps N] [--every N] [--base FILE.dxf]
//! history open DIR FROM TO
//! ```
//!
//! `make` writes `steps.ndjson` (one committed record per line: the command, as the browser keeps it today),
//! `results.ndjson` (one line a step with what is different afterwards: the objects as the DXF writer has
//! them and the changed rows of the tables, a stand-in until the engine writes such records), a snapshot
//! `v<step>.dxf` of the start and of every N steps, the last one also as binary DXF, and `session.json`.
//! `open` starts a fresh engine from the snapshot of step FROM, replays up to step TO and says how long each
//! part took, how much memory it needed and whether the drawing equals the snapshot of TO, when there is one.
//!
//! The sessions are scripts with a fixed seed, not recordings of people:
//!
//! - `hand`: one person draws a small house on the canvas. Commands are started by name and answered with
//!   points, half of them on whole millimetres (a snap, a typed length), half wherever the pointer was; six
//!   steps of ten draw, the others change, erase or take back.
//! - `ai-few`: an AI makes a furnished house with few large building documents, then corrects it.
//! - `ai-many`: an AI draws the plans of many flats, one JSON command for every line, door and text.
//! - `edits`: single changes anywhere in the drawing given with `--base`.
//! - `moves`: many objects of `--base` are selected with a window and moved together.

use std::error::Error;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use bidcad_engine::doc::{Drawing, EntityStore, Handle};
use bidcad_engine::geom::Vec2;
use bidcad_engine::{Input, Session};
use bidcad_protocol::{self as p, Request, ResultValue, map};
use bidcad_wasm::Facade;
use serde_json::{Value, json};

type Res<T> = Result<T, Box<dyn Error>>;

/// xorshift64*: repeatable without a dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n.saturating_sub(1))
    }
    fn chance(&mut self, share: f64) -> bool {
        self.next() < share
    }
    /// A point as a person gives it: on a whole step of 50 mm, or wherever the pointer was.
    fn click(&mut self, lo: Vec2, hi: Vec2) -> Vec2 {
        let v = Vec2::new(self.range(lo.x, hi.x), self.range(lo.y, hi.y));
        if self.chance(0.5) { Vec2::new((v.x / 50.0).round() * 50.0, (v.y / 50.0).round() * 50.0) } else { v }
    }
}

/// The recording: the engine and the files it fills.
struct Log {
    f: Facade,
    dir: PathBuf,
    steps: std::io::BufWriter<std::fs::File>,
    results: std::io::BufWriter<std::fs::File>,
    every: usize,
    n: usize,
    refused: usize,
    wants_snapshot: usize,
    commands: std::collections::BTreeMap<String, (usize, usize)>,
    bytes: usize,
    snapshot_ms: Vec<f64>,
    command_ms: f64,
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// The most memory this process ever held, in MB.
fn peak_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = status.lines().find_map(|l| l.strip_prefix("VmHWM:")).and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f64>().ok());
    kb.unwrap_or(0.0) / 1024.0
}

/// The drawing on screen as the browser's snapshot has it.
fn snapshot(f: &mut Facade) -> Res<Vec<u8>> {
    let out = f.handle(0, Request::DocSnapshot, None);
    match (out.response.ok, out.bytes) {
        (Some(ResultValue::Snapshot(s)), Some(b)) => {
            let part = s.docs.last().ok_or("no drawing")?;
            let (from, len) = (part.offset as usize, part.length as usize);
            Ok(b.get(from..from + len).ok_or("a snapshot shorter than it says")?.to_vec())
        }
        _ => Err(format!("no snapshot: {:?}", out.response.err).into()),
    }
}

/// An engine with only the given drawing open.
fn opened(bytes: &[u8]) -> Res<Facade> {
    let mut f = Facade::default();
    let prm = p::DocOpenParams { name: "drawing.dxf".into(), title: None, restore: false, path: None };
    let out = f.handle(0, Request::DocOpen(prm), Some(bytes));
    if let Some(e) = out.response.err {
        return Err(format!("the drawing does not open: {e:?}").into());
    }
    if f.session.docs.len() > 1 {
        f.handle(0, Request::DocClose(p::DocCloseParams { index: Some(0) }), None);
    }
    Ok(f)
}

/// An object as the lines of its DXF record.
fn object(d: &Drawing, e: &bidcad_engine::doc::Entity) -> String {
    let (kind, tags) = bidcad_io::entity_groups(d, e);
    let mut out = kind;
    for t in &tags {
        let _ = write!(out, "\n{}\n{}", t.code, t.value.as_str());
    }
    out
}

/// The objects of `after` that `before` has not or has otherwise, and the handles of those that are gone.
fn objects(d: &Drawing, before: &EntityStore, after: &EntityStore) -> Value {
    let same = |e: &std::sync::Arc<bidcad_engine::doc::Entity>| before.get(e.handle).is_some_and(|b| std::sync::Arc::ptr_eq(b, e) || b == e);
    let set: Vec<String> = after.iter().filter(|e| !same(e)).map(|e| object(d, e)).collect();
    let gone: Vec<String> = before.iter().filter(|e| !after.contains(e.handle)).map(|e| map::hex(e.handle)).collect();
    json!({"set": set, "gone": gone})
}

fn rows<T: serde::Serialize + PartialEq>(before: &[T], after: &[T]) -> Vec<Value> {
    after.iter().filter(|r| !before.contains(r)).filter_map(|r| serde_json::to_value(r).ok()).collect()
}

/// What a step left, without knowing the command that made it.
fn result(command: &str, before: &Drawing, after: &Drawing) -> Res<String> {
    let mut out = json!({"command": command, "model": objects(after, &before.model, &after.model)});
    let mut blocks = serde_json::Map::new();
    for (name, b) in &after.blocks {
        let old = before.blocks.get(name);
        if old.is_some_and(|o| std::sync::Arc::ptr_eq(o, b)) {
            continue;
        }
        let none = EntityStore::new();
        blocks.insert(name.clone(), objects(after, old.map_or(&none, |o| &o.entities), &b.entities));
    }
    let layouts: Vec<Value> = after
        .layouts
        .iter()
        .map(|l| {
            let none = EntityStore::new();
            let old = before.layouts.iter().find(|o| o.name == l.name).map_or(&none, |o| &o.entities);
            json!({"name": l.name, "objects": objects(after, old, &l.entities)})
        })
        .filter(|v| v["objects"]["set"].as_array().is_some_and(|a| !a.is_empty()))
        .collect();
    let mut put = |k: &str, v: Vec<Value>| {
        if !v.is_empty() {
            out[k] = v.into();
        }
    };
    put("layouts", layouts);
    put("layers", rows(&before.layers, &after.layers));
    put("materials", rows(&before.materials3d, &after.materials3d));
    put("scene", rows(std::slice::from_ref(&before.scene3d), std::slice::from_ref(&after.scene3d)));
    if !blocks.is_empty() {
        out["blocks"] = blocks.into();
    }
    Ok(serde_json::to_string(&out)?)
}

impl Log {
    fn new(dir: &Path, every: usize, base: Option<&Path>) -> Res<Log> {
        std::fs::create_dir_all(dir)?;
        let f = match base {
            Some(b) => opened(&std::fs::read(b)?)?,
            None => {
                let mut f = Facade::default();
                f.handle(0, Request::DocNew(p::DocNewParams { metric: true }), None);
                f.handle(0, Request::DocClose(p::DocCloseParams { index: Some(0) }), None);
                f
            }
        };
        let mut log = Log {
            f,
            dir: dir.into(),
            steps: std::io::BufWriter::new(std::fs::File::create(dir.join("steps.ndjson"))?),
            results: std::io::BufWriter::new(std::fs::File::create(dir.join("results.ndjson"))?),
            every,
            n: 0,
            refused: 0,
            wants_snapshot: 0,
            commands: std::collections::BTreeMap::new(),
            bytes: 0,
            snapshot_ms: Vec::new(),
            command_ms: 0.0,
        };
        log.keep()?;
        Ok(log)
    }

    /// Keep the drawing as it is now.
    fn keep(&mut self) -> Res<()> {
        let t = Instant::now();
        let b = snapshot(&mut self.f)?;
        self.snapshot_ms.push(ms(t));
        std::fs::write(self.dir.join(format!("v{}.dxf", self.n)), b)?;
        Ok(())
    }

    /// One step: what `go` does in the engine; writes the records it leaves.
    fn step(&mut self, go: impl FnOnce(&mut Session) -> bidcad_engine::Result<()>) -> Res<bool> {
        let before = self.f.session.state()?.doc.clone();
        let t = Instant::now();
        let done = go(&mut self.f.session);
        if self.f.session.running.is_some() {
            self.f.session.cancel();
        }
        let committed = self.f.delta().committed;
        self.command_ms += ms(t);
        if done.is_err() || committed.is_empty() {
            self.refused += 1;
        }
        if let Some(c) = committed.last() {
            let name = match c {
                p::Committed::Execute { id, .. } => id,
                p::Committed::Interactive { name, .. } => name,
            };
            let line = result(name, &before, self.f.session.doc()?)?;
            writeln!(self.results, "{line}")?;
        }
        drop(before);
        for c in &committed {
            let line = serde_json::to_string(c)?;
            let (name, wants) = match c {
                p::Committed::Execute { id, snapshot, .. } => (id, *snapshot),
                p::Committed::Interactive { name, snapshot, .. } => (name, *snapshot),
            };
            let e = self.commands.entry(name.clone()).or_default();
            *e = (e.0 + 1, e.1 + line.len());
            self.wants_snapshot += usize::from(wants);
            self.bytes += line.len();
            writeln!(self.steps, "{line}")?;
            self.n += 1;
            if self.n.is_multiple_of(self.every) {
                self.keep()?;
            }
        }
        Ok(!committed.is_empty())
    }

    fn json(&mut self, id: &str, params: &Value) -> Res<bool> {
        self.step(|s| s.execute(id, params).map(|_| ()))
    }

    /// A command started on the canvas with what is selected and answered with `inputs`.
    fn canvas(&mut self, name: &str, selected: Vec<Handle>, inputs: Vec<Input>) -> Res<bool> {
        self.step(|s| {
            s.set_selection(selected);
            s.start(name)?;
            for i in inputs {
                if s.running.is_some() {
                    s.input(i)?;
                }
            }
            Ok(())
        })
    }

    fn handles(&self) -> Vec<Handle> {
        self.f.session.doc().map(|d| d.model.iter().map(|e| e.handle).collect()).unwrap_or_default()
    }

    fn finish(mut self, session: &str) -> Res<()> {
        self.steps.flush()?;
        self.results.flush()?;
        if !self.n.is_multiple_of(self.every) {
            self.keep()?;
        }
        let d = self.f.session.doc()?;
        let binary = bidcad_io::SaveOptions { binary: true, ..Default::default() };
        let b = bidcad_io::write_with_detail(d, "drawing.dxf", &binary, bidcad_io::MeshDetail::Boxes, None)?;
        let objects = d.entity_count();
        std::fs::write(self.dir.join(format!("v{}.bin", self.n)), b)?;
        let commands: Value = self
            .commands
            .iter()
            .map(|(k, (n, bytes))| (k.clone(), json!({"steps": n, "bytesEach": bytes / n.max(&1)})))
            .collect::<serde_json::Map<_, _>>()
            .into();
        let mean = self.snapshot_ms.iter().sum::<f64>() / self.snapshot_ms.len().max(1) as f64;
        let out = json!({
            "session": session, "steps": self.n, "every": self.every, "objects": objects, "recordBytes": self.bytes,
            "refused": self.refused, "askSnapshot": self.wants_snapshot, "commandMs": self.command_ms / self.n.max(1) as f64,
            "snapshotMs": mean, "peakMb": peak_mb(), "commands": commands,
        });
        std::fs::write(self.dir.join("session.json"), serde_json::to_string_pretty(&out)?)?;
        eprintln!("{out}");
        Ok(())
    }
}

fn pt(v: Vec2) -> Input {
    Input::Point(v)
}

fn say(t: impl Into<String>) -> Input {
    Input::Text(t.into())
}

const ROOMS: [&str; 10] = ["LIVING ROOM", "KITCHEN", "BEDROOM 1", "BEDROOM 2", "BATHROOM", "HALL", "TERRACE", "STUDY", "LAUNDRY", "GARAGE"];
const LAYERS: [(&str, u8); 7] = [("WALLS", 7), ("DOORS", 3), ("WINDOWS", 4), ("FURNITURE", 8), ("TEXTS", 2), ("DIMENSIONS", 1), ("GARDEN", 82)];

fn door_block(log: &mut Log) -> Res<()> {
    log.json("layer.current", &json!({"name": "DOORS"}))?;
    log.json("line", &json!({"points": [[0, 0], [0, 900]]}))?;
    log.json("arc", &json!({"center": [0, 0], "radius": 900, "start": 0, "end": 90}))?;
    let hs: Vec<String> = log.handles().iter().rev().take(2).map(|h| map::hex(*h)).collect();
    log.json("block", &json!({"name": "DOOR-90", "base": [0, 0], "handles": hs, "keep": "delete"}))?;
    Ok(())
}

/// One person, a plan of 18 by 12 metres.
fn hand(log: &mut Log, steps: usize, r: &mut Rng) -> Res<()> {
    let (lo, hi) = (Vec2::new(0.0, 0.0), Vec2::new(18_000.0, 12_000.0));
    for (name, color) in LAYERS {
        log.json("layer.new", &json!({"name": name, "color": color}))?;
    }
    door_block(log)?;
    while log.n < steps {
        let hs = log.handles();
        let one = |r: &mut Rng| hs.get(r.below(hs.len())).copied().into_iter().collect::<Vec<_>>();
        // What somebody just drew is changed more often than what is old.
        let recent = |r: &mut Rng, n: usize| {
            let end = hs.len() - r.below(hs.len().min(40)).min(hs.len());
            hs.get(end.saturating_sub(n)..end).map(<[Handle]>::to_vec).unwrap_or_default()
        };
        let a = r.click(lo, hi);
        let near = |r: &mut Rng, d: f64| r.click(Vec2::new(a.x - d, a.y - d), Vec2::new(a.x + d, a.y + d));
        match r.below(100) {
            0..16 => {
                let mut points = vec![pt(a)];
                for _ in 0..=r.below(4) {
                    points.push(pt(near(r, 4000.0)));
                }
                points.push(Input::Enter);
                log.canvas("line", vec![], points)?;
            }
            16..24 => {
                let mut points = vec![pt(a)];
                for _ in 0..3 + r.below(5) {
                    points.push(pt(near(r, 3000.0)));
                }
                points.push(Input::Keyword("Close".into()));
                log.canvas("pline", vec![], points)?;
            }
            24..34 => {
                let b = near(r, 1500.0);
                log.canvas("rectang", vec![], vec![pt(a), pt(b)])?;
            }
            34..39 => {
                let b = near(r, 400.0);
                log.canvas("circle", vec![], vec![pt(a), pt(b)])?;
            }
            39..42 => {
                let (b, c) = (near(r, 900.0), near(r, 900.0));
                log.canvas("arc", vec![], vec![pt(a), pt(b), pt(c)])?;
            }
            42..47 => {
                let text = ROOMS[r.below(ROOMS.len())];
                log.canvas("text", vec![], vec![pt(a), say("200"), say("0"), say(text), Input::Enter])?;
            }
            47..53 => {
                let (b, c) = (near(r, 4000.0), near(r, 1500.0));
                log.canvas("dimlinear", vec![], vec![pt(a), pt(b), pt(c)])?;
            }
            53..58 => {
                log.json("insert", &json!({"name": "DOOR-90", "at": [a.x, a.y], "rotation": 90 * r.below(4)}))?;
            }
            58..63 => {
                let side = near(r, 2000.0);
                log.canvas("offset", vec![], vec![say("150"), Input::Pick(one(r)), pt(side), Input::Enter])?;
            }
            63..68 => {
                let to = near(r, 3000.0);
                let n = 1 + r.below(8);
                log.canvas("copy", recent(r, n), vec![pt(a), pt(to), Input::Enter])?;
            }
            68..79 => {
                let to = near(r, 800.0);
                let n = 1 + r.below(6);
                log.canvas("move", recent(r, n), vec![pt(a), pt(to)])?;
            }
            79..83 => {
                let n = 1 + r.below(4);
                log.canvas("rotate", recent(r, n), vec![pt(a), say("90")])?;
            }
            83..88 => {
                let h = one(r).into_iter().map(|h| (h, 0)).collect::<Vec<_>>();
                log.step(|s| {
                    s.start_grip_edit(&h)?;
                    s.input(pt(a))
                })?;
            }
            88..93 => {
                let n = 1 + r.below(3);
                log.canvas("erase", recent(r, n), vec![])?;
            }
            93..95 => {
                let hx: Vec<String> = recent(r, 3).iter().map(|h| map::hex(*h)).collect();
                log.json("properties.set", &json!({"handles": hx, "layer": LAYERS[r.below(LAYERS.len())].0}))?;
            }
            95..97 => {
                log.json("layer.current", &json!({"name": LAYERS[r.below(LAYERS.len())].0}))?;
            }
            _ => {
                log.json("u", &json!({}))?;
            }
        }
    }
    Ok(())
}

/// The example house of the building document, then garden, more furniture, looks and corrections.
fn ai_few(log: &mut Log, steps: usize, r: &mut Rng) -> Res<()> {
    let help = log.f.session.execute("model3d.help", &json!({"topic": "examples", "example": "house"}))?;
    let mut house = help.pointer("/examples/0/document").cloned().ok_or("no example house in the help of the engine")?;
    // First the shell, then the furniture: two large calls.
    let furniture = house.as_object_mut().and_then(|o| o.remove("furniture")).unwrap_or(json!([]));
    log.json("model3d.apply", &json!({"document": house}))?;
    log.json("model3d.apply", &json!({"document": {"units": "m", "furniture": furniture}}))?;
    log.json("model3d.views", &json!({}))?;
    let things = [
        "armchair",
        "table.side",
        "bookcase",
        "plant.indoor",
        "rug",
        "lamp.floor",
        "painting",
        "vase",
        "nightstand",
        "dresser",
        "books",
        "curtain",
        "mirror",
        "basin",
        "shower",
        "towel.rail",
        "cabinet.wall",
        "hood",
        "microwave",
        "dishwasher",
        "stool.bar",
        "console",
        "person",
        "bin",
    ];
    let outside = [
        "tree",
        "tree.conifer",
        "shrub",
        "hedge",
        "grass.tuft",
        "lounger",
        "umbrella",
        "bench.outdoor",
        "grill",
        "car",
        "bicycle",
        "lamp.wall.outdoor",
    ];
    let mut call = 0;
    while log.n < steps {
        call += 1;
        let level = if call % 2 == 0 { "Upper floor" } else { "Ground floor" };
        let doc = match call % 6 {
            // A room or a piece of garden with everything in it.
            0..=2 => {
                let garden = call % 6 == 2;
                let entries: Vec<Value> = (0..12 + r.below(18))
                    .map(|i| {
                        let (name, x, y) = if garden {
                            (outside[r.below(outside.len())], r.range(-8.0, 18.0), r.range(-12.0, -1.0))
                        } else {
                            (things[r.below(things.len())], r.range(0.5, 9.5), r.range(0.5, 7.5))
                        };
                        let at = [(x * 100.0).round() / 100.0, (y * 100.0).round() / 100.0];
                        let level = if garden { "Ground floor" } else { level };
                        let facing = ["north", "east", "south", "west"][r.below(4)];
                        json!({"id": format!("c{call}-{i}"), "component": name, "center": at, "facing": facing, "level": level})
                    })
                    .collect();
                json!({"units": "m", "furniture": entries})
            }
            // How it looks.
            3 => json!({"units": "m",
                "materials": [{"name": format!("plaster {call}"), "like": "paint.white", "color": format!("#{:02x}c4ae", 140 + call % 100), "layers": [{"kind": "stains", "amount": 0.2}, {"kind": "dust", "amount": 0.1}]}],
                "lights": [{"id": format!("spot-{call}"), "kind": "area", "at": [r.range(1.0, 9.0), r.range(1.0, 7.0)], "power": 30, "temperature": 3500, "width": 0.6, "depth": 0.6}],
                "cameras": [{"id": format!("cam-{call}"), "name": format!("View {call}"), "from": [r.range(-6.0, 0.0), -9], "to": [5, 4, 3], "lens": 28}]}),
            // Corrections after looking at a picture.
            4 => {
                let entries: Vec<Value> = (0..4 + r.below(6))
                    .map(|i| json!({"id": format!("c{}-{i}", call - 2), "center": [r.range(-8.0, 9.0), r.range(-9.0, 7.0)]}))
                    .collect();
                json!({"units": "m", "furniture": entries, "windows": [{"id": "w-living", "width": 2.0 + r.range(0.0, 0.6)}]})
            }
            _ => {
                json!({"units": "m", "remove": [format!("c{}-0", call - 3), format!("c{}-1", call - 3)], "walls": [{"id": "g-spine", "thickness": 0.1 + 0.01 * (call % 5) as f64}]})
            }
        };
        log.json("model3d.apply", &json!({"document": doc}))?;
        if call > steps * 3 {
            break;
        }
    }
    Ok(())
}

/// Flats of a block, 40 to a row, drawn line by line.
fn ai_many(log: &mut Log, steps: usize, r: &mut Rng) -> Res<()> {
    for (name, color) in LAYERS {
        log.json("layer.new", &json!({"name": name, "color": color}))?;
    }
    door_block(log)?;
    let mut flat = 0;
    while log.n < steps {
        let (ox, oy) = ((flat % 40) as f64 * 14_000.0, (flat / 40) as f64 * 12_000.0);
        flat += 1;
        let at = |x: f64, y: f64| json!([ox + x, oy + y]);
        log.json("layer.current", &json!({"name": "WALLS"}))?;
        for (x0, y0, x1, y1) in [
            (0., 0., 12_000., 0.),
            (12_000., 0., 12_000., 9_000.),
            (12_000., 9_000., 0., 9_000.),
            (0., 9_000., 0., 0.),
            (7_000., 0., 7_000., 9_000.),
            (0., 5_000., 7_000., 5_000.),
            (7_000., 6_000., 12_000., 6_000.),
        ] {
            log.json("line", &json!({"points": [at(x0, y0), at(x1, y1)]}))?;
            log.json("line", &json!({"points": [at(x0 + 150.0, y0 + 150.0), at(x1 + 150.0, y1 + 150.0)]}))?;
        }
        log.json("layer.current", &json!({"name": "DOORS"}))?;
        for _ in 0..5 {
            log.json("insert", &json!({"name": "DOOR-90", "at": at((r.range(0.0, 110.0)).round() * 100.0, (r.range(0.0, 80.0)).round() * 100.0), "rotation": 90 * r.below(4)}))?;
        }
        log.json("layer.current", &json!({"name": "FURNITURE"}))?;
        for _ in 0..22 {
            let (x, y) = ((r.range(3.0, 105.0)).round() * 100.0, (r.range(3.0, 75.0)).round() * 100.0);
            let (w, d) = (400.0 + 100.0 * r.below(18) as f64, 400.0 + 100.0 * r.below(8) as f64);
            log.json("rectang", &json!({"p1": at(x, y), "p2": at(x + w, y + d)}))?;
            if r.chance(0.3) {
                log.json("circle", &json!({"center": at(x + w / 2.0, y + d / 2.0), "radius": 150}))?;
            }
            if r.chance(0.15) {
                let h = log.handles().last().map(|h| map::hex(*h)).unwrap_or_default();
                log.json("move", &json!({"handles": [h], "delta": [100 * r.below(9), -50]}))?;
            }
            if r.chance(0.05) {
                let h = log.handles().last().map(|h| map::hex(*h)).unwrap_or_default();
                log.json("erase", &json!({"handles": [h]}))?;
            }
        }
        log.json("layer.current", &json!({"name": "TEXTS"}))?;
        for (i, (x, y)) in [(3500., 2500.), (3500., 7000.), (9500., 3000.), (9500., 7500.)].into_iter().enumerate() {
            log.json("text", &json!({"at": at(x, y), "text": format!("{} {}", ROOMS[i], flat), "height": 200, "justify": "MC"}))?;
        }
        log.json("layer.current", &json!({"name": "DIMENSIONS"}))?;
        for (x0, x1) in [(0., 7_000.), (7_000., 12_000.)] {
            log.json("dimlinear", &json!({"p1": at(x0, 0.0), "p2": at(x1, 0.0), "at": at((x0 + x1) / 2.0, -900.0)}))?;
        }
    }
    Ok(())
}

/// Where the objects of a drawing are: the middle nine tenths, so that a lost one does not count.
fn extent(log: &Log) -> (Vec2, Vec2) {
    let Ok(d) = log.f.session.doc() else { return (Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0)) };
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for e in d.model.iter() {
        let b = bidcad_engine::doc::entity_bounds(d, e, 0);
        xs.push(b.min.x);
        ys.push(b.min.y);
    }
    let pick = |v: &mut Vec<f64>, share: f64| {
        v.retain(|x| x.is_finite());
        v.sort_by(f64::total_cmp);
        v.get(((v.len() as f64 * share) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.0)
    };
    (Vec2::new(pick(&mut xs, 0.05), pick(&mut ys, 0.05)), Vec2::new(pick(&mut xs, 0.95), pick(&mut ys, 0.95)))
}

fn edits(log: &mut Log, steps: usize, r: &mut Rng) -> Res<()> {
    let (lo, hi) = extent(log);
    let size = ((hi.x - lo.x).abs() + (hi.y - lo.y).abs()).max(1.0) / 2.0;
    let mut tries = 0;
    let mut hs = log.handles();
    while log.n < steps && tries < steps * 3 {
        tries += 1;
        if tries % 50 == 0 {
            hs = log.handles();
        }
        let h: Vec<Handle> = hs.get(r.below(hs.len())).copied().into_iter().collect();
        let a = r.click(lo, hi);
        let b = Vec2::new(a.x + r.range(-0.01, 0.01) * size, a.y + r.range(-0.01, 0.01) * size);
        match r.below(20) {
            0..7 => log.canvas("move", h, vec![pt(a), pt(b)])?,
            7..10 => log.canvas("copy", h, vec![pt(a), pt(b), Input::Enter])?,
            10..12 => log.canvas("erase", h, vec![])?,
            12..14 => log.canvas("rotate", h, vec![pt(a), say("15")])?,
            14..16 => log.json("properties.set", &json!({"handles": h.iter().map(|h| map::hex(*h)).collect::<Vec<_>>(), "color": 1 + r.below(7)}))?,
            16..18 => log.canvas("line", vec![], vec![pt(a), pt(b), Input::Enter])?,
            _ => log.canvas("text", vec![], vec![pt(a), say(format!("{:.3}", size / 500.0)), say("0"), say("REVISED"), Input::Enter])?,
        };
    }
    Ok(())
}

fn moves(log: &mut Log, steps: usize, r: &mut Rng) -> Res<()> {
    let (lo, hi) = extent(log);
    let (w, h) = (hi.x - lo.x, hi.y - lo.y);
    let mut tries = 0;
    while log.n < steps && tries < steps * 3 {
        tries += 1;
        // From a hundredth to a third of the sheet in each direction.
        let share = 0.1 + 0.25 * r.next();
        let a = Vec2::new(r.range(lo.x, hi.x - w * share), r.range(lo.y, hi.y - h * share));
        let b = Vec2::new(a.x + w * share, a.y + h * share);
        log.f.session.execute("select", &json!({"window": [[a.x, a.y], [b.x, b.y]]}))?;
        let hs = log.f.session.state().map(|s| s.selection.clone()).unwrap_or_default();
        if hs.len() < 20 {
            continue;
        }
        let to = Vec2::new(a.x + r.range(-0.02, 0.02) * w, a.y + r.range(-0.02, 0.02) * h);
        log.canvas("move", hs, vec![pt(a), pt(to)])?;
    }
    Ok(())
}

fn make(args: &[String]) -> Res<()> {
    let (session, dir) = (args.first().ok_or("which session?")?, args.get(1).ok_or("which folder?")?);
    let option = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let steps = option("--steps").map_or(Ok(1000), |v| v.parse())?;
    let every = option("--every").map_or(Ok(50), |v| v.parse::<usize>())?.max(1);
    let mut log = Log::new(Path::new(dir), every, option("--base").map(Path::new))?;
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    match session.as_str() {
        "hand" => hand(&mut log, steps, &mut r)?,
        "ai-few" => ai_few(&mut log, steps, &mut r)?,
        "ai-many" => ai_many(&mut log, steps, &mut r)?,
        "edits" => edits(&mut log, steps, &mut r)?,
        "moves" => moves(&mut log, steps, &mut r)?,
        other => return Err(format!("no session {other}").into()),
    }
    log.finish(session)
}

/// How two snapshots differ, in lines; empty when they are the same.
fn difference(a: &[u8], b: &[u8]) -> String {
    if a == b {
        return String::new();
    }
    let (a, b) = (String::from_utf8_lossy(a), String::from_utf8_lossy(b));
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let differ = a.iter().zip(&b).filter(|(x, y)| x != y).count() + a.len().abs_diff(b.len());
    let mut out = format!("{differ} of {} lines", a.len());
    if let Some(i) = a.iter().zip(&b).position(|(x, y)| x != y) {
        let _ = write!(out, "; first at {i}: {:?} / {:?}", a.get(i.saturating_sub(3)..=i), b.get(i.saturating_sub(3)..=i));
    }
    out
}

fn open(args: &[String]) -> Res<()> {
    let [dir, from, to] = args else { return Err("open DIR FROM TO".into()) };
    let dir = Path::new(dir);
    let (from, to): (usize, usize) = (from.parse()?, to.parse()?);
    let bytes = std::fs::read(dir.join(format!("v{from}.dxf")))?;
    let steps = std::fs::read_to_string(dir.join("steps.ndjson"))?;
    let t = Instant::now();
    let mut f = opened(&bytes)?;
    let read = ms(t);
    let t = Instant::now();
    let mut failed = std::collections::BTreeMap::<String, usize>::new();
    for line in steps.lines().skip(from).take(to.saturating_sub(from)) {
        let rec = bidcad_engine::Committed::try_from(serde_json::from_str::<p::Committed>(line)?)?;
        if let Err(e) = f.session.replay(&rec) {
            let v: Value = serde_json::from_str(line)?;
            *failed.entry(format!("{}: {e}", v["id"].as_str().or(v["kind"].as_str()).unwrap_or("?"))).or_default() += 1;
        }
    }
    let replay = ms(t);
    let t = Instant::now();
    let d = f.session.doc()?;
    let list = bidcad_engine::render::build(d, &bidcad_engine::doc::Space::Model, &bidcad_engine::render::Options::default());
    let picture = ms(t);
    let peak = peak_mb();
    drop(list);
    let same = match std::fs::read(dir.join(format!("v{to}.dxf"))) {
        // Both read once, so that the order of what the reader keeps does not count.
        Ok(want) => match difference(&snapshot(&mut opened(&want)?)?, &snapshot(&mut opened(&snapshot(&mut f)?)?)?) {
            d if d.is_empty() => "equal".to_string(),
            d => d,
        },
        Err(_) => "no snapshot to compare with".into(),
    };
    println!(
        "{}",
        json!({"from": from, "to": to, "readMs": read, "replayMs": replay, "listMs": picture, "peakMb": peak, "failed": failed, "drawing": same})
    );
    Ok(())
}

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("make") => make(args.get(1..).unwrap_or_default()),
        Some("open") => open(args.get(1..).unwrap_or_default()),
        _ => Err("history make SESSION DIR [--steps N] [--every N] [--base FILE.dxf] | history open DIR FROM TO".into()),
    }
}
