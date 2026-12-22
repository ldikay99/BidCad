//! Pipes, ducts and cables: runs in space with an elevation at every point.

use bidcad_doc::{Category3d, Model3d, Shape3d};
use bidcad_geom::Vec2;
use serde_json::Value;

use super::guide::{self, Def, Guide, MATERIAL, Q, dist, guide};
use super::{base_level, length, make, num_opt, per_metre, size_opt, storey, with_common};
use crate::cmd::{CommandSpec, bad, str_param};
use crate::{Result, Session};

/// Runs hang under the ceiling unless told where.
fn overhead(s: &Session) -> f64 {
    base_level(s) + storey(s) - 0.3 * per_metre(s)
}

/// The category a `system` names, among the ones that suit the command.
fn system(cmd: &str, p: &Value, names: &[(&str, Category3d)], default: Category3d) -> Result<Category3d> {
    let Some(t) = str_param(p, "system").map(str::trim).filter(|t| !t.is_empty()) else { return Ok(default) };
    let found = names.iter().find(|(n, _)| n.eq_ignore_ascii_case(t)).map(|(_, c)| *c);
    found.ok_or_else(|| bad(cmd, format!("`system` must be one of: {}", names.iter().map(|n| n.0).collect::<Vec<_>>().join(", "))))
}

const PIPES: &[(&str, Category3d)] = &[
    ("coldWater", Category3d::ColdWater),
    ("hotWater", Category3d::HotWater),
    ("drainage", Category3d::Drainage),
    ("vent", Category3d::Vent),
    ("gas", Category3d::Gas),
];
const DUCTS: &[(&str, Category3d)] =
    &[("supplyAir", Category3d::SupplyAir), ("returnAir", Category3d::ReturnAir), ("exhaustAir", Category3d::ExhaustAir)];
const CABLES: &[(&str, Category3d)] = &[("electrical", Category3d::Electrical), ("data", Category3d::Data)];

fn run_of(cmd: &str, s: &Session, p: &Value, name: &str, category: Category3d, size: Vec2, bend: f64) -> Result<Vec<Model3d>> {
    let z = num_opt(cmd, p, "elevation")?.unwrap_or_else(|| overhead(s));
    let (mut path, closed, _) = super::profiles::path_param(cmd, s, p, z)?;
    if closed && let Some(f) = path.first().copied() {
        path.push(f);
    }
    // `fall`: drop for each unit of length, for drains.
    if let Some(k) = num_opt(cmd, p, "fall")? {
        let mut gone = 0.0;
        let mut last = path.first().map_or(Vec2::ZERO, |q| q.xy());
        for q in &mut path {
            gone += q.xy().dist(last);
            last = q.xy();
            q.z -= gone * k;
        }
    }
    let corner = num_opt(cmd, p, "corner")?.unwrap_or(bend);
    let (path, placement) = super::building::from_first(&path);
    let mut m = Model3d::new(name, category, Shape3d::Run { path, size, corner });
    m.placement = placement;
    Ok(vec![m])
}

fn diameter(cmd: &str, p: &Value) -> Result<Option<f64>> {
    Ok(super::radius(cmd, p)?.map(|r| r * 2.0))
}

pub fn build_pipe(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "pipe";
    let c = system(cmd, p, PIPES, Category3d::ColdWater)?;
    let usual = match c {
        Category3d::Drainage | Category3d::Vent => length(s, 100.0, 4.0),
        _ => length(s, 22.0, 0.75),
    };
    let d = diameter(cmd, p)?.unwrap_or(usual);
    run_of(cmd, s, p, "Pipe", c, Vec2::new(d, 0.0), d * 1.5)
}

pub fn build_duct(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "duct";
    let c = system(cmd, p, DUCTS, Category3d::SupplyAir)?;
    let size = match diameter(cmd, p)? {
        Some(d) => Vec2::new(d, 0.0),
        None => {
            let w = size_opt(cmd, p, "width")?.unwrap_or_else(|| length(s, 300.0, 12.0));
            Vec2::new(w, size_opt(cmd, p, "height")?.unwrap_or_else(|| length(s, 200.0, 8.0)))
        }
    };
    run_of(cmd, s, p, "Duct", c, size, 0.0)
}

pub fn build_cable(s: &Session, p: &Value) -> Result<Vec<Model3d>> {
    let cmd = "cable";
    let c = system(cmd, p, CABLES, Category3d::Electrical)?;
    let d = diameter(cmd, p)?.unwrap_or_else(|| length(s, 20.0, 0.75));
    run_of(cmd, s, p, "Cable", c, Vec2::new(d, 0.0), d * 2.0)
}

const HANGING: (&str, Q) =
    ("Elevation", Q::Num { key: "elevation", msg: "Specify elevation from here on", def: Def::From(|s, _| Some(overhead(s))) });
const fn run(first: &'static str) -> Q {
    Q::Points { key: "points", first, next: "Specify next point", min: 2, close: false, rise: true }
}
const PIPE: Guide = guide("pipe", &[run("Specify start point of the pipe")])
    .options(&[
        HANGING,
        ("Diameter", dist("diameter", "Specify diameter", 22.0, 0.75)),
        (
            "System",
            Q::Choice {
                key: "system",
                msg: "What does it carry?",
                options: &[("Cold water", "coldWater"), ("Hot water", "hotWater"), ("Drainage", "drainage"), ("Vent", "vent"), ("Gas", "gas")],
            },
        ),
        ("Fall", guide::num("fall", "Specify fall for each unit of length (0.02 is 2 in 100)", 0.02)),
        MATERIAL,
    ])
    .preview(build_pipe);
const DUCT: Guide = guide("duct", &[run("Specify start point of the duct")])
    .options(&[
        HANGING,
        ("Width", dist("width", "Specify width", 300.0, 12.0)),
        ("Height", dist("height", "Specify height", 200.0, 8.0)),
        ("Round", dist("diameter", "Specify diameter of a round duct", 250.0, 10.0)),
        (
            "System",
            Q::Choice {
                key: "system",
                msg: "What does it carry?",
                options: &[("Supply air", "supplyAir"), ("Return air", "returnAir"), ("Exhaust air", "exhaustAir")],
            },
        ),
        MATERIAL,
    ])
    .preview(build_duct);
const CABLE: Guide = guide("cable", &[run("Specify start point of the cable")])
    .options(&[
        HANGING,
        ("Diameter", dist("diameter", "Specify diameter", 20.0, 0.75)),
        ("System", Q::Choice { key: "system", msg: "What does it carry?", options: &[("Electrical", "electrical"), ("Data", "data")] }),
        MATERIAL,
    ])
    .preview(build_cable);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("pipe", "Pipe", |s, p| make(s, p, "pipe", build_pipe))
            .menu(&["3D", "Building", "Pipe"])
            .params(with_common!(
                "points: [[x, y, z?]] | path: handle, diameter? | radius?, system? (coldWater|hotWater|drainage|vent|gas), corner? (radius of the bends), fall? (per unit of length)"
            ))
            .interactive(|_| guide::run(&PIPE)),
        CommandSpec::new("duct", "Duct", |s, p| make(s, p, "duct", build_duct))
            .menu(&["3D", "Building", "Duct"])
            .params(with_common!(
                "points: [[x, y, z?]] | path: handle, width?, height? | diameter? (round), system? (supplyAir|returnAir|exhaustAir), corner? (radius of the bends)"
            ))
            .interactive(|_| guide::run(&DUCT)),
        CommandSpec::new("cable", "Cable", |s, p| make(s, p, "cable", build_cable))
            .menu(&["3D", "Building", "Cable"])
            .params(with_common!("points: [[x, y, z?]] | path: handle, diameter?, system? (electrical|data), corner?"))
            .interactive(|_| guide::run(&CABLE)),
    ]
}
