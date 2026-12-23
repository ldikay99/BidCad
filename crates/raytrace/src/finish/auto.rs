//! "Automatic": what a photographer sets first, exposure and white, measured from the picture.

use bidcad_doc::Grade3d;

use super::Light;
use super::fast::{full, log2, smooth};
use super::maps::lum;

/// Pixels looked at.
const SAMPLE: usize = 60_000;

pub(super) fn automatic(light: &Light) -> Grade3d {
    let mut g = Grade3d::default();
    let step = (light.px.len() / SAMPLE).max(1);
    let mut all: Vec<([f32; 3], f32)> = light
        .px
        .iter()
        .step_by(step)
        .map(|p| {
            let c = [p[0], p[1], p[2]].map(full);
            (c, log2(lum(c).max(1e-6)))
        })
        .collect();
    let lit = all.iter().filter(|p| p.1 > -10.0).count();
    if lit * 20 < all.len() || lit == 0 {
        return g;
    }
    all.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
    let at = |k: f64| all.get(((all.len() - 1) as f64 * k) as usize).map_or(0.0, |p| p.1);
    let (dark, middle, bright) = (at(0.05), at(0.5), at(0.95));

    // The middle to a mid tone. A night stays a night: far from it, only a part of the way.
    let off = -1.75 - middle;
    let mut stops = 0.75 * off / (1.0 + 0.35 * off.abs());
    // The bright parts end near white: neither grey nor lost.
    let room = -0.05 - bright;
    stops = if stops > 0.0 { stops.min(room.max(0.0) + 0.5) } else { stops.max(room.min(0.0) - 0.2) };
    if room > 0.4 && stops < room * 0.4 {
        stops = room.min(1.5) * 0.4;
    }
    let stops = stops.clamp(-1.6, 1.6);
    let near = |v: f32, to: f32| f64::from((v * to).round() / to);
    g.set("exposure", near(stops, 20.0));
    // What is still too bright or too dark after that.
    let over = (bright + stops - 0.1).max(0.0);
    g.set("highlights", -near((over * 28.0).min(60.0), 1.0));
    let under = (-6.0 - (dark + stops)).max(0.0);
    g.set("shadows", near((under * 9.0).min(30.0), 1.0));

    // White: the mean colour of what is almost grey and well lit. Strong colours say nothing
    // about the light.
    let (mut sum, mut n) = ([0.0f64; 3], 0.0f64);
    for (c, l) in &all {
        let (top, low) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let grey = 1.0 - smooth(0.25, 0.6, (top - low) / top.max(1e-6));
        let w = f64::from(grey * smooth(-5.0, -2.0, l + stops) * (1.0 - smooth(0.5, 1.5, l + stops)));
        sum.iter_mut().zip(c).for_each(|(s, c)| *s += w * f64::from(c / top.max(1e-6)));
        n += w;
    }
    if n > all.len() as f64 * 0.03 {
        let [r, gr, b] = sum.map(|s| log2((s / n) as f32));
        // Part of the cast stays: the light of an evening is not to be measured away. Of green less is
        // taken: a sky or a lawn has it of its own, and white walls turn pink without it.
        let warm = 0.65 * (r - b);
        let green = 0.35 * (gr - 0.5 * (r + b));
        let warm = if warm.abs() < 0.03 { 0.0 } else { warm };
        let green = if green.abs() < 0.02 { 0.0 } else { green };
        // (Stops between red and blue, and of green, for a full turn of each.)
        g.set("temperature", f64::from((-warm / 1.55 * 100.0).round().clamp(-45.0, 45.0)));
        g.set("tint", f64::from((green / 0.30 * 100.0).round().clamp(-12.0, 12.0)));
    }
    g
}
