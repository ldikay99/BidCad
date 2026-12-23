//! The storeys of the building whose plans are in the drawing.
//!
//! The plans of a building of several floors stand side by side on the sheet. Which of them is
//! which storey, how high each one is and what stands over what is read from the drawing as well
//! as it can be, but it is the person, or whoever draws for them, who decides. Every value
//! therefore says who stated it ([`StatedBy`]), how sure it is and why. What was decided is never
//! guessed again.
//!
//! It is the drawing's own data: it is in its files, undone and redone with it, and nothing of it
//! is ever drawn.

use bidcad_geom::{Vec2, in_range};
use serde::{Deserialize, Deserializer, Serialize};

use crate::Handle;

/// Most storeys of a drawing, typical ones counted once.
pub const MAX_STOREYS: usize = 400;
/// Most storeys one plan stands for.
pub const MAX_REPEAT: u32 = 200;
/// Most parts of a storey with a floor level of their own.
pub const MAX_PARTS: usize = 64;
/// Most rooms of such a part.
pub const MAX_PART_ROOMS: usize = 256;
/// Most findings kept as looked at.
pub const MAX_DISMISSED: usize = 5_000;
/// Objects of a plan that tell where it is when it was moved.
pub const MAX_PLAN_MARKS: usize = 16;
const MAX_NAME: usize = 255;
const MAX_REASON: usize = 1_000;
const MAX_CODES: usize = 8;
const MAX_CODE: usize = 64;

/// Who stated a value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatedBy {
    /// Read from the plan: a proposal, read again when the plan changes.
    #[default]
    Plan,
    /// The proposal was accepted as it was.
    Accepted,
    /// Set by a person or by whoever works for them.
    Decided,
}

/// Which sentence something says and what goes into it, for an interface in another language.
/// Lengths are metres.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Worded3d {
    pub code: String,
    pub params: serde_json::Map<String, serde_json::Value>,
}

impl Worded3d {
    /// `params` is an object; anything else is nothing.
    pub fn new(code: &str, params: serde_json::Value) -> Self {
        Worded3d { code: code.into(), params: if let serde_json::Value::Object(o) = params { o } else { serde_json::Map::new() } }
    }
}

/// A reason in plain words and by its codes: one for each part of the sentence.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Why3d {
    pub text: String,
    pub codes: Vec<Worded3d>,
}

impl Why3d {
    pub fn new(code: &str, params: serde_json::Value, text: impl Into<String>) -> Self {
        Why3d { text: text.into(), codes: vec![Worded3d::new(code, params)] }
    }
    /// With one more part, which begins with its comma.
    pub fn and(mut self, code: &str, params: serde_json::Value, text: &str) -> Self {
        self.text.push_str(text);
        self.codes.push(Worded3d::new(code, params));
        self
    }
}

impl From<&str> for Why3d {
    fn from(text: &str) -> Self {
        Why3d { text: text.into(), codes: Vec::new() }
    }
}

/// A value of a storey and where it comes from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Stated3d<T> {
    pub value: T,
    pub by: StatedBy,
    /// How sure the reading of the plan is, 0 to 1.
    pub sure: f64,
    /// What it was read from, in plain words.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// The same by its codes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<Worded3d>,
}

impl<T> Stated3d<T> {
    /// A proposal.
    pub fn read(value: T, sure: f64, why: impl Into<Why3d>) -> Self {
        let why = why.into();
        Stated3d { value, by: StatedBy::Plan, sure, why: why.text, reasons: why.codes }
    }
    pub fn decided(value: T, why: impl Into<Why3d>) -> Self {
        Stated3d { by: StatedBy::Decided, ..Stated3d::read(value, 1.0, why) }
    }
    /// Another value for the same reason.
    pub fn with<U>(&self, value: U, by: StatedBy) -> Stated3d<U> {
        Stated3d { value, by, sure: self.sure, why: self.why.clone(), reasons: self.reasons.clone() }
    }
    pub fn reason(&self) -> Why3d {
        Why3d { text: self.why.clone(), codes: self.reasons.clone() }
    }
    /// Whether it is settled: it is not read from the plan again.
    pub fn is_settled(&self) -> bool {
        self.by != StatedBy::Plan
    }
}

/// A part of a storey whose floor is higher or lower than the storey's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StoreyPart3d {
    /// Its finished floor, drawing units.
    pub floor: f64,
    /// A point in each of its rooms, on the sheet.
    pub rooms: Vec<Vec2>,
}

/// An object of a plan and the lower left corner of its box when the plan was read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanMark3d {
    pub handle: Handle,
    pub at: Vec2,
}

/// A storey. Lengths, areas and points are drawing units.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Storey3d {
    /// Its number for good, whatever it is called and wherever it is in the list; from 1.
    pub id: u32,
    pub name: Stated3d<String>,
    /// Its place counted from the ground storey: 0 that one, 1 the next above, -1 the basement.
    pub order: Stated3d<i32>,
    /// Finished floor.
    pub floor: Stated3d<f64>,
    /// From its floor to the next one.
    pub height: Stated3d<f64>,
    /// Where its plan is on the sheet: two opposite corners. `None`: it has no plan.
    pub area: Stated3d<Option<[Vec2; 2]>>,
    /// A point of its plan, and the point of the plan of the storey below it stands over.
    pub align: Stated3d<Option<[Vec2; 2]>>,
    /// Whether the model has it.
    pub used: Stated3d<bool>,
    /// How many equal storeys its plan stands for, from this one up.
    pub repeat: Stated3d<u32>,
    /// Rooms with a floor level of their own.
    pub parts: Stated3d<Vec<StoreyPart3d>>,
    /// What the plan is known by when it was moved on the sheet.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<PlanMark3d>,
}

/// A finding of the checks somebody looked at and does not want to see again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Dismissed3d {
    /// The finding: what it is about and the objects.
    pub finding: String,
    /// What it came from. When that is different the finding is a new one.
    pub cause: String,
    pub reason: String,
}

/// The storeys of a drawing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Storeys3d {
    /// Those of the model from the bottom up, then those that are not used.
    #[serde(deserialize_with = "readable")]
    pub list: Vec<Storey3d>,
    #[serde(skip_serializing_if = "Vec::is_empty", deserialize_with = "readable")]
    pub dismissed: Vec<Dismissed3d>,
    /// The last number given to a storey.
    pub last: u32,
    /// The plans to use were picked: one drawn later is no storey of the model until it is said.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chosen: bool,
    /// How the plans were read, as the scene crate writes it, when that was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<serde_json::Value>,
}

/// The entries of a list that can be read: one that is damaged does not cost the others.
fn readable<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

fn cut(t: &mut String, most: usize) {
    if let Some((i, _)) = t.char_indices().nth(most) {
        t.truncate(i);
    }
    if t.chars().any(char::is_control) {
        *t = t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    }
}

impl<T: Default> Stated3d<T> {
    /// Back to nothing known when the value cannot be one.
    fn keep(&mut self, good: impl Fn(&T) -> bool) {
        if !good(&self.value) {
            *self = Stated3d::default();
        }
        self.sure = if self.sure.is_finite() { self.sure.clamp(0.0, 1.0) } else { 0.0 };
        cut(&mut self.why, MAX_REASON);
        self.reasons.truncate(MAX_CODES);
        for r in &mut self.reasons {
            cut(&mut r.code, MAX_CODE);
            if serde_json::to_string(&r.params).map_or(usize::MAX, |t| t.len()) > 4 * MAX_REASON {
                r.params.clear();
            }
        }
    }
}

fn on_sheet(p: &Vec2) -> bool {
    in_range(p.x) && in_range(p.y)
}

impl Storey3d {
    fn sane(&mut self) {
        cut(&mut self.name.value, MAX_NAME);
        self.name.keep(|_| true);
        self.order.keep(|n| n.unsigned_abs() <= MAX_STOREYS as u32);
        self.floor.keep(|v| in_range(*v));
        self.height.keep(|v| in_range(*v) && *v >= 0.0);
        self.area.keep(|a| a.is_none_or(|a| a.iter().all(on_sheet)));
        self.align.keep(|a| a.is_none_or(|a| a.iter().all(on_sheet)));
        self.used.keep(|_| true);
        self.repeat.keep(|n| (1..=MAX_REPEAT).contains(n));
        self.repeat.value = self.repeat.value.max(1);
        self.parts.value.truncate(MAX_PARTS);
        for p in &mut self.parts.value {
            p.rooms.retain(on_sheet);
            p.rooms.truncate(MAX_PART_ROOMS);
        }
        self.parts.value.retain(|p| in_range(p.floor) && !p.rooms.is_empty());
        self.parts.keep(|_| true);
        self.marks.retain(|m| on_sheet(&m.at));
        self.marks.truncate(MAX_PLAN_MARKS);
    }
}

impl Storeys3d {
    /// Within its limits, whatever a file says: numbers that are numbers, storeys with numbers of
    /// their own, texts of a sensible length.
    pub fn sane(mut self) -> Storeys3d {
        self.list.truncate(MAX_STOREYS);
        let mut seen = std::collections::BTreeSet::new();
        let most = self.list.iter().map(|s| s.id).filter(|i| *i < u32::MAX / 2).max().unwrap_or(0);
        self.last = if self.last < u32::MAX / 2 { self.last.max(most) } else { most };
        for s in &mut self.list {
            s.sane();
            if s.id == 0 || s.id >= u32::MAX / 2 || !seen.insert(s.id) {
                self.last += 1;
                s.id = self.last;
                seen.insert(s.id);
            }
        }
        self.dismissed.truncate(MAX_DISMISSED);
        for d in &mut self.dismissed {
            cut(&mut d.finding, MAX_NAME);
            cut(&mut d.cause, MAX_REASON);
            cut(&mut d.reason, MAX_REASON);
        }
        self
    }

    /// A number no storey has or had.
    pub fn next_id(&mut self) -> u32 {
        self.last = self.last.saturating_add(1);
        self.last
    }

    pub fn get(&self, id: u32) -> Option<&Storey3d> {
        self.list.iter().find(|s| s.id == id)
    }

    /// Those of the model, from the bottom up.
    pub fn used(&self) -> impl DoubleEndedIterator<Item = &Storey3d> {
        self.list.iter().filter(|s| s.used.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nonsense_is_put_within_the_limits_and_the_rest_stays() {
        let good = Storey3d {
            id: 7,
            name: Stated3d::decided("Upstairs".into(), "said"),
            floor: Stated3d::decided(3.2, ""),
            height: Stated3d::decided(3.0, ""),
            area: Stated3d::read(Some([Vec2::ZERO, Vec2::new(4.0, 5.0)]), 0.9, "title"),
            used: Stated3d::read(true, 1.0, ""),
            repeat: Stated3d::read(1, 1.0, ""),
            ..Storey3d::default()
        };
        let bad = Storey3d {
            id: 7,
            name: Stated3d::decided("x\n".repeat(5_000), ""),
            floor: Stated3d { value: f64::NAN, by: StatedBy::Decided, sure: f64::INFINITY, why: "y".repeat(9_999), reasons: Vec::new() },
            height: Stated3d::decided(-4.0, ""),
            order: Stated3d::decided(i32::MIN, ""),
            area: Stated3d::decided(Some([Vec2::new(f64::INFINITY, 0.0), Vec2::ZERO]), ""),
            align: Stated3d::decided(Some([Vec2::new(1e300, 0.0), Vec2::ZERO]), ""),
            repeat: Stated3d::decided(u32::MAX, ""),
            parts: Stated3d::decided(
                vec![StoreyPart3d { floor: f64::NAN, rooms: vec![Vec2::ZERO] }, StoreyPart3d { floor: 1.0, rooms: vec![Vec2::new(f64::NAN, 0.0)] }],
                "",
            ),
            marks: vec![PlanMark3d { handle: Handle(1), at: Vec2::new(f64::NAN, 0.0) }],
            ..Storey3d::default()
        };
        let s = Storeys3d { list: vec![good.clone(), bad, good.clone()], last: u32::MAX, ..Storeys3d::default() }.sane();
        assert_eq!(s.list[0], good);
        assert_eq!(s.list.iter().map(|s| s.id).collect::<Vec<_>>(), [7, 8, 9]);
        assert_eq!(s.last, 9);
        let b = &s.list[1];
        assert_eq!((b.floor.value, b.height.value, b.order.value, b.repeat.value), (0.0, 0.0, 0, 1));
        assert_eq!(b.floor.by, StatedBy::Plan, "it is read from the plan again");
        let long = Storey3d {
            name: Stated3d { reasons: vec![Worded3d::new(&"z".repeat(999), json!({ "a": "b".repeat(9_999) })); 99], ..Stated3d::default() },
            ..Storey3d::default()
        };
        let long = Storeys3d { list: vec![long], ..Storeys3d::default() }.sane();
        let l = &long.list[0].name.reasons;
        assert!(l.len() == MAX_CODES && l[0].code.len() == MAX_CODE && l[0].params.is_empty());
        assert!(b.area.value.is_none() && b.align.value.is_none() && b.parts.value.is_empty() && b.marks.is_empty());
        assert!(b.name.value.chars().count() <= MAX_NAME && !b.name.value.contains('\n'));
        assert_eq!(s.clone().sane(), s, "once is enough");
        // It can be written and read.
        let t = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Storeys3d>(&t).unwrap(), s);
        assert!(Storeys3d { list: vec![good; MAX_STOREYS + 9], ..Storeys3d::default() }.sane().list.len() == MAX_STOREYS);
    }

    #[test]
    fn one_damaged_storey_does_not_cost_the_others() {
        let t = r#"{"list":[{"id":1,"name":{"value":"A","by":"decided"}},{"id":"two"},7,null,{"id":3,"floor":{"value":4.5}}],"dismissed":[{"finding":"x"},5],"last":3}"#;
        let s: Storeys3d = serde_json::from_str(t).unwrap();
        assert_eq!(s.list.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!((s.list[0].name.value.as_str(), s.list[0].name.by, s.list[1].floor.value), ("A", StatedBy::Decided, 4.5));
        assert_eq!(s.dismissed.len(), 1);
    }
}
