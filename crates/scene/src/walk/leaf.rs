//! Leaves of doors that let people through: they open by themselves ahead of whoever walks.

use std::collections::HashSet;

use bidcad_doc::Handle;

use crate::tour::Door;
use crate::{Node, SceneMesh};

/// Open this far a leaf is out of the way, and stays where it is.
pub const OPEN: f64 = 0.75;

/// The openings whose leaves are not in the way.
pub(super) fn passable(doors: &[Door]) -> HashSet<(Handle, u32)> {
    doors.iter().map(|d| (d.wall, d.index as u32)).collect()
}

/// Triangles of a node without the leaves that open by themselves.
pub(super) fn without(node: &Node, mesh: &SceneMesh, doors: &HashSet<(Handle, u32)>) -> Vec<[u32; 3]> {
    let gone = |of: u32, share: f64| share.abs() < OPEN && doors.contains(&(node.handle, of));
    mesh.without(|m| gone(m.of, m.share)).into_iter().map(|t| t.1).collect()
}
