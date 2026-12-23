//! A sheet of materials, each on a ball, on a wall with edges and on the floor:
//! `cargo run --release -p bidcad-raytrace --example looks -- OUT.png [WIDTH] [SAMPLES] [SECONDS] [NAME...]`.
//! Without names it shows every look of the library that has layers. A name with `=` is a material of
//! the library without its layers, for comparing; one with `+` is seen from nearer.

#[allow(dead_code)]
#[path = "../tests/all/util.rs"]
mod util;

use std::sync::Arc;

use bidcad_doc::Scene3d;
use bidcad_raytrace::{Options, look_at, render};
use bidcad_scene::{Scene, SceneCamera, library, looks};

use util::*;

fn stage(name: &str, time: f64) -> Option<Scene> {
    let (plain, name) = (name.starts_with('='), name.trim_start_matches('='));
    let mut m = library::builtin(name.trim_start_matches('+'))?;
    if plain {
        m.layers.clear();
    }
    let night = m.emission_strength > 0.0;
    let mut b = Build::default();
    b.scene.settings = Scene3d { sun_azimuth: 215.0, sun_altitude: if night { -8.0 } else { 38.0 }, ..Scene3d::default() };
    b.scene.time = time;
    let (glass, water) = (m.transmission > 0.5, name.contains("water"));
    let m = b.material(m);
    let floor = b.paint([0.55, 0.54, 0.52], 0.7);
    let dark = b.paint([0.08, 0.1, 0.13], 0.6);
    b.cuboid(v(-6.0, -6.0, -0.2), v(6.0, 6.0, -0.12), floor);
    if water {
        b.cuboid(v(-1.7, -1.5, -0.119), v(1.7, 1.4, -0.1), dark);
    }
    b.cuboid(v(-1.6, -1.4, -0.1), v(1.6, 1.3, 0.0), m);
    b.cuboid(v(-1.5, 0.9, 0.0), v(1.5, if glass && !water { 0.906 } else { 1.05 }, 1.9), if water { floor } else { m });
    if glass && !water {
        // Something to see through the pane.
        for i in 0..5 {
            let x = f64::from(i) * 0.6 - 1.25;
            let c = [[0.7, 0.12, 0.1], [0.9, 0.7, 0.2], [0.15, 0.4, 0.2], [0.12, 0.25, 0.6], [0.8, 0.8, 0.78]][i as usize];
            let p = b.paint(c, 0.5);
            b.cuboid(v(x, 1.9, 0.0), v(x + 0.35, 2.2, 1.1 + 0.15 * f64::from(i % 3)), p);
        }
    }
    let ball = b.mesh(sphere(0.55, 96), m);
    b.place(ball, shift(-0.55, 0.05, 0.55));
    Some(b.scene)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "looks.png".into());
    let mut number = |or: f64| args.next().and_then(|a| a.parse::<f64>().ok()).unwrap_or(or);
    let (width, samples, time) = (number(420.0) as u32, number(64.0) as u32, number(0.0));
    let mut names: Vec<String> = args.collect();
    if names.is_empty() {
        names = looks::looks().into_iter().map(|m| m.name).collect();
    }
    let height = width * 3 / 4;
    let columns = (names.len() as u32).min(4);
    let rows = (names.len() as u32).div_ceil(columns.max(1));
    let (w, h) = (columns * width, rows * height);
    let mut sheet = vec![0u8; (w * h * 4) as usize];
    for (i, name) in names.iter().enumerate() {
        let Some(scene) = stage(name, time) else {
            eprintln!("there is no material {name}");
            continue;
        };
        let near = name.contains('+');
        let (eye, to) = if near { (v(0.55, -1.0, 0.8), v(0.2, 0.9, 0.5)) } else { (v(1.7, -3.9, 1.75), v(0.0, 0.2, 0.62)) };
        // A picture of the open air is made for the ground; what stands in the sun here is lighter.
        let camera = SceneCamera { exposure: 0.5, ..look_at("stage", eye, to, 0.72) };
        let o = Options { width, height, samples, camera: Some(camera), ..Options::default() };
        let start = std::time::Instant::now();
        let picture = render(Arc::new(scene), o, &|_| true).expect("a picture");
        println!("{:>2} {name} {:.2} s", i + 1, start.elapsed().as_secs_f64());
        let (x, y) = (i as u32 % columns * width, i as u32 / columns * height);
        for (k, row) in picture.rgba.chunks_exact(width as usize * 4).enumerate() {
            let at = (((y + k as u32) * w + x) * 4) as usize;
            sheet[at..at + row.len()].copy_from_slice(row);
        }
    }
    std::fs::write(&out, png(w, h, &sheet)).expect("the sheet can be written");
}
