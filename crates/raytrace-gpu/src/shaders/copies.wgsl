// Objects of the same form have their triangles once, in the coordinates of the mesh. A copy has eight
// rows behind the triangles: three that lead into the mesh and three that lead back, then the first node
// of the form, the object's frame and how much larger it is placed (negative: mirrored), and the height
// over which nothing of it is there yet, in a film in which it is built, with the light of the cut there. One row for each
// part follows: its material and its lamp. A triangle of a form has the number of its part where others
// have their material.
//
// (COPIES, whether the scene has any, is put in front of this file: without them nothing of this is left.)

const COPY_ROWS = 8u;
/// In a hit: where the object is cut, seen from above.
const CUT = 0x80000000u;

fn copy_row(c: u32, k: u32) -> vec4f { return bitcast<vec4f>(tris[c + k]); }
/// Three rows from `k` on applied to a point (`w` 1) or a direction (0).
fn copy_across(c: u32, k: u32, p: vec4f) -> vec3f { return vec3f(dot(copy_row(c, k), p), dot(copy_row(c, k + 1u), p), dot(copy_row(c, k + 2u), p)); }
/// A normal of the mesh in the scene, not of unit length.
fn copy_normal(c: u32, n: vec3f) -> vec3f { return copy_row(c, 0u).xyz * n.x + copy_row(c, 1u).xyz * n.y + copy_row(c, 2u).xyz * n.z; }
fn copy_larger(c: u32) -> f32 { return bitcast<f32>(tris[c + 6u].z); }
/// The row of the part a triangle belongs to.
fn copy_part(c: u32, mat: u32) -> vec4u { return tris[c + COPY_ROWS + (mat & MATERIAL)]; }
/// Where a ray is under the height at which a copy is cut: from and to.
fn copy_under(c: u32, o: vec3f, d: vec3f, tmax: f32) -> vec2f {
  let far = bitcast<f32>(tris[c + 7u].x) - o.z;
  if (d.z < 0.0) { return vec2f(max(far / d.z, 0.0), tmax); }
  if (d.z > 0.0) { return vec2f(0.0, min(tmax, far / d.z)); }
  return vec2f(0.0, select(tmax, 0.0, far < 0.0));
}
