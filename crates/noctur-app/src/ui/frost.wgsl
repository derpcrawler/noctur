// Real blur of what is drawn before it (ui/frost.rs): a dual Kawase blur, some steps down (three for the
// band, four for a panel) and one fewer back up, then laid over the frame as frosted glass.

struct U {
  area: vec4f,    // what was copied, in the frame's pixels (x, y, w, h)
  tint: vec4f,    // the frost: rgb and amount, in sRGB as glass.wgsl mixes it
  solid: f32,     // the band is frosted fully above this height, pixels from the frame's top
  end: f32,       // and not at all below this one
  shown: f32,     // how far the band shows, 0 to 1
  sat: f32,       // the frost's saturation
  srgb: f32,      // 1 when the frame stores sRGB, so that samples are linear
  radius: f32,    // a panel's corners, pixels
  shadow_y: f32,  // how far its shadow lies below it, and how soft it is, pixels
  shadow_blur: f32,
  panel: vec4f,   // a panel in the frame's pixels; with no width, the band
  shadow: vec4f,  // the panel's shadow, rgb in sRGB and alpha
}

struct Out {
  @builtin(position) pos: vec4f,
  @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
  // One triangle covering the viewport.
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Out(vec4f(p * 2.0 - 1.0, 0.0, 1.0), vec2f(p.x, 1.0 - p.y));
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var soft: sampler;

fn at(uv: vec2f) -> vec3f {
  return textureSampleLevel(source, soft, uv, 0.0).rgb;
}

// Half the size: the middle and four diagonal neighbours.
@fragment
fn down(o: Out) -> @location(0) vec4f {
  let h = 1.0 / vec2f(textureDimensions(source));
  let sum = at(o.uv) * 4.0 + at(o.uv - h) + at(o.uv + h) + at(o.uv + vec2f(h.x, -h.y)) + at(o.uv + vec2f(-h.x, h.y));
  return vec4f(sum / 8.0, 1.0);
}

// Twice the size: eight neighbours in a ring.
@fragment
fn up(o: Out) -> @location(0) vec4f {
  let h = 1.0 / vec2f(textureDimensions(source));
  var sum = at(o.uv + vec2f(-2.0 * h.x, 0.0)) + at(o.uv + vec2f(2.0 * h.x, 0.0));
  sum += at(o.uv + vec2f(0.0, -2.0 * h.y)) + at(o.uv + vec2f(0.0, 2.0 * h.y));
  sum += 2.0 * (at(o.uv + h) + at(o.uv - h) + at(o.uv + vec2f(h.x, -h.y)) + at(o.uv + vec2f(-h.x, h.y)));
  return vec4f(sum / 12.0, 1.0);
}

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var sharp: texture_2d<f32>;
@group(0) @binding(2) var mild: texture_2d<f32>;
@group(0) @binding(3) var full: texture_2d<f32>;
@group(0) @binding(4) var fine: sampler;

fn to_srgb(c: vec3f) -> vec3f {
  return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

fn to_linear(c: vec3f) -> vec3f {
  return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

fn saturated(c: vec3f, amount: f32) -> vec3f {
  return mix(vec3f(dot(c, vec3f(0.2126, 0.7152, 0.0722))), c, amount);
}

fn box_distance(p: vec2f, rect: vec4f, rad: f32) -> f32 {
  let q = abs(p - rect.xy - 0.5 * rect.zw) - 0.5 * rect.zw + rad;
  return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - rad;
}

// A panel: the frame under it blurred, under the frost, in its rounded rectangle, and its shadow outside
// it only, so that the shadow does not darken the glass.
fn panel(o: Out) -> vec4f {
  let p = o.pos.xy;
  let inside = clamp(0.5 - box_distance(p, u.panel, u.radius), 0.0, 1.0);
  let d = box_distance(p - vec2f(0.0, u.shadow_y), u.panel, u.radius);
  let shade = u.shadow.a / (1.0 + exp(3.4 * d / max(u.shadow_blur, 1.0))) * (1.0 - inside);
  var color = textureSampleLevel(full, fine, o.uv, 0.0).rgb;
  if (u.srgb > 0.5) { color = to_srgb(color); }
  color = mix(saturated(color, u.sat), u.tint.rgb, u.tint.a);
  var dark = u.shadow.rgb;
  if (u.srgb > 0.5) { color = to_linear(color); dark = to_linear(dark); }
  let a = inside + shade;
  if (a <= 0.0) { discard; }
  return vec4f((color * inside + dark * shade) / a, a);
}

// The frame under the band, blurred more the higher it is, under the frost. Below the band nothing is
// drawn: that part was copied only so that the blur near the band's bottom takes in what is under it.
@fragment
fn compose(o: Out) -> @location(0) vec4f {
  if (u.panel.z > 0.0) { return panel(o); }
  let y = o.pos.y;
  if (y > u.end) { discard; }
  let t = clamp((y - u.solid) / max(u.end - u.solid, 1.0), 0.0, 1.0);
  let cover = 1.0 - smoothstep(0.0, 1.0, t);
  let a = textureSampleLevel(sharp, fine, o.uv, 0.0).rgb;
  let b = textureSampleLevel(mild, fine, o.uv, 0.0).rgb;
  let c = textureSampleLevel(full, fine, o.uv, 0.0).rgb;
  var color = select(mix(b, c, cover * 2.0 - 1.0), mix(a, b, cover * 2.0), cover < 0.5);
  if (u.srgb > 0.5) { color = to_srgb(color); }
  color = mix(saturated(color, mix(1.0, u.sat, cover)), u.tint.rgb, u.tint.a * cover);
  if (u.srgb > 0.5) { color = to_linear(color); }
  return vec4f(color, u.shown);
}
