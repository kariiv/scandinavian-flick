// Bloom and the final picture.
@group(0) @binding(0) var tIn: texture_2d<f32>;
@group(0) @binding(1) var sLin: sampler;
struct Look { a: vec4f, e: vec4f, s: vec4f, c: vec4f } // extra gain, bloom, vignette, seed; exposure of the look, seconds, start afresh, middle brightness; sun in the picture, seen, aspect; its colour
@group(0) @binding(2) var<uniform> K: Look;
@group(0) @binding(3) var tBloom: texture_2d<f32>;
@group(0) @binding(4) var tLut: texture_3d<f32>;
@group(0) @binding(5) var tExp: texture_2d<f32>;    // one pixel: exposure, brightness, how much of the sun is seen
@group(0) @binding(6) var tDepth: texture_multisampled_2d<f32>;
@group(0) @binding(9) var sNear: sampler;
fn deep(p: vec2i) -> f32 { return textureLoad(tDepth, p, 0).r; }

struct O { @builtin(position) p: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) i: u32) -> O { let q = vec2f(f32((i << 1u) & 2u), f32(i & 2u)); var o: O; o.p = vec4f(q * 2. - 1., 0., 1.); o.uv = vec2f(q.x, 1. - q.y); return o; }
fn lum(c: vec3f) -> f32 { return dot(c, vec3f(.2126, .7152, .0722)); }
fn clean(c: vec3f) -> vec3f { return clamp(c, vec3f(0.), vec3f(900.)); }
fn s(uv: vec2f, x: f32, y: f32, px: vec2f) -> vec3f { return clean(textureSampleLevel(tIn, sLin, uv + vec2f(x, y) * px, 0.).rgb); }
fn k(c: vec3f) -> vec4f { let w = 1. / (1. + lum(c)); return vec4f(c * w, w); }
@fragment fn first(i: O) -> @location(0) vec4f { // one hot pixel must not sparkle
  let px = 1. / vec2f(textureDimensions(tIn)); let q = k(s(i.uv, -1., -1., px)) + k(s(i.uv, 1., -1., px)) + k(s(i.uv, -1., 1., px)) + k(s(i.uv, 1., 1., px)); return vec4f(q.rgb / q.a, 1.);
}
@fragment fn down(i: O) -> @location(0) vec4f {
  let px = 1. / vec2f(textureDimensions(tIn)); let c = s(i.uv, 0., 0., px) * .125 + (s(i.uv, -2., 2., px) + s(i.uv, 2., 2., px) + s(i.uv, -2., -2., px) + s(i.uv, 2., -2., px)) * .03125
    + (s(i.uv, 0., 2., px) + s(i.uv, -2., 0., px) + s(i.uv, 2., 0., px) + s(i.uv, 0., -2., px)) * .0625 + (s(i.uv, -1., 1., px) + s(i.uv, 1., 1., px) + s(i.uv, -1., -1., px) + s(i.uv, 1., -1., px)) * .125; return vec4f(c, 1.);
}
@fragment fn upward(i: O) -> @location(0) vec4f {
  let px = 1. / vec2f(textureDimensions(tIn)); let c = (s(i.uv, 0., 0., px) * 4. + (s(i.uv, -1., 0., px) + s(i.uv, 1., 0., px) + s(i.uv, 0., 1., px) + s(i.uv, 0., -1., px)) * 2. + s(i.uv, -1., -1., px) + s(i.uv, 1., -1., px) + s(i.uv, -1., 1., px) + s(i.uv, 1., 1., px)) * .0625;
  return vec4f(c, .55); // blended over the sharper level
}
@fragment fn expose(i: O) -> @location(0) vec4f { // the eye gets used to bright and dark places
  var s = 0.; var w = 0.;
  for (var j = 0; j < 9; j++) { for (var x = 0; x < 16; x++) {
    let u = (vec2f(f32(x), f32(j)) + .5) / vec2f(16., 9.); let c = (u - vec2f(.5, .58)) * vec2f(1.1, 1.5); let k = .25 + exp(-dot(c, c) * 4.);
    s += k * clamp(log2(max(lum(clean(textureSampleLevel(tIn, sLin, u, 0.).rgb)), 1e-4)), -12., 6.); w += k;
  } }
  let m = s / w; let g = K.e.x * clamp(exp2((log2(K.e.w / K.e.x) - m) * .36), .62, 1.55); let old = textureLoad(tExp, vec2i(0), 0); let snap = K.e.z > .5 || old.r < 1e-5; var p = old.r; if (snap) { p = g; }
  var sun = 0.; let size = vec2f(textureDimensions(tDepth));
  if (K.s.z > .5) { for (var k = 0; k < 16; k++) {
    let a = f32(k) * 2.4; let u = K.s.xy + vec2f(cos(a) / K.s.w, sin(a)) * sqrt((f32(k) + .5) / 16.) * .018;
    if (all(u > vec2f(0.)) && all(u < vec2f(1.)) && deep(vec2i(u * size)) <= 0.) { sun += .0625; }
  } }
  return vec4f(exp2(mix(log2(p), log2(g), 1. - exp(-K.e.y * select(2.2, 3.6, g < p)))), m, mix(old.b, sun, select(1. - exp(-K.e.y * 25.), 1., snap)), 1.);
}
fn spot(uv: vec2f, c: vec2f, r: f32, soft: f32) -> f32 { return smoothstep(r, r * (1. - soft), length((uv - c) * vec2f(K.s.w, 1.))); }
fn flare(uv: vec2f, seen: f32) -> vec3f { // the sun in the lens
  let s = K.s.xy; let x = .5 - s; let q = (uv - s) * vec2f(K.s.w, 1.); let r = length(q);
  let f = vec3f(.9, .55, .30) * spot(uv, s + x * 1.35, .045, .5) * .35 + vec3f(.35, .65, .55) * spot(uv, s + x * 1.72, .085, .25) * .16 + vec3f(.55, .45, .8) * spot(uv, s + x * 2.35, .16, .3) * .09
    + vec3f(.9, .7, .4) * spot(uv, s + x * .62, .022, .6) * .4 + vec3f(1., .72, .42) * (.020 / (r * r * 60. + .12)) * 1.6;
  return f * K.c.rgb * seen * smoothstep(1.1, .5, length(x));
}
@fragment fn last(i: O) -> @location(0) vec4f {
  let dim = vec2f(textureDimensions(tIn)); let t = 1. / dim; let U = K.a; let ex = textureLoad(tExp, vec2i(0), 0); let sq = U.x * ex.r; let c = s(i.uv, 0., 0., t);
  // sharpen in a compressed range, never past the neighbours
  let a = s(i.uv, 1., 0., t) * sq; let b = s(i.uv, -1., 0., t) * sq; let d = s(i.uv, 0., 1., t) * sq; let e = s(i.uv, 0., -1., t) * sq; let m = c * sq;
  let ca = a / (1. + a); let cb = b / (1. + b); let cd = d / (1. + d); let ce = e / (1. + e); let cm = m / (1. + m); let lo = min(min(ca, cb), min(cd, ce)); let hi = max(max(ca, cb), max(cd, ce));
  let q = min(clamp(cm + (cm - (ca + cb + cd + ce) * .25) * .35, min(lo, cm), max(hi, cm)), vec3f(.9995)); var col = q / (1. - q);
  col = mix(col, textureSampleLevel(tBloom, sLin, i.uv, 0.).rgb * sq, U.y); if (K.s.z * ex.b > .003) { col += flare(i.uv, ex.b) * sq; } let asp = dim.x / dim.y; let v = (i.uv - .5) * vec2f(asp, 1.) / length(vec2f(asp, 1.)) * 2.; let r2 = dot(v, v); let vg = 1. / (1. + U.z * r2); col *= vg * vg;
  let n = 48.; let g = clamp((log2(max(col, vec3f(1e-5))) + 9.5) / 16., vec3f(0.), vec3f(1.)); var o = textureSampleLevel(tLut, sLin, g * (n - 1.) / n + .5 / n, 0.).rgb;
  let h = fract(sin(vec2f(dot(i.p.xy + U.w, vec2f(12.9898, 78.233)), dot(i.p.xy + U.w, vec2f(39.346, 11.135)))) * 43758.5453); let L = lum(o); o += (h.x + h.y - 1.) * (.012 * (.35 + 2.2 * L * (1. - L)) + 1. / 255.); return vec4f(o, 1.);
}
