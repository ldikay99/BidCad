//! What else than the camera changes during a tour: the light of the sun and the exposure.

use bidcad_doc::{Ease3d, MAX_TOUR_TRACKS, MAX_TRACK_KEYS, Scene3d, Track3d};

use super::motion::{eased, level_rate, slopes};

/// The channels there are, with the lowest and highest value of their keys.
pub const CHANNELS: [(&str, f64, f64); 3] = [
    (Track3d::EXPOSURE, -20.0, 20.0),
    (Track3d::SUN_ALTITUDE, -90.0, 90.0),
    // More than a turn: the sun of several days.
    (Track3d::SUN_AZIMUTH, -36_000.0, 36_000.0),
];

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
        (!keys.is_empty()).then(|| Channel { name: t.channel.clone(), keys })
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
        let (_, lo, hi) = CHANNELS.iter().find(|c| c.0 == channel)?;
        self.list.iter().find(|c| c.name == channel)?.at(if time.is_finite() { time } else { 0.0 }).map(|v| v.clamp(*lo, *hi))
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
