//! Rooms as people call them: "the kitchen" of a house whose kitchen, dining and living room are one, in the
//! words of several languages.

use bidcad_doc::{Drawing, EntityKind, Handle, Shape3d};

use super::Room;
use crate::build::mat;
use crate::plan::RoomKind;
use crate::plan::words::{room_kind, room_kinds};

/// What makes a part of a room what it is, the best first: of the second list only what is there without the first.
fn makes(k: RoomKind) -> [&'static [&'static str]; 2] {
    match k {
        RoomKind::Kitchen => [&["kitchen.", "cooktop", "range", "stool.bar"], &["cabinet.base", "refrigerator", "oven"]],
        RoomKind::Living => [&["sofa", "armchair", "chair.lounge", "table.coffee"], &["tv.", "fireplace"]],
        RoomKind::Dining => [&["table.dining", "table.round", "chair.dining", "set.dining"], &[]],
        RoomKind::Study => [&["desk", "chair.office"], &["bookcase"]],
        RoomKind::Bedroom => [&["bed", "nightstand"], &["wardrobe"]],
        _ => [&[], &[]],
    }
}

/// The largest room, not one of `taken`, that is or has what `word` says in any language: "cocina" is the kitchen.
pub fn room_for<'a>(rooms: &'a [Room], word: &str, taken: &[Handle]) -> Option<&'a Room> {
    let kind = room_kind(word)?;
    let free = || rooms.iter().filter(|r| !taken.contains(&r.handle));
    // One that is only that goes before one that has it as well.
    free().find(|r| room_kinds(&r.name) == [kind]).or_else(|| free().find(|r| room_kinds(&r.name).contains(&kind)))
}

/// The things of the part of a room that `word` names; none when the room is nothing else, or has none.
pub fn part_of_room(d: &Drawing, r: &Room, word: &str) -> Vec<Handle> {
    let Some(kind) = room_kind(word).filter(|_| room_kinds(word).len() == 1 && room_kinds(&r.name).len() > 1) else { return Vec::new() };
    let k = crate::metres_per_unit(d);
    let here: Vec<(Handle, &str)> = d
        .model
        .iter()
        .filter(|e| d.is_visible(e))
        .filter_map(|e| match &e.kind {
            EntityKind::Model3d(m) if mat::is_usable(&m.placement) => match &m.shape {
                Shape3d::Component { id, .. } => {
                    let at = mat::origin(&m.placement) * k;
                    (r.holds(at.xy()) && (-0.3..2.6).contains(&(at.z - r.z))).then_some((e.handle, id.as_str()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    makes(kind)
        .into_iter()
        .map(|list| here.iter().filter(|(_, id)| list.iter().any(|w| id.starts_with(w))).map(|(h, _)| *h).collect::<Vec<_>>())
        .find(|l| !l.is_empty())
        .unwrap_or_default()
}
