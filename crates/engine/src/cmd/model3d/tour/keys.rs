//! A tour as an animation: its stops as keys on a line of time. `model3d.tour.keys` says what
//! there is, `model3d.tour.change` changes it and `model3d.tour.curves` gives its curves.

use bidcad_doc::{Ease3d, MAX_TOUR_STOPS, MAX_TOUR_TRACKS, MAX_TRACK_KEYS, TourStop3d, Track3d, TrackKey3d};
use bidcad_scene::tour::{CHANNELS, LONGEST, Light, Motion, SHORTEST, Tracks, bounds, open_channel, opens};
use serde_json::{Map, Value, json};

use super::super::{flag, num_opt, per_metre, point_json, size_opt};
use super::{Tour, easy, findings, in_units, range, reach_of, read_ease, read_stop, view_stop, which};
use crate::cmd::{CommandSpec, bad, refused, str_param};
use crate::{Result, Session};

/// Most changes of one call.
const MAX_CHANGES: usize = 5000;
/// Most values of one curve.
const MAX_VALUES: u64 = 2000;
/// Times are kept to a microsecond: what is added up stays round.
const TICK: f64 = 1e-6;
/// Longest time there is, seconds.
const END: f64 = 1e7;

fn tidy(v: f64) -> f64 {
    (v / TICK).round() * TICK
}
fn round6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

pub(super) fn without(p: &Value, keys: &[&str]) -> Value {
    let mut o = p.clone();
    if let Some(o) = o.as_object_mut() {
        o.retain(|k, _| !keys.contains(&k.as_str()));
    }
    o
}

/// The shot a key belongs to when that is only decided by where it is.
const ANY: usize = usize::MAX;

#[derive(Clone, Debug)]
struct Key {
    /// When the camera arrives.
    time: f64,
    stop: TourStop3d,
    /// Its number at the start, from 1; 0 for a new one.
    number: usize,
    shot: usize,
    touched: bool,
}

/// The keys of a tour by their time. Between changes only the times count; the seconds and pauses
/// of the stops are made from them at the end.
#[derive(Clone, Debug)]
struct Keys {
    list: Vec<Key>,
    /// When a closed tour is back at its first stop.
    end: f64,
    closed: bool,
    /// The first key begins with a cut: a closed tour jumps back to it.
    jumps_back: bool,
    tracks: Vec<Track3d>,
}

impl Keys {
    fn new(stops: Vec<TourStop3d>, closed: bool, tracks: Vec<Track3d>) -> Keys {
        let jumps_back = stops.first().is_some_and(|s| s.cut);
        let cuts: Vec<bool> = stops.iter().skip(1).map(|s| s.cut).collect();
        let (mut now, mut list) = (0.0, Vec::with_capacity(stops.len()));
        let mut end = 0.0;
        for (i, stop) in stops.into_iter().enumerate() {
            let leave = tidy(now + stop.pause);
            end = leave + if closed && !jumps_back { stop.seconds } else { 0.0 };
            let next = if cuts.get(i) == Some(&true) { leave } else { tidy(leave + stop.seconds) };
            list.push(Key { time: now, stop, number: i + 1, shot: 0, touched: false });
            now = next;
        }
        Keys { list, end, closed, jumps_back, tracks }
    }

    /// Number the shots, and take their names: they go with the shot, not with a key.
    fn shots(&mut self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (i, k) in self.list.iter_mut().enumerate() {
            if i == 0 || k.stop.cut {
                names.push(std::mem::take(&mut k.stop.name));
            }
            k.shot = names.len().saturating_sub(1);
        }
        names
    }

    /// Sort by time. A shot begins at whichever of its keys comes first now.
    fn settle(&mut self, names: &[String]) {
        self.list.sort_by(|a, b| a.time.total_cmp(&b.time));
        let mut begun = vec![false; names.len()];
        for (i, k) in self.list.iter_mut().enumerate() {
            let first = begun.get_mut(k.shot).is_some_and(|b| !std::mem::replace(b, true));
            k.stop.cut = first && (k.shot > 0 || i > 0);
            if i == 0 {
                k.stop.cut = self.jumps_back;
            }
            k.stop.name = if first { names.get(k.shot).cloned().unwrap_or_default() } else { String::new() };
        }
    }

    fn leave(&self, i: usize) -> f64 {
        self.list.get(i).map_or(0.0, |k| k.time + k.stop.pause)
    }

    fn last_moment(&self) -> f64 {
        self.leave(self.list.len().saturating_sub(1)).max(if self.closed && !self.jumps_back { self.end } else { 0.0 })
    }

    /// The stops that come at the times of the keys, and which of them were touched.
    fn stops(mut self) -> (Vec<TourStop3d>, Vec<usize>) {
        self.list.sort_by(|a, b| a.time.total_cmp(&b.time));
        // Nothing begins before the beginning, and no two keys are at one time.
        if let Some(k) = self.list.first_mut() {
            k.stop.pause = tidy(k.stop.pause + k.time.max(0.0));
            k.time = 0.0;
        }
        for i in 1..self.list.len() {
            let least = self.list.get(i - 1).map_or(0.0, |k| k.time);
            if let Some(k) = self.list.get_mut(i) {
                k.time = tidy(k.time.max(if k.stop.cut { least } else { least + SHORTEST }));
            }
        }
        let count = self.list.len();
        for i in 0..count {
            let next = self.list.get(i + 1).map(|n| (n.time, n.stop.cut));
            let (goes_on, end) = (self.closed && !self.jumps_back, self.end);
            let Some(k) = self.list.get_mut(i) else { continue };
            match next {
                // Before a cut the camera waits for it.
                Some((time, true)) => k.stop.pause = round6(time - k.time),
                Some((time, false)) => {
                    k.stop.pause = round6(k.stop.pause.min(time - k.time - SHORTEST).max(0.0));
                    k.stop.seconds = round6(time - k.time - k.stop.pause);
                }
                None if goes_on => k.stop.seconds = round6((end - k.time - k.stop.pause).max(SHORTEST)),
                None => {}
            }
        }
        let touched = self.list.iter().enumerate().filter(|(_, k)| k.touched).map(|(i, _)| i + 1).collect();
        (self.list.into_iter().map(|k| k.stop).collect(), touched)
    }

    /// Move everything after key `i` in time.
    fn push_after(&mut self, i: usize, by: f64) {
        self.list.iter_mut().skip(i + 1).for_each(|k| k.time += by);
        self.end += by;
    }

    /// Where the keys with these numbers are now.
    fn find(&self, cmd: &str, p: &Value, count: usize) -> Result<Vec<usize>> {
        let v = p.get("keys").or(p.get("key")).filter(|v| !v.is_null()).ok_or_else(|| bad(cmd, "`keys` (their numbers, from 1) is required"))?;
        let one = std::slice::from_ref(v);
        let list = v.as_array().map_or(one, Vec::as_slice);
        if list.is_empty() || list.len() > MAX_TOUR_STOPS {
            return Err(bad(cmd, "`keys` must be a list of numbers of keys, from 1"));
        }
        let mut out = Vec::with_capacity(list.len());
        for v in list {
            let n = v
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| bad(cmd, "The number of a key is counted from 1"))?;
            if n > count {
                return Err(refused(cmd, format!("There is no key {n}: the animation has {count}.")));
            }
            let i = self.list.iter().position(|k| k.number == n).ok_or_else(|| refused(cmd, format!("Key {n} was deleted by a change before.")))?;
            out.push(i);
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    fn motion(&self, per: f64) -> Option<Motion> {
        let (stops, _) = self.clone().stops();
        Motion::new(&bidcad_scene::tour::placed(&stops, &bidcad_geom::Mat4::IDENTITY, 1.0 / per), self.closed)
    }
}

/// Stops that arrive at `times`, in their order.
pub(super) fn at_times(cmd: &str, stops: Vec<TourStop3d>, times: &[f64]) -> Result<Vec<TourStop3d>> {
    let first = times.first().copied().unwrap_or(0.0);
    let back = |w: &[f64], cut: bool| if let [a, b] = w { b < a || (b == a && !cut) } else { false };
    if let Some(i) = times.windows(2).zip(stops.iter().skip(1)).position(|(w, s)| back(w, s.cut)) {
        return Err(bad(cmd, format!("The `time` of stop {} must be after that of stop {}", i + 2, i + 1)));
    }
    let last = stops.last().cloned().unwrap_or_default();
    let mut k = Keys::new(stops, false, Vec::new());
    for (k, t) in k.list.iter_mut().zip(times) {
        k.time = t - first;
    }
    let (mut stops, _) = k.stops();
    if let Some(l) = stops.last_mut() {
        l.seconds = last.seconds;
    }
    Ok(stops)
}

/// A curve cut in two where `x` of its time has passed: the same movement with a key in it.
fn split(c: [f64; 4], x: f64) -> (Ease3d, Ease3d) {
    let mix = |a: (f64, f64), b: (f64, f64), u: f64| (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
    let [x1, y1, x2, y2] = c;
    let (a, b, c, d) = ((0.0, 0.0), (x1, y1), (x2, y2), (1.0, 1.0));
    let parts = |u: f64| {
        let (ab, bc, cd) = (mix(a, b, u), mix(b, c, u), mix(c, d, u));
        let (abc, bcd) = (mix(ab, bc, u), mix(bc, cd, u));
        (ab, abc, mix(abc, bcd, u), bcd, cd)
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..48 {
        let u = (lo + hi) / 2.0;
        if parts(u).2.0 < x { lo = u } else { hi = u }
    }
    let (ab, abc, m, bcd, cd) = parts((lo + hi) / 2.0);
    let fit = |p: (f64, f64), q: (f64, f64), from: (f64, f64), to: (f64, f64)| {
        let (w, h) = (to.0 - from.0, to.1 - from.1);
        if w < 1e-6 || h.abs() < 1e-6 {
            return Ease3d::LINEAR;
        }
        let of = |p: (f64, f64)| [round6((p.0 - from.0) / w).clamp(0.0, 1.0), round6((p.1 - from.1) / h).clamp(-1.0, 2.0)];
        let ([a, b], [c, d]) = (of(p), of(q));
        Ease3d::Curve([a, b, c, d])
    };
    (fit(ab, abc, a, m), fit(bcd, cd, m, d))
}

// ---------- tracks ----------

fn read_keys(cmd: &str, channel: &str, v: &Value) -> Result<Vec<TrackKey3d>> {
    let (lo, hi) = bounds(channel).unwrap_or((f64::MIN, f64::MAX));
    let list = v.as_array().ok_or_else(|| bad(cmd, "The `keys` of a track must be a list: [{time, value, ease?}]"))?;
    if list.len() > MAX_TRACK_KEYS {
        return Err(bad(cmd, format!("A track can have at most {MAX_TRACK_KEYS} keys")));
    }
    let mut out: Vec<TrackKey3d> = Vec::with_capacity(list.len());
    for (i, k) in list.iter().enumerate() {
        if let Some(o) = k.as_object().and_then(|o| o.keys().find(|k| !["time", "value", "ease"].contains(&k.as_str()))) {
            return Err(bad(cmd, format!("A key of a track has no `{o}`: use time, value and ease")));
        }
        let need = |key: &str| bad(cmd, format!("Key {} of {channel} needs a `{key}`", i + 1));
        let time = range(cmd, k, "time", 0.0, END)?.ok_or_else(|| need("time"))?;
        let value = range(cmd, k, "value", lo, hi)?.ok_or_else(|| need("value"))?;
        let ease = k.get("ease").map_or(Ok(None), |v| read_ease(cmd, v))?;
        out.push(TrackKey3d { time, value, ease, ..Default::default() });
    }
    out.sort_by(|a, b| a.time.total_cmp(&b.time));
    // Of two keys at one time the later one counts.
    out.reverse();
    out.dedup_by(|a, b| (a.time - b.time).abs() < 1e-3);
    out.reverse();
    Ok(out)
}

/// The channels a change is about: one, or one for each leaf of a door.
fn channels_of(cmd: &str, s: &Session, p: &Value) -> Result<Vec<String>> {
    let name = str_param(p, "channel").map(str::trim).unwrap_or_default();
    if name.eq_ignore_ascii_case("open") {
        return Ok(super::super::opens::for_track(cmd, s, p)?.into_iter().map(|(h, part)| open_channel(h, part)).collect());
    }
    let own = CHANNELS.iter().find(|c| c.0.eq_ignore_ascii_case(name)).map(|c| c.0.to_string());
    let own = own.or_else(|| opens(name).map(|(h, part)| open_channel(h, part)));
    Ok(vec![own.unwrap_or_else(|| name.to_string())])
}

fn set_track(cmd: &str, s: &Session, tracks: &mut Vec<Track3d>, p: &Value) -> Result<()> {
    channels_of(cmd, s, p)?.iter().try_for_each(|c| set_channel(cmd, tracks, c, p))
}

fn set_channel(cmd: &str, tracks: &mut Vec<Track3d>, channel: &str, p: &Value) -> Result<()> {
    let there = tracks.iter().position(|t| t.channel == channel);
    let keys = p.get("keys").filter(|v| !v.is_null());
    // One of a newer version can only go.
    if bounds(channel).is_none() && (there.is_none() || keys.is_some()) {
        let names: Vec<&str> = CHANNELS.iter().map(|c| c.0).collect();
        return Err(bad(cmd, format!("There is no channel \"{channel}\". Channels: {}, open (with `object`).", names.join(", "))));
    }
    let keys = keys.map_or(Ok(Vec::new()), |v| read_keys(cmd, channel, v))?;
    match there {
        Some(i) if keys.is_empty() => {
            tracks.remove(i);
        }
        Some(i) => {
            if let Some(t) = tracks.get_mut(i) {
                t.keys = keys;
            }
        }
        None if keys.is_empty() => {}
        None if tracks.len() >= MAX_TOUR_TRACKS => return Err(refused(cmd, format!("A tour can have at most {MAX_TOUR_TRACKS} tracks."))),
        None => tracks.push(Track3d { channel: channel.into(), keys, ..Default::default() }),
    }
    Ok(())
}

/// The tracks after the `tracks` of the parameters: all of them, or `old` when it is not given.
pub(super) fn read_tracks(cmd: &str, s: &Session, p: &Value, old: &[Track3d]) -> Result<Vec<Track3d>> {
    let Some(v) = p.get("tracks").filter(|v| !v.is_null()) else { return Ok(old.to_vec()) };
    let list = v.as_array().filter(|l| l.len() <= MAX_TOUR_TRACKS);
    let list =
        list.ok_or_else(|| bad(cmd, format!("`tracks` must be a list of at most {MAX_TOUR_TRACKS}: [{{channel, keys: [{{time, value, ease?}}]}}]")))?;
    // What a newer version wrote is not ours to delete.
    let mut out: Vec<Track3d> = old.iter().filter(|t| bounds(&t.channel).is_none()).cloned().collect();
    for t in list {
        set_track(cmd, s, &mut out, t)?;
    }
    Ok(out)
}

// ---------- changes ----------

struct Editor<'a> {
    cmd: &'a str,
    s: &'a Session,
    per: f64,
    keys: Keys,
    /// How many keys there were at the start.
    count: usize,
    /// The motion of the keys as they are now, when it is known.
    motion: Option<Motion>,
}

impl Editor<'_> {
    fn number(&self, p: &Value, key: &str) -> Result<f64> {
        num_opt(self.cmd, p, key)?.filter(|v| v.abs() <= END).ok_or_else(|| bad(self.cmd, format!("`{key}` (seconds) is required")))
    }
    fn time(&self, p: &Value, key: &str) -> Result<f64> {
        let t = self.number(p, key)?;
        if t < 0.0 { Err(bad(self.cmd, format!("`{key}` must be a time from 0"))) } else { Ok(t) }
    }

    fn change(&mut self, p: &Value) -> Result<()> {
        let what = str_param(p, "do").map(str::trim).unwrap_or_default().to_ascii_lowercase();
        if what != "add" {
            self.motion = None;
        }
        match what.as_str() {
            "add" => self.add(p),
            "set" => self.set(p),
            "move" => self.shift(p),
            "stretch" => self.stretch(p),
            "copy" => self.copy(p),
            "delete" => self.delete(p),
            "length" => self.length(p),
            "track" => set_track(self.cmd, self.s, &mut self.keys.tracks, p),
            _ => Err(bad(self.cmd, "`do` must be add, set, move, stretch, copy, delete, length or track")),
        }
    }

    /// The fields of a key over `old`; `true` for `view` is the 3D view.
    fn fields(&self, p: &Value, old: TourStop3d) -> Result<TourStop3d> {
        let mut q = without(p, &["do", "keys", "key", "time", "view"]);
        let mut old = old;
        match p.get("view") {
            Some(Value::Bool(true)) => {
                let v = view_stop(self.s)?;
                (old.position, old.target, old.lens) = (v.position, v.target, v.lens);
            }
            None | Some(Value::Null | Value::Bool(false)) => {}
            Some(v) => {
                if let Some(o) = q.as_object_mut() {
                    o.insert("view".into(), v.clone());
                }
            }
        }
        if let Some(k) = ["tour", "handle", "stop", "after", "check"].iter().find(|k| q.get(**k).is_some()) {
            return Err(bad(self.cmd, format!("A key has no `{k}`")));
        }
        read_stop(self.cmd, self.s, &q, old).map(|r| r.0)
    }

    fn add(&mut self, p: &Value) -> Result<()> {
        let time = tidy(self.time(p, "time")?);
        // At the time of a key, that key is changed.
        if let Some(i) = self.keys.list.iter().rposition(|k| (k.time - time).abs() < SHORTEST / 2.0) {
            return self.set_at(&[i], p);
        }
        if self.keys.list.len() >= MAX_TOUR_STOPS {
            return Err(refused(self.cmd, format!("A tour can have at most {MAX_TOUR_STOPS} stops.")));
        }
        if self.motion.is_none() {
            self.motion = self.keys.motion(self.per);
        }
        let pose = self.motion.as_ref().map(|m| m.at(time)).ok_or_else(|| refused(self.cmd, "The tour has no usable stops."))?;
        let mut stop = in_units(vec![super::motion::stop_at(&pose)], self.per).pop().unwrap_or_default();
        let at = self.keys.list.partition_point(|k| k.time <= time);
        let next = self
            .keys
            .list
            .get(at)
            .map(|k| (k.time, k.stop.cut))
            .or_else(|| (self.keys.closed && !self.keys.jumps_back && time < self.keys.end).then_some((self.keys.end, false)));
        if let Some(b) = at.checked_sub(1).and_then(|i| self.keys.list.get_mut(i)) {
            let leave = if let Some((t, true)) = next { t } else { b.time + b.stop.pause };
            if time < leave {
                // It cuts a pause in two.
                stop.pause = leave - time;
                b.stop.pause = 0.0;
                stop.ease = b.stop.ease;
            } else if let (Some((end, false)), Some(e)) = (next, b.stop.ease) {
                let (one, two) = match e {
                    Ease3d::Hold => (e, e),
                    Ease3d::Curve(c) => split(c, ((time - leave) / (end - leave).max(TICK)).clamp(0.0, 1.0)),
                };
                (b.stop.ease, stop.ease) = (Some(one), Some(two));
            }
        }
        let stop = self.fields(p, stop)?;
        self.keys.list.insert(at, Key { time, stop, number: 0, shot: 0, touched: true });
        // Only a key that is where the camera goes anyway leaves the motion as it was.
        if p.as_object().is_some_and(|o| o.len() > 2) {
            self.motion = None;
        }
        Ok(())
    }

    fn set(&mut self, p: &Value) -> Result<()> {
        let list = self.keys.find(self.cmd, p, self.count)?;
        self.set_at(&list, p)
    }

    fn set_at(&mut self, list: &[usize], p: &Value) -> Result<()> {
        self.motion = None;
        let metres = 1.0 / self.per;
        for i in list {
            let Some(old) = self.keys.list.get(*i).map(|k| k.stop.clone()) else { continue };
            let next = self.keys.list.get(i + 1).map(|k| (k.time, k.stop.cut));
            let time = self.keys.list.get(*i).map_or(0.0, |k| k.time);
            // As they are now: changes before may have moved a key.
            let (pause, seconds) = match next {
                Some((t, true)) => (t - time, old.seconds),
                Some((t, false)) => {
                    let pause = old.pause.min(t - time - SHORTEST).max(0.0);
                    (pause, t - time - pause)
                }
                None => (old.pause, old.seconds),
            };
            let was = TourStop3d { pause, seconds, ..old.clone() };
            let new = self.fields(p, was.clone())?;
            // A longer wait, or a longer way: all that comes later comes later.
            let mut by = new.pause - was.pause;
            if new.seconds != was.seconds {
                if next.is_some_and(|n| n.1) {
                    return Err(refused(
                        self.cmd,
                        "After this key there is a cut: that takes no time. Use `pause` for how long the camera waits for it.",
                    ));
                }
                by += new.seconds - was.seconds;
            }
            let (cut, was_cut) = (new.cut, old.cut);
            if let Some(k) = self.keys.list.get_mut(*i) {
                (k.stop, k.touched) = (new, true);
            }
            if by != 0.0 {
                self.keys.push_after(*i, by);
            }
            if *i == 0 {
                self.keys.jumps_back = cut;
            } else if was_cut && !cut {
                // The camera has to go there now.
                let k = self.keys.list.get(*i).map(|k| k.stop.clone()).unwrap_or_default();
                if let Some(b) = self.keys.list.get_mut(i - 1) {
                    b.stop.pause = 0.0;
                    let gap = time - b.time;
                    let least = easy(&b.stop, &k, metres);
                    if gap < SHORTEST * 2.0 {
                        self.keys.push_after(i - 1, least - gap);
                    }
                }
            }
        }
        Ok(())
    }

    fn shift(&mut self, p: &Value) -> Result<()> {
        let list = self.keys.find(self.cmd, p, self.count)?;
        let mut by = tidy(self.number(p, "by")?);
        let names = self.keys.shots();
        if flag(self.cmd, p, "ripple", false)? {
            let first = list.first().copied().unwrap_or(0);
            // Not past the key before them.
            let here = self.keys.list.get(first).map_or(0.0, |k| k.time);
            let cut = self.keys.list.get(first).is_some_and(|k| k.stop.cut);
            let before = first.checked_sub(1).and_then(|i| self.keys.list.get(i)).map_or(0.0, |k| k.time + if cut { 0.0 } else { SHORTEST });
            by = by.max((before - here).min(0.0));
            self.keys.list.iter_mut().skip(first).for_each(|k| k.time += by);
            self.keys.end += by;
        } else {
            for i in &list {
                if let Some(k) = self.keys.list.get_mut(*i) {
                    k.time = (k.time + by).max(0.0);
                }
            }
        }
        self.touch(&list);
        self.keys.settle(&names);
        Ok(())
    }

    fn touch(&mut self, list: &[usize]) {
        for i in list {
            if let Some(k) = self.keys.list.get_mut(*i) {
                k.touched = true;
            }
        }
    }

    fn stretch(&mut self, p: &Value) -> Result<()> {
        let list = self.keys.find(self.cmd, p, self.count)?;
        let from = self.time(p, "from")?;
        let factor = range(self.cmd, p, "factor", 0.001, 1000.0)?.ok_or_else(|| bad(self.cmd, "`factor` is required"))?;
        let names = self.keys.shots();
        for i in &list {
            if let Some(k) = self.keys.list.get_mut(*i) {
                k.time = tidy((from + (k.time - from) * factor).clamp(0.0, END));
                k.stop.pause = tidy(k.stop.pause * factor);
            }
        }
        self.touch(&list);
        self.keys.settle(&names);
        Ok(())
    }

    fn copy(&mut self, p: &Value) -> Result<()> {
        let list = self.keys.find(self.cmd, p, self.count)?;
        let to = tidy(self.time(p, "to")?);
        if self.keys.list.len() + list.len() > MAX_TOUR_STOPS {
            return Err(refused(self.cmd, format!("A tour can have at most {MAX_TOUR_STOPS} stops.")));
        }
        let mut names = self.keys.shots();
        let begin = list.first().and_then(|i| self.keys.list.get(*i)).map_or(0.0, |k| k.time);
        let size = |shot: usize, only: Option<&[usize]>| {
            self.keys.list.iter().enumerate().filter(|(i, k)| k.shot == shot && only.is_none_or(|o| o.contains(i))).count()
        };
        // A shot that is copied whole is a shot again.
        let mut whole: Vec<(usize, usize)> = Vec::new();
        for shot in 0..names.len() {
            let n = size(shot, Some(&list));
            if n > 0 && n == size(shot, None) {
                whole.push((shot, names.len()));
                let name = names.get(shot).cloned().unwrap_or_default();
                names.push(name);
            }
        }
        let made: Vec<Key> = list
            .iter()
            .filter_map(|i| self.keys.list.get(*i))
            .map(|k| Key {
                time: tidy(k.time - begin + to),
                number: 0,
                shot: whole.iter().find(|w| w.0 == k.shot).map_or(ANY, |w| w.1),
                touched: true,
                stop: k.stop.clone(),
            })
            .collect();
        self.keys.list.extend(made);
        self.keys.settle(&names);
        Ok(())
    }

    fn delete(&mut self, p: &Value) -> Result<()> {
        let list = self.keys.find(self.cmd, p, self.count)?;
        if list.len() >= self.keys.list.len() {
            return Err(refused(self.cmd, "An animation needs a key: delete the tour instead (model3d.tour.delete)."));
        }
        let names = self.keys.shots();
        if flag(self.cmd, p, "ripple", false)? {
            // Each takes along the time until the next key.
            for i in list.iter().rev() {
                let time = |i: usize| self.keys.list.get(i).map(|k| k.time);
                if let (Some(a), Some(b)) = (time(*i), time(i + 1)) {
                    self.keys.push_after(*i, a - b);
                }
            }
        }
        let mut i = 0;
        self.keys.list.retain(|_| {
            i += 1;
            list.binary_search(&(i - 1)).is_err()
        });
        self.keys.settle(&names);
        Ok(())
    }

    fn length(&mut self, p: &Value) -> Result<()> {
        let seconds = size_opt(self.cmd, p, "seconds")?.filter(|v| *v <= END).ok_or_else(|| bad(self.cmd, "`seconds` is required"))?;
        let all = self.keys.last_moment();
        if all <= 0.0 {
            return Err(refused(self.cmd, "The animation takes no time yet: add a key first."));
        }
        let k = seconds / all;
        for key in &mut self.keys.list {
            (key.time, key.stop.pause) = (tidy(key.time * k), tidy(key.stop.pause * k));
        }
        self.keys.end *= k;
        self.keys.tracks.iter_mut().flat_map(|t| &mut t.keys).for_each(|q| q.time = tidy(q.time * k));
        Ok(())
    }
}

/// A tour after `changes`, and the numbers of the keys they touched. Its stops are where they
/// are in the drawing.
fn changed(cmd: &str, s: &Session, mut t: Tour, changes: &Value) -> Result<(Tour, Vec<usize>)> {
    let list = changes.as_array().ok_or_else(|| bad(cmd, "`changes` must be a list: [{do: add|set|move|stretch|copy|delete|length|track, ...}]"))?;
    if list.len() > MAX_CHANGES {
        return Err(bad(cmd, format!("`changes` can have at most {MAX_CHANGES}")));
    }
    t.settle();
    let keys = Keys::new(t.stops().to_vec(), t.closed(), t.tracks().to_vec());
    let mut e = Editor { cmd, s, per: per_metre(s), count: keys.list.len(), keys, motion: None };
    for (i, c) in list.iter().enumerate() {
        e.change(c).map_err(|e| match e {
            crate::EngineError::BadParams { cmd, msg } if list.len() > 1 => {
                crate::EngineError::BadParams { cmd, msg: format!("changes[{i}]: {msg}") }
            }
            e => e,
        })?;
    }
    let (closed, tracks) = (e.keys.closed, std::mem::take(&mut e.keys.tracks));
    let (stops, touched) = e.keys.stops();
    if stops.iter().any(|s| s.seconds > LONGEST || s.pause > LONGEST) {
        return Err(refused(cmd, format!("Between two keys there can be at most {LONGEST} seconds.")));
    }
    t.set(stops, closed);
    if let bidcad_doc::Shape3d::Tour { tracks: x, .. } = &mut t.model.shape {
        *x = tracks;
    }
    Ok((t, touched))
}

/// A tour as it would be after `changes`, without changing the drawing: for looking at it while
/// something is dragged.
pub fn preview(s: &Session, tour: bidcad_doc::Handle, changes: &Value) -> Result<bidcad_doc::Model3d> {
    let cmd = "view3d.tour";
    let t = super::find(cmd, s, tour)?;
    let (t, _) = changed(cmd, s, t, changes)?;
    super::super::check::shape(&t.model.shape).map_err(|e| bad(cmd, e.message))?;
    Ok(t.model)
}

// ---------- answers ----------

/// The tracks for people and programs: what opens with its object, its part and its name.
pub(super) fn tracks_json(s: &Session, t: &Tour) -> Value {
    let one = |t: &Track3d| {
        let mut v = json!(t);
        if let (Some((h, part)), Some(o)) = (opens(&t.channel), v.as_object_mut()) {
            o.insert("object".into(), json!(h.hex()));
            part.into_iter().for_each(|p| drop(o.insert("part".into(), json!(p))));
            if let Some(n) = super::super::opens::name_of(s, h, part) {
                o.insert("name".into(), json!(n));
            }
        }
        v
    };
    json!(t.tracks().iter().map(one).collect::<Vec<_>>())
}

pub(super) fn keys_json(s: &Session, t: &Tour, per: f64) -> Map<String, Value> {
    let world = t.world();
    let m = t.motion(1.0 / per);
    let (times, shots) = m.as_ref().map(|m| (m.arrivals(), m.shots())).unwrap_or_default();
    let shot_of = |i: usize| shots.iter().position(|s| (s.first..=s.last).contains(&i)).unwrap_or(0) + 1;
    let keys: Vec<Value> = world
        .iter()
        .enumerate()
        .map(|(i, s)| {
            json!({
                "key": i + 1, "time": round6(times.get(i).copied().unwrap_or(0.0)), "shot": shot_of(i), "cut": s.cut,
                "position": point_json(s.position), "target": point_json(s.target), "lens": round6(s.lens), "roll": round6(s.roll),
                "focus": round6(s.focus), "blur": round6(s.blur), "pause": round6(s.pause), "flow": round6(s.flow), "ease": s.ease,
            })
        })
        .collect();
    let shots: Vec<Value> = shots
        .iter()
        .enumerate()
        .map(|(n, s)| {
            let name = world.get(s.first).map(|k| k.name.trim()).filter(|n| !n.is_empty()).map_or_else(|| format!("Shot {}", n + 1), str::to_string);
            json!({ "shot": n + 1, "name": name, "first": s.first + 1, "last": s.last + 1, "from": round6(s.from), "to": round6(s.to) })
        })
        .collect();
    let mut o = Map::new();
    o.insert("handle".into(), json!(t.handle.hex()));
    o.insert("name".into(), json!(t.model.name));
    o.insert("closed".into(), json!(t.closed()));
    o.insert("seconds".into(), json!(round6(m.as_ref().map_or(0.0, Motion::duration))));
    o.insert("keys".into(), json!(keys));
    o.insert("shots".into(), json!(shots));
    o.insert("tracks".into(), tracks_json(s, t));
    o
}

fn run_keys(s: &mut Session, p: &Value) -> Result<Value> {
    let t = which("model3d.tour.keys", s, p)?;
    Ok(Value::Object(keys_json(s, &t, per_metre(s))))
}

fn run_change(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.change";
    let t = which(cmd, s, p)?;
    let look = flag(cmd, p, "check", false)?;
    let (t, touched) = changed(cmd, s, t, p.get("changes").unwrap_or(&Value::Null))?;
    super::super::replace(s, cmd, t.handle, t.model.clone())?;
    let per = per_metre(s);
    let mut o = keys_json(s, &t, per);
    o.insert("selected".into(), json!(touched));
    if look && let Some(m) = t.motion(1.0 / per) {
        let model = super::Model::new(cmd, s, reach_of(&m))?;
        let list = findings(&t, &m, &model.solids, per);
        o.insert("ok".into(), json!(list.is_empty()));
        o.insert("findings".into(), json!(list));
    }
    Ok(Value::Object(o))
}

/// The curves there are, and their units. `m` stands for the unit of the drawing.
const CURVES: [(&str, &str); 16] = [
    ("x", "drawing units"),
    ("y", "drawing units"),
    ("z", "drawing units"),
    ("azimuth", "degrees"),
    ("elevation", "degrees"),
    ("roll", "degrees"),
    ("lens", "mm"),
    ("focus", "drawing units"),
    ("blur", "f-number"),
    ("speed", "m/s"),
    ("exposure", "stops"),
    ("sunAltitude", "degrees"),
    ("sunAzimuth", "degrees"),
    ("plan", SHARE),
    ("build", SHARE),
    ("distance", "drawing units"),
];

/// The unit of what opens: 0 closed, 1 all open; and of what is drawn or built.
const SHARE: &str = "share";
/// Most curves of one answer.
const MAX_CURVES: usize = 40;

fn run_curves(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "model3d.tour.curves";
    let t = which(cmd, s, p)?;
    let per = per_metre(s);
    let m = t.motion(1.0 / per).ok_or_else(|| refused(cmd, "The tour has no usable stops."))?;
    let tracks = Tracks::new(t.tracks());
    let own = |c: &(&str, &str)| (c.0.to_string(), c.1.to_string());
    let wanted: Vec<(String, String)> = match p.get("channels").filter(|v| !v.is_null()) {
        None => {
            let used = CURVES.iter().filter(|c| bounds(c.0).is_none() || tracks.value(c.0, 0.0).is_some()).map(own);
            // What opens comes last, as far as there is room for it.
            used.chain(t.tracks().iter().filter(|t| opens(&t.channel).is_some()).map(|t| (t.channel.clone(), SHARE.into())))
                .take(MAX_CURVES)
                .collect()
        }
        Some(v) => {
            let names = v.as_array().ok_or_else(|| bad(cmd, "`channels` must be a list of names"))?;
            let find = |v: &Value| {
                let n = v.as_str().unwrap_or_default();
                let all: Vec<&str> = CURVES.iter().map(|c| c.0).collect();
                let c = CURVES.iter().find(|c| c.0.eq_ignore_ascii_case(n.trim())).map(own);
                let c = c.or_else(|| opens(n.trim()).map(|(h, part)| (open_channel(h, part), SHARE.into())));
                c.ok_or_else(|| bad(cmd, format!("There is no channel \"{n}\". Channels: {}.", all.join(", "))))
            };
            names.iter().take(MAX_CURVES).map(find).collect::<Result<_>>()?
        }
    };
    let count = super::count_opt(cmd, p, "count", MAX_VALUES)?.unwrap_or(200).max(2);
    let end = m.duration();
    let from = range(cmd, p, "from", 0.0, END)?.unwrap_or(0.0).min(end);
    let to = range(cmd, p, "to", 0.0, END)?.unwrap_or(end).min(end);
    if to < from {
        return Err(bad(cmd, "`to` must be a time after `from`"));
    }
    let scene = Light {
        exposure: Some(s.doc()?.scene3d.exposure),
        sun_altitude: Some(s.doc()?.scene3d.sun_altitude),
        sun_azimuth: Some(s.doc()?.scene3d.sun_azimuth),
    };
    let mut values: Vec<Vec<f64>> = vec![Vec::with_capacity(count as usize); wanted.len()];
    let mut turned: Option<f64> = None;
    for i in 0..count {
        let time = from + (to - from) * i as f64 / (count - 1) as f64;
        let q = m.at(time);
        // A turn past north goes on counting.
        let mut azimuth = q.azimuth;
        if let Some(l) = turned {
            azimuth = l + (azimuth - l + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        }
        turned = Some(azimuth);
        let light = |name: &str, own: Option<f64>| tracks.value(name, time).or(own).unwrap_or(0.0);
        for ((name, _), out) in wanted.iter().zip(&mut values) {
            let v = match name.as_str() {
                "x" => q.eye.x * per,
                "y" => q.eye.y * per,
                "z" => q.eye.z * per,
                "azimuth" => azimuth.to_degrees(),
                "elevation" => q.elevation.to_degrees(),
                "roll" => q.roll.to_degrees(),
                "lens" => super::motion::lens_of(q.fov),
                "focus" => q.sharp() * per,
                "distance" => q.distance * per,
                "blur" => q.blur,
                "speed" => m.speed(time),
                "exposure" => light(name, scene.exposure),
                "sunAltitude" => light(name, scene.sun_altitude.map(f64::to_degrees)),
                "sunAzimuth" => light(name, scene.sun_azimuth.map(f64::to_degrees)),
                // Without a track all of it is there.
                "build" => light(name, Some(1.0)),
                _ => light(name, None),
            };
            out.push(round6(v));
        }
    }
    let channels: Vec<Value> = wanted
        .iter()
        .zip(values)
        .map(|((name, unit), v)| {
            let (lo, hi) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
            json!({ "channel": name, "unit": unit, "min": lo, "max": hi, "values": v })
        })
        .collect();
    Ok(json!({ "handle": t.handle.hex(), "seconds": round6(end), "from": round6(from), "to": round6(to), "count": count, "channels": channels }))
}

macro_rules! keys_answer {
    () => {
        " \u{2192} {handle, name, closed, seconds, keys: [{key, time, shot, cut, position, target, lens, roll, focus, blur, pause, flow, ease}], shots: [{shot, name, first, last, from, to}], tracks: [{channel, keys: [{time, value, ease?}], object?, part?, name? (of what opens)}]"
    };
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("model3d.tour.keys", "Keys of an Animation", run_keys)
            .params(concat!("{tour?}", keys_answer!(), "} (a tour is an animation and its stops are its keys; `time` is when the camera arrives, `key` the number of the stop)"))
            .noundo(),
        CommandSpec::new("model3d.tour.change", "Change Animation", run_change).params(concat!(
            "{tour?, changes: [{do: add, time, ...fields (left out: as the animation is then; view: true: the 3D view)} | {do: set, keys: [n], ...fields} | {do: move, keys: [n], by: seconds, ripple?: all later keys too} | {do: stretch, keys: [n], from: time, factor} | {do: copy, keys: [n], to: time} | {do: delete, keys: [n], ripple?} | {do: length, seconds (of all)} | {do: track, channel: exposure|sunAltitude|sunAzimuth|plan|build, keys: [{time, value, ease?}] | null} | {do: track, channel: open, object: handle, name or mark, opening?, part? (as in model3d.open), keys: [{time, value: 0 closed to 1 open, ease?}] | null}] (all or none; numbers as at the start; fields: position, target, lens, roll, focus, blur, pause, seconds, flow, cut, name, ease), check?}",
            keys_answer!(),
            ", selected: [numbers of the changed keys]}"
        )),
        CommandSpec::new("model3d.tour.curves", "Curves of an Animation", run_curves)
            .params("{tour?, channels?: [x|y|z|azimuth|elevation|roll|lens|focus|distance|blur|speed|exposure|sunAltitude|sunAzimuth|plan|build|open:handle/part (the `channel` of a track)], count? (200, at most 2000), from?, to? (seconds)} \u{2192} {seconds, from, to, count, channels: [{channel, unit, min, max, values}]} (at equal times)")
            .noundo(),
    ]
}
