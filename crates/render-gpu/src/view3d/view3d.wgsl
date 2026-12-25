// Positions are metres relative to the build origin; depth is reversed (1 near, 0 far).
struct Frame {
  clip: array<vec4f, 4>, // rows, for positions relative to the eye
  sun_clip: array<vec4f, 3>, // rows
  eye: vec4f, // w: 1 perspective, 0 parallel
  right: vec4f, // w: half width (at depth 1 in perspective)
  up: vec4f,
  fwd: vec4f, // w: depth where stored depths start
  size: vec4f, // target px, 1 / target px
  sun_dir: vec4f, // w: 1 when it casts shadows
  sun: vec4f, // w: ambient occlusion strength
  around: array<vec4f, 6>, // light of the sky and the ground on a surface facing +x, -x, +y, -y, +z, -z
  below: vec4f, // light from below the horizon, w: shadow texel in metres
  room: vec4f, // light in rooms, w: exposure
  roof: vec4f, // middle and 1 / half side of the map of roofs, w: 1 when there is one
  high: vec4f, // its top and 1 / depth, exposure in rooms and in the open (times that of the frame)
  haze: vec4f, // horizontal direction of the sun, metres until the ground is lost in the haze, 1 for a real sky
  top: vec4f, // display colours from here on
  bottom: vec4f,
  ink: vec4f,
  cap: vec4f,
  selected: vec4f,
  hovered: vec4f,
  ground: vec4f, // level, fade radius, cell, fill opacity
  mid: vec4f, // fade centre, drawing origin
  opt: vec4f, // style, edge half width px, edge depth bias, 1 linear output, 2 light
  cut: vec4f, // plane count, outline px, push of one object over another: share of the distance, step of depth
  planes: array<vec4f, 8>,
  place: vec4f, // what makes a position the place in the drawing, the moment in seconds
  shift: vec4f, // how far the picture is moved within a pixel (clip space)
}
struct Material {
  color: vec4f, // linear, w: opacity
  emit: vec4f, // linear, w: roughness
  prop: vec4f, // metallic, reflectance, clear coat, textured
  uv: vec4f, // repeats per metre, bump, 1 for a pattern that never repeats (a lawn)
}
@group(0) @binding(0) var<uniform> f: Frame;
// Lists, 1024 texels in a row: four for an object, the material of each part of each object, four for a material.
@group(0) @binding(1) var objects: texture_2d<f32>;
@group(0) @binding(2) var dresses: texture_2d<u32>;
@group(0) @binding(3) var looks: texture_2d<f32>;
@group(1) @binding(0) var sun_map: texture_depth_2d;
@group(1) @binding(1) var sun_cmp: sampler_comparison;
@group(1) @binding(2) var img: texture_2d<f32>;
@group(1) @binding(3) var img2: texture_2d<f32>;
@group(1) @binding(4) var smooth_s: sampler;
@group(1) @binding(5) var roof_map: texture_depth_2d;
@group(1) @binding(6) var sky_t: texture_2d<f32>;
@group(2) @binding(0) var<uniform> m: Material;
@group(2) @binding(1) var base_t: texture_2d<f32>; // sRGB colour, roughness
@group(2) @binding(2) var bump_t: texture_2d<f32>;
@group(2) @binding(3) var tile_s: sampler;

struct Vert {
  @location(0) pos: vec3f,
  @location(1) oct: vec2f,
  @location(2) uv: vec2f,
  @location(3) tag: u32, // which part of its mesh, and from bit 12 on the number of a mesh that is drawn with others
}
// An object: the rows of its matrix, and what it is like.
struct Inst {
  a: vec4f,
  b: vec4f,
  c: vec4f,
  color: vec4f, // w: how high it is built
  flags: u32, // 1 selected, 2 hovered, 4 mirrored, from 256 on how many it is laid over
  dress: u32, // where the materials of its parts begin
}
struct V {
  // The same corners give the same depth in every program: some draw depths only.
  @builtin(position) @invariant at: vec4f,
  @location(0) w: vec3f,
  @location(1) n: vec3f,
  @location(2) uv: vec2f,
  @location(3) @interpolate(flat) color: vec4f,
  @location(4) @interpolate(flat) flags: u32,
  @location(5) @interpolate(flat) look: u32, // its material in the list
}

fn object(node: u32, tag: u32) -> Inst {
  let k = node + (tag >> 12u);
  let at = vec2u((k & 255u) * 4u, k >> 8u);
  let last = textureLoad(objects, at + vec2u(3u, 0u), 0);
  let rgb = u32(last.x);
  var i: Inst;
  i.a = textureLoad(objects, at, 0);
  i.b = textureLoad(objects, at + vec2u(1u, 0u), 0);
  i.c = textureLoad(objects, at + vec2u(2u, 0u), 0);
  i.color = vec4f(vec3f(f32(rgb >> 16u), f32((rgb >> 8u) & 255u), f32(rgb & 255u)) / 255.0, last.w);
  i.flags = u32(last.y);
  i.dress = u32(last.z);
  return i;
}
fn material(k: u32) -> Material {
  let at = vec2u((k & 255u) * 4u, k >> 8u);
  return Material(
    textureLoad(looks, at, 0),
    textureLoad(looks, at + vec2u(1u, 0u), 0),
    textureLoad(looks, at + vec2u(2u, 0u), 0),
    textureLoad(looks, at + vec2u(3u, 0u), 0),
  );
}
fn unoct(e: vec2f) -> vec3f {
  let z = 1.0 - abs(e.x) - abs(e.y);
  let t = max(-z, 0.0);
  return normalize(vec3f(e.x - select(-t, t, e.x >= 0.0), e.y - select(-t, t, e.y >= 0.0), z));
}
fn oct(n: vec3f) -> vec2f {
  let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
  let q = (1.0 - abs(p.yx)) * select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
  return select(p, q, n.z < 0.0);
}
fn place(i: Inst, p: vec3f) -> vec3f {
  let q = vec4f(p, 1.0);
  return vec3f(dot(i.a, q), dot(i.b, q), dot(i.c, q));
}
fn to_clip(w: vec3f) -> vec4f {
  let q = vec4f(w - f.eye.xyz, 1.0);
  return vec4f(dot(f.clip[0], q), dot(f.clip[1], q), dot(f.clip[2], q), dot(f.clip[3], q));
}
// Pushed towards the eye by so many steps: who wins where two faces are in one plane. It stays in place in the picture.
fn over(p: vec4f, steps: f32) -> vec4f {
  let share = select(f.cut.z * 0.03, p.z * f.cut.z, f.eye.w > 0.5);
  return vec4f(p.xy, p.z + steps * (share + f.cut.w * p.w), p.w);
}
fn to_sun(w: vec3f) -> vec3f {
  let q = vec4f(w, 1.0);
  return vec3f(dot(f.sun_clip[0], q), dot(f.sun_clip[1], q), dot(f.sun_clip[2], q));
}
// Unit vector from a point to the viewer.
fn to_eye(w: vec3f) -> vec3f {
  return normalize(select(-f.fwd.xyz, f.eye.xyz - w, f.eye.w > 0.5));
}
fn is_cut(w: vec3f) -> bool {
  for (var i = 0; i < i32(f.cut.x); i++) {
    if dot(f.planes[i], vec4f(w, 1.0)) < 0.0 { return true; }
  }
  return false;
}
// Cut away by the section, or higher than its object is built so far.
fn is_gone(v: V) -> bool { return v.w.z > v.color.w || is_cut(v.w); }
fn to_linear(c: vec3f) -> vec3f {
  return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}
fn to_srgb(c: vec3f) -> vec3f {
  return select(1.055 * pow(max(c, vec3f(1e-6)), vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}
// A display colour with coverage, premultiplied for the target.
fn put(c: vec3f, a: f32) -> vec4f {
  if f.opt.w > 1.5 {
    // Light for a film, less than 1: a lamp beside a wall gives a smooth edge. `light` in cinema.wgsl undoes it.
    let x = to_linear(c);
    return vec4f(x / (1.0 + max(x.r, max(x.g, x.b))) * a, a);
  }
  return vec4f(select(c, to_linear(c), f.opt.w > 0.5) * a, a);
}
// From light to a display colour as the path tracer does it: only the brightest third bends, colours keep their
// hue, and far beyond white they fade to white.
fn film(c: vec3f, exposure: f32) -> vec3f {
  let x = max(c, vec3f(0.0)) * exposure;
  // A film bends the light itself, once all of it is there.
  if f.opt.w > 1.5 { return to_srgb(x); }
  let peak = max(x.r, max(x.g, x.b));
  let t = max(peak - 0.7, 0.0) / 0.3;
  let top = min(select(peak, 0.7 + 0.3 * t * (1.0 + t * 0.00131) / (1.0 + t), peak > 0.7), 1.0);
  let y = x * (top / max(peak, 1e-6));
  return to_srgb(mix(vec3f(top), y, 1.0 / (1.0 + 0.3 * max(peak - top, 0.0))));
}
// Exposure where a share of the light is that of a room.
fn exposure(inside: f32) -> f32 {
  return f.room.w * mix(f.high.w, f.high.z, inside);
}
// A pixel's worth of noise hides the steps of a slow gradient.
fn grain(p: vec2f) -> f32 {
  return (fract(52.98 * fract(dot(p, vec2f(0.0671, 0.00584)))) - 0.5) / 255.0;
}
// Light of the sky, that of the horizon for directions below it.
fn sky(d: vec3f) -> vec3f {
  let c = dot(d.xy, f.haze.xy) / max(length(d.xy), 1e-5);
  let uv = vec2f(acos(clamp(c, -1.0, 1.0)) * 0.3183099 * 31.0 + 0.5, sqrt(max(d.z, 0.0)) * 47.0 + 0.5);
  return textureSampleLevel(sky_t, smooth_s, uv / vec2f(32.0, 48.0), 0.0).rgb;
}
// Light on a surface from the sky and the ground.
fn around(n: vec3f) -> vec3f {
  let q = n * n;
  let x = select(f.around[1].rgb, f.around[0].rgb, n.x > 0.0);
  let y = select(f.around[3].rgb, f.around[2].rgb, n.y > 0.0);
  let z = select(f.around[5].rgb, f.around[4].rgb, n.z > 0.0);
  return x * q.x + y * q.y + z * q.z;
}
// Light in a room: a little different on every side, or its corners vanish.
fn room(n: vec3f) -> vec3f {
  return f.room.rgb * (1.0 + dot(n, vec3f(0.10, -0.06, 0.12)));
}

@vertex fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}
// From the eye through a pixel. A parallel view looks along one direction: its sky is that of a wide lens.
fn through(p: vec2f) -> vec3f {
  let s = (p * f.size.zw * 2.0 - 1.0) * vec2f(1.0, -1.0) - f.shift.xy;
  let k = select(vec2f(0.4 * f.size.x * f.size.w, 0.4), vec2f(f.right.w, f.up.w), f.eye.w > 0.5);
  return normalize(f.fwd.xyz + f.right.xyz * s.x * k.x + f.up.xyz * s.y * k.y);
}
@fragment fn fs_back(@builtin(position) p: vec4f) -> @location(0) vec4f {
  if f.haze.w < 0.5 {
    return put(mix(f.top.rgb, f.bottom.rgb, smoothstep(0.0, 1.0, p.y * f.size.w)) + grain(p.xy), 1.0);
  }
  let d = through(p.xy);
  var c = sky(d);
  // Without a ground the haze goes on a little below the horizon.
  if f.ground.w < 0.5 { c = mix(c, f.below.rgb, smoothstep(0.0, 0.0714, -d.z)); }
  // The disc of the sun with the glare of a lens.
  let off = max(1.0 - dot(d, f.sun_dir.xyz), 0.0);
  c += f.sun.rgb * step(0.0, d.z) * (30.0 * (1.0 - smoothstep(0.00006, 0.00012, off)) + 0.25 * exp(-off * 900.0));
  return put(film(c, exposure(0.0)) + grain(p.xy), 1.0);
}

@vertex fn vs_mesh(v: Vert, @location(4) node: u32) -> V { return mesh_corner(v, object(node, v.tag)); }
fn mesh_corner(v: Vert, i: Inst) -> V {
  var o: V;
  o.w = place(i, v.pos);
  let n = unoct(v.oct);
  let c = vec3f(dot(cross(i.b.xyz, i.c.xyz), n), dot(cross(i.c.xyz, i.a.xyz), n), dot(cross(i.a.xyz, i.b.xyz), n));
  o.n = select(c, -c, (i.flags & 4u) != 0u);
  // Laid over others: its faces come out a little, those that show, and win where depth is coarse.
  let steps = f32(i.flags >> 8u);
  if steps > 0.0 {
    let out = o.n * inverseSqrt(max(dot(o.n, o.n), 1e-30));
    o.w += out * (sign(dot(out, to_eye(o.w))) * steps * 1.5e-4);
  }
  o.at = over(to_clip(o.w), steps);
  o.uv = v.uv;
  o.color = i.color;
  o.flags = i.flags;
  let k = i.dress + (v.tag & 4095u);
  o.look = textureLoad(dresses, vec2u(k & 1023u, k >> 10u), 0).r;
  return o;
}
// z 0: a point of the ground near its openings. 1: a corner of the ground, as far away as it reaches.
@vertex fn vs_ground(@location(0) p: vec3f) -> V {
  var o: V;
  let reach = select(f.ground.y, max(f.ground.y, f.haze.z * 12.0), f.haze.w > 0.5);
  o.w = vec3f(select(p.xy, f.mid.xy + p.xy * reach, p.z > 0.5), f.ground.x);
  // Everything that stands on the ground hides it.
  o.at = over(to_clip(o.w), -2.0);
  o.color = vec4f(0.0, 0.0, 0.0, 1e30);
  o.n = vec3f(0.0, 0.0, 1.0);
  o.uv = o.w.xy - f.mid.zw;
  return o;
}
@vertex fn vs_sun(@location(0) pos: vec3f, @location(3) tag: u32, @location(4) node: u32) -> V {
  var o: V;
  let i = object(node, tag);
  o.w = place(i, pos);
  o.color = i.color;
  o.at = vec4f(to_sun(o.w), 1.0);
  return o;
}
// The model from straight above, to know what stands under a roof.
@vertex fn vs_roof(@location(0) pos: vec3f, @location(3) tag: u32, @location(4) node: u32) -> V {
  var o: V;
  let i = object(node, tag);
  o.w = place(i, pos);
  o.color = i.color;
  o.at = vec4f((o.w.xy - f.roof.xy) * f.roof.z, (f.high.x - o.w.z) * f.high.y, 1.0);
  return o;
}
@fragment fn fs_sun(v: V) {
  if is_gone(v) { discard; }
}

// 0 in full shadow, 1 in the sun. A view without shadows has none under a roof (`inside`): it would shine through.
fn sunlight(w: vec3f, n: vec3f, inside: f32) -> f32 {
  if f.sun_dir.w < 0.5 { return 1.0 - inside; }
  let s = to_sun(w + n * f.below.w * 2.0);
  let uv = vec2f(s.x, -s.y) * 0.5 + 0.5;
  let texel = 1.0 / f32(textureDimensions(sun_map).x);
  // The pictures of one image of a video ask beside each other.
  let off = vec2f(f.around[0].w, f.around[1].w);
  var sum = 0.0;
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      sum += textureSampleCompareLevel(sun_map, sun_cmp, uv + (vec2f(f32(x), f32(y)) + off) * texel * 1.25, min(s.z, 1.0));
    }
  }
  let e = smoothstep(0.92, 1.0, max(abs(s.x), abs(s.y)));
  return mix(sum / 9.0, 1.0, e);
}
// How much of what lies in front of a surface has a roof over it: 0 in the open, 1 in a room. Walls ask a step
// away from themselves, so that eaves do not count. `reach`: how far around the point it asks, metres; walls ask
// that far only ahead and little to the sides, or they would look over the wall across at the end of a room.
fn indoors(w: vec3f, n: vec3f, reach: f32) -> f32 {
  if f.roof.w < 0.5 { return 0.0; }
  let p = w + vec3f(n.xy * 1.1, 0.1 + 0.3 * n.z);
  let s = vec3f((p.xy - f.roof.xy) * f.roof.z, max((f.high.x - p.z) * f.high.y, 0.0));
  if max(abs(s.x), abs(s.y)) >= 1.0 { return 0.0; }
  let uv = vec2f(s.x, -s.y) * 0.5 + 0.5;
  let level = length(n.xy);
  let to = select(vec2f(1.0, 0.0), n.xy / max(level, 1e-4), level > 0.01) * reach * f.roof.z * 0.5;
  let ahead = vec2f(to.x, -to.y);
  let beside = vec2f(ahead.y, -ahead.x) * (1.0 - 0.75 * min(level, 1.0));
  var open = 0.0;
  for (var i = 0; i < 4; i++) {
    let o = vec2f(f32(i & 1) - 0.5, f32(i >> 1u) - 0.5) * 2.0;
    open += textureSampleCompareLevel(roof_map, sun_cmp, uv + ahead * o.x + beside * o.y, s.z);
  }
  return 1.0 - open * 0.25;
}
struct Lit { diffuse: vec3f, shine: vec3f, edge: f32 }
fn lit(albedo: vec3f, rough: f32, metal: f32, f0: f32, coat: f32, n: vec3f, geo: vec3f, w: vec3f, ao: f32, inside: f32) -> Lit {
  let v = to_eye(w);
  let nv = max(dot(n, v), 1e-3);
  let l = f.sun_dir.xyz;
  let nl = max(dot(n, l), 0.0) * smoothstep(-0.02, 0.1, dot(geo, l));
  let h = normalize(l + v);
  let r = max(rough, 0.05);
  let a2 = r * r * r * r;
  let nh = max(dot(n, h), 0.0);
  let d = nh * nh * (a2 - 1.0) + 1.0;
  let g = nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2);
  let spec0 = mix(vec3f(f0), albedo, metal);
  let fr = spec0 + (1.0 - spec0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
  var sun = vec3f(0.0);
  if nl > 0.0 { sun = f.sun.rgb * nl * sunlight(w, geo, inside) * mix(1.0, ao, 0.5); }
  // Reflected sky with the usual fit of the environment response.
  let q = r * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
  let e = min(q.x * q.x, exp2(-9.28 * nv)) * q.x + q.y;
  let env = spec0 * (q.z - 1.04 * e) + (q.w + 1.04 * e);
  let up = reflect(-v, n);
  let gloss = coat * (0.04 + 0.96 * pow(1.0 - nv, 5.0));
  let ambient = mix(around(n), room(n), inside);
  // What shines back: the sky and the ground, or the room; blurred by roughness.
  var clear = vec3f(0.0);
  if r < 0.7 || coat > 0.0 { clear = mix(mix(sky(up), f.below.rgb, smoothstep(0.0, 0.12, -up.z)), room(up), inside); }
  let blurred = mix(clear, mix(around(up), room(up), inside), smoothstep(0.1, 0.7, r));
  var o: Lit;
  o.diffuse = albedo * (1.0 - metal) * (sun + ambient * ao);
  o.shine = sun * fr * min(a2 / (d * d) * 0.5 / max(g, 1e-4), 20.0) + (blurred * env + clear * gloss) * ao;
  o.edge = max(env.g, gloss);
  return o;
}
fn occlusion(p: vec4f) -> f32 {
  return mix(1.0, textureSampleLevel(img, smooth_s, p.xy * f.size.zw, 0.0).r, f.sun.w);
}
fn hash(p: vec2f) -> f32 {
  let q = fract(vec3f(p.x, p.y, p.x) * 0.1031);
  let k = q + dot(q, q.yzx + 33.33);
  return fract((k.x + k.y) * k.z);
}
fn noise(p: vec2f) -> f32 {
  let i = floor(p);
  let t = p - i;
  let u = t * t * (3.0 - 2.0 * t);
  return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), u.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + 1.0), u.x), u.y);
}
// A lawn, metres in: two turns of its image that take over from each other, light and dark patches as wide as
// steps and as beds, and from far away its mean colour, where the image would only repeat.
fn lawn(p: vec2f) -> vec4f {
  let a = textureSample(base_t, tile_s, p * m.uv.xy);
  let b = textureSample(base_t, tile_s, vec2f(dot(p, vec2f(0.55, 0.42)), dot(p, vec2f(-0.42, 0.55))) * m.uv.xy + 0.37);
  let mean = textureSampleLevel(base_t, tile_s, vec2f(0.5), 12.0);
  let foot = max(fwidth(p.x * m.uv.x), fwidth(p.y * m.uv.y));
  var c = mix(a, b, smoothstep(0.35, 0.65, noise(p * 1.3)));
  c = mix(c, mean, 0.9 * smoothstep(0.004, 0.06, foot));
  let beds = noise(p * 0.09);
  let wide = beds * 0.6 + noise(p * 0.37 + 7.3) * 0.4 - 0.5;
  let dry = abs(2.0 * beds - 1.0) - 0.5;
  return vec4f(c.rgb * (1.0 + 0.35 * wide) * vec3f(1.0 + 0.16 * dry, 1.0, 1.0 - 0.16 * dry), c.a);
}
fn tint(c: vec3f, flags: u32) -> vec3f {
  let s = mix(c, f.selected.rgb, select(0.0, 0.42, (flags & 1u) != 0u));
  return mix(s, f.hovered.rgb, select(0.0, 0.22, (flags & 2u) != 0u));
}

// The inside of a cut solid shows as its cut face.
@fragment fn fs_cap(v: V, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  if is_gone(v) || front != ((v.flags & 4u) != 0u) { discard; }
  // Where it is being built it glows.
  return put(tint(select(f.cap.rgb, vec3f(1.0, 0.63, 0.24), v.color.w < 1e20), v.flags), 1.0);
}
// Faces without the light of the scene, for weak computers: no images, no shadows.
@fragment fn fs_plain(v: V) -> @location(0) vec4f {
  if is_gone(v) { discard; }
  let style = i32(f.opt.x);
  if style == 3 { return put(tint(vec3f(1.0), v.flags), 1.0); }
  let eye = to_eye(v.w);
  var n = normalize(v.n);
  if dot(n, eye) < 0.0 { n = -n; }
  let nv = max(dot(n, eye), 0.0);
  if style == 5 { return put(tint(v.color.rgb, v.flags), 0.10 + 0.4 * pow(1.0 - nv, 3.0) + 0.2 * f32(v.flags & 1u)); }
  // The light of a studio: over the viewer's left shoulder, softer from above. Colours keep some grey, so that
  // white ones do not vanish into each other.
  let key = max(dot(n, normalize(-f.fwd.xyz * 0.75 - f.right.xyz * 0.45 + f.up.xyz * 0.5)), 0.0);
  let c = mix(v.color.rgb, vec3f(0.7), 0.15);
  return put(tint(c * (0.42 + 0.44 * key + 0.10 * (0.5 + 0.5 * n.z) + 0.06 * nv), v.flags), 1.0);
}
// Only the depth is written: faces that hide the lines behind them.
@fragment fn fs_hide(v: V) -> @location(0) vec4f {
  if is_gone(v) { discard; }
  return vec4f(0.0);
}
@fragment fn fs_mesh(v: V) -> @location(0) vec4f {
  let uv = v.uv * m.uv.xy;
  var tex: vec4f;
  if m.uv.w > 0.5 { tex = lawn(v.uv); } else { tex = textureSample(base_t, tile_s, uv); }
  let bump = textureSample(bump_t, tile_s, uv).xyz * 2.0 - 1.0;
  let px = dpdx(v.w);
  let py = dpdy(v.w);
  let ux = dpdx(uv);
  let uy = dpdy(uv);
  if is_gone(v) { discard; }
  return surface(v, m, tex, bump, Turn(px, py, ux, uy));
}
// The same for a material without images, from the list.
@fragment fn fs_many(v: V) -> @location(0) vec4f {
  if is_gone(v) { discard; }
  return surface(v, material(v.look), vec4f(1.0), vec3f(0.0, 0.0, 1.0), Turn(vec3f(0.0), vec3f(0.0), vec2f(0.0), vec2f(0.0)));
}
// How position and texture coordinates change from one pixel to the next.
struct Turn { px: vec3f, py: vec3f, ux: vec2f, uy: vec2f }
fn surface(v: V, m: Material, tex: vec4f, bump: vec3f, by: Turn) -> vec4f {
  let eye = to_eye(v.w);
  var n = normalize(v.n);
  if dot(n, eye) < 0.0 { n = -n; }
  let geo = n;
  let style = i32(f.opt.x);
  let ao = occlusion(v.at);
  // Half a wall to each side; walls have the room in front of them.
  // The top of a wall across, no wider than half of what it asks about, is no roof.
  let inside = smoothstep(0.55, 1.0, indoors(v.w, geo, 0.4 - 0.3 * abs(geo.z)));
  if style == 2 {
    let c = lit(vec3f(0.78), 0.9, 0.0, 0.03, 0.0, n, geo, v.w, ao, inside);
    return put(tint(film(c.diffuse + c.shine, exposure(inside)), v.flags), m.color.w);
  }
  var albedo = m.color.rgb;
  var rough = m.emit.w;
  if m.prop.w > 0.5 {
    albedo = tex.rgb;
    rough = tex.a;
    // Tangent frame from the screen derivatives of position and texture coordinates.
    let a = cross(by.py, n);
    let b = cross(n, by.px);
    let t = a * by.ux.x + b * by.uy.x;
    let s = a * by.ux.y + b * by.uy.y;
    let k = m.uv.z / sqrt(max(max(dot(t, t), dot(s, s)), 1e-20));
    n = normalize(n * max(bump.z, 0.1) + (t * bump.x + s * bump.y) * k);
    if dot(n, eye) < 0.02 { n = geo; }
  }
  let c = lit(albedo, rough, m.prop.x, m.prop.y, m.prop.z, n, geo, v.w, ao, inside);
  // Clear materials keep their reflections and lose the rest.
  let a = mix(m.color.w, 1.0, clamp(c.edge, 0.0, 1.0));
  return put(tint(film((c.diffuse * m.color.w + c.shine) / a + m.emit.rgb, exposure(inside)), v.flags), a);
}

fn grid(p: vec2f, cell: f32) -> f32 {
  let q = p / cell;
  let w = max(fwidth(q), vec2f(1e-6));
  let d = abs(fract(q - 0.5) - 0.5) / w;
  let l = (1.0 - smoothstep(vec2f(0.4), vec2f(1.2), d)) * (1.0 - smoothstep(vec2f(0.12), vec2f(0.4), w));
  return max(l.x, l.y);
}
@fragment fn fs_ground(v: V) -> @location(0) vec4f {
  // The ground goes on for kilometres: where a pixel meets it is exact only when worked out from the eye.
  var at = v.w;
  let ray = through(v.at.xy);
  if f.eye.w > 0.5 && ray.z * (f.ground.x - f.eye.z) > 0.0 { at = f.eye.xyz + ray * ((f.ground.x - f.eye.z) / ray.z); }
  let uv = at.xy - f.mid.zw;
  var minor = 0.0;
  var major = 0.0;
  if f.ink.w > 0.5 {
    minor = grid(uv, f.ground.z);
    major = grid(uv, f.ground.z * 10.0);
  }
  let w = fwidth(uv);
  var tex: vec4f;
  if m.uv.w > 0.5 { tex = lawn(uv); } else { tex = textureSample(base_t, tile_s, uv * m.uv.xy); }
  let far = length(at.xy - f.mid.xy);
  let eye = to_eye(at);
  let fade = (1.0 - smoothstep(0.35, 1.0, far / f.ground.y)) * smoothstep(0.0, 0.06, abs(eye.z));
  let real = f.haze.w > 0.5;
  var a = f.ground.w * select(fade, 1.0, real);
  var c = f.bottom.rgb;
  let n = vec3f(0.0, 0.0, 1.0);
  if a > 0.0 {
    let albedo = select(m.color.rgb, tex.rgb, m.prop.w > 0.5);
    // The ground is in a room only where nothing around it is open: beside a house it lies under eaves.
    let inside = smoothstep(0.75, 1.0, indoors(at, n, 2.4));
    let l = lit(select(albedo, vec3f(0.6), f.opt.x > 1.5), 0.95, 0.0, 0.02, 0.0, n, n, at, occlusion(v.at), inside);
    var light = l.diffuse + l.shine;
    if real {
      let k = min(far, length(at - f.eye.xyz)) / f.haze.z;
      light = mix(sky(vec3f(-eye.xy, 0.0)), light, exp(-k * k));
    }
    c = film(light, exposure(inside)) + select(0.0, grain(v.at.xy), real);
  }
  if f.ink.w > 0.5 {
    let line = max(minor * 0.12, major * 0.28) * fade * (1.0 - 0.4 * f.ground.w);
    let k = line + a * (1.0 - line);
    c = mix(c, f.ink.rgb, line / max(k, 1e-4));
    a = k;
    // Axes through the drawing's origin: X red, Y green.
    let ax = (1.0 - smoothstep(vec2f(0.8), vec2f(1.6), abs(uv.yx) / max(w.yx, vec2f(1e-6)))) * fade * 0.8;
    c = mix(mix(c, vec3f(0.80, 0.27, 0.27), ax.x), vec3f(0.30, 0.65, 0.32), ax.y);
    a = max(a, max(ax.x, ax.y));
  }
  if a < 0.004 || is_cut(at) { discard; }
  return put(c, a);
}

struct E {
  @builtin(position) at: vec4f,
  @location(0) w: vec3f,
  @location(1) color: vec4f,
  @location(2) @interpolate(flat) top: f32,
}
// Each end of an edge comes twice, with the other end; the corner number gives the side.
@vertex fn vs_edge(@location(0) p: vec3f, @location(1) q: vec3f, @location(4) node: u32, @builtin(vertex_index) k: u32) -> E {
  let i = object(node, 0u);
  var a = place(i, p) - f.eye.xyz;
  var b = place(i, q) - f.eye.xyz;
  let persp = f.eye.w > 0.5;
  // Ends behind the eye move to just in front of it.
  let za = dot(a, f.fwd.xyz);
  let zb = dot(b, f.fwd.xyz);
  let near = 0.01;
  if persp {
    if za < near && zb > near { a = mix(b, a, (zb - near) / (zb - za)); }
    else if zb < near && za > near { b = mix(a, b, (za - near) / (za - zb)); }
  }
  let w = a + f.eye.xyz;
  // Towards the viewer, so an edge wins over the faces it bounds; it stays in place on screen.
  let bias = f.opt.z;
  let near_a = select(a - f.fwd.xyz * bias * f.up.w, a * (1.0 - bias), persp);
  let ca = to_clip(near_a + f.eye.xyz);
  let cb = to_clip(b + f.eye.xyz);
  let sa = ca.xy / ca.w * f.size.xy;
  let sb = cb.xy / cb.w * f.size.xy;
  let d = sb - sa;
  let dir = d / max(length(d), 1e-6);
  let side = select(-1.0, 1.0, (k & 1u) == 0u);
  // The second end sees the direction reversed; its sides are swapped to match.
  let off = (vec2f(-dir.y, dir.x) * side - dir) * f.opt.y * 2.0;
  var o: E;
  o.at = ca + vec4f(off * f.size.zw * ca.w, 0.0, 0.0);
  o.w = w;
  o.top = i.color.w;
  let mode = i32(f.opt.x);
  var c = vec4f(f.ink.rgb, 1.0);
  if mode == 5 { c = vec4f(mix(i.color.rgb, f.ink.rgb, 0.35), 0.8); }
  if mode == 3 { c = vec4f(0.05, 0.05, 0.06, 1.0); }
  if mode <= 2 || mode == 4 { c = vec4f(0.07, 0.08, 0.10, 0.75); }
  if mode == 6 { c = vec4f(mix(i.color.rgb, f.ink.rgb, 0.45), 1.0); }
  if (i.flags & 1u) != 0u { c = vec4f(f.selected.rgb, 1.0); }
  if (i.flags & 2u) != 0u { c = vec4f(f.hovered.rgb, 1.0); }
  o.color = c;
  return o;
}
@fragment fn fs_edge(v: E) -> @location(0) vec4f {
  if v.w.z > v.top || is_cut(v.w) { discard; }
  return put(v.color.rgb, v.color.a);
}
@fragment fn fs_faint(v: E) -> @location(0) vec4f {
  if v.w.z > v.top || is_cut(v.w) { discard; }
  return put(v.color.rgb, v.color.a * 0.16);
}

// Contact darkening: normals and log depth at half size, then sampled around each pixel.
@fragment fn fs_pre(v: V) -> @location(0) vec4f {
  if is_gone(v) { discard; }
  var n = normalize(v.n);
  if dot(n, to_eye(v.w)) < 0.0 { n = -n; }
  let z = max(dot(v.w - f.eye.xyz, f.fwd.xyz) - f.fwd.w, 0.0);
  let e = clamp(log2(1.0 + z * 8.0) / 20.0, 0.0, 0.9999) * 255.0;
  return vec4f(oct(n) * 0.5 + 0.5, floor(e) / 255.0, fract(e));
}
fn depth_of(c: vec4f) -> f32 {
  return (exp2((floor(c.z * 255.0 + 0.5) + c.w) / 255.0 * 20.0) - 1.0) / 8.0;
}
// A point relative to the eye in camera axes.
fn at_px(p: vec2f, z: f32, half_px: vec2f) -> vec3f {
  let s = (p * half_px * 2.0 - 1.0) * vec2f(1.0, -1.0) * vec2f(f.right.w, f.up.w);
  return vec3f(s * select(1.0, z, f.eye.w > 0.5), z);
}
// Half as large, for `fs_ao`.
@fragment fn fs_small(@builtin(position) p: vec4f) -> @location(0) vec4f {
  return textureLoad(img, min(vec2i(p.xy) * 2, vec2i(textureDimensions(img)) - 1), 0);
}
// One number for a direction: far apart for the six sides of a box.
fn facing(n: vec3f) -> f32 { return dot(n, vec3f(0.36, 0.48, 0.8)) * 0.5 + 0.5; }
// How open a place is, which way it faces and the depth it is at.
@fragment fn fs_ao(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let size = vec2f(textureDimensions(img));
  let c = textureLoad(img, vec2i(p.xy), 0);
  if c.w == 1.0 && c.z == 1.0 { return vec4f(1.0); }
  let z = depth_of(c);
  let at = at_px(p.xy, z, 1.0 / size);
  let nw = unoct(c.xy * 2.0 - 1.0);
  let n = vec3f(dot(nw, f.right.xyz), dot(nw, f.up.xyz), dot(nw, f.fwd.xyz));
  let reach = 0.7;
  let px = min(reach * size.y * 0.5 / (f.up.w * select(1.0, max(z, 0.01), f.eye.w > 0.5)), size.y * 0.2);
  if px < 1.5 { return vec4f(1.0, facing(nw), c.zw); }
  // Sixteen directions in a 4 x 4 pattern, which the 4 x 4 blur then averages exactly. Every row and every
  // column goes all the way round: beside an edge the blur has only some of them.
  let cell = vec2u(p.xy) & vec2u(3u);
  let turn = f32(((cell.x + cell.y) & 3u) * 4u + cell.y) * 0.3927;
  var sum = 0.0;
  for (var i = 0; i < 12; i++) {
    let r = (f32(i) + 0.5) / 12.0;
    let t = turn + f32(i) * 2.4;
    let q = clamp(p.xy + vec2f(cos(t), sin(t)) * (r * r * px + 1.0), vec2f(0.5), size - 0.5);
    let s = at_px(floor(q) + 0.5, depth_of(textureLoad(img, vec2i(q), 0)), 1.0 / size) - at;
    let d2 = dot(s, s);
    sum += max(dot(s, n) - 0.004 - z * 0.0015, 0.0) / sqrt(d2 + 1e-4) * max(1.0 - d2 / (reach * reach), 0.0);
  }
  return vec4f(clamp(1.0 - sum / 12.0 * 2.3, 0.0, 1.0), facing(nw), c.zw);
}
// How far a point may be off a surface `z` metres away and still count as on it, metres: more than depths are
// rounded, and less than what `fs_ao` takes for a step, or a dark strip just behind a surface would be part of it.
fn slack(z: f32) -> f32 { return 0.003 + 0.0015 * z; }
// A surface as `fs_blur` knows it: the way it faces, how far from the eye it is that way, `facing`, the slack.
struct Side { n: vec3f, level: f32, face: f32, slack: f32 }
// How much the place `c` at the pixel `q` belongs to it.
fn on_side(s: Side, c: vec4f, q: vec2f, size: vec2f) -> f32 {
  let off = abs(dot(s.n, at_px(q + 0.5, depth_of(c), 1.0 / size)) - s.level) / s.slack;
  return saturate(1.0 - off) * saturate(2.0 - abs(c.g - s.face) * 40.0);
}
// The mean of what lies in the same surface. Of a gap or the side of a board, as narrow as a line, only pieces
// are seen at this size: they are as light as the lighter places around them, or they would leave dashes.
@fragment fn fs_blur(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let own = textureLoad(img2, vec2i(p.xy), 0);
  if own.w == 1.0 && own.z == 1.0 { return vec4f(1.0); }
  let size = vec2f(textureDimensions(img));
  let nw = unoct(own.xy * 2.0 - 1.0);
  let n = vec3f(dot(nw, f.right.xyz), dot(nw, f.up.xyz), dot(nw, f.fwd.xyz));
  let z = depth_of(own);
  let side = Side(n, dot(n, at_px(p.xy, z, 1.0 / size)), facing(nw), slack(z));
  var sum = vec2f(0.0);
  var light = vec2f(1e-6);
  for (var y = -2; y < 2; y++) {
    for (var x = -2; x < 2; x++) {
      let q = clamp(floor(p.xy) + vec2f(f32(x), f32(y)), vec2f(0.0), size - 1.0);
      let c = textureLoad(img, vec2i(q), 0);
      sum += vec2f(c.r, 1.0) * on_side(side, c, q, size);
      light += vec2f(c.r, 1.0) * c.r * c.r * c.r * c.r;
    }
  }
  // Left, up, right and down: a line has nothing of its own on two opposite sides.
  var far = vec4f(0.0);
  for (var i = 0; i < 4; i++) {
    let o = select(vec2f(0.0, 2.0), vec2f(2.0, 0.0), (i & 1) == 0) * select(1.0, -1.0, i < 2);
    let q = clamp(floor(p.xy) + o, vec2f(0.0), size - 1.0);
    far[i] = on_side(side, textureLoad(img, vec2i(q), 0), q, size);
  }
  let two = max(far.xy, far.zw);
  let mean = sum.x / max(sum.y, 1e-3);
  return vec4f(mix(light.x / light.y, mean, min(two.x, two.y)));
}

// Selection (red) and hover (green) silhouettes, then a line around them.
@fragment fn fs_mask(v: V) -> @location(0) vec4f {
  if is_gone(v) { discard; }
  return vec4f(f32(v.flags & 1u), f32((v.flags >> 1u) & 1u), 0.0, 1.0);
}
// A picture made elsewhere, in place of the model.
@fragment fn fs_picture(@builtin(position) p: vec4f) -> @location(0) vec4f {
  return put(textureSampleLevel(img, smooth_s, p.xy * f.size.zw, 0.0).rgb, 1.0);
}
@fragment fn fs_outline(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let uv = p.xy * f.size.zw;
  let in_it = textureSampleLevel(img, smooth_s, uv, 0.0).rg;
  var near = vec2f(0.0);
  for (var i = 0; i < 12; i++) {
    let t = f32(i) * 0.5236;
    near = max(near, textureSampleLevel(img, smooth_s, uv + vec2f(cos(t), sin(t)) * f.cut.y * f.size.zw, 0.0).rg);
  }
  let a = near * (1.0 - in_it);
  let c = put(f.selected.rgb, a.r);
  return c * (1.0 - a.g) + put(f.hovered.rgb, a.g);
}
