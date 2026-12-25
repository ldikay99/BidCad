//! What else than the camera changes during a tour: the light of the sun, the exposure, doors and
//! drawers that open, and how far the model is built.

use std::collections::BTreeMap;

use bidcad_doc::{Drawing, Ease3d, EntityKind, Handle, MAX_TOUR_TRACKS, MAX_TRACK_KEYS, Scene3d, Track3d};

use super::assembly::Stage;
use super::motion::{eased, level_rate, slopes};
use crate::moving::{self, ByHand, Mover};

/// Begins the names of channels of things that open: [`opens`].
const OPEN: &str = "open:";

/// The channels with a name of their own, with the lowest and highest value of their keys.
pub const CHANNELS: [(&str, f64, f64); 5] = [
    (Track3d::EXPOSURE, -20.0, 20.0),
    (Track3d::SUN_ALTITUDE, -90.0, 90.0),
    // More than a turn: the sun of several days.
    (Track3d::SUN_AZIMUTH, -36_000.0, 36_000.0),
    (Track3d::BUILD, 0.0, 1.0),
    (Track3d::PLAN, 0.0, 1.0),
];

/// What an `open:` channel moves: an object, and which of its parts.
pub fn opens(channel: &str) -> Option<(Handle, Option<u32>)> {
    let what = channel.strip_prefix(OPEN)?;
    match what.split_once('/') {
        Some((h, part)) => Some((Handle::parse_hex(h)?, Some(part.parse().ok()?))),
        None => Some((Handle::parse_hex(what)?, None)),
    }
}

/// The channel of how far something stands open: `open:2F` for all that opens in an object,
/// `open:2F/1` for its part 1 as `model3d.parts` counts them.
pub fn open_channel(object: Handle, part: Option<u32>) -> String {
    match part {
        Some(p) => format!("{OPEN}{}/{p}", object.hex()),
        None => format!("{OPEN}{}", object.hex()),
    }
}

/// The lowest and highest value of the keys of a channel; `None` for one of a newer version.
pub fn bounds(channel: &str) -> Option<(f64, f64)> {
    let own = CHANNELS.iter().find(|c| c.0 == channel).map(|c| (c.1, c.2));
    // From closed to all open, and below 0 what also opens the other way.
    own.or_else(|| opens(channel).map(|_| (-1.0, 1.0)))
}

/// The light of the scene at a moment of a tour; `None` for what the tour leaves alone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    /// Stops.
    pub exposure: Option<f64>,
    /// Radians.
    pub sun_altitude: Option<f64>,
    pub sun_azimuth: Option<f64>,
}

impl Light {
    /// Whether the sun moves.
    pub fn sun(&self) -> bool {
        self.sun_altitude.is_some() || self.sun_azimuth.is_some()
    }

    pub fn put(&self, s: &mut Scene3d) {
        s.exposure = self.exposure.unwrap_or(s.exposure);
        s.sun_altitude = self.sun_altitude.unwrap_or(s.sun_altitude);
        s.sun_azimuth = self.sun_azimuth.unwrap_or(s.sun_azimuth);
    }
}

#[derive(Clone, Copy, Debug)]
struct Key {
    time: f64,
    value: f64,
    ease: Option<Ease3d>,
    /// How fast it changes here where nobody says so.
    rate: f64,
}

#[derive(Clone, Debug)]
struct Channel {
    name: String,
    opens: Option<(Handle, Option<u32>)>,
    keys: Vec<Key>,
}

/// The tracks of a tour, by time.
#[derive(Clone, Debug, Default)]
pub struct Tracks {
    list: Vec<Channel>,
}

impl Channel {
    fn new(t: &Track3d) -> Option<Channel> {
        let mut keys: Vec<Key> = t
            .keys
            .iter()
            .take(MAX_TRACK_KEYS)
            .filter(|k| k.time.is_finite() && k.value.is_finite())
            .map(|k| Key { time: k.time, value: k.value, ease: k.ease.filter(Ease3d::usable), rate: 0.0 })
            .collect();
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        let old = keys.clone();
        for (i, k) in keys.iter_mut().enumerate().skip(1) {
            let (Some(a), Some(c)) = (old.get(i - 1), old.get(i + 1)) else { continue };
            let (h0, h1) = (k.time - a.time, c.time - k.time);
            if h0 <= 0.0 || h1 <= 0.0 {
                continue;
            }
            let (p, q) = ((k.value - a.value) / h0, (c.value - k.value) / h1);
            // As fast as the side the person said, or smoothly.
            k.rate = match (a.ease, k.ease) {
                (Some(Ease3d::Hold), _) | (_, Some(Ease3d::Hold)) => 0.0,
                (Some(Ease3d::Curve(e)), _) => p * slopes(&e).1,
                (_, Some(Ease3d::Curve(e))) => q * slopes(&e).0,
                _ => level_rate(p, h0, q, h1),
            };
        }
        (!keys.is_empty()).then(|| Channel { name: t.channel.clone(), opens: opens(&t.channel), keys })
    }

    fn at(&self, time: f64) -> Option<f64> {
        let i = self.keys.partition_point(|k| k.time <= time);
        let Some(a) = i.checked_sub(1).and_then(|i| self.keys.get(i)) else { return self.keys.first().map(|k| k.value) };
        let Some(b) = self.keys.get(i) else { return Some(a.value) };
        let h = b.time - a.time;
        let s = ((time - a.time) / h).clamp(0.0, 1.0);
        Some(match a.ease {
            Some(Ease3d::Hold) => a.value,
            Some(Ease3d::Curve(c)) => a.value + (b.value - a.value) * eased(&c, s),
            None => {
                // Between two values it never leaves them.
                let most = (b.value - a.value) / h * 3.0;
                let fit = |r: f64| if r * most <= 0.0 { 0.0 } else { r.clamp(-most.abs(), most.abs()) * h };
                let (s2, s3) = (s * s, s * s * s);
                a.value + (b.value - a.value) * (3.0 * s2 - 2.0 * s3) + fit(a.rate) * (s3 - 2.0 * s2 + s) + fit(b.rate) * (s3 - s2)
            }
        })
        .filter(|v| v.is_finite())
    }
}

impl Tracks {
    pub fn new(list: &[Track3d]) -> Tracks {
        Tracks { list: list.iter().take(MAX_TOUR_TRACKS).filter_map(Channel::new).collect() }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The value of a channel at a moment, as its keys have it.
    pub fn value(&self, channel: &str, time: f64) -> Option<f64> {
        let (lo, hi) = bounds(channel)?;
        self.list.iter().find(|c| c.name == channel)?.at(if time.is_finite() { time } else { 0.0 }).map(|v| v.clamp(lo, hi))
    }

    fn has(&self, channel: &str) -> bool {
        self.list.iter().any(|c| c.name == channel)
    }

    /// Whether the model is built in it, or its plan drawn: objects are not always where they stand.
    pub fn builds(&self) -> bool {
        self.has(Track3d::BUILD) || self.draws_plan()
    }

    /// Whether the plan is drawn with light: the scene needs its lines
    /// ([`BuildOptions::plan_light`](crate::BuildOptions)).
    pub fn draws_plan(&self) -> bool {
        self.has(Track3d::PLAN)
    }

    /// How far the model is built at a moment. Without a track all of it stands.
    pub fn stage(&self, time: f64) -> Stage {
        Stage { plan: self.value(Track3d::PLAN, time).unwrap_or(0.0), build: self.value(Track3d::BUILD, time).unwrap_or(1.0) }
    }

    /// From when on all of the model stands, to the end; `None` for a tour that does not build it to the end.
    pub fn built_from(&self) -> Option<f64> {
        let keys = &self.list.iter().find(|c| c.name == Track3d::BUILD)?.keys;
        let built = keys.iter().rev().take_while(|k| k.value >= 1.0).last()?;
        Some(if keys.first().is_some_and(|k| k.value >= 1.0 && k.time >= built.time) { 0.0 } else { built.time })
    }

    /// Whether anything opens or closes in it.
    pub fn opens(&self) -> bool {
        self.list.iter().any(|c| c.opens.is_some())
    }

    /// The objects that open or close in it, each once and in the order of their handles.
    pub fn objects(&self) -> Vec<Handle> {
        let mut out: Vec<Handle> = self.list.iter().filter_map(|c| c.opens).map(|o| o.0).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// When the first and the last key of an object are.
    pub fn span(&self, object: Handle) -> Option<(f64, f64)> {
        let own = self.list.iter().filter(|c| c.opens.is_some_and(|o| o.0 == object));
        let ends = own.filter_map(|c| Some((c.keys.first()?.time, c.keys.last()?.time)));
        ends.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// How open the parts of an object are at a moment; `None` when the tour leaves it alone. Lamps
    /// are as the drawing has them.
    pub fn shares(&self, object: Handle, movers: &[Mover], time: f64) -> Option<Vec<f64>> {
        let own = || self.list.iter().filter_map(|c| Some((c, c.opens.filter(|o| o.0 == object)?.1)));
        own().next()?;
        let mut out: Vec<f64> = movers.iter().map(|m| m.share).collect();
        // All of it first, and then what single parts do.
        for (c, part) in own().filter(|o| o.1.is_none()).chain(own().filter(|o| o.1.is_some())) {
            let Some(v) = c.at(if time.is_finite() { time } else { 0.0 }) else { continue };
            for (i, (s, m)) in out.iter_mut().zip(movers).enumerate() {
                if !m.kind.is_switch() && part.is_none_or(|p| p as usize == i) {
                    *s = v.clamp(m.low.min(0.0), 1.0);
                }
            }
        }
        Some(moving::allowed(movers, &out))
    }

    /// How open everything is at a moment, for the scene of that moment. Without a moment: as it is
    /// drawn, with all there is to see when it opens.
    pub fn by_hand(&self, d: &Drawing, time: Option<f64>) -> BTreeMap<Handle, ByHand> {
        let metres = crate::metres_per_unit(d);
        let one = |h: Handle| {
            let EntityKind::Model3d(m) = &d.entity(h)?.kind else { return None };
            let shares = match time {
                Some(t) => Some(self.shares(h, &moving::movers(m, metres), t)?),
                None => None,
            };
            Some((h, ByHand { shares, inside: time.is_none() }))
        };
        self.objects().into_iter().filter_map(one).collect()
    }

    /// Open and close the objects of a drawing as they are at a moment.
    pub fn open(&self, d: &mut Drawing, time: f64) {
        let metres = crate::metres_per_unit(d);
        for (h, hand) in self.by_hand(d, Some(time)) {
            d.model.modify(h, |e| {
                if let (EntityKind::Model3d(m), Some(shares)) = (&mut e.kind, &hand.shares) {
                    let all = moving::movers(m, metres);
                    moving::keep(m, &all, shares);
                }
            });
        }
    }

    pub fn at(&self, time: f64) -> Light {
        let get = |c: &str| self.value(c, time);
        Light {
            exposure: get(Track3d::EXPOSURE),
            sun_altitude: get(Track3d::SUN_ALTITUDE).map(f64::to_radians),
            sun_azimuth: get(Track3d::SUN_AZIMUTH).map(f64::to_radians),
        }
    }
}

#[cfg(test)]
mod tests {
    use bidcad_doc::TrackKey3d;

    use super::*;
    use crate::moving::{MoverKind, Tie};

    fn track(channel: &str, keys: &[(f64, f64)]) -> Track3d {
        let keys = keys.iter().map(|(time, value)| TrackKey3d { time: *time, value: *value, ..Default::default() }).collect();
        Track3d { channel: channel.into(), keys, ..Default::default() }
    }

    fn mover(kind: MoverKind, tie: Tie) -> Mover {
        Mover { name: "leaf", kind, of: 0, low: 0.0, share: 0.0, tie, ready: true }
    }

    #[test]
    fn a_channel_says_what_it_opens() {
        for (text, what) in [("open:2F", Some((Handle(0x2f), None))), ("open:2F/3", Some((Handle(0x2f), Some(3))))] {
            assert_eq!(opens(text), what);
            let (h, part) = what.unwrap();
            assert_eq!(open_channel(h, part), text);
            assert_eq!(bounds(text), Some((-1.0, 1.0)));
        }
        for text in ["open", "open:", "open:zz", "open:2F/", "open:2F/-1", "open:2F/x", "exposure", ""] {
            assert_eq!(opens(text), None, "{text}");
        }
        assert_eq!((bounds("exposure"), bounds("colour")), (Some((-20.0, 20.0)), None));
    }

    #[test]
    fn a_door_opens_between_its_keys_and_its_second_leaf_after_the_first() {
        let t = Tracks::new(&[track("open:2F", &[(1.0, 0.0), (2.0, 1.0)]), track("open:30/1", &[(0.0, 1.0)])]);
        let leaves = [mover(MoverKind::Leaf, Tie::Free), mover(MoverKind::Leaf, Tie::After(0)), mover(MoverKind::Lamp, Tie::Free)];
        let at = |time: f64| t.shares(Handle(0x2f), &leaves, time).unwrap();
        assert_eq!((at(0.0), at(9.0)), (vec![0.0; 3], vec![1.0, 1.0, 0.0]));
        let half = at(1.5);
        assert!((half[0] - 0.5).abs() < 1e-9 && half[1] <= half[0] && half[2] == 0.0);
        assert_eq!(t.shares(Handle(0x30), &leaves, 0.0).unwrap()[0], 0.0);
        assert_eq!((t.shares(Handle(7), &leaves, 0.0), t.span(Handle(0x2f))), (None, Some((1.0, 2.0))));
        assert_eq!(t.objects(), [Handle(0x2f), Handle(0x30)]);
        // Times that are none, and values out of range.
        let wild = Tracks::new(&[track("open:2F", &[(0.0, 9.0), (f64::NAN, 1.0)])]);
        assert_eq!(wild.shares(Handle(0x2f), &leaves, f64::NAN).unwrap(), [1.0, 1.0, 0.0]);
    }
}
