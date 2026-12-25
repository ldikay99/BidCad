//! The small language a [`super::Change`] says in what is different between two JSON values.
//!
//! | Patch | For | Means |
//! |---|---|---|
//! | `[v]` | anything | replaced by `v` |
//! | `{"key": patch, …}` | an object | those fields change; `null`: the field is gone |
//! | `{"*": patch}` | a list | every entry changes like that |
//! | `{"~": [step, …]}` | a list | from the start: `n` keep so many, `-n` leave out so many, `[v, …]` put these in, `patch` change one. What is left at the end stays |
//! | `1.5` | a number | so much is added |
//! | `"@0"` | `{x, y}` | the point goes through matrix 0 |
//! | `"v0"` | `{x, y}` | the direction goes through matrix 0 (without its shift) |
//! | `"*0"` | a number | times the scale of matrix 0 |
//! | `"+3"`, `"-3"` | a number | the third number above (below) it that a computer can hold |
//! | `{"=": patch, …}` | an object, a list | first this patch, then the rest on what came out |
//! | `{"=": patch}`, `{"=": patch, "~": patch}` | a number | this patch, and then the other (so that a sum in a list is no count) |
//!
//! Sums, products and square roots are exact to the bit on every processor (IEEE 754), and [`diff`]
//! writes one of them only after it did the same sum and got the same bits. Where only the last
//! bits are different, as after going back by the distance something was moved, `"="` and the steps
//! `"+1"` say so: these count in whole numbers. Everything else is written out. So applying a patch
//! never comes out differently.

use std::collections::HashMap;

use bidcad_geom::{Mat3, Vec2};
use serde_json::{Map, Number, Value, json};

use super::{Fit, misfit};

/// The most a change may add to a drawing in memory, roughly in bytes.
const MAX_GROWTH: usize = 512 << 20;

/// What the objects of a step may have gone through, to write short what happened to them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ways {
    pub matrices: Vec<Mat3>,
    /// Numbers something moved by.
    pub shifts: Vec<f64>,
}

/// Counts what a change from outside makes, so that a short one cannot fill the memory.
#[derive(Debug)]
pub(super) struct Budget(usize);

impl Budget {
    pub(super) fn new() -> Budget {
        Budget(MAX_GROWTH)
    }
    pub(super) fn spend(&mut self, bytes: usize) -> Fit {
        match self.0.checked_sub(bytes) {
            Some(left) => {
                self.0 = left;
                Ok(())
            }
            None => misfit("it makes more than a drawing can hold"),
        }
    }
    pub(super) fn spend_on(&mut self, v: &Value) -> Fit {
        self.spend(weight(v))
    }
}

/// Roughly the bytes a value takes.
fn weight(v: &Value) -> usize {
    32 + match v {
        Value::String(s) => s.len(),
        Value::Array(a) => a.iter().map(weight).sum(),
        Value::Object(o) => o.iter().map(|(k, v)| 32 + k.len() + weight(v)).sum(),
        _ => 0,
    }
}

fn float(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) if n.is_f64() => n.as_f64(),
        _ => None,
    }
}

fn number(v: f64) -> Option<Value> {
    Number::from_f64(v).map(Value::Number)
}

fn point(v: &Value) -> Option<Vec2> {
    let o = v.as_object()?;
    Some(Vec2::new(float(o.get("x")?)?, float(o.get("y")?)?))
}

fn same_bits(a: Vec2, b: Vec2) -> bool {
    a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits()
}

/// Exactly the same, unlike `==`, which takes -0.0 for 0.0.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (float(a), float(b)) {
            (Some(x), Some(y)) => x.to_bits() == y.to_bits(),
            _ => x == y,
        },
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, a)| y.get(k).is_some_and(|b| same(a, b))),
        _ => a == b,
    }
}

/// Farther apart than this, a number is as short written out.
const MAX_STEPS: u64 = 99_999;

/// How many numbers a computer can hold lie between `a` and `b`, as the patch from `a` to `b`.
/// `None`: too many, or on two sides of zero.
fn steps_between(a: f64, b: f64) -> Option<String> {
    let (x, y) = (a.to_bits(), b.to_bits());
    if a.is_sign_negative() != b.is_sign_negative() || x.abs_diff(y) > MAX_STEPS {
        return None;
    }
    Some(format!("{}{}", if y > x { '+' } else { '-' }, x.abs_diff(y)))
}

/// The number so many steps from `v`; see [`steps_between`].
fn stepped_from(v: f64, steps: &str) -> Option<f64> {
    let (sign, n) = steps.split_at_checked(1)?;
    let n = n.parse::<u64>().ok().filter(|n| *n <= MAX_STEPS)?;
    let bits = if sign == "+" { v.to_bits().checked_add(n)? } else { v.to_bits().checked_sub(n)? };
    // Not over to the other side of zero.
    Some(f64::from_bits(bits)).filter(|w| w.is_sign_negative() == v.is_sign_negative())
}

/// How long a patch is as text.
fn length(p: &Value) -> usize {
    match p {
        Value::String(s) => s.len() + 2,
        Value::Array(a) => 1 + a.iter().map(|v| length(v) + 1).sum::<usize>().max(1),
        Value::Object(o) => 1 + o.iter().map(|(k, v)| k.len() + 4 + length(v)).sum::<usize>().max(1),
        v => v.to_string().len(),
    }
}

/// `first`, and what is left to turn its result `there` into `new`.
fn first_then(first: Value, there: &Value, new: &Value) -> Option<Value> {
    let rest = match (there, new) {
        // Not in the same way once more: that need not come to an end.
        (Value::Array(a), Value::Array(b)) if !same(there, new) => step_by_step(a, b, &Ways::default()),
        _ => diff(there, new, &Ways::default()),
    };
    match rest {
        None => Some(first),
        Some(Value::Object(mut rest)) if !rest.contains_key("=") => {
            rest.insert("=".into(), first);
            Some(Value::Object(rest))
        }
        Some(_) => None,
    }
}

/// The scale of a matrix, as [`Mat3::scale_factor`] has it. Written out here because it must stay
/// as it is for as long as records are read.
fn scale(m: &Mat3) -> f64 {
    (m.a * m.d - m.b * m.c).abs().sqrt()
}

fn through(m: &Mat3, p: Vec2, shift: bool) -> Vec2 {
    let (x, y) = (m.a * p.x + m.c * p.y, m.b * p.x + m.d * p.y);
    if shift { Vec2::new(x + m.e, y + m.f) } else { Vec2::new(x, y) }
}

/// What turns `old` into `new`; `None` when they are the same to the bit.
pub(super) fn diff(old: &Value, new: &Value, ways: &Ways) -> Option<Value> {
    if same(old, new) {
        return None;
    }
    let whole = || Some(json!([new]));
    match (old, new) {
        (Value::Number(_), Value::Number(_)) => {
            let (Some(a), Some(b)) = (float(old), float(new)) else { return whole() };
            let exact = |v: f64| v.to_bits() == b.to_bits();
            if let Some(i) = ways.matrices.iter().position(|m| exact(a * scale(m))) {
                return Some(Value::String(format!("*{i}")));
            }
            let shift = ways.shifts.iter().copied().find(|d| exact(a + d)).and_then(number);
            // Up to the last bits: longer than the number itself, but the same for many objects.
            let nearly = || ways.shifts.iter().find_map(|d| Some(json!({ "=": number(*d)?, "~": steps_between(a + d, b).filter(|s| s.len() < 4)? })));
            shift.or_else(|| steps_between(a, b).map(Value::String)).or_else(nearly).or_else(whole)
        }
        // A field with the name of a patch would be read as one.
        (Value::Object(a), Value::Object(b)) if a.contains_key("=") || b.contains_key("=") => whole(),
        (Value::Object(a), Value::Object(b)) => {
            if let Some(p) = moved(old, new, ways) {
                return Some(p);
            }
            let mut out = Map::new();
            for (k, o) in a {
                match b.get(k) {
                    None => _ = out.insert(k.clone(), Value::Null),
                    Some(n) => out.extend(diff(o, n, ways).map(|p| (k.clone(), p))),
                }
            }
            for (k, n) in b.iter().filter(|(k, _)| !a.contains_key(*k)) {
                out.insert(k.clone(), json!([n]));
            }
            if out.is_empty() { whole() } else { Some(Value::Object(out)) }
        }
        (Value::Array(a), Value::Array(b)) => list(a, b, ways),
        _ => whole(),
    }
}

/// The patch of a point that went through one of the matrices, exactly or up to the last bits.
fn moved(old: &Value, new: &Value, ways: &Ways) -> Option<Value> {
    let (p, q) = (point(old)?, point(new)?);
    if same_bits(p, q) {
        return None;
    }
    let others = |k: &str| !matches!(k, "x" | "y");
    let (Value::Object(a), Value::Object(b)) = (old, new) else { return None };
    if a.len() == b.len() && a.iter().filter(|(k, _)| others(k)).all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))) {
        let by = |shift: bool| ways.matrices.iter().position(|m| same_bits(through(m, p, shift), q));
        if let Some(name) = by(true).map(|i| format!("@{i}")).or_else(|| by(false).map(|i| format!("v{i}"))) {
            return Some(Value::String(name));
        }
    }
    let mut best: Option<Value> = None;
    for shift in [true, false] {
        for (i, m) in ways.matrices.iter().enumerate() {
            let r = through(m, p, shift);
            let mut there = old.clone();
            let fields = there.as_object_mut()?;
            for (k, v) in [("x", r.x), ("y", r.y)] {
                fields.insert(k.into(), number(v)?);
            }
            let name = Value::String(format!("{}{i}", if shift { '@' } else { 'v' }));
            let Some(p) = first_then(name, &there, new) else { continue };
            if best.as_ref().is_none_or(|b| length(&p) < length(b)) {
                best = Some(p);
            }
        }
    }
    best.filter(|p| length(p) < length(new))
}

/// What an entry of a list goes by.
fn key(v: &Value) -> Option<String> {
    let o = v.as_object()?;
    ["handle", "id", "name", "h"].iter().find_map(|k| o.get(*k)).filter(|v| v.is_string() || v.is_number()).map(Value::to_string)
}

/// The patch of a list, step by step.
#[derive(Default)]
struct Steps(Vec<Value>);

impl Steps {
    fn count(&mut self, n: usize, sign: i64) {
        let n = i64::try_from(n).unwrap_or(i64::MAX).saturating_mul(sign);
        if n == 0 {
            return;
        }
        if let Some(last) = self.0.last_mut()
            && let Some(m) = last.as_i64().filter(|m| m.signum() == n.signum())
        {
            *last = json!(m.saturating_add(n));
            return;
        }
        self.0.push(json!(n));
    }
    fn put(&mut self, v: &Value) {
        match self.0.last_mut() {
            Some(Value::Array(list)) => list.push(v.clone()),
            _ => self.0.push(json!([v])),
        }
    }
    fn change(&mut self, old: &Value, new: &Value, ways: &Ways) {
        match diff(old, new, ways) {
            None => self.count(1, 1),
            // What is added to a number would be read as a count here.
            Some(Value::Number(n)) => self.0.push(json!({ "=": n })),
            Some(Value::Array(_)) => {
                self.count(1, -1);
                self.put(new);
            }
            Some(p) => self.0.push(p),
        }
    }
}

/// The patch of a list: every entry in the same way with the exceptions after it, or step by step,
/// whichever is shorter.
fn list(a: &[Value], b: &[Value], ways: &Ways) -> Option<Value> {
    let one_by_one = step_by_step(a, b, ways);
    // Too short to look for something shorter.
    if one_by_one.as_ref().is_some_and(|p| length(p) < 60) {
        return one_by_one;
    }
    let alike = most_alike(a, b, ways).filter(|p| one_by_one.as_ref().is_none_or(|o| length(p) < length(o)));
    alike.or(one_by_one)
}

/// How most entries change, and then those that are different after that.
fn most_alike(a: &[Value], b: &[Value], ways: &Ways) -> Option<Value> {
    if a.len() != b.len() || a.len() < 2 {
        return None;
    }
    // Without the exceptions of an entry itself, so that all of them are counted as the same.
    let mut found: HashMap<String, (usize, usize, Value)> = HashMap::new();
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if let Some(p) = diff(x, y, ways).map(plain).filter(|p| !p.is_array()) {
            found.entry(p.to_string()).or_insert((0, usize::MAX - i, p)).0 += 1;
        }
    }
    // The most frequent, and of two as frequent ones the first.
    let (_, _, p) = found.into_values().max_by_key(|(n, first, _)| (*n, *first))?;
    let mut there = Value::Array(a.to_vec());
    let every = json!({ "*": p });
    apply(&every, &mut there, &ways.matrices, &mut Budget::new()).ok()?;
    first_then(every, &there, &Value::Array(b.to_vec()))
}

/// A patch without the corrections after `"="`.
fn plain(p: Value) -> Value {
    match p {
        Value::Object(mut o) => match o.remove("=") {
            Some(first) => plain(first),
            None => Value::Object(o.into_iter().map(|(k, v)| (k, plain(v))).collect()),
        },
        p => p,
    }
}

fn step_by_step(a: &[Value], b: &[Value], ways: &Ways) -> Option<Value> {
    let head = a.iter().zip(b).take_while(|(x, y)| same(x, y)).count();
    let (a, b) = (a.get(head..)?, b.get(head..)?);
    let tail = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| same(x, y)).count();
    let (a, b) = (a.get(..a.len().checked_sub(tail)?)?, b.get(..b.len().checked_sub(tail)?)?);
    let mut out = Steps::default();
    out.count(head, 1);
    let keys: Option<Vec<String>> = b.iter().map(key).collect();
    let places = keys.and_then(|keys| {
        let was: HashMap<String, usize> = a.iter().enumerate().map(|(i, v)| Some((key(v)?, i))).collect::<Option<_>>()?;
        (was.len() == a.len()).then(|| keys.iter().map(|k| was.get(k).copied()).collect::<Vec<_>>())
    });
    match places {
        // Entries with a name or handle: those that are still there, in the order they had.
        Some(places) => {
            let mut at = 0;
            for (new, was) in b.iter().zip(places) {
                match was.filter(|w| *w >= at).and_then(|w| Some((w, a.get(w)?))) {
                    Some((w, old)) => {
                        out.count(w - at, -1);
                        out.change(old, new, ways);
                        at = w + 1;
                    }
                    None => out.put(new),
                }
            }
            out.count(a.len().saturating_sub(at), -1);
        }
        None if a.len() == b.len() => a.iter().zip(b).for_each(|(x, y)| out.change(x, y, ways)),
        None => {
            out.count(a.len(), -1);
            b.iter().for_each(|v| out.put(v));
        }
    }
    Some(json!({ "~": out.0 }))
}

/// The matrix a text like `@0` names.
fn matrix<'a>(name: &str, matrices: &'a [Mat3]) -> Fit<&'a Mat3> {
    let m = name.get(1..).and_then(|n| n.parse::<usize>().ok()).and_then(|i| matrices.get(i));
    m.map_or_else(|| misfit(format!("there is no matrix \"{}\"", name.chars().take(20).collect::<String>())), Ok)
}

/// Change `v` as `patch` says.
pub(super) fn apply(patch: &Value, v: &mut Value, matrices: &[Mat3], budget: &mut Budget) -> Fit {
    let put = |v: &mut Value, n: f64| match number(n) {
        Some(n) => {
            *v = n;
            Ok(())
        }
        None => misfit("a number is too large"),
    };
    match patch {
        Value::Array(new) => {
            let [new] = new.as_slice() else { return misfit("a value is not one value") };
            budget.spend_on(new)?;
            *v = new.clone();
            Ok(())
        }
        Value::Number(d) => match (float(v), d.as_f64()) {
            (Some(a), Some(d)) => put(v, a + d),
            _ => misfit("something is added to what is not a number"),
        },
        Value::String(name) if name.starts_with('*') => {
            let m = matrix(name, matrices)?;
            float(v).map_or_else(|| misfit("what is scaled is not a number"), |a| put(v, a * scale(m)))
        }
        Value::String(name) if name.starts_with(['@', 'v']) => {
            let m = matrix(name, matrices)?;
            let (Some(p), Some(o)) = (point(v), v.as_object_mut()) else { return misfit("what moves is not a point") };
            let q = through(m, p, name.starts_with('@'));
            for (k, n) in [("x", q.x), ("y", q.y)] {
                if let Some(slot) = o.get_mut(k) {
                    put(slot, n)?;
                }
            }
            Ok(())
        }
        Value::String(steps) if steps.starts_with(['+', '-']) => match float(v).and_then(|v| stepped_from(v, steps)) {
            Some(n) => put(v, n),
            None => misfit("a number has no such neighbour"),
        },
        Value::Object(fields) => {
            if let Some(first) = fields.get("=") {
                apply(first, v, matrices, budget)?;
            }
            parts(fields, v, matrices, budget)
        }
        _ => misfit("a change of an unknown kind"),
    }
}

/// The fields of an object, or the entries of a list, change; what `"="` says has been done.
fn parts(fields: &Map<String, Value>, v: &mut Value, matrices: &[Mat3], budget: &mut Budget) -> Fit {
    match v {
        Value::Object(o) => {
            for (k, p) in fields.iter().filter(|(k, _)| *k != "=") {
                match (p, o.get_mut(k)) {
                    (Value::Null, Some(_)) => _ = o.remove(k),
                    (Value::Null, None) => return misfit(format!("there is no \"{k}\"")),
                    (p, Some(v)) => apply(p, v, matrices, budget)?,
                    (Value::Array(_), None) => {
                        let mut new = Value::Null;
                        apply(p, &mut new, matrices, budget)?;
                        o.insert(k.clone(), new);
                    }
                    _ => return misfit(format!("there is no \"{k}\"")),
                }
            }
            Ok(())
        }
        Value::Array(list) => match (fields.get("*"), fields.get("~").and_then(Value::as_array)) {
            (Some(p), None) => list.iter_mut().try_for_each(|v| apply(p, v, matrices, budget)),
            (None, Some(steps)) => {
                *list = stepped(steps, std::mem::take(list), matrices, budget)?;
                Ok(())
            }
            _ => misfit("a list changes in an unknown way"),
        },
        Value::Number(_) if fields.keys().all(|k| k == "=" || k == "~") => fields.get("~").map_or(Ok(()), |p| apply(p, v, matrices, budget)),
        _ => misfit("what changes has no parts"),
    }
}

fn stepped(steps: &[Value], old: Vec<Value>, matrices: &[Mat3], budget: &mut Budget) -> Fit<Vec<Value>> {
    let mut old = old.into_iter();
    let mut out = Vec::with_capacity(old.len());
    for s in steps {
        match s {
            Value::Number(n) => {
                let Some(n) = n.as_i64() else { return misfit("a list has no such place") };
                let many = usize::try_from(n.unsigned_abs()).unwrap_or(usize::MAX);
                if many > old.len() {
                    return misfit("a list is too short");
                }
                let taken = old.by_ref().take(many);
                if n > 0 { out.extend(taken) } else { taken.for_each(drop) }
            }
            Value::Array(new) => {
                budget.spend_on(s)?;
                out.extend(new.iter().cloned());
            }
            p => {
                let Some(mut v) = old.next() else { return misfit("a list is too short") };
                apply(p, &mut v, matrices, budget)?;
                out.push(v);
            }
        }
    }
    out.extend(old);
    Ok(out)
}
