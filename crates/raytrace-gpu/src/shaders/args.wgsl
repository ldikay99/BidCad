// Counts become numbers of workgroups for the next steps.

struct Counts { next: u32, ended: u32, looks: u32, alive: u32, flip: u32, pixels: u32, rays: u32, seen: u32, places: u32 }
@group(0) @binding(0) var<storage, read_write> counters: Counts;
/// Groups of four words: rays, looks, endings.
@group(0) @binding(1) var<storage, read_write> args: array<vec4u>;

fn groups(n: u32) -> vec4u { return vec4u((n + 63u) / 64u, 1u, 1u, 0u); }

/// After `shade`: looks and endings.
@compute @workgroup_size(1)
fn between() {
  counters.rays += counters.alive;
  counters.seen += counters.looks;
  args[1] = groups(counters.looks);
  args[2] = groups(counters.ended);
}
/// After `begin`: the other half of the queue is next.
@compute @workgroup_size(1)
fn around() {
  counters.alive = counters.next;
  counters.flip = 1u - counters.flip;
  counters.next = 0u;
  counters.ended = 0u;
  counters.looks = 0u;
  args[0] = groups(counters.alive);
}
/// After `start`.
@compute @workgroup_size(1)
fn first() {
  args[0] = groups(counters.alive);
}
