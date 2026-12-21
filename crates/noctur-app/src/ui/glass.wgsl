// Noctur's background and glass, with the look of 1.5:
// - the moving gradient: Paper Shaders' mesh gradient (@paper-design/shaders 0.0.82), sizing "cover",
//   no grain, with a dither against banding;
// - a card: glass that bends the gradient at its rim, tints and saturates it, and has a lit edge;
// - a pane: the same without a rim, for the sidebar;
// - a pill: the glass of a control on top of any of these, a translucent tint with a lit rim;
// - a groove: the recess a segmented control's pill lies in;
// - the primary button: polished metal in dark, deep blue glass in light;
// - the lens: 1.5.5's Liquid Glass on a switch's knob and on the sidebar's selection while it moves;
// - the graph of the speeds. iced can draw curves itself, but then smooths the edges of the whole window,
//   which takes more than all the glass on Home.
// Coordinates are the framebuffer's pixels, y down. The glass behind a card is computed, not sampled: it is
// the gradient at a bent position, so no copy of the background is needed.

struct U {
  rect: vec4f,      // the shape in pixels (x, y, w, h); unused for the background
  tint: vec4f,      // rgb and amount
  shadow: vec4f,    // rgb and opacity
  res: vec2f,       // the window in pixels
  pointer: vec2f,   // the pointer in pixels, far away when it is outside
  time: f32,        // seconds × speed
  px: f32,          // pixels per point
  radius: f32,      // corner radius, points
  bend: f32,        // how far the rim bends, a fraction of the window's shorter side
  fall: f32,        // how far the bend reaches inward, points
  sat: f32,         // saturation inside
  distortion: f32,
  swirl: f32,
  kind: f32,        // 0 background, 1 card, 2 pane, 3 pill, 4 groove, 5 primary button, 6 graph, 7 lens,
                    // 8 a rim alone, 9 the band over a scrolled list
  srgb: f32,        // 1 when the target stores sRGB (the output is converted to linear then)
  scale: f32,       // Paper's u_scale
  light: f32,       // 1 in the light theme
  rim: f32,         // the pill's rim: its brightness
  glow: f32,        // how much the pointer lights the rim, 0 to 1
  fade_from: f32,   // the band over a scrolled list fades out between these two heights, and the sidebar's right edge fades in, pixels
  fade_to: f32,
  cached: f32,      // 1 when the gradient at the window's pixels is in mesh_texture
  pad0: f32,
  pad1: f32,
  pad2: f32,
  colors: array<vec4f, 6>,  // the gradient's; for the primary button its four shades
  // The graph: for each moment the heights of both curves in points, and their slopes there.
  speeds: array<vec4f, 60>,
}

@group(0) @binding(0) var<uniform> u: U;
// The gradient at the window's pixels, drawn once a frame at a lower resolution (fs_gradient): reading
// it costs far less than working it out again for each card.
@group(1) @binding(0) var mesh_texture: texture_2d<f32>;
@group(1) @binding(1) var mesh_sampler: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  // One triangle covering the viewport, which iced sets to the primitive's bounds.
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

fn rotate(v: vec2f, th: f32) -> vec2f {
  return mat2x2f(cos(th), sin(th), -sin(th), cos(th)) * v;
}

fn get_position(i: i32, t: f32) -> vec2f {
  let a = f32(i) * 0.37;
  let b = 0.6 + fract(f32(i) / 3.0) * 0.9;
  let c = 0.8 + fract(f32(i + 1) / 4.0);
  return 0.5 + 0.5 * vec2f(sin(t * b + a), cos(t * c + a * 1.5));
}

// Paper's mesh gradient at an object UV (centre 0, y up).
fn mesh(uv_in: vec2f) -> vec3f {
  var uv = uv_in + 0.5;
  let t = 0.5 * (u.time + 41.5);
  let radius = smoothstep(0.0, 1.0, length(uv - 0.5));
  let center = 1.0 - radius;
  for (var k = 1.0; k <= 2.0; k += 1.0) {
    uv.x += u.distortion * center / k * sin(t + k * 0.4 * smoothstep(0.0, 1.0, uv.y)) * cos(0.2 * t + k * 2.4 * smoothstep(0.0, 1.0, uv.y));
    uv.y += u.distortion * center / k * cos(t + k * 2.0 * smoothstep(0.0, 1.0, uv.x));
  }
  let r = rotate(uv - 0.5, -3.0 * u.swirl * radius) + 0.5;
  var color = vec3f(0.0);
  var total = 0.0;
  for (var i = 0; i < 6; i++) {
    let w = 1.0 / (pow(length(r - get_position(i, t)), 3.5) + 1e-3);
    color += u.colors[i].rgb * u.colors[i].a * w;
    total += w;
  }
  return color / max(1e-4, total);
}

// The gradient at an object UV of the window: read from the texture when it is there.
fn backdrop(uv: vec2f) -> vec3f {
  if (u.cached > 0.5) {
    let at = uv * u.scale * max(u.res.x, u.res.y) * vec2f(1.0, -1.0) + 0.5 * u.res;
    return textureSampleLevel(mesh_texture, mesh_sampler, at / u.res, 0.0).rgb;
  }
  return mesh(uv);
}

// A pixel position to Paper's object UV ("cover": the longer side spans 1, y up).
fn object_uv(p: vec2f) -> vec2f {
  return (p - 0.5 * u.res) * vec2f(1.0, -1.0) / max(u.res.x, u.res.y) / u.scale;
}

fn to_linear(c: vec3f) -> vec3f {
  return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

fn finish(c_in: vec3f, p: vec2f, a: f32) -> vec4f {
  // Two hashes, about ±1/255.
  let d = fract(sin(dot(p, vec2f(12.9898, 78.233))) * 43758.5453)
    + fract(sin(dot(p + 0.37, vec2f(39.346, 11.135))) * 24634.6345) - 1.0;
  var c = clamp(c_in + d / 255.0, vec3f(0.0), vec3f(1.0));
  if (u.srgb > 0.5) { c = to_linear(c); }
  return vec4f(c, a);
}

// The distance to a rounded rectangle, negative inside.
fn box_distance(p: vec2f, rect: vec4f, rad: f32) -> f32 {
  let q = abs(p - rect.xy - 0.5 * rect.zw) - 0.5 * rect.zw + rad;
  return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - rad;
}

// The part of a pixel inside a 1 pt line along the inner edge.
fn rim_cover(d: f32) -> f32 {
  return clamp(0.5 - d, 0.0, 1.0) - clamp(0.5 - d - u.px, 0.0, 1.0);
}

fn saturated(c: vec3f, amount: f32) -> vec3f {
  return mix(vec3f(dot(c, vec3f(0.2126, 0.7152, 0.0722))), c, amount);
}

// `over` drawn on `under`, both with straight alpha.
fn layered(over: vec4f, under: vec4f) -> vec4f {
  let a = over.a + under.a * (1.0 - over.a);
  return vec4f((over.rgb * over.a + under.rgb * under.a * (1.0 - over.a)) / max(a, 1e-4), a);
}

// The soft shadow of the shape: `down` points lower, with `blur` as in CSS.
fn shadow(p: vec2f, rad: f32, down: f32, blur: f32) -> vec4f {
  let d = box_distance(p - vec2f(0.0, down * u.px), u.rect, rad);
  return vec4f(u.shadow.rgb, u.shadow.a / (1.0 + exp(3.4 * d / (blur * u.px))));
}

fn card(p: vec2f) -> vec4f {
  let size = u.rect.zw;
  let c = u.rect.xy + 0.5 * size;
  let rad = u.radius * u.px;
  let d = box_distance(p, u.rect, rad);
  // `--ec-card-depth`: two shadows, a wide one 2 px down and a tight one 1 px down.
  let light_theme = u.light > 0.5;
  let wide = shadow(p, rad, 2.0, 10.0);
  let tight = shadow(p, rad, 1.0, 2.0);
  let shade_c = select(vec3f(0.0), vec3f(45.0, 55.0, 85.0) / 255.0, light_theme);
  let variant = u.rim;
  let lifted = select(1.0, 1.0 + 0.6 * u.glow, variant > 1.5);
  let wide_a = wide.a / max(u.shadow.a, 1e-4) * select(0.22, 0.06, light_theme) * lifted;
  let tight_a = tight.a / max(u.shadow.a, 1e-4) * select(0.16, 0.04, light_theme);
  var under = vec4f(shade_c, tight_a + wide_a * (1.0 - tight_a));
  if (variant > 0.5) {
    // As the macOS Dock's glass: a dark hairline just outside the rim keeps the edge crisp.
    let outline = card_outline(d);
    under = layered(vec4f(0.0, 0.0, 0.0, outline * select(0.12, 0.45, u.light < 0.5)), under);
  }
  if (d > 0.5) { return under; }

  // The bend points away from the card's centre, scaled to its shape. It is strongest at the rim and
  // drops steeply inward, so a wide strip behind is squeezed into a thin band at the rim.
  let n = normalize((p - c) / max(0.5 * size, vec2f(1.0)) + vec2f(1e-5));
  let bend = u.bend * min(u.res.x, u.res.y);
  // With Liquid Glass the bend keeps to the last few pixels of the rim, as the Dock's does.
  let fall = select(u.fall, 2.5, variant > 0.5);
  let x = clamp(-d / (1.8 * fall * u.px), 0.0, 1.0);
  let deeper = select(1.0, 1.0 + 0.8 * u.glow, variant > 1.5);
  let off = n * 1.4 * bend * deeper * (1.0 - sqrt(x * (2.0 - x)));
  let uv = object_uv(p);
  let k = off * vec2f(1.0, -1.0) / max(u.res.x, u.res.y) / u.scale;
  var color = backdrop(uv + k);
  if (length(off) > 0.5) {
    // Colour split: red bent a little more and blue a little less than green.
    color.r = backdrop(uv + 1.12 * k).r;
    color.b = backdrop(uv + 0.88 * k).b;
  }
  color = saturated(color, u.sat);
  color = mix(color, u.tint.rgb, u.tint.a);

  // Edge light: a thin bright line inside the rim with a soft glow under it, strongest on the top and
  // bottom edges, brighter near the pointer.
  if (variant < 0.5) {
    let vert = abs(n.y);
    let line = exp(d / (1.2 * u.px));
    let glow = exp(d / (9.0 * u.px));
    let near = exp(-length(u.pointer - p) / (70.0 * u.px));
    color += line * (0.01 + 0.07 * vert * vert + 0.16 * near);
    color += glow * (0.015 * vert * vert + 0.04 * near);
    color *= 1.0 - 0.04 * glow * (1.0 - vert);
  }

  let dark = u.light < 0.5;
  if (variant > 0.5) {
    // With Liquid Glass, as the macOS Dock's glass measured: a rim one device pixel wide, bright on the
    // top and bottom edges and nearly dark on the sides, with a glow just inside it that falls off within
    // two pixels and a faint tail over six. The pointer brightens the rim near it. Under the pointer the
    // card also bends a little more at its rim and casts a deeper shadow (`variant` 2).
    // Only near the rim: deep inside, where the edge's way is undefined, nothing is worked out.
    // The light's strength and lay follow the iOS Noctur's subscription panel (its own Liquid Glass,
    // measured): about 45 levels at the rim pixel, on the top and bottom and half that down the right
    // side, none on the left, and the rim takes the colour of what it bends.
    // Along the bottom the inner glow builds over a few more pixels, as the panel's does.
    if (d > -12.0 * u.px) {
      let dir = edge_dir(p, d, rad);
      let rim = dock_rim(d) + 0.12 * exp(min(d, 0.0) / (2.5 * u.px)) * smoothstep(0.0, 0.6, dir.y);
      let near = exp(-length(u.pointer - p) / (90.0 * u.px)) * u.glow;
      let face = clamp(dot(dir, normalize(u.pointer - c + vec2f(1e-4, 0.0))), 0.0, 1.0);
      let side = max(dir.x, 0.0);
      let lit = 0.04 + 0.96 * dir.y * dir.y + 0.5 * side * side + near * 0.6 * (0.4 + 0.6 * face);
      let tone = mix(vec3f(1.0), clamp(saturated(color, 1.4) * 2.2, vec3f(0.0), vec3f(1.0)), 0.45);
      color += tone * rim * lit * select(0.17, 0.27, dark);
    }
    color = mix(color, vec3f(1.0), select(0.3, 0.03, dark) * u.glow);
    return layered(vec4f(color, clamp(0.5 - d, 0.0, 1.0)), under);
  }
  // 1.5.5's skin (eclipse-skin.css) draws the rest. Under the pointer the card lifts a little.
  color = mix(color, vec3f(1.0), select(0.45, 0.045, dark) * u.glow);
  // A 1 px line inside the top edge (`--ec-card-hi`, an inset shadow 1 px down).
  let inner_d = d + u.px;
  let shifted = box_distance(p - vec2f(0.0, u.px), u.rect, rad) + u.px;
  let top_line = clamp(0.5 - inner_d, 0.0, 1.0) * (1.0 - clamp(0.5 - shifted, 0.0, 1.0));
  color = mix(color, vec3f(1.0), top_line * select(0.8, 0.08, dark));
  // The ring: a hairline, under a 150° gradient lit at the top left, under the pointer's glimmer (a
  // 150 px circle, fading out at 70 % of it, as strong as the hover's light).
  var ring = select(vec4f(35.0, 45.0, 78.0, 0.1 * 255.0) / 255.0, vec4f(1.0, 1.0, 1.0, 0.1), dark);
  ring = vec4f(ring.rgb * ring.a, ring.a);
  let way = vec2f(0.5, 0.8660254);
  let t = dot(p - c, way) / max(abs(size.x * way.x) + abs(size.y * way.y), 1.0) + 0.5;
  ring = over_premul(card_gradient(t, dark), ring);
  let glint_c = select(vec3f(63.0, 91.0, 184.0) / 255.0, vec3f(236.0, 241.0, 255.0) / 255.0, dark);
  let glint_a = select(0.55, 0.7, dark) * u.glow * clamp(1.0 - length(p - u.pointer) / (105.0 * u.px), 0.0, 1.0);
  ring = over_premul(vec4f(glint_c * glint_a, glint_a), ring);
  let inside = rim_cover(d);
  color = color * (1.0 - inside * ring.a) + ring.rgb * inside;
  return layered(vec4f(color, clamp(0.5 - d, 0.0, 1.0)), under);
}

// The frosted band over the top of a scrolled list, as macOS's scroll edge: the sidebar's glass over the
// background, solid down to fade_from and fading out by fade_to, shown as far as `glow` says. What scrolls
// under it is not blurred, since a shader here cannot read what is drawn before it: it fades into the band.
fn scroll_edge(p: vec2f) -> vec4f {
  let t = clamp((p.y - u.fade_from) / max(u.fade_to - u.fade_from, 1.0), 0.0, 1.0);
  let cover = 1.0 - smoothstep(0.0, 1.0, t);
  let color = mix(saturated(backdrop(object_uv(p)), u.sat), u.tint.rgb, u.tint.a);
  return vec4f(color, cover * u.glow);
}

// The lit glass rim alone, over a surface drawn by something else: a dialog's frame, or the sidebar's
// right edge (`bend` 1: that edge only). Lit as a card's rim is, with the pointer's highlight.
fn rim_only(p: vec2f) -> vec4f {
  let rad = u.radius * u.px;
  let d = box_distance(p, u.rect, rad);
  let rim = dock_rim(d);
  if (d > 0.5 || rim <= 0.0) { return vec4f(0.0); }
  let dir = edge_dir(p, d, rad);
  let c = u.rect.xy + 0.5 * u.rect.zw;
  let near = exp(-length(u.pointer - p) / (90.0 * u.px)) * u.glow;
  let face = clamp(dot(dir, normalize(u.pointer - c + vec2f(1e-4, 0.0))), 0.0, 1.0);
  let pointer = near * 0.6 * (0.4 + 0.6 * face);
  // As the cards' rim (the iOS panel's strength and lay); the sidebar's right edge is a hairline about
  // 12 levels over the sidebar at rest.
  let side = max(dir.x, 0.0);
  var lit = (0.04 + 0.96 * dir.y * dir.y + 0.5 * side * side + pointer) * 0.53;
  if (u.bend > 0.5) {
    // Faded in below the page's title, where the frosted band of a scrolled list meets the edge.
    let below = smoothstep(u.fade_from, max(u.fade_to, u.fade_from + 1.0), p.y);
    lit = (0.15 + 0.5 * pointer) * smoothstep(0.5, 0.9, dir.x) * below;
  }
  let a = rim * lit * select(0.22, 0.34, u.light < 0.5);
  return vec4f(1.0, 1.0, 1.0, clamp(a, 0.0, 1.0));
}

// A direction from a difference of distances; straight up where there is none.
fn safe_dir(dd: vec2f) -> vec2f {
  if (dot(dd, dd) < 1e-6) { return vec2f(0.0, -1.0); }
  return normalize(dd);
}

// The way out of the rounded rectangle `u.rect` at `p`, `d` its distance there; straight up where it is
// undefined (on the shape's middle lines).
fn edge_dir(p: vec2f, d: f32, rad: f32) -> vec2f {
  let dd = vec2f(box_distance(p + vec2f(1.0, 0.0), u.rect, rad) - d, box_distance(p + vec2f(0.0, 1.0), u.rect, rad) - d);
  if (dot(dd, dd) < 1e-6) { return vec2f(0.0, -1.0); }
  return normalize(dd);
}

// The Dock's rim across the edge on a screen of two pixels a point, `d` of those pixels out (negative
// inside): a line one pixel wide at the edge, then a glow at 0.6 of it falling off over 0.9 px and a tail at
// 0.15 over 6 px. One point wide in all.
fn dock_rim_2x(d: f32) -> f32 {
  let line = clamp(0.5 - d, 0.0, 1.0) - clamp(-0.5 - d, 0.0, 1.0);
  let x = -d - 1.0;
  let glow = select(0.0, 0.6 * exp(-x / 0.9) + 0.15 * exp(-x / 6.0), x > 0.0);
  return line + glow;
}

// The rim `d` device pixels out, as wide in points on every screen. With fewer pixels a point, a pixel takes
// the average of the two-pixels-a-point rim over what it covers: the line's share of it, and the glow
// integrated over it. In the light theme the line stays one full device pixel (averaged, the
// white line fades on a pale page), with the glow averaged beyond it.
fn dock_rim(d: f32) -> f32 {
  let k = 2.0 / u.px;
  if (k <= 1.0) { return dock_rim_2x(d); }
  let a = (d - 0.5) * k;
  let b = (d + 0.5) * k;
  let line = max(min(b, 0.0) - max(a, -1.0), 0.0);
  var glow = 0.0;
  let far = -a - 1.0;
  if (far > 0.0) {
    let near = max(-b - 1.0, 0.0);
    glow = 0.54 * (exp(-near / 0.9) - exp(-far / 0.9)) + 0.9 * (exp(-near / 6.0) - exp(-far / 6.0));
  }
  let averaged = (line + glow) / k;
  if (u.light > 0.5) {
    return max(clamp(0.5 - d, 0.0, 1.0) - clamp(-0.5 - d, 0.0, 1.0), averaged);
  }
  return averaged;
}

// The dark hairline outside a card's rim, `d` device pixels out, as wide in points on every screen: on a
// screen of two pixels a point it fades out from half a pixel to 1.6 pixels outside the edge.
fn card_outline(d: f32) -> f32 {
  let k = 2.0 / u.px;
  if (k <= 1.0) { return 1.0 - smoothstep(0.5, 1.6, d); }
  var sum = 0.0;
  for (var i = 0; i < 4; i++) {
    sum += 1.0 - smoothstep(0.5, 1.6, (d - 0.5 + (f32(i) + 0.5) / 4.0) * k);
  }
  return sum / 4.0;
}

// `over` drawn on `under`, both premultiplied.
fn over_premul(over: vec4f, under: vec4f) -> vec4f {
  return over + under * (1.0 - over.a);
}

// The card's rim gradient (`--ec-card-rim`) at `t` along it, premultiplied: the colour stops of
// dark or light, with CSS's straight lines between them.
fn card_gradient(t: f32, dark: bool) -> vec4f {
  var stops: array<vec4f, 4>;
  var at: array<f32, 4>;
  if (dark) {
    stops = array<vec4f, 4>(vec4f(246.0, 249.0, 255.0, 0.3 * 255.0), vec4f(219.0, 223.0, 234.0, 0.05 * 255.0),
      vec4f(0.0), vec4f(242.0, 245.0, 254.0, 0.12 * 255.0));
    at = array<f32, 4>(0.0, 0.3, 0.62, 1.0);
  } else {
    stops = array<vec4f, 4>(vec4f(255.0, 255.0, 255.0, 0.95 * 255.0), vec4f(0.0), vec4f(0.0),
      vec4f(120.0, 132.0, 170.0, 0.14 * 255.0));
    at = array<f32, 4>(0.0, 0.35, 0.65, 1.0);
  }
  let k = clamp(t, 0.0, 1.0);
  var i = 0;
  if (k > at[1]) { i = 1; }
  if (k > at[2]) { i = 2; }
  let f = (k - at[i]) / max(at[i + 1] - at[i], 1e-4);
  let a = stops[i] / 255.0;
  let b = stops[i + 1] / 255.0;
  return mix(vec4f(a.rgb * a.a, a.a), vec4f(b.rgb * b.a, b.a), f);
}

fn pill(p: vec2f) -> vec4f {
  let size = u.rect.zw;
  let rad = min(u.radius * u.px, 0.5 * min(size.x, size.y));
  let d = box_distance(p, u.rect, rad);
  let under = shadow(p, rad, 1.0, mix(2.5, 4.0, u.light));
  if (d > 0.5) { return under; }
  // Which way the rim faces here: the light comes from the upper left and leaves through the lower
  // right, where glass is brightest.
  let e = 0.75 * u.px;
  let n = normalize(vec2f(
    box_distance(p + vec2f(e, 0.0), u.rect, rad) - box_distance(p - vec2f(e, 0.0), u.rect, rad),
    box_distance(p + vec2f(0.0, e), u.rect, rad) - box_distance(p - vec2f(0.0, e), u.rect, rad)) + vec2f(1e-5));
  let toward = dot(n, normalize(vec2f(0.9, 0.45)));
  let inside = rim_cover(d);
  let band = exp(d / (3.0 * u.px));
  let near = exp(-pow(length(u.pointer - p) / (36.0 * u.px), 2.0));
  var color = u.tint;
  if (u.light > 0.5) {
    color = mix(color, vec4f(0.80, 0.81, 0.86, color.a), 0.22 * band * clamp(0.6 - toward, 0.0, 1.0));
    color = mix(color, vec4f(1.0), inside * u.rim * clamp(0.75 + 0.4 * toward, 0.0, 1.0));
  } else {
    color = mix(color, vec4f(0.0, 0.0, 0.0, color.a), 0.10 * band * clamp(0.4 - toward, 0.0, 1.0));
    let lit = u.rim * (0.11 + 0.24 * pow(clamp(toward, 0.0, 1.0), 2.0)) + 0.5 * u.glow * near;
    color = layered(vec4f(0.94, 0.96, 1.0, inside * lit), color);
  }
  color.a *= clamp(0.5 - d, 0.0, 1.0);
  return layered(color, under);
}

fn groove(p: vec2f) -> vec4f {
  let rad = u.radius * u.px;
  let d = box_distance(p, u.rect, rad);
  // A line under the lower edge, where the surface catches the light again.
  let lip = box_distance(p - vec2f(0.0, u.px), u.rect, rad);
  let lip_a = clamp(0.5 - lip, 0.0, 1.0) * clamp(0.5 + d, 0.0, 1.0);
  let under = vec4f(1.0, 1.0, 1.0, lip_a * mix(0.06, 0.3, u.light));
  if (d > 0.5) { return under; }
  // The shade along the inner edge, deeper at the top.
  let deep = box_distance(p - vec2f(0.0, u.px), u.rect, rad);
  let shade = 1.0 / (1.0 + exp(-3.4 * deep / (3.0 * u.px)));
  // In light it has a thin outline instead.
  let depth = mix(0.58 * shade, 0.10 * rim_cover(d), u.light);
  let dark = vec4f(mix(vec3f(0.0), vec3f(35.0, 42.0, 66.0) / 255.0, u.light), depth);
  var color = layered(dark, u.tint);
  color.a *= clamp(0.5 - d, 0.0, 1.0);
  return layered(color, under);
}

fn primary(p: vec2f) -> vec4f {
  let size = u.rect.zw;
  let rad = min(u.radius * u.px, 0.5 * min(size.x, size.y));
  let d = box_distance(p, u.rect, rad);
  let under = shadow(p, rad, 2.0, 6.0);
  if (d > 0.5) { return under; }
  // Four shades along a line at 172 degrees, as a CSS gradient draws them.
  let along = vec2f(0.1392, 0.9903);
  let at = p - u.rect.xy - 0.5 * size;
  let t = dot(at, along) / (size.x * along.x + size.y * along.y) + 0.5;
  var color = mix(u.colors[0].rgb, u.colors[1].rgb, clamp(t / 0.28, 0.0, 1.0));
  color = mix(color, u.colors[2].rgb, clamp((t - 0.28) / 0.37, 0.0, 1.0));
  color = mix(color, u.colors[3].rgb, clamp((t - 0.65) / 0.35, 0.0, 1.0));
  let from_top = (p.y - u.rect.y) / u.px;
  // Light caught inside the edge, and a thin ring in it, brightest at the right. Only light draws this
  // pill; dark's primary is always its glass lens.
  let right = clamp(at.x / (0.5 * size.x), 0.0, 1.0);
  color = mix(color, vec3f(1.0), 0.14 * exp(d / (2.2 * u.px)));
  color = mix(color, vec3f(0.74, 0.82, 1.0), rim_cover(d + u.px) * (0.1 + 0.15 * clamp(from_top / 20.0, 0.0, 1.0) + 0.45 * pow(right, 6.0)));
  // Under the pointer.
  color = min(color * (1.0 + 0.06 * u.glow), vec3f(1.0));
  return layered(vec4f(color, clamp(0.5 - d, 0.0, 1.0)), under);
}

// Both curves at a place: their heights and slopes, between two moments `step` points apart.
fn speeds_at(x: f32, step: f32) -> vec4f {
  let i = clamp(i32(floor(x / step)), 0, i32(u.sat) - 2);
  let t = clamp(x / step - f32(i), 0.0, 1.0);
  let a = u.speeds[i];
  let b = u.speeds[i + 1];
  let height = a.xy * (2.0 * t * t * t - 3.0 * t * t + 1.0) + b.xy * (3.0 * t * t - 2.0 * t * t * t)
    + step * (a.zw * (t * t * t - 2.0 * t * t + t) + b.zw * (t * t * t - t * t));
  let slope = (a.xy - b.xy) * (6.0 * t * t - 6.0 * t) / step
    + a.zw * (3.0 * t * t - 4.0 * t + 1.0) + b.zw * (3.0 * t * t - 2.0 * t);
  return vec4f(height, slope);
}

// tint: the download's colour, shadow: the upload's, bend: where the first moment is, fall: the distance
// between two, sat: how many there are, glow: where the pointer is, below 0 for nowhere.
fn graph(p: vec2f) -> vec4f {
  let at = (p - u.rect.xy) / u.px;
  let size = u.rect.zw / u.px;
  if (at.x < 0.0 || at.x > size.x || at.y < 0.0 || at.y > size.y) { return vec4f(0.0); }
  var out = vec4f(0.0);
  let x = at.x - u.bend;
  let last = u.fall * (u.sat - 1.0);
  if (u.sat > 1.5 && x >= -0.75 && x <= last + 0.75) {
    let curves = speeds_at(x, u.fall);
    let height = size.y - at.y;
    let within = clamp(min(x, last - x) * u.px + 0.5, 0.0, 1.0);
    let under = clamp((curves.xy - height) * u.px + 0.5, vec2f(0.0), vec2f(1.0)) * within;
    let away = abs(curves.xy - height) / sqrt(1.0 + curves.zw * curves.zw);
    let line = clamp((0.75 - away) * u.px + 0.5, vec2f(0.0), vec2f(1.0)) * clamp(within + 0.5, 0.0, 1.0);
    out = layered(vec4f(u.shadow.rgb, 0.18 * under.y), out);
    out = layered(vec4f(u.tint.rgb, 0.3 * under.x), out);
    out = layered(vec4f(u.shadow.rgb, line.y), out);
    out = layered(vec4f(u.tint.rgb, line.x), out);
    // Both ends fade out over a tenth of the width.
    out.a *= clamp(min(at.x, size.x - at.x) / (0.1 * size.x), 0.0, 1.0);
  }
  if (u.glow >= 0.0) {
    out = layered(vec4f(u.colors[0].rgb, clamp(1.0 - abs(at.x - u.glow) * u.px, 0.0, 1.0)), out);
  }
  return out;
}

// The lens. Its values follow the uniforms in `speeds` (glass.rs, `Lens`):
// 0 the track under it (x, y, w, h; w 0: none), 1 the track's colour,
// 2 bevel, refraction (px), colour split, frost (0 clear, 1 the resting look),
// 3 rim light, top light, caustic, inner shading,
// 4 shadow softness, shadow offset (px), magnification, blur at the rim (px),
// 5 the resting look's colour and how much of it covers what is under,
// 6 the surface under it when solid (alpha 0: the glass of the pane in tint and sat),
// 7 the light of a press: where (px), how white, how far it reaches (px),
// 8 corner radius (px), how much the resting look darkens at its rim, the design unit (px), the track's
//   corner radius (px),
// 9 how much of the resting colour covers the bent glass (resting glass), how much less of it at the rim
//   (tinted glass), and a brightness factor for the whole glass.
// Like 1.5.5's lens it does not read the screen: it works out what lies under it, at bent points.

fn round_box(local: vec2f, half: vec2f, rad: f32) -> f32 {
  let q = abs(local) - half + rad;
  return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - rad;
}

// What the lens lies on, without the track.
fn lens_surface(q: vec2f) -> vec3f {
  let solid = u.speeds[6];
  if (solid.a > 0.0) { return solid.rgb; }
  return mix(saturated(backdrop(object_uv(q)), u.sat), u.tint.rgb, u.tint.a);
}

// What the lens lies on, the track included.
fn lens_below(q: vec2f) -> vec3f {
  var c = lens_surface(q);
  let track = u.speeds[0];
  if (track.z > 0.0) {
    let d = box_distance(q, track, min(u.speeds[8].w, 0.5 * min(track.z, track.w)));
    c = mix(c, u.speeds[1].rgb, u.speeds[1].a * clamp(0.5 - d, 0.0, 1.0));
  }
  return c;
}

// What lies under at `q`, softened over `blur` pixels.
fn lens_blurred(q: vec2f, blur: f32) -> vec3f {
  if (blur < 0.75) { return lens_below(q); }
  let k = 0.7 * blur;
  return 0.28 * lens_below(q) + 0.18 * (lens_below(q + vec2f(k, k)) + lens_below(q + vec2f(-k, k))
    + lens_below(q + vec2f(k, -k)) + lens_below(q + vec2f(-k, -k)));
}

// 1.5.5's dim: a darkening as its shader applies it.
fn dim3(k: vec3f) -> vec3f {
  return pow(clamp(k, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2));
}

fn dim1(k: f32) -> f32 {
  return pow(clamp(k, 0.0, 1.0), 1.0 / 2.2);
}

// The lens, after 1.5.5's engine.ts, in its design units (`unit` pixels each): the bend and the shading
// sit in a band at the rim and the middle stays flat; the top is dimmed a little, not lit; the rim's
// light is a thin line inside the edge, on its sides and bottom.
fn lens(p: vec2f) -> vec4f {
  let unit = max(u.speeds[8].z, 1e-3);
  let body = u.rect;
  let half_px = 0.5 * body.zw;
  let c = body.xy + half_px;
  let half = half_px / unit;
  let local = (p - c) / unit;
  let radius = u.speeds[8].x / unit;
  let dist = round_box(local, half, radius);
  let shape = u.speeds[4];
  let soft = max(shape.x / unit, 1.0);
  let offset = shape.y / unit;
  let ny = local.y / half.y;
  let nx = local.x / half.x;

  // The shadow: tight and wide, below the middle only, faded right at the glass.
  let v_fade = smoothstep(-0.1, 0.9, ny) * 0.92 + 0.08;
  let outside = smoothstep(-4.0, 14.0, dist);
  let near = 1.0 - smoothstep(-6.0, soft, round_box(local - vec2f(0.0, offset), half, radius));
  let far = 1.0 - smoothstep(-10.0, soft * 1.5, round_box(local - vec2f(0.0, offset * 1.6), half, radius));
  let sh = clamp((near + far) * u.shadow.a * v_fade * outside, 0.0, 0.85);
  let shade = vec4f(u.shadow.rgb, 1.0 - dim1(1.0 - sh));
  let aa = max(fwidth(dist), 1e-4);
  let mask = 1.0 - smoothstep(-aa, aa, dist);
  if (mask <= 0.0) { return shade; }

  let optics = u.speeds[2];
  let bevel = max(optics.x / unit, 2.0);
  let refract = optics.y / unit;
  let frost = optics.w;
  let clear = 1.0 - frost;
  // The height of the bevel: 0 at the rim, 1 where the flat middle begins.
  let t = pow(clamp(-dist / bevel, 0.0, 1.0), 1.0 / 1.4);
  let h = sqrt(1.0 - (1.0 - t) * (1.0 - t));
  let depth = clamp(1.0 - h, 0.0, 1.0);
  let e = 1.25;
  let dir = safe_dir(vec2f(round_box(local + vec2f(e, 0.0), half, radius) - dist,
    round_box(local + vec2f(0.0, e), half, radius) - dist));
  // The bend reaches 35 % of the bevel in from the rim. Its way in follows corners at least that round,
  // so it has no seams on the diagonals.
  let band = bevel * 0.35;
  let field_r = min(max(radius, band), min(half.x, half.y) - 0.5);
  let fd = round_box(local, half, field_r);
  let bend_dir = safe_dir(vec2f(round_box(local + vec2f(e, 0.0), half, field_r) - fd,
    round_box(local + vec2f(0.0, e), half, field_r) - fd));
  let bend_edge = 1.0 - smoothstep(0.0, band, -fd);
  let magnified = local / (shape.z * h + 1.0);
  let bend = -bend_dir * refract * pow(bend_edge, 1.6);
  let blur = mix(0.35, 1.0, pow(bend_edge, 1.3)) * shape.w;
  let at = c + magnified * unit;
  var glass = lens_blurred(at + bend * unit, blur);
  let split = optics.z * 0.35;
  if (split > 0.001) {
    glass.r = lens_blurred(at + bend * unit * (1.0 + split), blur).r;
    glass.b = lens_blurred(at + bend * unit * (1.0 - split), blur).b;
  }

  // The top: a little darker, a little bluer.
  let light = u.speeds[3];
  let top = (1.0 - smoothstep(-0.05, 0.75, ny)) * (1.0 - nx * 0.12) * light.y * 0.6 + 0.02 * clear;
  glass *= dim3(1.0 - vec3f(1.0, 1.0, 0.72) * top);

  // At rest: the knob's white, or the selection's tint over what is under.
  let rest = u.speeds[5];
  let frosted = mix(lens_blurred(at, blur), rest.rgb, rest.a) * (1.0 - u.speeds[8].y * pow(1.0 - h, 1.3));
  glass = mix(glass, frosted, frost);
  // Resting glass: its tint over what it bends, as 1.5.5's clear glass at rest.
  glass = mix(glass, rest.rgb, u.speeds[9].x * (1.0 - bend_edge * u.speeds[9].y));

  // Inner shading: just inside the rim, a wide band on the left, a deep ring.
  let up = clamp(-dir.y, 0.0, 1.0);
  let right = clamp(dir.x, 0.0, 1.0);
  let left = clamp(-dir.x, 0.0, 1.0);
  let down = clamp(dir.y, 0.0, 1.0);
  let inner = light.w;
  let inner_band = smoothstep(bevel * -0.19, bevel * -0.024, dist);
  glass *= dim1(1.0 - inner_band * (up + left * 0.6 + right * 0.3 + down * 0.15) * inner * 2.2);
  let deep_band = smoothstep(bevel * -0.73, bevel * -0.13, dist);
  glass *= dim1(1.0 - deep_band * left * inner * 2.0);
  let hx = (dist + bevel * 0.45) / (bevel * 0.26);
  let ring = exp(-hx * hx);
  glass *= dim1(1.0 - ring * (right * 0.9 + up * 0.5 + left * 0.4 + down * 0.3) * inner * 1.5);

  // The rim's light: a thin line just inside the edge, strongest on the right, then the left and the
  // bottom; the pointer turns it a little towards itself. It takes the colour of what the rim faces
  // where that differs from what the glass lies on.
  // 0.55 point wide, 1.1 pixels on a screen of two pixels a point. With fewer pixels a point its middle is
  // put on the middle of a pixel: between two, a line that thin shows as two faint pixels. In the light
  // theme that is the second pixel in, the first one the edge's smoothing covers in part, which lets the
  // pale page through the white line.
  let rim_w = max(0.55 * u.px / unit, 1.0);
  var rim_at = rim_w * 1.8;
  if (u.px < 2.0) {
    rim_at = (select(floor(rim_at * unit) + 0.5, 1.5, u.light > 0.5)) / unit;
  }
  let rim_line = 1.0 - smoothstep(0.0, rim_w * 1.6, abs(dist + rim_at));
  let fall = exp(-(local.y / 30.0) * (local.y / 30.0));
  let studio = right * right * fall * 0.9 + down * down * 0.2 + left * left * 0.55;
  // While the pointer is in the window the light turns towards it, aimed from the glass's middle.
  let light_dir = normalize(u.pointer - c + vec2f(1e-4, 0.0));
  let light_cos = dot(dir, light_dir);
  let aimed = pow(clamp(light_cos, 0.0, 1.0), 2.0) * 0.9 + pow(clamp(-light_cos, 0.0, 1.0), 2.0) * 0.55;
  let rim_dir = mix(studio, aimed, 0.4 * u.glow);
  let seen = lens_below(p + dir * 3.0 * unit);
  let under = lens_surface(p);
  let differs = seen - under;
  let much = min(max(max(abs(differs.r), abs(differs.g)), abs(differs.b)) * 2.0, 1.0);
  let rim_color = mix(vec3f(1.0), seen / max(max(max(seen.r, seen.g), seen.b), 1e-3), much * 0.6 * clear);
  glass += rim_color * rim_line * rim_dir * light.x;
  // The rim mirrors a neighbour of another colour in a thin band.
  glass += max(seen - glass, vec3f(0.0)) * rim_line * much * 0.35 * clear;

  // Caustic: warm light gathering inside the bottom edge.
  glass += vec3f(1.0, 0.92, 0.86) * smoothstep(0.72, 0.98, depth) * down * light.z;
  let press = u.speeds[7];
  if (press.z > 0.0) {
    let white = press.z * max(1.0 - length(p - press.xy) / max(press.w, 1.0), 0.0);
    glass = mix(glass, vec3f(1.0), min(white, 1.0));
  }
  glass = min(glass * max(u.speeds[9].z, 0.0), vec3f(1.0));
  return layered(vec4f(glass, mask), shade);
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let p = pos.xy;
  if (u.kind < 0.5) {
    if (u.radius > 0.0) {
      // A picture of the whole background in a rounded rectangle, for the choice of skin.
      let half = 0.5 * u.rect.zw;
      let from_middle = p - u.rect.xy - half;
      let q = abs(from_middle) - (half - u.radius);
      let edge = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - u.radius;
      let uv = from_middle * vec2f(1.0, -1.0) / max(u.rect.z, u.rect.w) / u.scale;
      return finish(mesh(uv), p, clamp(0.5 - edge, 0.0, 1.0));
    }
    return finish(backdrop(object_uv(p)), p, 1.0);
  }
  var out: vec4f;
  if (u.kind < 1.5) {
    out = card(p);
  } else if (u.kind < 2.5) {
    out = vec4f(mix(saturated(backdrop(object_uv(p)), u.sat), u.tint.rgb, u.tint.a), 1.0);
  } else if (u.kind < 3.5) {
    out = pill(p);
  } else if (u.kind < 4.5) {
    out = groove(p);
  } else if (u.kind < 5.5) {
    out = primary(p);
  } else if (u.kind < 6.5) {
    out = graph(p);
  } else if (u.kind < 7.5) {
    out = lens(p);
  } else if (u.kind < 8.5) {
    out = rim_only(p);
  } else {
    out = scroll_edge(p);
  }
  if (out.a <= 0.0) { discard; }
  return finish(out.rgb, p, out.a);
}

// The gradient for mesh_texture: rect.zw is the texture's size, res the window's.
@fragment
fn fs_gradient(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let p = pos.xy / u.rect.zw * u.res;
  return vec4f(mesh(object_uv(p)), 1.0);
}
