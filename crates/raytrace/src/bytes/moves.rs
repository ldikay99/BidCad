//! What moves in a mesh, for films of things that open. Names are left out: nobody asks a film what
//! a part is called.

use bidcad_geom::{Vec2, Vec3};
use bidcad_scene::SceneMesh;
use bidcad_scene::moving::{Mover, MoverKind, Piece, Step, Tie, Track, Way};

use super::{Reader, Writer, code};
use crate::Error;

const KINDS: [MoverKind; 7] =
    [MoverKind::Leaf, MoverKind::Sash, MoverKind::Drawer, MoverKind::Lid, MoverKind::Curtain, MoverKind::Lamp, MoverKind::Screen];

/// The numbers of a way of moving, zeros behind them.
fn numbers(w: &Way) -> (u8, [f64; 10]) {
    match *w {
        Way::Turn { pin, axis, from, to } => (0, [pin.x, pin.y, pin.z, axis.x, axis.y, axis.z, from, to, 0.0, 0.0]),
        Way::Slide { by } => (1, [by.x, by.y, by.z, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        Way::Fold { first, inner, outer, inset, each, nth, side, from, to } => {
            (2, [first.x, first.y, inner, inset, each, f64::from(nth), side, from, to, outer])
        }
        Way::Track(t) => (3, [t.y, t.out, t.top, t.radius, f64::from(u8::from(t.coil)), t.low, t.high, t.lift, 0.0, 0.0]),
        Way::Gather { pin, axis, left } => (4, [pin.x, pin.y, pin.z, axis.x, axis.y, axis.z, left, 0.0, 0.0, 0.0]),
    }
}

fn way(kind: u8, n: [f64; 10]) -> Result<Way, Error> {
    let [a, b, c, d, e, f, g, h, i, j] = n;
    Ok(match kind {
        0 => Way::Turn { pin: Vec3::new(a, b, c), axis: Vec3::new(d, e, f), from: g, to: h },
        1 => Way::Slide { by: Vec3::new(a, b, c) },
        // Folding doors have a few leaves, never thousands.
        2 => Way::Fold { first: Vec2::new(a, b), inner: c, outer: j, inset: d, each: e, nth: f.clamp(0.0, 1000.0) as u32, side: g, from: h, to: i },
        3 => Way::Track(Track { y: a, out: b, top: c, radius: d, coil: e > 0.5, low: f, high: g, lift: h }),
        4 => Way::Gather { pin: Vec3::new(a, b, c), axis: Vec3::new(d, e, f), left: g },
        _ => return Err(Error::Bytes("an unknown way of moving")),
    })
}

pub(super) fn write(w: &mut Writer, m: &SceneMesh) {
    w.count(m.movers.len());
    for v in &m.movers {
        w.u8(code(&KINDS, &v.kind));
        w.u8(u8::from(v.ready));
        let (tie, to) = match v.tie {
            Tie::Free => (0, 0),
            Tie::After(n) => (1, n),
            Tie::Turns => (2, 0),
            Tie::Inside(n) => (3, n),
        };
        w.u8(tie);
        w.u32(to);
        w.u32(v.of);
        w.f64s(&[v.low, v.share]);
    }
    w.count(m.pieces.len());
    for p in &m.pieces {
        w.count(p.steps.len());
        for s in &p.steps {
            w.u32(s.mover);
            let (kind, n) = numbers(&s.way);
            w.u8(kind);
            w.f64s(&n);
            w.f64s(&s.span);
        }
        w.matrix(&p.place);
        w.count(p.runs.len());
        p.runs.iter().flatten().for_each(|v| w.u32(*v));
    }
}

pub(super) fn read(r: &mut Reader) -> Result<(Vec<Mover>, Vec<Piece>), Error> {
    let movers = r.list(27, |r| {
        let kind = KINDS.get(usize::from(r.u8()?)).copied().ok_or(Error::Bytes("an unknown moving part"))?;
        let (ready, tie, to, of) = (r.u8()? != 0, r.u8()?, r.u32()?, r.u32()?);
        let [low, share] = r.f64s()?;
        let tie = match tie {
            1 => Tie::After(to),
            2 => Tie::Turns,
            3 => Tie::Inside(to),
            _ => Tie::Free,
        };
        Ok(Mover { name: "", kind, of, low, share, tie, ready })
    })?;
    let pieces = r.list(136, |r| {
        let steps = r.list(93, |r| {
            let (mover, kind) = (r.u32()?, r.u8()?);
            Ok(Step { mover, way: way(kind, r.f64s()?)?, span: r.f64s()? })
        })?;
        let place = r.matrix()?;
        let runs = r.list(8, |r| Ok([r.u32()?, r.u32()?]))?;
        // Lines are not in the file.
        Ok(Piece { steps, place, runs, edges: [0, 0] })
    })?;
    Ok((movers, pieces))
}
