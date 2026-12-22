//! Object snaps (OSNAP), polar tracking and ortho: [`bidcad_pick::snap`] with the session's settings
//! and prompt.

use bidcad_geom::Vec2;

use crate::{Input, Settings};
pub use bidcad_pick::snap::*;
use iso::IsoDraft;
use tracking::{CursorQuery, CursorSnap, TrackConfig, TrackSettings, candidate, candidate_with_prims, polar_snap};

/// The command input a pick at a snap gives: a deferred snap or a plain point.
impl From<&SnapHit> for Input {
    fn from(h: &SnapHit) -> Input {
        h.deferred.map_or(Input::Point(h.point), Input::Deferred)
    }
}

impl From<&Settings> for IsoDraft {
    fn from(s: &Settings) -> IsoDraft {
        IsoDraft { on: s.isodraft, plane: s.isoplane, snap: s.snapmode, spacing: s.snapunit.y }
    }
}

impl<'a> From<&'a Settings> for TrackSettings<'a> {
    fn from(s: &'a Settings) -> TrackSettings<'a> {
        TrackSettings {
            otrack: s.otrack,
            osmode: s.osmode,
            polar: s.polarmode && !s.orthomode,
            increment: s.polarang,
            additional: &s.polaraddang,
            flags: s.polar_flags,
        }
    }
}

impl crate::Session {
    /// The cursor at a point prompt, snapped: running object snaps first (resting on a snap point
    /// acquires it for tracking), then grid snap, then tracking paths (polar, object snap
    /// tracking, Extension, Parallel, Apparent Intersection), then ortho.
    pub fn snap_cursor(&mut self, raw: Vec2, q: &CursorQuery) -> CursorSnap {
        // Only what is needed of the settings: this runs with every move of the cursor.
        let set = &self.settings;
        // Holding Shift overrides ortho while it is held: on when ORTHOMODE is off, off when it
        // is on (ORTHOMODE itself is unchanged). Ortho on also turns polar tracking off.
        let ortho = set.orthomode ^ q.shift;
        let angbase = self.angle_settings().angbase;
        let Ok(st) = self.state() else { return CursorSnap { point: raw, ..Default::default() } };
        let (doc, space) = (st.doc.clone(), st.edit_space());
        if !raw.is_finite() {
            return CursorSnap { point: raw, ..Default::default() };
        }
        // Polar angles relative to the last segment when the base point is where it ends.
        let last = self.last_segment.filter(|(_, b)| q.base.is_some_and(|base| base.near(*b, 1e-9 * (1.0 + b.len())))).map(|(a, b)| a.angle_to(b));
        let cfg = TrackConfig::relative_to(TrackSettings { polar: set.polarmode && !ortho, ..TrackSettings::from(set) }, angbase, last);
        let osmode = set.osmode | if set.osnaphatch { mode::HATCH } else { 0 };
        let (snapmode, polarsnap, polardist) = (set.snapmode, set.polarsnap, set.polardist);
        // Snap spacing is the drawing's (SNAPUNIT lives in its header).
        let unit = doc.header.snap_unit();
        // Isometric snap (SNAPSTYL 1): its lattice in place of the rectangular grid. Not with
        // PolarSnap (SNAPTYPE 1): snap mode then steps along the tracking paths instead.
        let lattice = snapmode && set.isodraft && !polarsnap;
        let ix = crate::spatial::index(&doc, &space);
        let (hit, near_prims) = osnap_with_neighborhood(&doc, &space, &ix, raw, q.aperture, osmode, q.base, q.deferred);
        let cand = match (osmode & mode::HATCH, near_prims.as_deref()) {
            (0, Some(prims)) => candidate_with_prims(raw, hit.as_ref(), q.aperture, &cfg, q.base, prims),
            _ => candidate(&doc, &space, raw, hit.as_ref(), q.aperture, &cfg, q.base),
        };
        let wait = self.tracking.hover(cand, q.now, cfg.shift_acquire, q.shift);
        if let Some(h) = hit {
            self.tracking.last = None;
            return CursorSnap { point: h.point, snap: Some(h), track: None, wait };
        }
        let mut p = raw;
        if snapmode && !polarsnap {
            let (origin, angle) = grid_frame(&doc);
            p = if lattice { iso::lattice_snap(raw, unit.y, origin, angle) } else { grid_snap(raw, unit, origin, angle) };
        }
        if let Some(mut t) = self.tracking.track(&doc, &space, p, q.aperture, q.tol, &cfg, q.base) {
            // PolarSnap (SNAPTYPE 1): steps of POLARDIST, or of the snap X spacing when it is 0.
            let step = if polardist > 0.0 { polardist } else { unit.x };
            if snapmode
                && polarsnap
                && let Some(snapped) = polar_snap(&t, step)
            {
                t = snapped;
                self.tracking.last = Some(t.clone());
            }
            return CursorSnap { point: t.point, snap: None, track: Some(t), wait };
        }
        if let Some(b) = q.base
            && ortho
            && !q.corner
        {
            p = iso::ortho(&self.settings, b, p);
        }
        CursorSnap { point: p, snap: None, track: None, wait }
    }
}
