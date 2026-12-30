// The blur of a lens: what is in front of or behind the focused distance spreads over a disc.
struct Lens { coc: vec4f, look: vec4f } // scale, focus, largest disc in pixels of the half picture, near plane; tile, samples
@group(0) @binding(0) var tIn: texture_2d<f32>;
@group(0) @binding(1) var sLin: sampler;
@group(0) @binding(2) var<uniform> L: Lens;
@group(0) @binding(3) var tB: texture_2d<f32>;
@group(0) @binding(4) var tDepth: texture_multisampled_2d<f32>;
@group(0) @binding(9) var sNear: sampler;
fn deep(p: vec2i) -> f32 { return textureLoad(tDepth, p, 0).r; }

struct O { @builtin(position) p: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) i: u32) -> O { let q = vec2f(f32((i << 1u) & 2u), f32(i & 2u)); var o: O; o.p = vec4f(q * 2. - 1., 0., 1.); o.uv = vec2f(q.x, 1. - q.y); return o; }
fn clean(c: vec3f) -> vec3f { return clamp(c, vec3f(0.), vec3f(900.)); }
fn disc(q: vec2i) -> f32 { // negative in front of the focus
  let z = L.coc.w / max(deep(q), 1e-6); return clamp(L.coc.x * (z - L.coc.y) / z, -L.coc.z, L.coc.z);
}
@fragment fn half(i: O) -> @location(0) vec4f {
  let p = vec2i(i.p.xy) * 2; let s = vec2i(textureDimensions(tIn)) - 1; var a = vec3f(0.); var w = 0.; var lo = 1e3; var hi = -1e3;
  for (var k = 0; k < 4; k++) {
    let q = min(p + vec2i(k & 1, k >> 1u), s); let c = clean(textureLoad(tIn, q, 0).rgb); let r = disc(q);
    let m = (abs(r) + .05) / (max(c.r, max(c.g, c.b)) * .25 + 1.); a += c * m; w += m; lo = min(lo, r); hi = max(hi, r);
  }
  return vec4f(a / w, select(hi, lo, -lo > hi));
}
@fragment fn tile(i: O) -> @location(0) vec4f { // the widest disc in front of the focus in each tile
  let k = i32(L.look.x); let s = vec2i(textureDimensions(tIn)) - 1; let p = vec2i(i.p.xy) * k; var b = 0.;
  for (var y = 0; y < k; y++) { for (var x = 0; x < k; x++) { b = max(b, -textureLoad(tIn, min(p + vec2i(x, y), s), 0).a); } }
  return vec4f(b, 0., 0., 1.);
}
@fragment fn gather(i: O) -> @location(0) vec4f {
  let res = vec2f(textureDimensions(tIn)); let c0 = textureSampleLevel(tIn, sLin, i.uv, 0.); let tl = vec2i(i.p.xy / L.look.x); let ts = vec2i(textureDimensions(tB)) - 1; var nr = 0.;
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { nr = max(nr, textureLoad(tB, clamp(tl + vec2i(x, y), vec2i(0), ts), 0).r); } }
  let R = max(abs(c0.a), nr); if (R < .6) { return vec4f(c0.rgb, 0.); }
  var bg = vec4f(c0.rgb, 1.) * .5; var fg = vec4f(0.); let n = i32(L.look.y); let inv = 1. / f32(n);
  let rot = fract(52.9829189 * fract(dot(i.p.xy, vec2f(.06711056, .00583715)))) * 2.4;
  for (var k = 0; k < n; k++) {
    let r = sqrt((f32(k) + .5) * inv) * R; let a = f32(k) * 2.39996323 + rot; let s = textureSampleLevel(tIn, sLin, i.uv + vec2f(cos(a), sin(a)) * r / res, 0.);
    let bc = max(min(c0.a, s.a), 0.); let wb = clamp(bc - r + 1.5, 0., 1.); let wf = clamp(-s.a - r + 1.5, 0., 1.) * step(1., -s.a);
    // light is spread over the disc, so a wide disc is thin
    bg += vec4f(s.rgb, 1.) * wb; fg += vec4f(s.rgb, 1.) * wf * (R * R) / max(s.a * s.a, 1.);
  }
  let al = clamp(fg.a * inv * 1.15, 0., 1.); return vec4f(mix(bg.rgb / bg.a, fg.rgb / max(fg.a, 1e-4), al), al);
}
@fragment fn over(i: O) -> @location(0) vec4f {
  let p = vec2i(i.p.xy); let c = clean(textureLoad(tIn, p, 0).rgb); let r = disc(p); let h = .5 / vec2f(textureDimensions(tB));
  let d = .25 * (textureSampleLevel(tB, sLin, i.uv + h, 0.) + textureSampleLevel(tB, sLin, i.uv - h, 0.) + textureSampleLevel(tB, sLin, i.uv + vec2f(h.x, -h.y), 0.) + textureSampleLevel(tB, sLin, i.uv + vec2f(-h.x, h.y), 0.));
  let f = smoothstep(.35, 1.1, r); return vec4f(mix(c, clean(d.rgb), f + d.a - f * d.a), 1.);
}
