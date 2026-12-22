// Puts the two pictures of a divided canvas (the plan and the 3D view) in their places. Each is
// drawn into a texture of its own, so one that did not change is only copied. The viewport is the
// picture's rectangle: a triangle that covers it copies the texture pixel by pixel.

@group(0) @binding(0) var img: texture_2d<f32>;

struct Out {
  @builtin(position) at: vec4f,
  @location(0) uv: vec2f,
}

@vertex
fn vs_compose(@builtin(vertex_index) i: u32) -> Out {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  var o: Out;
  o.at = vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
  o.uv = p;
  return o;
}

@fragment
fn fs_compose(v: Out) -> @location(0) vec4f {
  let size = vec2f(textureDimensions(img));
  let px = clamp(v.uv * size, vec2f(0.0), size - 1.0);
  return vec4f(textureLoad(img, vec2i(px), 0).rgb, 1.0);
}
