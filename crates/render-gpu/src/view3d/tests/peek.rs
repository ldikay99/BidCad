//! The small picture of a camera over the view of who moves it.

use super::*;

const SMALL: (u32, u32) = (160, 90);

fn seen() -> View3d {
    let mut view = view_of(house(), 640.0, 360.0);
    view.set_options(Options3d { grid: false, ..view.options() });
    view
}

#[test]
fn view3d_small_picture_is_what_the_other_camera_sees() {
    let Some(gpu) = Offscreen::new() else { return };
    let mut view = seen();
    let own = view.camera().pose();
    let other = Pose3d { azimuth: own.azimuth + 1.8, elevation: 0.3, ..own };
    let (before, _) = gpu.shoot(&mut view, 1, 640, 360);
    view.set_peek(Some((other, 0.0, [8.0, 8.0, f64::from(SMALL.0), f64::from(SMALL.1)])));
    assert!(view.needs_redraw() && view.peek().is_some());
    let (after, _) = gpu.shoot(&mut view, 1, 640, 360);
    let small = gpu.target(SMALL.0, SMALL.1);
    view.peek_to(&small.of(&gpu, 1));
    let small = gpu.read(&small);
    keep("peek", &small, SMALL.0, SMALL.1);
    // Who moves it has the view of before, and the next frame as well.
    assert_eq!(view.camera().pose(), own);
    assert!(before == after);
    // The same place seen by itself, but for the shading of corners.
    let mut alone = seen();
    alone.camera_mut().set_pose(other);
    alone.camera_mut().resize(crate::view::Canvas::new(160.0, 90.0, 1.0));
    alone.set_options(Options3d { contact_shading: false, ..alone.options() });
    let (alone, _) = gpu.shoot(&mut alone, 1, SMALL.0, SMALL.1);
    let apart = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.len() as f64;
    assert!(apart(&small, &alone) < 4.0, "{}", apart(&small, &alone));
    assert!(small.chunks(4).any(|p| p[..3] != small[..3]));
    view.set_peek(None);
    assert!(view.peek().is_none() && view.needs_redraw());
}
