//! Three versions of one object: what the plan gave before (`base`), what it is in the drawing
//! (`mine`) and what the plan gives now (`plan`). Each property is taken from the plan when only
//! the plan changed it, and stays as it is when somebody changed it by hand.

use std::collections::BTreeMap;

use bidcad_doc::{Handle, Model3d, Shape3d};
use bidcad_geom::{Mat4, Vec2};
use serde_json::{Map, Value, json};

use super::doors::{self, Doors};
use super::shape::{Form, Placed, is_upright, set_form};

/// A property of an object, or of an opening or a named part of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prop {
    /// Its name in the definition: "material", "topRadius". Of an opening also "new" and "gone".
    pub key: String,
    /// What people call it.
    word: String,
    of: Of,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Of {
    #[default]
    Whole,
    Opening(&'static str),
    Part(String),
}

impl Prop {
    pub fn new(key: &str) -> Self {
        Prop { key: key.into(), word: key.into(), of: Of::Whole }
    }
    fn field(key: &str) -> Self {
        let key = if let "w" | "d" | "h" | "id" = key { word(key) } else { key };
        Prop { key: key.into(), word: word(key).into(), of: Of::Whole }
    }
    fn part(key: &str, part: &str) -> Self {
        Prop { of: Of::Part(part.into()), ..Prop::new(key) }
    }
    pub fn opening(key: &str, what: &'static str) -> Self {
        Prop { of: Of::Opening(what), ..Prop::new(key) }
    }
    pub fn json(&self) -> Value {
        match &self.of {
            Of::Whole => json!({ "property": self.key }),
            Of::Opening(o) => json!({ "property": self.key, "opening": o }),
            Of::Part(p) => json!({ "property": self.key, "part": p }),
        }
    }
}

impl std::fmt::Display for Prop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (&self.of, self.key.as_str()) {
            (Of::Whole, _) => write!(f, "{}", self.word),
            (Of::Part(p), _) => write!(f, "{} of its {p}", self.word),
            (Of::Opening(o), "new") => write!(f, "new {o}"),
            (Of::Opening(o), "gone") => write!(f, "{o} taken out"),
            (Of::Opening(o), _) => write!(f, "{} of a {o}", self.word),
        }
    }
}

/// Something to say about an object: its code and what goes into it, for an interface in another
/// language, and the same in a whole sentence without the name of the object.
#[derive(Clone, Debug)]
pub struct Remark {
    pub code: &'static str,
    pub params: Value,
    pub text: String,
}

/// What an object becomes.
#[derive(Clone, Debug, Default)]
pub struct Merged {
    pub model: Model3d,
    /// The properties taken from the plan.
    pub changed: Vec<Prop>,
    /// The properties that changed on both sides: they stay as they were made by hand.
    pub clash: Vec<Prop>,
    pub notes: Vec<Remark>,
}

pub struct Sides<'a> {
    pub base: &'a Model3d,
    pub mine: &'a Model3d,
    pub plan: &'a Model3d,
    /// The objects of the plan each opening comes from.
    pub base_from: &'a [Vec<Handle>],
    pub plan_from: &'a [Vec<Handle>],
    /// What counts as the same place, drawing units.
    pub tol: f64,
    /// A metre in drawing units.
    pub metre: f64,
}

/// Which side a property is taken from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Take {
    Mine,
    Plan,
}

impl Merged {
    /// Decide a property from what is the same.
    pub fn take(&mut self, what: Prop, plan_same: bool, mine_same: bool, agree: bool) -> Take {
        if plan_same || agree {
            return Take::Mine;
        }
        let list = if mine_same { &mut self.changed } else { &mut self.clash };
        if !list.contains(&what) {
            list.push(what);
        }
        if mine_same { Take::Plan } else { Take::Mine }
    }
    fn plain<T: PartialEq + Clone>(&mut self, what: Prop, base: &T, mine: &T, plan: &T) -> T {
        match self.take(what, plan == base, mine == base, mine == plan) {
            Take::Mine => mine.clone(),
            Take::Plan => plan.clone(),
        }
    }
    fn texts(
        &mut self,
        what: &dyn Fn(&str) -> Prop,
        base: &BTreeMap<String, String>,
        mine: &BTreeMap<String, String>,
        plan: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String> {
        let mut out = mine.clone();
        for k in base.keys().chain(plan.keys()) {
            let v = self.plain(what(k), &base.get(k), &mine.get(k), &plan.get(k));
            match v {
                Some(v) => out.insert(k.clone(), v.clone()),
                None => out.remove(k),
            };
        }
        out
    }
}

/// The same number, apart from the noise of a calculation.
fn near(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-9 + 1e-6 * a.abs().min(b.abs())
}

fn alike(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64().zip(y.as_f64()).is_some_and(|(x, y)| near(x, y)),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| alike(a, b)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, a)| y.get(k).is_some_and(|b| alike(a, b))),
        _ => a == b,
    }
}

/// What people call a field of a definition.
fn word(key: &str) -> &str {
    match key {
        "w" => "width",
        "d" => "depth",
        "h" => "height",
        "id" => "component",
        "kind" => "kind",
        "fov" => "width of the picture",
        "color" => "colour",
        "topRadius" => "top radius",
        "tube" => "radius of the tube",
        "run" => "length",
        "corner" => "radius of the corners",
        "ridge" => "direction of the ridge",
        "angle" => "slope",
        _ => key,
    }
}

/// The plain fields of a definition, each by itself.
fn fields(m: &mut Merged, base: &Value, mine: &Value, plan: &Value, depth: usize) -> Value {
    let (Value::Object(b), Value::Object(h), Value::Object(p)) = (base, mine, plan) else { return mine.clone() };
    let mut out: Map<String, Value> = h.clone();
    let none = Value::Null;
    for k in b.keys().chain(p.keys().filter(|k| !b.contains_key(*k))) {
        let (x, y, z) = (b.get(k).unwrap_or(&none), h.get(k).unwrap_or(&none), p.get(k).unwrap_or(&none));
        if depth < 4 && x.is_object() && y.is_object() && z.is_object() {
            out.insert(k.clone(), fields(m, x, y, z, depth + 1));
            continue;
        }
        if m.take(Prop::field(k), alike(x, z), alike(x, y), alike(y, z)) == Take::Plan {
            if z.is_null() {
                out.remove(k);
            } else {
                out.insert(k.clone(), z.clone());
            }
        }
    }
    Value::Object(out)
}

/// The fields of a definition besides where it lies and, in a wall, its openings.
fn plain_fields(s: &Shape3d) -> Value {
    let mut v = serde_json::to_value(s).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        let place: &[&str] = match s {
            Shape3d::Wall { .. } => &["path", "closed", "openings"],
            Shape3d::Extrude { .. } | Shape3d::Slab { .. } => &["profile"],
            Shape3d::Roof { .. } => &["outline"],
            Shape3d::Railing { .. } | Shape3d::Run { .. } => &["path"],
            _ => &[],
        };
        for k in place {
            o.remove(*k);
        }
    }
    v
}

/// A definition from its plain fields, with the place of `like`.
fn with_fields(mut v: Value, like: &Shape3d) -> Option<Shape3d> {
    let mut full = serde_json::to_value(like).ok()?;
    let (Some(f), Some(o)) = (full.as_object_mut(), v.as_object_mut()) else { return None };
    // Of the fields of `like` only the ones that say where it lies are kept.
    for k in plain_fields(like).as_object()?.keys() {
        f.remove(k);
    }
    f.append(o);
    serde_json::from_value(full).ok()
}

/// How far a placement turns and tilts, without where it is.
fn turn_same(a: &Mat4, b: &Mat4) -> bool {
    let part = |m: &Mat4| m.m.iter().take(3).flat_map(|r| r.iter().take(3).copied().collect::<Vec<_>>()).collect::<Vec<f64>>();
    part(a).iter().zip(part(b)).all(|(x, y)| (x - y).abs() <= 1e-7)
}

fn place(m: &Mat4) -> Vec2 {
    Vec2::new(m.m[0][3], m.m[1][3])
}

fn put(m: &mut Mat4, at: Vec2) {
    m.m[0][3] = at.x;
    m.m[1][3] = at.y;
}

/// Where the outline of a merged object comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outline {
    /// As it was.
    Mine,
    /// As it was, moved together with the plan.
    Moved,
    Plan,
}

/// The place and the outline of what is drawn where it lies.
fn outline(m: &mut Merged, s: &Sides) -> (Placed, Outline) {
    let (b, h, p) = (Placed::of(s.base), Placed::of(s.mine), Placed::of(s.plan));
    let what = if matches!(b.form, Form::Path { .. } | Form::Line(_)) { "path" } else { "outline" };
    let flat = is_upright(&b.at) && is_upright(&h.at) && is_upright(&p.at);
    let plan_same = b.same(&p, s.tol);
    let mine_same = b.same(&h, s.tol);
    if plan_same || mine_same || !flat || h.same(&p, s.tol) {
        return match m.take(Prop::new(what), plan_same, mine_same, h.same(&p, s.tol)) {
            Take::Mine => (h, Outline::Mine),
            Take::Plan => (p, Outline::Plan),
        };
    }
    // The whole of it moved in the plan, and only its form was changed by hand.
    if let Some(by) = b.moved_to(&p, s.tol)
        && b.moved_to(&h, s.tol).is_none()
    {
        m.changed.push(Prop::new("position"));
        return (h.moved(by), Outline::Moved);
    }
    // Its edge on one side, its holes on the other.
    let zero = Vec2::ZERO;
    let (edge, holes) = (b.same_outer(&h, zero, s.tol), b.same_holes(&h, zero, s.tol));
    let (plan_edge, plan_holes) = (b.same_outer(&p, zero, s.tol), b.same_holes(&p, zero, s.tol));
    let both = if edge && plan_holes {
        p.with_holes_of(&h)
    } else if holes && plan_edge {
        h.with_holes_of(&p)
    } else {
        None
    };
    if let Some(x) = both {
        m.changed.push(Prop::new(what));
        return (x, Outline::Plan);
    }
    m.clash.push(Prop::new(what));
    (h, Outline::Mine)
}

/// One object from its three versions.
pub fn merge(s: &Sides) -> Merged {
    let (b, h, p) = (s.base, s.mine, s.plan);
    let mut m = Merged::default();
    let name = m.plain(Prop::new("name"), &b.name, &h.name, &p.name);
    let category = m.plain(Prop::new("category"), &b.category, &h.category, &p.category);
    let material = m.plain(Prop::new("material"), &b.material, &h.material, &p.material);
    let parts = m.texts(&|k| Prop::part("material", k), &b.parts, &h.parts, &p.parts);
    let info = m.texts(&Prop::new, &b.info, &h.info, &p.info);
    let (shape, placement) = solid(&mut m, s);
    m.model = Model3d { name, category, shape, placement, material, parts, info };
    if h == b && !m.changed.is_empty() {
        // Nothing was done by hand: it is what the plan gives, to the last digit.
        m.model = p.clone();
        m.notes.clear();
    }
    m
}

fn solid(m: &mut Merged, s: &Sides) -> (Shape3d, Mat4) {
    let (b, h, p) = (s.base, s.mine, s.plan);
    let kind = std::mem::discriminant::<Shape3d>;
    if b.shape == p.shape && b.placement == p.placement {
        return (h.shape.clone(), h.placement);
    }
    if kind(&h.shape) != kind(&b.shape) || kind(&b.shape) != kind(&p.shape) {
        // Somebody made something else of it.
        let same = |x: &Model3d, y: &Model3d| x.shape == y.shape && x.placement == y.placement;
        return match m.take(Prop::new("shape"), false, same(b, h), false) {
            Take::Mine => (h.shape.clone(), h.placement),
            Take::Plan => (p.shape.clone(), p.placement),
        };
    }
    let z = |x: &Model3d| x.placement.m[2][3];
    let height = match m.take(Prop::new("elevation"), (z(b) - z(p)).abs() <= s.tol, (z(b) - z(h)).abs() <= s.tol, (z(h) - z(p)).abs() <= s.tol) {
        Take::Mine => z(h),
        Take::Plan => z(p),
    };
    let own = Placed::of(b).form;
    let (from, mut at, form) = if own == Form::Point {
        let xy = |x: &Model3d| place(&x.placement);
        let same = |x: &Model3d, y: &Model3d| xy(x).dist(xy(y)) <= s.tol;
        let mut at = h.placement;
        if m.take(Prop::new("position"), same(b, p), same(b, h), same(h, p)) == Take::Plan {
            put(&mut at, xy(p));
        }
        let turned = |x: &Model3d, y: &Model3d| turn_same(&x.placement, &y.placement);
        if m.take(Prop::new("direction"), turned(b, p), turned(b, h), turned(h, p)) == Take::Plan {
            let to = place(&at);
            at = p.placement;
            put(&mut at, to);
        }
        (Outline::Mine, at, None)
    } else {
        let (placed, from) = outline(m, s);
        (from, placed.at, Some(placed.form))
    };
    at.m[2][3] = height;
    let mut shape = h.shape.clone();
    let (x, y, z) = (plain_fields(&b.shape), plain_fields(&h.shape), plain_fields(&p.shape));
    if !alike(&x, &z) {
        let mut v = fields(m, &x, &y, &z, 0);
        let id = |v: &Value| v.get("id").cloned();
        // Another component has other sizes: those of the old one mean nothing to it.
        if id(&x) != id(&z)
            && id(&v) == id(&z)
            && let (Some(own), Some(of)) = (v.get_mut("params").and_then(Value::as_object_mut), z.get("params").and_then(Value::as_object))
        {
            own.retain(|k, _| of.contains_key(k));
        }
        if let Some(s) = with_fields(v, &h.shape) {
            shape = s;
        }
    }
    if let Some(f) = form {
        set_form(&mut shape, f);
    }
    let of = |x: &'_ Model3d| if let Shape3d::Wall { openings, .. } = &x.shape { openings.clone() } else { Vec::new() };
    let to = Placed { at, form: super::shape::form(&shape) };
    if let Shape3d::Wall { openings, height, .. } = &mut shape {
        *openings = doors::merge(m, s, &Doors { base: &of(b), mine: &of(h), plan: &of(p), to: &to, height: *height, from });
    }
    (shape, at)
}
