//! A picture made in parts, because it needs more memory than there is, is the same bit for bit as in one piece.

use std::sync::Arc;

use bidcad_doc::Grade3d;
use bidcad_raytrace::{Conductor, Options, RAW, Renderer, Strips};
use bidcad_scene::Scene;

use crate::picture::room;

/// Work through all rounds; `each` after every one. Tasks are done from the last to the first, as workers may.
fn work(c: &mut Conductor, scene: &Arc<Scene>, o: &Options, mut each: impl FnMut(&mut Conductor)) {
    let mut r = Renderer::new(scene.clone(), o.clone()).unwrap();
    loop {
        let round = c.next_round().unwrap();
        each(c);
        if let Some(l) = &round.light {
            r.remember(l).unwrap();
        }
        for t in round.tasks.iter().rev() {
            let part = r.work(c.filled(t)).unwrap();
            c.merge(part).unwrap();
        }
        if round.last {
            return;
        }
    }
}

/// The picture, its light, and the picture with a grade that looks at neighbours and at the whole.
struct Made {
    plain: Vec<u8>,
    light: Vec<u8>,
    graded: Vec<u8>,
}

fn grade() -> Grade3d {
    let mut g = Grade3d { look: "cinema".into(), ..Grade3d::default() };
    for (key, v) in [("sharpness", 70.0), ("glow", 60.0), ("vignette", 50.0), ("grain", 40.0), ("highlights", -50.0), ("softness", 20.0)] {
        assert!(g.set(key, v));
    }
    g
}

fn whole(scene: &Arc<Scene>, o: &Options) -> Made {
    let mut c = Conductor::new(Renderer::new(scene.clone(), o.clone()).unwrap().developer().clone()).unwrap();
    work(&mut c, scene, o, |_| ());
    let (plain, light) = (c.image(o.denoise).rgba, c.light(o.denoise).bytes());
    c.set_grade(grade());
    Made { plain, light, graded: c.image(o.denoise).rgba }
}

fn parts(scene: &Arc<Scene>, o: &Options, held: u32) -> (Made, usize) {
    let mut c = Conductor::in_parts(Renderer::new(scene.clone(), o.clone()).unwrap().developer().clone(), held).unwrap();
    let mut kept: Vec<Vec<u8>> = Vec::new();
    let (mut last, mut done) = (0..0, 0.0);
    work(&mut c, scene, o, |c| {
        let part = c.part().unwrap();
        assert!(part.end - part.start <= held.max(32) && (part == last || part.start == last.end), "{part:?} after {last:?}");
        assert!(c.progress() >= done);
        (last, done) = (part, c.progress());
        kept.push(c.finished());
        // There is always something to look at, of the picture's shape.
        let i = c.image(false);
        assert!(i.width > 0 && i.rgba.len() == i.width as usize * i.height as usize * 4);
    });
    c.settle();
    kept.push(c.finished());
    kept.retain(|b| !b.is_empty());
    let row = o.width as usize;
    let rows = |b: &Vec<u8>| (b.len() / RAW / row) as u32;
    let firsts: Vec<u32> = kept.iter().scan(0, |at, b| Some(std::mem::replace(at, *at + rows(b)))).collect();
    assert_eq!(kept.iter().map(rows).sum::<u32>(), o.height);
    let plain = kept.iter().zip(&firsts).flat_map(|(b, y)| c.plain(*y, b)).collect();
    let light: Vec<Vec<u8>> = kept.iter().zip(&firsts).map(|(b, y)| c.rows(*y, b)).collect();
    let mut s = Strips::new(o.width, o.height, false);
    light.iter().for_each(|b| s.survey(b));
    let graded = light.iter().flat_map(|b| s.picture(b, &grade(), 0)).collect();
    (Made { plain, light: light.concat(), graded }, kept.len())
}

/// How large the first difference is, and in which row.
fn same(a: &[u8], b: &[u8], width: u32, bytes: usize) -> Result<(), String> {
    match a.iter().zip(b).position(|(a, b)| a != b) {
        None if a.len() == b.len() => Ok(()),
        None => Err(format!("{} and {} bytes", a.len(), b.len())),
        Some(i) => Err(format!("row {}", i / bytes / width as usize)),
    }
}

fn check(o: &Options, scene: &Arc<Scene>, held: &[u32]) {
    let one = whole(scene, o);
    for h in held {
        let (many, n) = parts(scene, o, *h);
        assert!(n > 1, "{n} parts of {h} rows");
        assert_eq!(same(&one.plain, &many.plain, o.width, 4), Ok(()), "{h} rows held: the picture");
        assert_eq!(same(&one.light, &many.light, o.width, 8), Ok(()), "{h} rows held: its light");
        assert_eq!(same(&one.graded, &many.graded, o.width, 4), Ok(()), "{h} rows held: with a grade");
    }
}

#[test]
fn a_picture_in_parts_has_no_seams() {
    // With remembered light, tiles that need fewer samples than others, noise removed, a view through a window.
    let scene = Arc::new(room(true, true));
    let o = Options { width: 150, height: 213, samples: 40, ..Options::default() };
    check(&o, &scene, &[0, 150, 200]);
}

#[test]
fn nor_with_its_grain_or_a_fixed_exposure() {
    let scene = Arc::new(room(false, true));
    let o = Options { width: 97, height: 130, samples: 6, denoise: false, exposure: bidcad_raytrace::Exposure::Fixed, ..Options::default() };
    check(&o, &scene, &[1]);
}

#[test]
fn stopped_early_every_row_is_there() {
    let scene = Arc::new(room(true, false));
    let o = Options { width: 64, height: 160, samples: 64, ..Options::default() };
    let mut r = Renderer::new(scene.clone(), o.clone()).unwrap();
    let mut c = Conductor::in_parts(r.developer().clone(), 0).unwrap();
    let mut raw = Vec::new();
    let mut round = c.next_round().unwrap();
    loop {
        if let Some(l) = &round.light {
            r.remember(l).unwrap();
        }
        // Of the samples only the first of every pixel: then that part is finished as it is.
        let sampling = round.tasks.iter().any(|t| matches!(t, bidcad_raytrace::Task::Samples(_)));
        for t in &round.tasks {
            if !matches!(t, bidcad_raytrace::Task::Samples(j) if j.samples.start > 0) {
                let part = r.work(c.filled(t)).unwrap();
                c.merge(part).unwrap();
            }
        }
        if round.last {
            break;
        }
        round = if sampling { c.last_round() } else { c.next_round() }.unwrap();
        raw.extend(c.finished());
    }
    c.settle();
    raw.extend(c.finished());
    assert_eq!(raw.len(), 64 * 160 * RAW);
    let picture = c.plain(0, &raw);
    assert!(picture.chunks(64 * 4).all(|row| row.chunks(4).any(|p| p[0] > 20)), "no black row");
}
