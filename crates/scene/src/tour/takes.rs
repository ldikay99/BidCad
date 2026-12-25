//! A flight for a film that is cut where one take would show little: from a garden with nothing in it to the whole
//! building, and into an upper storey that the camera cannot reach by the stairs in the time there is.

use bidcad_doc::TourStop3d;
use bidcad_geom::work;

use super::flight::{Flight, Flown, Pilot, Place, Style, flown};
use super::shots::{Director, Shot, ShotKind, cut_together};
use super::{Motion, Room, Solids};
use crate::Scene;

/// The floor of an upper storey is so much higher at least, metres.
const STOREY: f64 = 1.8;
/// The least floor a room has to have to be shown for itself, square metres.
const ROOMY: f64 = 7.0;
/// Share of the time for the look at the whole building and for one into a room, and seconds at least and at most.
const WHOLE: (f64, f64, f64) = (0.3, 3.5, 6.0);
const LOOK: (f64, f64, f64) = (0.22, 3.0, 4.5);
/// The flight before them is not worth it in less, seconds.
const LEAST: f64 = 4.0;
/// It may be so much faster than a calm one.
const HURRY: f64 = 0.75;
/// A look into the garden before the whole building takes so long at least, seconds.
const GARDEN: f64 = 2.0;
/// It is one to look at with so much worth to be seen in its pictures: a pool and a terrace, not a tree on a lawn.
const SHOWN: f64 = 0.28;
/// Upper rooms that are tried.
const TRIED: usize = 3;

/// The flight a film gets when nobody says where it goes: [`flight`] when there is one storey and it ends with the whole
/// building in the picture. Else it is cut to the best look at the building at the end: after the garden, if there is
/// something in it, or after the last room. To an upper storey it goes up the stairs, or is cut to a room there. Who
/// says where it goes gets that in one take.
pub fn flight_in_takes(scene: &Scene, solids: &Solids, rooms: &[Room], o: &Flight) -> Result<Flown, String> {
    let mut pilot = Pilot::new(scene, solids, rooms, o);
    let one = work::part(0.0, 0.4, || flown(&mut pilot, o, f64::INFINITY))?;
    let told = o.from.is_some() || !o.through.is_empty() || o.to.is_some();
    if told || o.style != Style::Drone || !o.seconds.is_finite() {
        return Ok(one);
    }
    let director = Director::on(pilot.ground.clone(), scene, rooms);
    Ok(work::part(0.4, 1.0, || cut(&mut pilot, &director, rooms, o, &one)).unwrap_or(one))
}

/// `None`: nothing better than `one`.
fn cut(pilot: &mut Pilot, director: &Director, rooms: &[Room], o: &Flight, one: &Flown) -> Option<Flown> {
    let floor = rooms.iter().find(|r| Some(r.handle) == one.rooms.first().map(|f| f.1))?.z;
    let upper: Vec<&Room> = rooms.iter().filter(|r| r.z > floor + STOREY && r.area >= ROOMY).take(TRIED).collect();
    let share = |(k, least, most): (f64, f64, f64)| (o.seconds * k).clamp(least, most);
    let (whole, look) = (share(WHOLE), share(LOOK));
    let left = o.seconds - whole;
    if left < LEAST {
        return None;
    }
    let of_all = |seconds: f64| {
        let kinds = [ShotKind::PullOut, ShotKind::Rise, ShotKind::HalfOrbit, ShotKind::Slide];
        work::part(0.0, 0.5, || director.best(&kinds, None, seconds, 0.0))
    };
    if upper.is_empty()
        && one.out
        && let Some(m) = Motion::new(&one.stops, false)
    {
        let out = one.indoors.map_or(0.0, |i| i.1);
        // A garden with something in it is a part of the film; all of the building comes after it.
        let garden = |to: f64| {
            let n = ((to - out) / 0.4).ceil().clamp(1.0, 600.0);
            (0..=n as usize).map(|i| pilot.worth.picture(&m.at(out + (to - out) * i as f64 / n))).sum::<f64>() / (n + 1.0) > SHOWN
        };
        if director.shows_all(&m.at(m.duration())) && garden(m.duration()) {
            return None;
        }
        let at = m.arrivals().into_iter().take_while(|t| *t <= o.seconds - look).enumerate().last();
        if let Some((last, until)) = at
            && until > out + GARDEN
            && garden(until)
        {
            let mut f = one.clone();
            f.stops.truncate(last + 1);
            f.bare.retain(|b| b.0 < until);
            f.stops.extend(after_a_cut(&[of_all(o.seconds - until)?]));
            return Some(f);
        }
    }
    let end = of_all(whole)?;

    // The largest rooms of the storey it comes into, the largest one last.
    let mut below: Vec<Place> =
        rooms.iter().filter(|r| (r.z - floor).abs() < 0.6 && r.area >= ROOMY).take(2).map(|r| Place::Room(r.handle)).collect();
    below.reverse();
    let mut fly = |through: &[Place], to: Place, seconds: f64, most: f64| {
        work::part(0.5, 0.7, || flown(pilot, &Flight { through: through.to_vec(), to: Some(to), seconds, ..o.clone() }, most)).ok()
    };
    let main = below.last().copied().or_else(|| one.rooms.first().map(|r| Place::Room(r.1)))?;
    // Up the stairs in one take when there is time for it.
    let calm = left / HURRY;
    let climbs = upper.iter().map(|r| Place::Room(r.handle)).find_map(|r| {
        // Too far on the shortest way is too far through another room.
        let direct = fly(&[], r, left, calm)?;
        fly(&[main], r, left, calm).or(Some(direct))
    });
    if let Some(f) = climbs {
        return Some(joined(f, &[end], left, whole));
    }
    let mut stays = |seconds: f64| {
        let before = below.get(..below.len().saturating_sub(1)).unwrap_or_default();
        fly(before, main, seconds, seconds / HURRY).or_else(|| fly(&[], main, seconds, f64::INFINITY))
    };
    // Else a look into the best room there is upstairs.
    if left - look >= LEAST {
        let kinds = [ShotKind::PushIn, ShotKind::Slide, ShotKind::Reveal];
        let mut best: Option<(f64, Shot, &Room)> = None;
        for (i, r) in upper.iter().enumerate() {
            let (from, each) = (0.7, 0.3 / upper.len() as f64);
            let large = 0.12 * r.area.max(1.0).ln();
            let least = best.as_ref().map_or(0.0, |b| b.0 - large);
            let shot = work::part(from + each * i as f64, from + each * (i + 1) as f64, || director.best(&kinds, Some(r), look, least));
            if let Some(shot) = shot {
                best = Some((shot.score + large, shot, r));
            }
        }
        if let Some((_, shot, r)) = best
            && let Some(mut f) = stays(left - look)
        {
            f.rooms.push((r.name.clone(), r.handle));
            return Some(joined(f, &[shot, end], left, look + whole));
        }
    }
    Some(joined(stays(left)?, &[end], left, whole))
}

fn after_a_cut(shots: &[Shot]) -> Vec<TourStop3d> {
    let mut next = cut_together(shots);
    if let Some(first) = next.first_mut() {
        first.cut = true;
    }
    next
}

/// `shots` after the flight, which comes out of the rooms at `until`; they take `seconds`.
fn joined(mut f: Flown, shots: &[Shot], until: f64, seconds: f64) -> Flown {
    f.stops.extend(after_a_cut(shots));
    f.indoors = f.indoors.map(|(from, _)| (from, until));
    (f.calm, f.out) = (f.calm + seconds, true);
    f
}
