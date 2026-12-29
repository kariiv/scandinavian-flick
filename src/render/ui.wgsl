// Flat things over the picture: rounded boxes, letters and symbols.
struct View { size: vec2f, pad: vec2f }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;
@group(0) @binding(3) var photo: texture_2d<f32>;

struct In {
  @location(0) rect: vec4f,
  @location(1) uv: vec4f,
  @location(2) fill: vec4f,
  @location(3) edge: vec4f,
  // Corner radius, edge width, kind, unit of a stripe.
  @location(4) shape: vec4f,
}
struct V {
  @builtin(position) pos: vec4f,
  @location(0) p: vec2f,
  @location(1) uv: vec2f,
  @location(2) @interpolate(flat) half: vec2f,
  @location(3) @interpolate(flat) fill: vec4f,
  @location(4) @interpolate(flat) edge: vec4f,
  @location(5) @interpolate(flat) shape: vec4f,
}
@vertex fn vs(@builtin(vertex_index) i: u32, a: In) -> V {
  let c = vec2f(f32(i & 1u), f32(i >> 1u));
  // Boxes get a pixel more on each side for their soft edge.
  let grow = select(0., 1., a.shape.z != 1. && a.shape.z != 3.);
  let q = a.rect.xy - grow + c * (a.rect.zw + 2. * grow);
  var o: V;
  o.pos = vec4f(q / view.size * vec2f(2., -2.) + vec2f(-1., 1.), 0., 1.);
  o.half = a.rect.zw * .5;
  o.p = q - a.rect.xy - o.half;
  o.uv = mix(a.uv.xy, a.uv.zw, c);
  o.fill = a.fill;
  o.edge = a.edge;
  o.shape = a.shape;
  return o;
}
@fragment fn fs(v: V) -> @location(0) vec4f {
  if v.shape.z == 1. {
    let a = textureSampleLevel(atlas, smp, v.uv, 0.).r * v.fill.a;
    return vec4f(v.fill.rgb * a, a);
  }
  if v.shape.z == 3. { return textureSampleLevel(photo, smp, v.uv, 0.) * v.fill.a; }
  let r = min(v.shape.x, min(v.half.x, v.half.y));
  let q = abs(v.p) - v.half + r;
  let d = length(max(q, vec2f(0.))) + min(max(q.x, q.y), 0.) - r;
  let cover = clamp(.5 - d, 0., 1.);
  let inner = clamp(.5 - d - v.shape.y, 0., 1.);
  var c = v.fill;
  if v.shape.z == 2. {
    // Slanted stripes.
    let u = v.shape.w;
    let t = (v.p.x * .906 + v.p.y * .423) / u;
    c = mix(v.fill, v.edge, clamp((fract(t / 12.) * 12. - 7.) * u + .5, 0., 1.));
    return vec4f(c.rgb, 1.) * c.a * cover;
  }
  let f = vec4f(c.rgb, 1.) * c.a;
  let e = vec4f(v.edge.rgb, 1.) * v.edge.a;
  return mix(e, f, inner) * cover;
}
