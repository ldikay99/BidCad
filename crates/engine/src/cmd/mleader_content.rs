//! MLEADER's leader types (straight, spline, none) and block content: applied to the multileader
//! `mleader_kind` builds, for the prompt machine and the JSON form.

use bidcad_doc::{Entity, EntityKind, Handle, Insert};
use bidcad_geom::{Vec2, Vec3};
use serde_json::{Map, Value};

use super::{bad, str_param};
use crate::{EngineError, LeaderType, Result, Session};

/// The most attribute values one multileader block takes from the JSON form.
const MAX_ATTRIBUTE_VALUES: usize = 1024;

/// How the multileader differs from a straight leader with text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Content {
    pub leader: LeaderType,
    /// Block content: the block name, and whether its extents centre (rather than its insertion
    /// point) attaches to the end of the landing.
    pub block: Option<(String, bool)>,
    /// The block's attribute values by tag; an attribute left out shows its default value.
    pub attributes: Map<String, Value>,
}

/// A block MLEADER can use as content: defined, and not an anonymous (`*`) block.
pub(super) fn block_name(s: &Session, name: &str) -> Result<String> {
    let name = name.trim();
    match s.doc()?.block(name) {
        Some(b) if !b.name.starts_with('*') => Ok(b.name.clone()),
        _ => Err(EngineError::Other(format!("Block \"{name}\" not found."))),
    }
}

/// Apply the leader type and block content to a multileader from `mleader_kind`.
pub(super) fn apply(s: &Session, k: EntityKind, c: &Content) -> Result<EntityKind> {
    let EntityKind::MLeader(mut m) = k else { return Ok(k) };
    m.spline = c.leader == LeaderType::Spline;
    let land = m.landing.xy();
    // The side the content sits on, as `mleader_kind` chose it for the text.
    let dir = if m.leaders.first().and_then(|l| l.first()).is_some_and(|a| a.x > land.x) { -1.0 } else { 1.0 };
    if c.leader == LeaderType::None {
        // Content only, at the picked location (text from its top left corner).
        m.leaders.clear();
        m.dogleg = 0.0;
        if let Some(t) = &mut m.text {
            t.insert = m.landing;
            t.attach = 1;
        }
    }
    if let Some((name, center)) = &c.block {
        let anchor = land + Vec2::new(m.dogleg * dir, 0.0);
        let mut ins = Insert {
            block: name.clone(),
            insert: Vec3::new(anchor.x, anchor.y, m.landing.z),
            scale: Vec3::new(1.0, 1.0, 1.0),
            rotation: 0.0,
            attribs: Vec::new(),
            cols: 1,
            rows: 1,
            col_spacing: 0.0,
            row_spacing: 0.0,
        };
        if *center {
            // Move the block so the centre of its extents lands on the anchor.
            let d = s.doc()?;
            let probe = Entity { handle: Handle(0), common: Default::default(), kind: EntityKind::Insert(ins.clone()) };
            let b = bidcad_doc::entity_bounds(d, &probe, 0);
            if !b.is_empty() {
                let c = b.center();
                if c.is_finite() {
                    ins.insert = Vec3::new(ins.insert.x + anchor.x - c.x, ins.insert.y + anchor.y - c.y, ins.insert.z);
                }
            }
        }
        // The attributes go where the reference finally sits, filled like INSERT fills them.
        if let Some(blk) = s.doc()?.block(name) {
            ins.attribs = super::blocks::reference_attribs(blk, &ins, &c.attributes);
        }
        m.text = None;
        m.block = Some(ins);
    }
    Ok(EntityKind::MLeader(m))
}

/// `leaderType` ("straight" | "spline" | "none"), `block` (a block name) and `blockAttach`
/// ("center" | "insertion") from the JSON form.
pub(super) fn json_content(s: &Session, p: &Value) -> Result<Content> {
    let leader = match str_param(p, "leaderType").map(str::to_ascii_lowercase).as_deref() {
        None | Some("straight") => LeaderType::Straight,
        Some("spline") => LeaderType::Spline,
        Some("none") => LeaderType::None,
        Some(_) => return Err(bad("mleader", "`leaderType` must be \"straight\", \"spline\" or \"none\"")),
    };
    let block = match str_param(p, "block") {
        None => None,
        Some(n) => {
            let center = match str_param(p, "blockAttach").map(str::to_ascii_lowercase).as_deref() {
                None | Some("center") => true,
                Some("insertion") => false,
                Some(_) => return Err(bad("mleader", "`blockAttach` must be \"center\" or \"insertion\"")),
            };
            Some((block_name(s, n).map_err(|e| bad("mleader", e.to_string()))?, center))
        }
    };
    // `attributes` ({TAG: value}); `attribs` is accepted as INSERT spells it.
    let attributes = match p.get("attributes").or_else(|| p.get("attribs")).filter(|v| !v.is_null()) {
        None => Map::new(),
        Some(Value::Object(o)) => {
            if block.is_none() {
                return Err(bad("mleader", "`attributes` needs block content (`block`)"));
            }
            if o.len() > MAX_ATTRIBUTE_VALUES {
                return Err(bad("mleader", format!("at most {MAX_ATTRIBUTE_VALUES} attribute values")));
            }
            if let Some((k, _)) = o.iter().find(|(_, v)| !matches!(v, Value::String(_) | Value::Number(_) | Value::Bool(_))) {
                return Err(bad("mleader", format!("attribute `{k}` must be text or a number")));
            }
            o.clone()
        }
        Some(_) => return Err(bad("mleader", "`attributes` must be an object {TAG: value}")),
    };
    Ok(Content { leader, block, attributes })
}

/// The tags in `values` that block `name` has no (non-constant) attribute for.
pub(super) fn unknown_tags(s: &Session, name: &str, values: &Map<String, Value>) -> Vec<String> {
    let tags = super::blocks::block_attdefs(s, name);
    values.keys().filter(|k| !tags.iter().any(|(t, _, _)| t.eq_ignore_ascii_case(k))).cloned().collect()
}
