/// The colour in the guides of a lamp that is seen itself: more than any surface has.
const GLOW = 2.0;
/// An average colour above this shows a lamp.
const LAMP = 1.02;
const STEPS_OF_COLOR = vec3f(1023.0, 1023.0, 511.0);

/// What a pixel shows: samples, distance, colour and direction of its first surfaces, averages.
/// Stored distances are negative while all that is known is a pane that reflects.
struct Guide { count: f32, depth: f32, albedo: vec3f, normal: vec3f }

fn pack_guide(g: Guide, round_by: f32) -> vec4u {
  // Averages of many samples move by less than a step: each time rounded by chance, they still arrive.
  let c = vec3u(clamp(g.albedo, vec3f(0.0), vec3f(GLOW)) * STEPS_OF_COLOR + round_by);
  return vec4u(bitcast<u32>(g.depth), c.x | (c.y << 11u) | (c.z << 22u), pack2x16snorm(g.normal.xy),
    (pack2x16snorm(vec2f(g.normal.z, 0.0)) & 0xffffu) | (u32(min(g.count, 65535.0)) << 16u));
}
fn unpack_guide(p: vec4u) -> Guide {
  let c = vec3f(f32(p.y & 2047u), f32((p.y >> 11u) & 2047u), f32(p.y >> 22u)) / STEPS_OF_COLOR;
  return Guide(f32(p.w >> 16u), abs(bitcast<f32>(p.x)), c, vec3f(unpack2x16snorm(p.z), unpack2x16snorm(p.w).x));
}
