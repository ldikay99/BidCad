// A finished picture as video encoders take it: a plane of brightness, and below it, at half the size both
// ways, the two colour differences side by side (BT.709, 16 to 235 and 16 to 240).
@group(0) @binding(0) var picture: texture_2d<f32>;

const WEIGHTS = vec3f(0.2126, 0.7152, 0.0722);

@vertex
fn corner(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

fn at(x: i32, y: i32) -> vec3f {
    return textureLoad(picture, vec2i(x, y), 0).rgb;
}

@fragment
fn planes(@builtin(position) place: vec4f) -> @location(0) vec4f {
    let height = i32(textureDimensions(picture).y);
    let p = vec2i(place.xy);
    if p.y < height {
        return vec4f((16.0 + 219.0 * dot(at(p.x, p.y), WEIGHTS)) / 255.0);
    }
    let x = p.x / 2 * 2;
    let y = (p.y - height) * 2;
    let c = (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) * 0.25;
    let bright = dot(c, WEIGHTS);
    let blue = (c.b - bright) / 1.8556;
    let red = (c.r - bright) / 1.5748;
    return vec4f((128.0 + 224.0 * select(red, blue, p.x == x)) / 255.0);
}
