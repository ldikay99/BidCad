// Every path's next surface, and what every look at a light brings.

@group(0) @binding(4) var<storage, read_write> paths: array<vec4u>;
@group(0) @binding(5) var<storage, read_write> looks: array<vec4u>;
@group(0) @binding(6) var<storage, read_write> queue: array<u32>;
@group(0) @binding(7) var<storage, read_write> counters: Counters;

@compute @workgroup_size(64)
fn trace(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) lane: u32) {
  if (id.x >= atomicLoad(&counters.alive)) { return; }
  let at = queue[atomicLoad(&counters.flip) * S.run.z + id.x] * ROWS;
  let o = bitcast<vec3f>(paths[at].xyz);
  let d = bitcast<vec3f>(paths[at + 1u].xyz);
  let h = closest(o, d, ground_hit(o, d), lane);
  paths[at + 8u] = vec4u(bitcast<u32>(h.t), h.tri, bitcast<u32>(h.u), bitcast<u32>(h.v));
  if (COPIES) { paths[at + 9u].w = h.copy_; }
}

@compute @workgroup_size(64)
fn look(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) lane: u32) {
  if (id.x >= atomicLoad(&counters.looks)) { return; }
  let a = looks[id.x * LOOK_ROWS];
  let b = looks[id.x * LOOK_ROWS + 1u];
  let c = looks[id.x * LOOK_ROWS + 2u];
  let left = passes(bitcast<vec3f>(a.xyz), bitcast<vec3f>(b.xyz), bitcast<f32>(a.w), b.w, lane);
  if (top3(left) <= 0.0) { return; }
  let light = pack_color(bitcast<vec3f>(c.xyz) * left);
  let at = (c.w >> 2u) * ROWS + 6u;
  switch c.w & 3u {
    case 0u: { paths[at].x = light; }
    case 1u: { paths[at].y = light; }
    default: { paths[at].z = light; }
  }
}
