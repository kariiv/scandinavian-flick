// Shaders of the stage and the cars. World units are metres, y up.

struct Frame {
  vp: mat4x4f, light0: mat4x4f, light1: mat4x4f,
  right: vec4f, up: vec4f, fwd: vec4f,    // camera axes; w of the first two: tangent of half the view
  cam: vec4f,                             // w: time
  sun: vec4f,                             // w: least ambient light under trees
  sunc: vec4f,                            // w: strength of the light from the sky
  foga: vec4f, fogt: vec4f, fogs: vec4f,  // w of the last two: haze, wetness
  skyp: vec4f, map: vec4f, shift: vec4f, wind: vec4f, lod: vec4f,  // z of shift: soft edges of shadows, 0 or 1; w: with real land beyond the edge how much of the haze there is
  centre: vec4f, pixel: vec4f, push: vec4f, rush: vec4f, // w of push: there are tracks beside the road; rush: see `treeAway`
  disc: vec4f, ground: vec4f,             // w: water level, snow
  lamps: array<vec4f, 4>,                 // two head lamps: position and strength, direction
  sh: array<vec4f, 9>,
  w2c: mat4x4f, body: vec4f, wh: vec4f,   // into the car's frame; half its size, w: strength of the shadow under it; half tracks, half wheelbase, height above ground
  rear: array<vec4f, 3>,                  // two tail lamps: position and strength; their direction
}
@group(0) @binding(0) var<uniform> F: Frame;
@group(0) @binding(1) var tSky: texture_2d<f32>;
@group(0) @binding(2) var tCanopy: texture_2d<f32>;
@group(0) @binding(3) var tNoise: texture_2d<f32>;
@group(0) @binding(4) var tShadow: texture_depth_2d_array;
@group(0) @binding(5) var sCmp: sampler_comparison;
@group(0) @binding(6) var sRep: sampler;
@group(0) @binding(7) var sClamp: sampler;
@group(0) @binding(8) var<uniform> cascade: vec4u;
@group(0) @binding(9) var sFine: sampler; // for surfaces seen at a slant
@group(0) @binding(10) var tTread: texture_2d<f32>; // tracks beside the road: pressed down, torn; repeats every 256 m

@group(0) @binding(11) var tShades: texture_2d<f32>; // how much sun trees and houses let through to the ground, everywhere

const PI = 3.14159265;

fn sat(x: f32) -> f32 { return clamp(x, 0., 1.); }
fn ign(p: vec2f) -> f32 { return fract(52.9829189 * fract(dot(p, vec2f(.06711056, .00583715)))); }

// ---- sky, fog and light ----
fn skyTex(d: vec3f, lod: f32) -> vec3f {
  let uv = vec2f(atan2(d.z, d.x) * .15915494 + .5 + F.skyp.y, clamp((.5 - asin(clamp(d.y, -1., 1.)) * .31830989) / .5625, .002, .995));
  return pow(textureSampleLevel(tSky, sRep, uv, lod).rgb, vec3f(2.4)) * F.skyp.x * F.skyp.z;
}
fn fogOD(a: vec3f, v: vec3f, L: f32) -> f32 {
  let k = F.foga.y; var t = k * v.y; var near = L; var far = L;
  // With real mountains around, mist lies along the road and does not fill every valley beyond.
  if (F.shift.w > 0.) { t = max(t, -1.2); near = L / sqrt(1. + L * L / 1e6); far = F.shift.w * L / (1. + L / 3e4); }
  var m = 1. - .5 * t; if (abs(t) > 1e-3) { m = (1. - exp(-t)) / t; }
  return near * F.foga.x * exp(-k * clamp(a.y - F.foga.z, -30., 900.)) * m + far * F.foga.w;
}
fn fogIn(d: vec3f) -> vec3f {
  let mu = max(dot(d, F.sun.xyz), 0.);
  return skyTex(normalize(vec3f(d.x, max(d.y, .035), d.z)), 5.) * F.fogt.rgb + F.fogs.rgb * (.22 * pow(mu, 5.) + .55 * pow(mu, 28.));
}
fn fog(c: vec3f, wp: vec3f) -> vec3f {
  let v = wp - F.cam.xyz; let L = length(v); let T = exp(-fogOD(F.cam.xyz, v, L));
  if (T > .996) { return c; }
  return c * T + fogIn(v / L) * (1. - T);
}
fn canopyAt(wp: vec3f) -> vec4f { return textureSampleLevel(tCanopy, sClamp, (wp.xz - F.map.xy) * F.map.zw, 0.); }
fn ambientOpen(wp: vec3f, c: vec4f) -> f32 { // c: from canopyAt
  return mix(max(c.r, F.sun.w), 1., smoothstep(1.5, 15., wp.y - c.a));
}
fn irradiance(n: vec3f) -> vec3f { // average radiance over the hemisphere around n
  let v = F.sh[0].rgb * .282095 + .488603 * (F.sh[1].rgb * n.y + F.sh[2].rgb * n.z + F.sh[3].rgb * n.x)
    + 1.092548 * (F.sh[4].rgb * n.x * n.y + F.sh[5].rgb * n.y * n.z + F.sh[7].rgb * n.x * n.z)
    + F.sh[6].rgb * .315392 * (3. * n.z * n.z - 1.) + F.sh[8].rgb * .546274 * (n.x * n.x - n.y * n.y);
  return max(v, vec3f(0.)) * F.sunc.w;
}
fn envSpec(r: vec3f, rough: f32) -> vec3f {
  let up = skyTex(normalize(vec3f(r.x, max(r.y, .02), r.z)), rough * 6.);
  let w = .06 + rough * .5; return mix(up, F.ground.rgb * 3., smoothstep(w * .3, -w, r.y)) * F.sunc.w;
}

fn pcf(layer: i32, uv: vec2f, z: f32, wide: bool) -> f32 {
  let d = 1. / vec2f(textureDimensions(tShadow));
  if (!wide || F.shift.z < .5) { return textureSampleCompareLevel(tShadow, sCmp, uv, layer, z); }
  // Corners and middle first: only at an edge do the others tell more.
  let e = d * 1.1;
  let q = textureSampleCompareLevel(tShadow, sCmp, uv + vec2f(-1., -1.) * e, layer, z) + textureSampleCompareLevel(tShadow, sCmp, uv + vec2f(1., -1.) * e, layer, z)
    + textureSampleCompareLevel(tShadow, sCmp, uv + vec2f(-1., 1.) * e, layer, z) + textureSampleCompareLevel(tShadow, sCmp, uv + vec2f(1., 1.) * e, layer, z);
  let m = textureSampleCompareLevel(tShadow, sCmp, uv + vec2f(0., 0.) * e, layer, z);
  if (q + m == 0. || q + m == 5.) { return m; }
  let s = textureSampleCompareLevel(tShadow, sCmp, uv + vec2f(0., -1.) * e, layer, z) + textureSampleCompareLevel(tShadow, sCmp, uv + vec2f(-1., 0.) * e, layer, z)
    + textureSampleCompareLevel(tShadow, sCmp, uv + vec2f(1., 0.) * e, layer, z) + textureSampleCompareLevel(tShadow, sCmp, uv + vec2f(0., 1.) * e, layer, z);
  return (q + 2. * s + 4. * m) / 16.;
}
fn sunShadow(wp: vec3f, n: vec3f, wide: bool, c: vec4f) -> f32 { // c: from canopyAt
  let a = (F.light0 * vec4f(wp + n * .025, 1.)).xyz; let b = (F.light1 * vec4f(wp + n * .1, 1.)).xyz;
  let far = mix(c.g, c.b, smoothstep(3., 15., wp.y - c.a));
  let ka = max(abs(a.x), abs(a.y)); let g = abs(b.xy - F.shift.xy); let kb = max(g.x, g.y);
  if (kb >= .9 || b.z >= 1. || max(abs(b.x), abs(b.y)) > .995) { return far; }
  let ua = a.xy * vec2f(.5, -.5) + .5; let ub = b.xy * vec2f(.5, -.5) + .5;
  var s = 1.;
  if (ka < .97) {
    s = pcf(0, ua, a.z - .00018, wide);
    if (ka > .86) { s = mix(s, pcf(1, ub, b.z - .0007, wide), smoothstep(.86, .97, ka)); }
  } else { s = pcf(1, ub, b.z - .0007, wide); }
  s *= c.b;
  return mix(s, far, smoothstep(.72, .9, kb));
}

// What `canopyAt` says of the ground, with the shadows of single trees and houses where the shadow maps end.
fn shadesAt(wp: vec3f, n: vec3f, c: vec4f) -> vec4f {
  let b = abs((F.light1 * vec4f(wp + n * .1, 1.)).xy - F.shift.xy);
  if (max(b.x, b.y) < .72) { return c; }
  // The ground is seen at a slant: long towards the camera, narrow across.
  let v = F.cam.xyz - wp; let d = length(v); let e = d * F.pixel.x * 2. * F.map.zw; let to = v.xz / max(length(v.xz), .01);
  let long = d / max(abs(dot(v, n)), .06 * d);
  return vec4f(c.r, c.b * textureSampleGrad(tShades, sFine, (wp.xz - F.map.xy) * F.map.zw, to * e * long, vec2f(-to.y, to.x) * e).r, c.ba);
}

// The same for a surface lit from one side: nothing to look up where it faces away from the sun.
fn sunOn(wp: vec3f, ng: vec3f, n: vec3f, c: vec4f) -> f32 {
  if (max(dot(n, F.sun.xyz), dot(ng, F.sun.xyz)) <= 0.) { return 0.; }
  return sunShadow(wp, ng, true, c);
}

fn schlick(f0: vec3f, vh: f32) -> vec3f { return f0 + (1. - f0) * exp2((-5.55473 * vh - 6.98316) * vh); }
fn ggx(n: vec3f, v: vec3f, l: vec3f, rough: f32) -> f32 {
  let h = normalize(v + l); let a = rough * rough; let a2 = a * a;
  let nl = sat(dot(n, l)); let nv = sat(dot(n, v)); let nh = sat(dot(n, h));
  let vis = .5 / max(nl * sqrt(a2 + (1. - a2) * nv * nv) + nv * sqrt(a2 + (1. - a2) * nl * nl), 1e-6);
  let d = nh * nh * (a2 - 1.) + 1.; return vis * a2 / (PI * d * d);
}
fn envBrdf(nv: f32, rough: f32) -> vec2f {
  let r = rough * vec4f(-1., -.0275, -.572, .022) + vec4f(1., .0425, 1.04, -.04);
  let a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y; return vec2f(-1.04, 1.04) * a + r.zw;
}
fn lampLight(wp: vec3f) -> vec4f { // rgb: light from the head lamps, w: unused
  var s = 0.;
  for (var i = 0; i < 2; i++) {
    let p = F.lamps[i * 2]; let d = F.lamps[i * 2 + 1].xyz; if (p.w <= 0.) { continue; }
    let v = wp - p.xyz; let L = length(v); let q = v / max(L, .01); let c = dot(q, d);
    let hot = exp(-(1. - c) * 220.); let wide = smoothstep(.72, .97, c) * .16;
    s += p.w * (hot + wide) / (1. + L * L * .02);
  }
  return vec4f(vec3f(1., .93, .82) * s, 1.);
}

fn rearLight(wp: vec3f, n: vec3f, open: f32) -> vec3f { // the red of the tail and brake lamps; open: how much counts on a face turned away
  var s = 0.; if (F.rear[0].w + F.rear[1].w <= 0.) { return vec3f(0.); }
  for (var i = 0; i < 2; i++) {
    let d = wp - F.rear[i].xyz; let l2 = dot(d, d); if (l2 > 900.) { continue; } let q = d / sqrt(l2 + .01);
    s += F.rear[i].w * max(.15 + dot(q, F.rear[2].xyz), 0.) / (l2 + .35) * max(open, dot(n, -q));
  }
  return vec3f(1., .02, .008) * s;
}

struct Lit { alb: vec3f, n: vec3f, wp: vec3f, rough: f32, metal: f32, spec: f32, ao: f32, aoDirect: f32, sh: f32, cover: vec4f }
fn shade(m: Lit) -> vec3f {
  let v = normalize(F.cam.xyz - m.wp); let nl = sat(dot(m.n, F.sun.xyz)); let nv = max(dot(m.n, v), 1e-3);
  let rough = clamp(m.rough, .0525, 1.); let f0 = mix(vec3f(.04 * m.spec), m.alb, m.metal); let dif = m.alb * (1. - m.metal);
  let sun = F.sunc.rgb * nl * m.sh; let open = ambientOpen(m.wp, m.cover);
  var c = sun * dif / PI * m.aoDirect;
  if (nl > 0. && m.sh > 0.) { c += sun * ggx(m.n, v, F.sun.xyz, rough) * schlick(f0, sat(dot(v, normalize(v + F.sun.xyz)))); }
  c += irradiance(m.n) * dif * m.ao * open;
  let b = envBrdf(nv, rough); c += envSpec(reflect(-v, m.n), rough) * (f0 * b.x + b.y * m.spec) * m.ao * m.ao * open * open;
  let q = F.lamps[0]; let r = F.lamps[2];
  if (q.w + r.w > 0.) { let l = normalize((q.xyz + r.xyz) * .5 - m.wp); c += lampLight(m.wp).rgb * (sat(dot(m.n, l)) * .8 + .2) * m.alb / PI; }
  c += rearLight(m.wp, m.n, 0.) * m.alb;
  return c;
}

fn bend(n: vec3f, m: vec2f, wp: vec3f, uv: vec2f, dpx: vec3f, dpy: vec3f, dux: vec2f, duy: vec2f) -> vec3f { // normal map without stored tangents
  let q1 = cross(dpy, n); let q0 = cross(n, dpx);
  let t = q1 * dux.x + q0 * duy.x; let b = q1 * dux.y + q0 * duy.y;
  let d = max(dot(t, t), dot(b, b)); if (d <= 0.) { return n; }
  let k = 1. / sqrt(d); let z = sqrt(max(.02, 1. - dot(m, m)));
  return normalize(t * k * m.x - b * k * m.y + n * z);
}

// ---- models ----
// ==== end of the shared part ====
struct Mat { color: vec4f, p: vec4f, q: vec4f } // p: roughness, metalness, clear coat, kind; q: glow, normal map, texture, strength of leaf light
@group(1) @binding(0) var tBase: texture_2d<f32>;
@group(1) @binding(1) var tNorm: texture_2d<f32>;
@group(1) @binding(2) var<uniform> M: Mat;

const LEAF = 0; const BARK = 1; const COVER = 2; const PROP = 3; const PEOPLE = 4; const CAR = 5;

struct MeshIn {
  @location(0) pos: vec3f, @location(1) nrm: vec3f, @location(2) uv: vec2f, @location(3) col: vec4f,
  @location(4) r0: vec4f, @location(5) r1: vec4f, @location(6) r2: vec4f, @location(7) ex: vec4f, // ex.x: how it fades
}
struct MeshOut {
  @builtin(position) clip: vec4f, @location(0) wp: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f,
  @location(3) col: vec4f, @location(4) fade: vec2f,
}
// Where a tree changes from the full to the light model and from that to the flat picture: 0 to 1, how much of it. h: its own number.
// How far away a tree counts as. One that stands behind others (deep: 0 to 1) counts as farther, and more so the faster it rushes past. The same as `Sight::away`.
fn treeAway(org: vec3f, deep: f32) -> f32 {
  let v = org.xz - F.cam.xz; let d = length(v); return (d + deep * abs(F.rush.x * v.y - F.rush.y * v.x) / max(d, 1.) * smoothstep(12., 30., d)) * mix(F.rush.z, F.rush.w, deep) * F.lod.z;
}
// The same for the change to a flat picture, which would look blurred close by.
fn treeFlat(org: vec3f, away: f32) -> f32 { return min(away, distance(org.xz, F.cam.xz) * F.lod.z / F.pixel.w * F.lod.y); }
fn treeNear(d: f32, h: f32) -> f32 { let m = F.lod.x * (.88 + .24 * h); return smoothstep(m - .07 * F.lod.x, m + .07 * F.lod.x, d); }
fn treeFar(d: f32, h: f32) -> f32 { let m = F.lod.y * (.8 + .2 * h); return smoothstep(m - .12 * F.lod.y, m, d); }
fn place(i: MeshIn) -> MeshOut {
  var p = i.pos; let org = vec3f(i.r0.w, i.r1.w, i.r2.w); let kind = i32(M.p.w); let t = F.cam.w; let w = i.col.g; var thin = 1.; let own = select(.5, i.col.b, i.col.a > .998);
  var o: MeshOut; o.fade = vec2f(1., fract(sin(dot(org.xz, vec2f(12.9898, 78.233))) * 43758.5453));
  if (kind == LEAF || kind == BARK) {
    let ph = dot(org.xz, vec2f(.13, .17)); let sway = sin(t * .9 + ph) * .6 + sin(t * 2.1 + ph * 2.3) * .3;
    let flut = sin(t * 5.3 + own * 31. + ph * 7.) * .06; let a = F.wind.xz * F.wind.w * (w * w * (1. + sway) + w * flut);
    p.x += a.x; p.z += a.y;
  }
  let d = distance(F.cam.xz, org.xz) * F.lod.z; let mode = i32(i.ex.x);
  let away = treeAway(org, i.ex.y); if (mode == 1) { o.fade.x = 1. - treeNear(away, o.fade.y); }
  else if (mode == 2 || mode == 4) {
    let a = treeNear(away, o.fade.y);
    if (a < 1.) { o.fade.x = -a; } else if (mode == 2) { o.fade.x = 1. - treeFar(treeFlat(org, away), o.fade.y); }
    else { let e = F.lod.y * 1.8 * (1.9 + .6 * o.fade.y); p *= 1. - smoothstep(.7 * e, e, d); }
  } else if (mode == 3) { // undergrowth: each is seen as far as it says
    let far = fract(i.ex.x) * 1000.; let ds = distance(F.centre.xyz, org) * F.centre.w;
    thin = (1. - smoothstep(.72 * far, far, ds)) * (1. + .3 * smoothstep(45., 170., ds)); p *= thin;
    let q = org.xz - F.push.xz; let l = length(q); let k = smoothstep(1.7, .7, l) * step(abs(F.push.y - org.y), 1.5);
    p.y *= 1. - .8 * k; let g = q / max(l, .01) * k * .25 * w; p.x += g.x; p.z += g.y;
  }
  if (kind == PEOPLE) {
    let ph = fract(sin(dot(floor(org.xz * 2.), vec2f(12.9898, 78.233))) * 4375.5453) * 6.28; let ex = .35 + .65 * fract(ph * 7.3);
    p.x += w * (.035 * sin(t * (1.7 + ex) + ph) + .05 * ex * sin(t * 5.1 * ex + ph * 3.)); p.y += w * .055 * ex * abs(sin(t * (3.2 + ex * 2.) + ph)); p.z += w * .03 * sin(t * 2.3 + ph * 2.);
  }
  let h = vec4f(p, 1.); o.wp = vec3f(dot(i.r0, h), dot(i.r1, h), dot(i.r2, h));
  if (kind == PROP && w > 0.) {
    let s = w * .1 * (.4 + F.wind.w * 2.); let a = o.wp;
    o.wp += vec3f(F.wind.x, .25, F.wind.z) * s * (sin(t * 7. + a.x * 3.1 + a.y * 4. + a.z * 2.3) + .5 * sin(t * 11.7 + a.z * 5.));
  }
  o.n = vec3f(dot(i.r0.xyz, i.nrm), dot(i.r1.xyz, i.nrm), dot(i.r2.xyz, i.nrm));
  if (mode == 3 && dot(i.ex.yz, i.ex.yz) > 0.) { // a car lies it down: ex.yz: which way and how far, ex.w: slope that way
    let k = length(i.ex.yz); let g = i.ex.yz / k; let a = min(k, 1.) * 1.38; let s = sin(a); let c = cos(a); let up = max(o.wp.y - org.y, 0.);
    o.wp += vec3f(g.x * up * s, up * (c - 1. + s * i.ex.w), g.y * up * s); let e = dot(o.n.xz, g); let f = e * c + o.n.y * s; o.n = vec3f(o.n.x + g.x * (f - e), o.n.y * c - e * s, o.n.z + g.y * (f - e));
  }
  o.uv = i.uv; o.col = i.col;
  if (kind == LEAF && i.col.a < .998) { // a blade of grass is never thinner than a pixel, but lets through more (see `blades` in plants.rs)
    let a = i.col.a * 255. / 254. * 6.2831853; let s = vec3f(cos(a), 0., sin(a)); let sw = vec3f(dot(i.r0.xyz, s), dot(i.r1.xyz, s), dot(i.r2.xyz, s));
    let to = F.cam.xyz - o.wp; let r = normalize(vec3f(to.z, 0., -to.x) + vec3f(1e-5, 0., 0.)); let side = dot(sw, r); let have = abs(side) * i.col.b * .0255 * thin; let stalk = fract(i.col.b * 127.5 + .001) > .25; let need = length(to) * F.pixel.x * select(1.25, 1., stalk); let wide = max(have, need);
    o.wp += r * select(-1., 1., side >= 0.) * (wide - have); o.col.a = have / wide; o.col.b = .5; o.col.g = fract(floor(i.col.a * 255. + .5) % 127. * .618034 + o.fade.y * 7.);
    if (stalk) { o.col.g += .9 * smoothstep(.2, .5, o.col.a); } // a stalk carries something: near ones are always there
  }
  return o;
}
@vertex fn vs_mesh(i: MeshIn) -> MeshOut { var o = place(i); o.clip = F.vp * vec4f(o.wp, 1.); return o; }

fn dither(fade: f32, p: vec2f) -> bool {
  let z = ign(p); if (fade >= .999) { return false; }
  if (fade >= 0.) { return z > fade; } return z < 1. + fade;
}

// What never fades has a shader without `discard`: only then does the card skip what lies hidden.
@fragment fn fs_mesh(i: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4f { let c = solid(i, front); if (dither(i.fade.x, i.clip.xy)) { discard; } return c; }
@fragment fn fs_mesh_whole(i: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4f { return solid(i, front); }
fn solid(i: MeshOut, front: bool) -> vec4f {
  let dpx = dpdx(i.wp); let dpy = dpdy(i.wp); let dux = dpdx(i.uv); let duy = dpdy(i.uv);
  let kind = i32(M.p.w); var ng = normalize(i.n); if (!front) { ng = -ng; } var n = ng;
  if (M.q.y > .5) { n = bend(ng, textureSampleGrad(tNorm, sFine, i.uv, dux, duy).xy * 2. - 1., i.wp, i.uv, dpx, dpy, dux, duy); }
  var alb = M.color.rgb; if (M.q.z > .5) { alb *= textureSampleGrad(tBase, sFine, i.uv, dux, duy).rgb; }
  let ao = i.col.r; var m: Lit; m.rough = M.p.x; m.metal = M.p.y; m.spec = 1.; m.ao = ao; m.aoDirect = 1.; m.wp = i.wp; let l = dot(alb, vec3f(.33)); let snow = F.ground.w;
  if (kind == BARK) {
    let s = smoothstep(.34, .60, i.col.b * .9 + (l - .12) * .6) * step(.02, i.col.b); alb = mix(alb, vec3f(.80, .84, .90), s);
  } else if (kind == COVER) {
    let up = snow * smoothstep(.05, .5, ng.y) * smoothstep(.1, .4, ao);
    let c = smoothstep(.40, .62, max(i.col.g, up) * (.35 + M.q.w) + (l - .14) * 1.2 - .12);
    let nz = textureSampleLevel(tNoise, sRep, i.wp.xz * .6, 0.).b; let moss = mix(vec3f(.045, .055, .016), vec3f(.13, .16, .05), nz);
    alb = mix(alb * (.85 + .3 * i.col.b), mix(moss, vec3f(.78, .82, .88), snow), c); n = normalize(mix(n, ng, c * .7)); m.aoDirect = mix(.6, 1., ao);
  } else if (kind == PROP || kind == PEOPLE) {
    if (kind == PROP) {
      let nz = sin(i.wp.x * 5.1 + sin(i.wp.z * 3.7)) * sin(i.wp.z * 4.3 + i.wp.y * 3.) * .12;
      let s = snow * smoothstep(.42, .66, i.col.b + nz + (l - .2) * .25); alb = mix(alb, vec3f(.80, .84, .90), s); m.rough = mix(m.rough, .9, s);
    }
    m.aoDirect = mix(.55, 1., ao);
  } else { m.aoDirect = mix(.5, 1., ao); }
  if (F.fogs.w > .9) { let w = smoothstep(-.5, .4, ng.y); m.rough = mix(m.rough, .4, .6 * w); alb *= mix(.86, .66, w * smoothstep(.3, .8, M.p.x)); }
  m.alb = alb; m.n = n; m.cover = canopyAt(i.wp); m.sh = sunOn(i.wp, ng, n, m.cover);
  var c = shade(m) + alb * M.q.x;
  if (M.p.z > 0.) { // lacquer
    let v = normalize(F.cam.xyz - i.wp); let nv = max(dot(ng, v), 1e-3); let open = ambientOpen(i.wp, m.cover); let f = (.04 + .96 * pow(1. - nv, 5.)) * M.p.z;
    c = c * (1. - f) + envSpec(reflect(-v, ng), .06) * f * open * ao + F.sunc.rgb * m.sh * sat(dot(ng, F.sun.xyz)) * ggx(ng, v, F.sun.xyz, .09) * .04 * M.p.z;
  }
  return vec4f(fog(c, i.wp), 0.);
}

@fragment fn fs_glass(i: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  var n = normalize(i.n); if (!front) { n = -n; } let v = normalize(F.cam.xyz - i.wp); let nv = max(dot(n, v), 1e-3); let f = .04 + .96 * pow(1. - nv, 5.); let cover = canopyAt(i.wp); let sh = sunShadow(i.wp, n, false, cover);
  let c = M.color.rgb * irradiance(n) * M.color.a + envSpec(reflect(-v, n), .04) * f * ambientOpen(i.wp, cover) + F.sunc.rgb * sh * sat(dot(n, F.sun.xyz)) * ggx(n, v, F.sun.xyz, .08) * .04;
  let a = mix(M.color.a, 1., f); return vec4f(fog(c, i.wp) , a);
}

// In the last channel of the picture only leaves and grass are more than 0: air.wgsl leaves them out of the shade in corners.
struct Cut { @location(0) c: vec4f }
@fragment fn fs_leaf(i: MeshOut) -> Cut {
  let dpx = dpdx(i.wp); let dpy = dpdy(i.wp); let dux = dpdx(i.uv); let duy = dpdy(i.uv);
  let ts = vec2f(textureDimensions(tBase)); let bias = -.5; let g2 = exp2(bias);
  let mip = max(0., .5 * log2(max(dot(dux * ts, dux * ts), dot(duy * ts, duy * ts))) + bias);
  var t = textureSampleGrad(tBase, sFine, i.uv, dux * g2, duy * g2); let lo = textureSampleLevel(tBase, sFine, i.uv, mip + 3.);
  let crisp = M.q.w; let lw = vec3f(.3, .5, .2); let g = smoothstep(.2, 1.6, mip + .5) * crisp;
  var a = sat(t.a + (t.a - lo.a) * 1.5 * g); var alb = t.rgb * M.color.rgb * pow(clamp((dot(t.rgb, lw) + .004) / (dot(lo.rgb, lw) + .004), .45, 2.2), 1.3 * g);
  a *= 1. + mip * .06; let v = normalize(F.cam.xyz - i.wp); let gn = normalize(cross(dpx, dpy)); if (i.col.a > .998) { a *= smoothstep(.04, .22, abs(dot(gn, v))); }
  let sharp = sat((a - .4) / max(fwidth(a), .0001) + .5); a = mix(sharp, smoothstep(.08, .92, a), smoothstep(.6, 2.2, mip));
  // whole samples of a pixel, or it would be dots; a number of the blade's own decides about the rest
  if (i.col.a < .998) { a = min(floor(a * i.col.a * F.pixel.y + i.col.g) / F.pixel.y, 1.); }
  if (a <= .03 || dither(i.fade.x, i.clip.xy)) { discard; }
  let ao = i.col.r; alb *= (1. + (i.col.b - .5) * vec3f(.256, .16, .064)) * mix(vec3f(.82, .88, .86), vec3f(1.2, 1.1, .96), i.fade.y);
  let ng = normalize(i.n); let n = bend(ng, textureSampleGrad(tNorm, sFine, i.uv, dux, duy).xy * 2. - 1., i.wp, i.uv, dpx, dpy, dux, duy);
  var o: Cut; o.c = vec4f(fog(foliage(alb, n, ng, i.wp, v, mix(.8, 1., ao), M.p.z, .45, 1.4, mix(.3, 1., ao), ao), i.wp), a); return o;
}
fn foliage(alb: vec3f, n: vec3f, ng: vec3f, wp: vec3f, v: vec3f, direct: f32, trans: f32, k0: f32, k1: f32, ind: f32, ao: f32) -> vec3f {
  let cover = canopyAt(wp); let l = F.sun.xyz; let sun = F.sunc.rgb * sunShadow(wp, ng, false, cover); let nl = sat(dot(n, l));
  var c = sun * nl * direct * alb / PI; let b = sat(-dot(n, l) * .55 + .45); let vs = pow(sat(dot(-v, l)), 4.);
  c += sun * alb / PI * mix(vec3f(1.1, 1.15, .55), vec3f(.42, .46, .52), smoothstep(.22, .45, alb.b)) * (b * k0 + vs * k1) * trans * direct;
  let open = ambientOpen(wp, cover); c += irradiance(n) * alb * ind * open;
  let q = F.lamps[0]; if (q.w > 0.) { c += lampLight(wp).rgb * alb / PI * .7; }
  return c;
}

// ---- flat trees and people seen from far away ----
struct Imp { p: vec4f, q: vec4f } // p: columns, rows, blocks per row, light through leaves; q: near edge kind, lift
@group(1) @binding(4) var<uniform> I: Imp;
@group(1) @binding(5) var tKind: texture_2d<f32>; // of trees: how much of a leaf, how near
struct ImpOut {
  @builtin(position) clip: vec4f, @location(0) wp: vec3f, @location(1) c: vec2f, @location(2) f: vec4f, // view angle, row, fade, how far it is turned
  @location(3) r: vec3f, @location(4) fw: vec3f, @location(5) tint: f32, @location(6) wide: f32,
}
const QUAD = array<vec2f, 6>(vec2f(-.5, 0.), vec2f(.5, 0.), vec2f(.5, 1.), vec2f(-.5, 0.), vec2f(.5, 1.), vec2f(-.5, 1.));
// Drawn with six indices for these four corners: far trees are so many that their corners cost more than their pixels.
const CORNER = array<vec2f, 4>(vec2f(-.5, 0.), vec2f(.5, 0.), vec2f(-.5, 1.), vec2f(.5, 1.));
@vertex fn vs_imp(@builtin(vertex_index) vi: u32, @location(0) pos: vec4f, @location(1) im: vec4f) -> ImpOut {
  let q = CORNER[vi]; var o: ImpOut; let org = pos.xyz; let tc = F.cam.xyz - org; let fw = normalize(vec3f(tc.x, 0., tc.z) + vec3f(0., 0., 1e-5)); let rt = vec3f(fw.z, 0., -fw.x);
  let d = distance(F.cam.xz, org.xz) * F.lod.z; var fade = treeFar(treeFlat(org, treeAway(org, (im.x - floor(im.x + .5)) * 2.5)), fract(sin(dot(org.xz, vec2f(12.9898, 78.233))) * 43758.5453)); if (I.q.x > .5) { fade = smoothstep(F.lod.w - 2., F.lod.w, d); }
  var sc = pos.w; if (fade <= 0.) { sc = 0.; }
  o.wp = org + rt * q.x * im.z * sc + vec3f(0., q.y * im.w * sc, 0.); o.clip = F.vp * vec4f(o.wp, 1.);
  let az = (atan2(fw.x, fw.z) - im.y) / 6.2831853 * I.p.x + I.p.x * 4.; o.c = vec2f(q.x + .5, q.y); o.f = vec4f(az - floor(az / I.p.x) * I.p.x, im.x, fade, im.y); o.wide = im.z * sc;
  o.r = rt; o.fw = fw; o.tint = fract(sin(dot(org.xz, vec2f(12.9898, 78.233))) * 43758.5453); return o;
}
fn cell(c: f32, row0: f32, u: vec2f) -> vec2f {
  let v = floor(row0 + .5); let row = floor(v / I.p.z + .01); let blk = v - row * I.p.z; let k = c - floor(c / I.p.x) * I.p.x;
  return vec2f((blk * I.p.x + k + clamp(u.x, .004, .996)) / (I.p.x * I.p.z), (row + 1. - clamp(u.y, .002, .998)) / I.p.y);
}
@fragment fn fs_imp(i: ImpOut) -> Cut {
  let k = vec2f(1. / (I.p.x * I.p.z), -1. / I.p.y); let gx = dpdx(i.c) * k; let gy = dpdy(i.c) * k;
  let dz = ign(i.clip.xy); if (i.f.z < .999 && dz < 1. - i.f.z) { discard; }
  let c0 = floor(i.f.x); var t = clamp((i.f.x - c0 - .5) * 8. + .5, 0., 1.); if (I.q.x > .5) { t = step(.5, i.f.x - c0); }
  let uv = cell(select(c0, c0 + 1., t > dz), i.f.y, i.c); var c = textureSampleGrad(tBase, sFine, uv, gx, gy); let ts = vec2f(textureDimensions(tBase));
  let mip = max(0., .5 * log2(max(dot(gx * ts, gx * ts), dot(gy * ts, gy * ts)))); c.a *= 1. + mip * .18; if (c.a < .4) { discard; }
  let nr = textureSampleGrad(tNorm, sFine, uv, gx, gy); let ao = nr.b; var alb = c.rgb * I.q.y; if (I.p.z < 1.5) { alb *= mix(vec3f(.82, .88, .86), vec3f(1.2, 1.1, .96), i.tint); }
  let xy = nr.rg * 2. - 1.; let n = normalize(i.r * xy.x + vec3f(0., xy.y, 0.) + i.fw * sqrt(max(.05, 1. - dot(xy, xy)))); let v = normalize(F.cam.xyz - i.wp);
  var o: Cut; let direct = mix(.06, .72, ao * ao);
  o.c = vec4f(fog(foliage(alb, n, n, i.wp, v, direct, I.p.w * mix(.1, .8, ao) / max(direct, .01), .4, 1.3, mix(.12, .9, ao), ao), i.wp), 0.); return o;
}

// A tree, from pictures of its light model (snap.wgsl), lit as that is in `fs_leaf` and `fs_mesh`.
@fragment fn fs_flat(i: ImpOut) -> Cut {
  let k = vec2f(1. / I.p.x, -1. / I.p.y); let gx = dpdx(i.c) * k; let gy = dpdy(i.c) * k;
  let dz = ign(i.clip.xy); if (i.f.z < .999 && dz < 1. - i.f.z) { discard; }
  let c0 = floor(i.f.x); let t = clamp((i.f.x - c0 - .5) * 8. + .5, 0., 1.); let uv = cell(select(c0, c0 + 1., t > dz), i.f.y, i.c);
  let c = textureSampleGrad(tBase, sFine, uv, gx, gy); if (c.a < F.pixel.z) { discard; }
  let q = textureSampleGrad(tNorm, sFine, uv, gx, gy) / c.a; let kd = textureSampleGrad(tKind, sFine, uv, gx, gy).rg / c.a; let ao = q.w; let leaf = kd.x;
  let m = normalize(q.xyz * 2. - 1.); let a = sin(i.f.w); let b = cos(i.f.w); let n = vec3f(m.x * b + m.z * a, m.y, m.z * b - m.x * a);
  let alb = c.rgb / c.a * mix(vec3f(1.), mix(vec3f(.82, .88, .86), vec3f(1.2, 1.1, .96), i.tint), leaf); let v = normalize(F.cam.xyz - i.wp);
  let wp = i.wp + i.fw * (kd.y - .5) * 1.2 * i.wide;
  var o: Cut; o.c = vec4f(fog(foliage(alb, n, n, wp, v, mix(mix(.5, 1., ao), mix(.8, 1., ao), leaf), I.p.w * leaf, .45, 1.4, mix(ao, mix(.3, 1., ao), leaf), ao), i.wp), c.a); return o;
}

// ---- ground ----
struct Ground { t: vec4f, h: vec4f, k: array<vec4f, 12>, r: array<vec4f, 3>, m: vec4f } // k: gain and tile size, r: roughness, m: size of the soil map, how much of it is on the road and on the land
@group(1) @binding(10) var tAlb: texture_2d_array<f32>;
@group(1) @binding(11) var tNrm: texture_2d_array<f32>;
@group(1) @binding(12) var tCtl: texture_2d<f32>;
@group(1) @binding(13) var tH: texture_2d<f32>;
@group(1) @binding(14) var<uniform> G: Ground;
@group(1) @binding(16) var tSide: texture_2d<f32>;
const DRY = false; // a desert, set in the same way as the next
const MIXED = false; // whether the stage has a soil map; set when the shader is built
@group(1) @binding(17) var tSoil: texture_2d<f32>; // sand, mud, clay, stones

struct LandOut { @builtin(position) clip: vec4f, @location(0) wp: vec3f }
@vertex fn vs_land(@location(0) p: vec3f, @location(1) at: vec2f) -> LandOut {
  let gw = p.xz + at; let gi = clamp(vec2i(floor((gw - G.h.xy) / G.h.z + .5)), vec2i(0), vec2i(textureDimensions(tH)) - 1);
  var o: LandOut; o.wp = vec3f(gw.x, textureLoad(tH, gi, 0).r + p.y, gw.y); o.clip = F.vp * vec4f(o.wp, 1.); return o;
}
struct RoadIn { @location(0) p: vec3f, @location(1) n: vec3f, @location(2) road: vec3f, @location(3) kind: vec4f, @location(4) soil: vec4f }
struct RoadOut { @builtin(position) clip: vec4f, @location(0) wp: vec3f, @location(1) n: vec3f, @location(2) road: vec3f, @location(3) kind: vec4f, @location(4) soil: vec4f }
@vertex fn vs_road(i: RoadIn) -> RoadOut { var o: RoadOut; o.wp = i.p; o.n = i.n; o.road = i.road; o.kind = i.kind; o.soil = i.soil; o.clip = F.vp * vec4f(i.p, 1.); return o; }

struct Mix { c: vec3f, n: vec2f, r: f32, w: f32, h: f32 }
var<private> S: Mix;
const ROT = mat2x2f(.8, .6, -.6, .8);
struct At { p: vec2f, dx: vec2f, dy: vec2f }
fn alb(i: i32, a: vec2f, dx: vec2f, dy: vec2f) -> vec3f { return textureSampleGrad(tAlb, sFine, a, i, dx, dy).rgb; }
fn nrm(i: i32, a: vec2f, dx: vec2f, dy: vec2f) -> vec3f { return textureSampleGrad(tNrm, sFine, a, i, dx, dy).xyz; }
fn rgh(i: i32) -> f32 { return G.r[i / 4][i % 4]; }
// Layers under 5% would hardly show. The second, larger copy hides that the texture repeats; far away its bumps are too small to see.
fn lay(i: i32, w: f32, q: At, bump: f32, far: f32, nz: f32) {
  if (w < .05) { return; }
  let s = G.k[i].w; let a = q.p / s; let ax = q.dx / s; let ay = q.dy / s; let b = ROT * q.p / (s * 3.37) + .37; let bx = ROT * q.dx / (s * 3.37); let by = ROT * q.dy / (s * 3.37);
  let k = clamp(.28 + .5 * far + (nz - .5) * .7, 0., .8); let c = mix(alb(i, a, ax, ay), alb(i, b, bx, by), k); var n = nrm(i, a, ax, ay); n = vec3f(n.x - .5, .5 - n.y, n.z);
  let kn = k * smoothstep(.75, .45, far); if (kn > .01) { let m = nrm(i, b, bx, by); n = vec3f(mix(n.xy, transpose(ROT) * vec2f(m.x - .5, .5 - m.y), kn), mix(n.z, m.z, kn)); }
  let hw = w * (.12 + n.z * n.z * 1.6) * smoothstep(.0, .25, w); S.c += c * G.k[i].rgb * hw; S.n += n.xy * 2. * bump * hw; S.r += rgh(i) * hw; S.h += n.z * hw; S.w += hw;
}
struct Rock { c: vec3f, n: vec2f, h: f32 }
// Seen from the front and from the side, whichever way the bank looks more: as `Relief::on` in cliffs.rs.
fn rockAt(i: i32, wp: vec3f, dx: vec3f, dy: vec3f, side: vec2f, far: f32) -> Rock {
  let q = side * side; let k = q * q * q; let w = k / max(k.x + k.y, 1e-9); let s = G.k[i].w; var r = Rock(vec3f(0.), vec2f(0.), 0.); let f = vec2f(select(1., -1., side.x > 0.), select(-1., 1., side.y > 0.));
  for (var j = 0; j < 2; j++) {
    if (w[j] < .01) { continue; } let m = vec2f(f[j], -1.) / s;
    let p = select(wp.xy, wp.zy, j == 0) * m; let px = select(dx.xy, dx.zy, j == 0) * m; let py = select(dy.xy, dy.zy, j == 0) * m;
    let b = p * .27 + .37; let c = mix(alb(i, p, px, py), alb(i, b, px * .27, py * .27), .25 + .25 * far); let n = nrm(i, p, px, py);
    r.c += w[j] * c; r.n += w[j] * (n.xy * 2. - 1.); r.h += w[j] * n.z;
  }
  return r;
}
fn layRock(i: i32, w: f32, wp: vec3f, dx: vec3f, dy: vec3f, N: vec3f, bump: f32, far: f32) {
  if (w < .05) { return; }
  let side = N.xz / max(length(N.xz), 1e-4); let r = rockAt(i, wp, dx, dy, side, far); let u = vec3f(side.y, 0., -side.x); let d = u * r.n.x + cross(N, u) * r.n.y;
  let hw = w * (.12 + r.h * r.h * 1.6); S.c += r.c * G.k[i].rgb * hw; S.n += d.xz * bump * hw; S.r += rgh(i) * hw; S.h += r.h * hw; S.w += hw;
}
fn tread(wp: vec3f, dx: vec3f, dy: vec3f) -> vec4f { // pressed down, torn, slope of the ruts
  if (F.push.w < .5) { return vec4f(0.); } let f = 1. - smoothstep(85., 108., distance(wp.xz, F.cam.xz)); if (f <= 0.) { return vec4f(0.); }
  let u = wp.xz / 256.; let ux = dx.xz / 256.; let uy = dy.xz / 256.; let t = textureSampleGrad(tTread, sRep, u, ux, uy).rg;
  let e = .09 / 256.; let gx = textureSampleGrad(tTread, sRep, u + vec2f(e, 0.), ux, uy).r; let gz = textureSampleGrad(tTread, sRep, u + vec2f(0., e), ux, uy).r;
  return vec4f(t, vec2f(gx, gz) - t.r) * f;
}
fn nature(wp: vec3f, dx: vec3f, dy: vec3f, N: vec3f, D: f32, meadow: f32, open: f32, far: f32, nz: vec4f, nf: vec4f, w0: f32) {
  let q = At(wp.xz, dx.xz, dy.xz); let tr = tread(wp, dx, dy); var w = w0;
  if (F.ground.w > .5) {
    let hard = tr.r * .85; lay(0, w * hard, q, .7, far, nf.b); w *= 1. - hard;
    let rock = smoothstep(.80, .66, N.y + (nf.r - .5) * .22 + (nz.g - .5) * .16); let lump = sat(smoothstep(.45, .7, nz.g) * .8 + smoothstep(9., 3., D) * .6);
    lay(2, w * (1. - rock) * (1. - lump * .75), q, .55, far, nf.g); lay(1, w * (1. - rock) * lump * .75, q, .6, far, nf.b); layRock(3, w * rock, wp, dx, dy, N, 1.1, far);
  } else {
    let bare = smoothstep(.12, .5, tr.g + ((nf.g - .5) * .5 + (nz.a - .5) * .3) * tr.r) * smoothstep(.1, .6, tr.r); lay(7, w * bare, q, 1., far, nf.b); w *= 1. - bare;
    let rock = smoothstep(.82, .66, N.y + (nf.r - .5) * .2); let water = F.disc.w; let wetB = smoothstep(water + 1.3 + nz.g, water + .1, wp.y);
    let grass = sat(smoothstep(13., 4.5, D + (nz.g - .5) * 11. + (nf.r - .5) * 6.) * (.45 + .8 * open) + meadow); let lit = smoothstep(.36, .62, nz.r * .55 + nf.r * .45 + (.5 - open) * .5); let a = 1. - rock;
    lay(2, w * a * grass, q, .9, far, nf.g); lay(3, w * a * (1. - grass) * (1. - lit), q, 1., far, nf.b); lay(4, w * a * (1. - grass) * lit, q, 1., far, nf.g); layRock(5, w * rock, wp, dx, dy, N, 1.1, far); lay(7, w * wetB, q, .8, far, nf.b);
  }
  S.c *= 1. - select(.38, .16, F.ground.w > .5) * tr.r; S.n += tr.zw * S.w * select(1.6, 2.2, F.ground.w > .5);
}
// Shares of sand, mud, clay and stones as the car feels them, broken up by noise at their edges.
fn ragged(m: vec4f, nz: vec4f, nf: vec4f) -> vec4f {
  if (dot(m, vec4f(1.)) < .02) { return vec4f(0.); }
  let n = vec4f(nf.g, nf.b, nz.b, nf.a) - .5; let o = smoothstep(vec4f(.12), vec4f(.78), m + (n * 1.5 + (nf.r - .5) * .4) * sqrt(m) * (1.15 - m)); return o / max(dot(o, vec4f(1.)), 1.); // full in the middle: one kind is cheaper to draw than four
}
fn soilAt(wp: vec3f) -> vec4f { if (!MIXED) { return vec4f(0.); } return textureSampleLevel(tSoil, sClamp, (wp.xz - G.t.xy) * G.m.xy, 0.); }
fn soft(m: vec4f, w: f32, q: At, far: f32, nf: vec4f) { // the two strongest of sand, mud and clay
  if (!MIXED || w * (m.x + m.y + m.z) < .015) { return; }
  var i = 0; if (m.y > m[i]) { i = 1; } if (m.z > m[i]) { i = 2; } var j = select(0, 1, i == 0); let k = 3 - i - j; if (m[k] > m[j]) { j = k; }
  for (var n = 0; n < 2; n++) {
    let l = select(j, i, n == 0); let v = w * m[l]; if (v < .05) { break; }
    let s = G.k[8 + l].w; let a = q.p / s; let ax = q.dx / s; let ay = q.dy / s; let r = 1. / (s * 3.37); let kk = clamp(.1 + .6 * far + (nf.g - .5) * 1.1, 0., .8);
    var c = alb(8 + l, a, ax, ay); if (kk > .02) { c = mix(c, alb(8 + l, ROT * q.p * r + .37, ROT * q.dx * r, ROT * q.dy * r), kk); } let t = nrm(8 + l, a, ax, ay); let nn = vec2f(t.x - .5, .5 - t.y) * (1. - .6 * kk);
    let hw = v * (.12 + t.z * t.z * 1.6) * smoothstep(.0, .25, v); S.c += c * G.k[8 + l].rgb * hw; S.n += nn * 2.2 * hw; S.r += rgh(8 + l) * hw; S.h += t.z * hw; S.w += hw;
  }
}
fn ctl(wp: vec3f) -> vec4f { return textureSampleLevel(tCtl, sClamp, (wp.xz - G.t.xy + .5 * G.h.z) * G.t.zw, 0.); }
fn sideRoad(wp: vec3f, q: At, far: f32, nz: vec4f, nf: vec4f, w: f32) -> f32 { // public roads that leave the stage; returns how much of the ground they are
  let t = textureSampleLevel(tSide, sClamp, (wp.xz - G.t.xy + .5 * G.h.z) * G.t.zw, 0.); let d = t.r * 10. - 4.; let on = (1. - smoothstep(-.3, .45, d + (nf.g - .5) * 1.1 + (nf.a - .5) * .4)) * w;
  if (on < .01) { return 0.; }
  if (F.ground.w > .5) { lay(0, on * .8, q, .9, far, nf.b); lay(1, on * .2, q, .8, far, nf.g); return on; }
  let paved = smoothstep(.70, .80, t.g); let track = 1. - smoothstep(.36, .6, t.g); let grass = track * smoothstep(-.95, -1.35, d) * .85; let loose = sat(smoothstep(-.9, -.2, d) + smoothstep(.55, .75, nz.b) * .5 + track * .5);
  lay(6, on * paved, q, .6, far, nf.b); S.c *= 1. - .5 * on * smoothstep(.88, .97, t.g); lay(0, on * (1. - paved) * (1. - loose) * (1. - grass), q, .95, far, nf.g); lay(1, on * (1. - paved) * loose * (1. - grass), q, 1.05, far, nf.b);
  return on * (1. - grass * (1. - paved));
}
fn underCar(wp: vec3f) -> f32 { // the car keeps the light of the sky off the ground
  if (F.body.w <= 0.) { return 1.; } let p = (F.w2c * vec4f(wp, 1.)).xyz; let air = F.wh.w; let y = p.y + air; if (abs(p.x) > 3.4 || abs(p.z) > 6.2 || y > .2 || y < -.5) { return 1.; }
  let d = abs(p.xz) - F.body.xz + .4; let s = length(max(d, vec2f(0.))) + min(max(d.x, d.y), 0.) - .4; let soft = .38 + air * 1.1; var a = (1. - smoothstep(-soft * 1.15, soft, s)) * .86;
  let w = vec2f(select(F.wh.y, F.wh.x, p.z > 0.), F.wh.z); let q = (abs(p.xz) - w) / vec2f(.17, .3); a = max(a, .8 * exp(-dot(q, q) * .9)); return 1. - a * F.body.w * (1. - smoothstep(.05, .2, y)) / (1. + air * 2.2);
}
var<private> pool: f32 = 0.; // a puddle that the tyres feel too
var<private> film: f32 = 0.; // rain stands on asphalt and sinks into gravel
fn rings(p: vec2f) -> vec2f { // where drops fall into a puddle
  let i = floor(p); let h = fract(sin(vec3f(dot(i, vec2f(127.1, 311.7)), dot(i, vec2f(269.5, 183.3)), dot(i, vec2f(419.2, 371.9)))) * 43758.5453); let t = fract(F.cam.w * (1.1 + .6 * h.x) + h.z);
  let d = p - i - .5 - (h.xy - .5) * .4; let r = length(d); let x = (r - t * .42) * 38.; return d / max(r, 1e-3) * sin(x) * exp(-x * x * .12) * (1. - t) * smoothstep(.5, .4, r) * .22;
}
fn finish(wp: vec3f, N: vec3f, far: f32, dist: f32, nz: vec4f, pol: f32, wet: f32, puddle0: f32, cover: vec4f) -> vec4f {
  let snow = F.ground.w > .5; S.c /= S.w; S.n /= S.w; S.r /= S.w; S.h /= S.w; S.n *= 1. - .55 * smoothstep(60., 260., dist);
  let mac = textureSampleLevel(tNoise, sRep, wp.xz / 310., 0.).r * .6 + nz.g * .4;
  if (snow) { S.r = mix(S.r, .42, pol * .8); S.c *= mix(1., .90, pol); S.n *= mix(1., .55, pol); S.c *= mix(.94, 1.05, mac); }
  else {
    S.c *= mix(vec3f(1.), vec3f(.80, .79, .78), pol); S.n *= mix(1., .6, pol); S.c *= mix(vec3f(.74, .76, .74), vec3f(1.26, 1.2, 1.14), mac);
    let dk = wet * (1. - .35 * S.h); S.c *= mix(1., .52, dk); S.r = mix(S.r, .46 + .3 * S.h, wet * .8); if (F.fogs.w > .9) { S.r = mix(S.r, .17 + .34 * S.h, smoothstep(.7, .85, wet) * .85 * film); S.c *= mix(.72, 1., film); } let p = max(puddle0 * smoothstep(.62, .30, S.h), pool * smoothstep(1.25, .85, S.h + 1. - pool)); S.r = mix(S.r, .05, p); S.c *= mix(1., .55, p); S.n *= 1. - p * .97;
    if (F.fogs.w > .9 && p > .05 && dist < 26.) { S.n += (rings(wp.xz * 4.3) + rings(wp.zx * 6.1 + 3.7)) * p * smoothstep(26., 8., dist); }
  }
  var m: Lit; m.alb = S.c; m.n = normalize(vec3f(N.x + S.n.x, N.y, N.z + S.n.y)); m.wp = wp; m.rough = S.r; m.metal = 0.; m.spec = 1.; m.ao = min(1., mix(1., .45 + .75 * S.h, .55 * (1. - .6 * far))); m.aoDirect = 1.; m.cover = cover; m.sh = sunOn(wp, N, m.n, shadesAt(wp, N, cover));
  var c = shade(m);
  if (snow && dist < 34.) { // crystals that catch the sun
    let q = floor(wp.xz * 55.); let h = fract(sin(vec3f(dot(q, vec2f(127.1, 311.7)), dot(q, vec2f(269.5, 183.3)), dot(q, vec2f(419.2, 371.9)))) * 43758.5453); let fn1 = normalize(vec3f(h.x - .5, .55 + h.z * .5, h.y - .5));
    let v = normalize(F.cam.xyz - wp); c += F.sunc.rgb * m.sh * sat(dot(m.n, F.sun.xyz)) * m.alb / PI * pow(max(dot(fn1, normalize(v + F.sun.xyz)), 0.), 420.) * smoothstep(34., 6., dist) * step(.5, h.z) * 16.;
  }
  return vec4f(fog(c * underCar(wp), wp), 0.);
}
fn acrossRoad(d: f32, wp: vec3f) -> vec2f { let a = dpdx(wp.xz); let b = dpdy(wp.xz); let u = dpdx(d); let v = dpdy(d); let k = a.x * b.y - a.y * b.x; let g = vec2f(u * b.y - v * a.y, v * a.x - u * b.x) * sign(k); return g / max(length(g), 1e-9); }
fn landSoil(wp: vec3f, N: vec3f, nz: vec4f, nf: vec4f) -> vec4f { if (!MIXED || G.m.w <= 0.) { return vec4f(0.); } let m = soilAt(wp) * G.m.w; return ragged(vec4f(m.xyz, 0.), nz, nf) * smoothstep(.72, .86, N.y); } // not on rock
@fragment fn fs_land(i: LandOut) -> @location(0) vec4f {
  let wp = i.wp; let dx = dpdx(wp); let dy = dpdy(wp); let dist = length(wp - F.cam.xyz); let far = smoothstep(18., 90., dist); let ct = ctl(wp);
  let nz = textureSample(tNoise, sRep, wp.xz / 97.); let nf = textureSample(tNoise, sRep, wp.zx / 23.); let cn = canopyAt(wp);
  var N = vec3f(ct.r * 2. - 1.004, 0., ct.g * 2. - 1.004); N.y = sqrt(max(.02, 1. - dot(N.xz, N.xz))); N = normalize(N); S = Mix(vec3f(0.), vec2f(0.), 0., 1e-5, 0.);
  let q = At(wp.xz, dx.xz, dy.xz); let so = sideRoad(wp, q, far, nz, nf, 1.); let sm = landSoil(wp, N, nz, nf); let sw = sm.x + sm.y + sm.z; soft(sm, 1. - so, q, far, nf);
  nature(wp, dx, dy, N, ct.b * 51., ct.a, cn.r, far, nz, nf, (1. - so) * (1. - sw)); return finish(wp, N, far, dist, nz, 0., max(F.fogs.w * .6, (sm.y * .85 + sm.z * .35) * (1. - so)), sm.y * (1. - so) * smoothstep(.5, .75, nz.b) * .8, cn);
}
@fragment fn fs_road(i: RoadOut) -> @location(0) vec4f {
  let wp = i.wp; let dx = dpdx(wp); let dy = dpdy(wp); let dist = length(wp - F.cam.xyz); let far = smoothstep(18., 90., dist); let ct = ctl(wp);
  let nz = textureSample(tNoise, sRep, wp.xz / 97.); let nf = textureSample(tNoise, sRep, wp.zx / 23.); let cn = canopyAt(wp); let N = normalize(i.n);
  let q = At(wp.xz, dx.xz, dy.xz); let rp = At(i.road.yx, dpdx(i.road.yx), dpdy(i.road.yx)); S = Mix(vec3f(0.), vec2f(0.), 0., 1e-5, 0.);
  let d = i.road.y; let ad = abs(d); let e = ad - i.road.z; let tar = i.kind.x; let ice = i.kind.y; let wet = i.kind.z; let en = e + (nf.g - .5) * 1.3 + (nf.a - .5) * .35;
  let edge0 = select(i.soil.y, i.soil.z, d > 0.) * smoothstep(-1.9, -.6, e); let bare = (1. - tar) * (1. - ice) * (1. - wet) * G.m.z; let raw = soilAt(wp); var sm = vec4f(0.); if (MIXED) { sm = ragged(vec4f(raw.xyz * bare, raw.w * bare + edge0 * (1. - ice)), nz, nf); }
  let on = 1. - smoothstep(-.12, .55, en); let rr = (ad - .79) / .30; let rut = exp(-rr * rr); var frost = 0.; var pol = 0.; var pud = 0.; var gw = 0.;
  if (F.ground.w > .5) {
    let edge = smoothstep(-1.15, -.2, en); let im = sat(ice * smoothstep(.30, .62, nf.r * .55 + nz.g * .3 + .35 * rut + ice * .25)) * on * (1. - edge);
    let grit = sm.w * (1. - im); if (MIXED) { lay(4, on * grit, q, .9, far, nf.r); } let sn = 1. - grit;
    lay(0, on * (1. - edge * .7) * (1. - im) * sn, rp, .9, far, nf.b); lay(1, on * edge * .8, q, .8, far, nf.g); lay(5, im, q, .35, far, nf.b); lay(4, on * (1. - edge) * smoothstep(.66, .80, nf.b * .6 + nz.b * .4 + rut * .14) * .7 * (1. - im) * sn, q, .7, far, nf.g);
    let so = sideRoad(wp, q, far, nz, nf, 1. - on); nature(wp, dx, dy, N, max(e, 0.), 0., cn.r, far, nz, nf, 1. - on - so); pol = on * rut * (1. - im);
  } else {
    let dc = d / .42; let loose = sat(smoothstep(-1.05, -.25, en) + .85 * exp(-dc * dc) * smoothstep(.25, .6, nf.b + .15) + smoothstep(.62, .8, nz.b) * .6) * (1. - rut * .8); let tr = tar * (1. - smoothstep(-.5, -.12, en));
    film = tr; let dt = d / .4; var turf = 0.; if (MIXED) { turf = sat(i.soil.x * exp(-dt * dt) * bare * 1.7 - nf.a * .55); } let sw = sm.x + sm.y + sm.z; let r1 = on * (1. - sw) * (1. - turf); let r2 = r1 * (1. - sm.w);
    lay(6, r2 * tr, q, .6, far, nf.b);
    if (i.soil.w > .01) { // fresh and black, with a broken line in the middle and one along each edge
      S.c *= 1. - .5 * tr * smoothstep(0., .55, i.soil.w) * (.92 + .16 * nz.g); let px = max(length(vec2f(dpdx(d), dpdy(d))), .004); let own = smoothstep(.8, .95, i.soil.w) * tar;
      if (own > .01) {
        let sp = max(length(vec2f(dpdx(i.road.x), dpdy(i.road.x))), .01); let s = abs(fract(i.road.x / 12.) - .5) * 12.; let dash = mix(smoothstep(1.5 + sp, 1.5 - sp, s), .25, smoothstep(3., 9., sp));
        let mid = smoothstep(.06 + px, .06 - px, ad) * min(1., .12 / px) * dash; let side = smoothstep(.06 + px, .06 - px, abs(e + .38)) * min(1., .12 / px);
        let m = own * max(mid, side) * (.55 + .45 * smoothstep(.25, .5, nf.r * .6 + nz.b * .4)); S.c = mix(S.c, vec3f(.62, .62, .59) * S.w, m); S.n *= 1. - .5 * m; S.r = mix(S.r, .55 * S.w, m);
      }
    }
    lay(0, r2 * (1. - tr) * (1. - loose), q, .95, far, nf.g); lay(1, r2 * (1. - tr) * loose + r1 * sm.w, q, 1.05, far, nf.b); lay(7, wet * .8, q, .6, far, nf.r);
    soft(sm, on * (1. - turf), q, far, nf); if (MIXED) { lay(2, on * turf, q, 1.1, far, nf.g); } let mire = on * (sm.y + sm.z * .45);
    if (MIXED && mire > .01 && far < .98) { let across = acrossRoad(d, wp); let rs = (ad - .79) / .17; let deep = on * (sm.y + sm.z * .7) * (1. - far); S.n += across * sign(d) * rs * exp(-rs * rs * .5) * -.75 * deep * S.w * (.6 + .8 * nf.b); S.c *= 1. - .3 * deep * exp(-rs * rs * .6); }
    let so = sideRoad(wp, q, far, nz, nf, 1. - on); let free = 1. - on - so; let mud = free * smoothstep(1.5, .4, e) * .5; let ls = landSoil(wp, N, nz, nf); let lw = ls.x + ls.y + ls.z; lay(1, mud * (1. - lw), q, 1., far, nf.b); soft(ls, free, q, far, nf); nature(wp, dx, dy, N, max(e, 0.), ct.a, cn.r, far, nz, nf, (free - mud * free) * (1. - lw)); pol = on * rut * (1. - tr) * .7 * (1. - .7 * sw);
    pud = on * smoothstep(.55, .72, nz.b * .55 + nf.r * .3 + rut * .22 - loose * .2) * F.fogs.w; if (F.fogs.w > .9) { pud *= .3; pool = on * smoothstep(.075, .15, i.kind.w + (nf.g - .5) * .09); } gw = sat(max(max(F.fogs.w * .85, wet * 1.2), mire * (.55 + .45 * rut) + free * ls.y * .8)); pud = max(pud, on * sm.y * smoothstep(.5, .8, nz.b * .5 + nf.r * .25 + rut * .4));
    let slick = tr * smoothstep(.38, .62, ice + (nf.r - .5) * .6 * (1. - ice * .6)); pud = max(pud, slick * .55 * smoothstep(.6, .35, nf.b)); gw = max(gw, slick * .4); frost = slick * (1.05 + .75 * smoothstep(.3, .65, nf.b * .7 + nz.g * .3)); // ice, pale wherever it is slippery
  }
  S.c = mix(S.c, vec3f(.55, .6, .66) * S.w, frost * .45);
  return finish(wp, N, far, dist, nz, pol, gw, pud, cn);
}

// ---- rock on the banks ----
struct CliffOut { @builtin(position) clip: vec4f, @location(0) wp: vec3f, @location(1) n: vec3f, @location(2) side: vec4f }
@vertex fn vs_cliff(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) side: vec4f) -> CliffOut { var o: CliffOut; o.wp = p; o.n = n.xyz; o.side = side; o.clip = F.vp * vec4f(p, 1.); return o; }
@fragment fn fs_cliff(i: CliffOut) -> @location(0) vec4f {
  let wp = i.wp; let dx = dpdx(wp); let dy = dpdy(wp); let dist = length(wp - F.cam.xyz); let far = smoothstep(18., 90., dist); let snow = F.ground.w > .5; let id = select(5, 3, snow);
  let nz = textureSample(tNoise, sRep, wp.xz / 97.); let nf = textureSample(tNoise, sRep, vec2f(wp.x + wp.z, wp.y * 1.4) / 23.); let cn = canopyAt(wp); let ng = normalize(i.n); let side = normalize(i.side.xy);
  let r = rockAt(id, wp, dx, dy, side, far); S = Mix(vec3f(0.), vec2f(0.), 0., 1e-5, 0.);
  let u = normalize(cross(vec3f(0., 1., 0.), ng) + vec3f(1e-4, 0., 0.)); let n = normalize(ng + (u * r.n.x + cross(ng, u) * r.n.y) * 1.15 * (1. - .4 * far));
  let grown = smoothstep(select(.70, .56, snow), select(.86, .74, snow), ng.y * .75 + n.y * .25 + (nf.g - .5) * .30 + (nz.g - .5) * .2); let q = At(wp.xz, dx.xz, dy.xz);
  let bare = 1. - grown; S.c = r.c * G.k[id].rgb * bare * mix(.72, 1.22, nf.r); S.r = rgh(id) * bare; S.h = r.h * bare; S.w = bare + 1e-5; lay(2, grown, q, .6, far, nf.g);
  return finish(wp, normalize(mix(n, ng, grown * .6)), far, dist, nz, 0., F.fogs.w * .6, 0., cn);
}

// ---- hills beyond the stage, water and sky ----
struct FarOut { @builtin(position) clip: vec4f, @location(0) wp: vec3f, @location(1) n: vec3f }
@vertex fn vs_far(@location(0) p: vec3f, @location(1) n: vec3f) -> FarOut { var o: FarOut; o.wp = p; o.n = n; o.clip = F.vp * vec4f(p, 1.); return o; }
@fragment fn fs_far(i: FarOut) -> @location(0) vec4f {
  let wp = i.wp; let a = textureSample(tNoise, sRep, wp.xz / 900.); let b = textureSample(tNoise, sRep, wp.xz / 210.); let c = textureSample(tNoise, sRep, vec2f(wp.x + wp.z, wp.y * 2.) / 330.); let n = normalize(i.n); var col: vec3f;
  if (F.ground.w > .5) {
    let rk = smoothstep(.80, .58, n.y + (b.g - .5) * .28 + (c.b - .5) * .3); let tr = smoothstep(.42, .60, a.g * .6 + b.b * .4) * smoothstep(330., 190., wp.y + (a.r - .5) * 130.) * (1. - rk);
    col = mix(mix(vec3f(.80, .84, .90), vec3f(.135, .13, .14) * (.6 + c.g), rk), vec3f(.075, .095, .085) * (.7 + b.a), tr * .85);
  } else if (DRY) { let rk = smoothstep(.93, .74, n.y + (b.g - .5) * .2); col = mix(mix(vec3f(.27, .20, .13), vec3f(.36, .28, .19), b.b), vec3f(.22, .155, .10), rk) * (.7 + .6 * b.a); col = mix(col, vec3f(.10, .095, .05), .5 * smoothstep(.55, .75, a.g * .5 + b.r * .5) * (1. - rk));
  } else { col = mix(vec3f(.030, .042, .018), vec3f(.085, .10, .035), sat(b.b * .7 + (a.g - .5) * .9)) * (.55 + .8 * b.a); }
  let l = col * (F.sunc.rgb * sat(dot(n, F.sun.xyz)) / PI + irradiance(n)); return vec4f(fog(l, wp), 0.);
}
// ---- the real land beyond the edge ----
@group(1) @binding(20) var tCanopy2: texture_2d<f32>; // a wood from above: slope, light between the crowns, tree
struct RangeOut { @builtin(position) clip: vec4f, @location(0) wp: vec3f, @location(1) n: vec3f, @location(2) kind: vec4f, @location(3) light: vec4f }
@vertex fn vs_range(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) kind: vec4f, @location(3) light: vec4f) -> RangeOut {
  var o: RangeOut; o.wp = p; o.n = n.xyz; o.kind = kind; o.light = light; o.clip = F.vp * vec4f(p, 1.); return o;
}
@fragment fn fs_range(i: RangeOut) -> @location(0) vec4f {
  let wp = i.wp; let n0 = normalize(i.n); let q = wp.xz;
  let big = textureSample(tNoise, sRep, q / 1900.); let mid = textureSample(tNoise, sRep, q / 310.); let fin = textureSample(tNoise, sRep, vec2f(q.x + q.y * .3, q.y - q.x * .3 + wp.y) / 70.);
  let t = textureSample(tCanopy2, sFine, q / 160.); let u = textureSample(tCanopy2, sFine, vec2f(q.y, -q.x) / 97. + mid.xy * .02);
  // Borders between two kinds are ragged.
  let r = (mid.a - .5) * .5 + (fin.b - .5) * .7; let sharp = vec2f(.34, .66);
  let wood = smoothstep(sharp.x, sharp.y, i.kind.x + r * .8 * step(.02, i.kind.x)); let rock = smoothstep(sharp.x, sharp.y, i.kind.y + r * step(.02, i.kind.y)) * (1. - wood * .6);
  let sea = smoothstep(.4, .6, i.kind.w); let grass = sat(i.kind.z + r * .5);
  // Meadows and heath, with bushes.
  var col = mix(vec3f(.085, .080, .036), mix(vec3f(.135, .118, .048), vec3f(.085, .105, .034), big.b), grass) * (.7 + .6 * mid.b) * (.85 + .3 * fin.a);
  let snowy = F.ground.w > .5;
  if (DRY) { // Earth, paler where nothing grows.
    let soil = mix(vec3f(.41, .285, .17), vec3f(.53, .39, .245), mid.b); let field = mix(vec3f(.31, .25, .14), vec3f(.20, .19, .09), big.b);
    col = mix(soil, field, sat(grass * .8 - .1)) * (.72 + .4 * mid.a + .2 * fin.a);
  } else if (snowy) { col = vec3f(.80, .84, .90) * (.9 + .1 * fin.a); }
  var n = n0; var ao = 1.;
  let bush = smoothstep(.42, .62, u.b * (1.35 - grass * .7) - .1 + r * .3) * (1. - rock); col = mix(col, vec3f(.034, .046, .017), bush * select(.85, .2, DRY || snowy));
  n = normalize(n + vec3f(u.x - .5, 0., u.y - .5) * bush * .9);
  // Pale limestone in layers.
  let lay = textureSample(tNoise, sRep, vec2f(q.x + q.y, wp.y * 7. + mid.r * 40.) / 260.);
  var stone = mix(vec3f(.115, .105, .088), vec3f(.235, .215, .18), lay.b * .7 + fin.g * .3) * (.55 + .7 * fin.b);
  if (DRY) { stone = mix(vec3f(.165, .115, .075), vec3f(.27, .20, .135), lay.b * .7 + fin.g * .3) * (.65 + .55 * fin.b); }
  col = mix(col, stone, rock); n = normalize(n + (vec3f(fin.r, lay.g, fin.a) - .5) * rock * .9);
  // Woods: each crown has a light side and dark around it.
  var kinds = mix(vec3f(.040, .050, .020), vec3f(.074, .088, .028), sat(big.g * 1.6 - .45 + (mid.b - .5) * .8 + (t.a - .5) * .7)) * (.7 + .6 * t.a);
  if (snowy) { kinds = mix(vec3f(.060, .078, .068), vec3f(.20, .22, .22), sat(t.b * 1.1 - .45 + (t.a - .5) * .5)) * (.8 + .4 * t.a); }
  col = mix(col, kinds, wood); n = normalize(mix(n, normalize(n0 + vec3f(t.x - .5, 0., t.y - .5) * 2.2), wood)); ao *= mix(1., .30 + .85 * t.b, wood);
  // Houses with tiled roofs.
  let hc = floor(q / 17.); let hh = fract(sin(dot(hc, vec2f(12.9898, 78.233))) * 43758.5453); let hp = abs(fract(q / 17.) - .5);
  let house = smoothstep(.55, .75, i.light.z + (mid.g - .5) * .4) * step(hh, .5) * step(max(hp.x, hp.y), .34); col = mix(col, mix(vec3f(.30, .13, .075), vec3f(.44, .39, .31), step(.33, fract(hh * 7.))), house); ao = mix(ao, 1., house);
  col = mix(col, vec3f(.80, .84, .90), smoothstep(.4, .6, i.light.w + r * .8 * step(.02, i.light.w)));
  let sky = irradiance(n) * i.light.y; let sun = F.sunc.rgb * sat(dot(n, F.sun.xyz)) * sat(dot(n0, F.sun.xyz) * 6. + .4) * i.light.x / PI;
  var l = col * (sun * mix(1., ao, .8) + sky * ao);
  let v = normalize(wp - F.cam.xyz);
  // Lakes are frozen where it is winter.
  if (!snowy) { l = mix(l, skyTex(reflect(v, vec3f(0., 1., 0.)), 4.) * .45 + vec3f(.006, .014, .022) * irradiance(vec3f(0., 1., 0.)), sea); }
  return vec4f(fog(l, wp), 0.);
}
struct WaterOut { @builtin(position) clip: vec4f, @location(0) wp: vec3f, @location(1) d: f32 }
@vertex fn vs_water(@location(0) p: vec4f) -> WaterOut { var o: WaterOut; o.wp = p.xyz; o.d = p.w; o.clip = F.vp * vec4f(p.xyz, 1.); return o; }
@fragment fn fs_water(i: WaterOut) -> @location(0) vec4f {
  let wp = i.wp; let t = F.cam.w; let V = normalize(F.cam.xyz - wp); let dist = length(F.cam.xyz - wp); let fl = 1. / (1. + dist * .012); let q = wp.xz;
  let a = textureSample(tNoise, sRep, q / 7. + t * vec2f(.021, .013)); let b = textureSample(tNoise, sRep, q.yx / 2.3 - t * vec2f(.05, .031)); let c = textureSample(tNoise, sRep, q / 61. + t * .004);
  let s = ((vec2f(a.b, b.g) - .5) * .20 + (vec2f(b.r, a.a) - .5) * .12) * fl * (.25 + c.r); let N = normalize(vec3f(s.x, 1., s.y)); var R = reflect(-V, N); R.y = abs(R.y); let f = .02 + .98 * pow(1. - max(dot(N, V), 0.), 5.);
  let cn = canopyAt(wp); let line = .10 + .10 * textureSampleLevel(tNoise, sRep, vec2f(atan2(R.z, R.x) * 1.9, .3), 0.).b; let tree = smoothstep(line + .05, line - .05, R.y); let top = skyTex(vec3f(0., 1., 0.), 5.);
  let refl = mix(skyTex(R, 1.5), vec3f(.012, .017, .008) * dot(top, vec3f(.6)) + fogIn(R) * .10, tree * .85); let deep = vec3f(.020, .021, .012) * dot(top, vec3f(.5)) * cn.r * 3.;
  let sp = pow(max(dot(N, normalize(V + F.sun.xyz)), 0.), 900.) * cn.g; let col = mix(deep, refl, f) + F.sunc.rgb * sp * 60. * f;
  let op = mix(.62 * smoothstep(0., .5, i.d) + .1, 1., max(f, smoothstep(.4, 1., i.d))); return vec4f(fog(col, wp), smoothstep(.0, .10, i.d) * op);
}
struct SkyOut { @builtin(position) clip: vec4f, @location(0) d: vec3f }
@vertex fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2. - 1.; var o: SkyOut; o.clip = vec4f(p, 0., 1.); o.d = F.fwd.xyz + F.right.xyz * p.x * F.right.w + F.up.xyz * p.y * F.up.w; return o;
}
@fragment fn fs_sky(i: SkyOut) -> @location(0) vec4f {
  let n = normalize(i.d); var c = skyTex(vec3f(n.x, max(n.y, .004), n.z), 0.); let mu = max(dot(n, F.sun.xyz), 0.); c = mix(c, fogIn(n), F.fogt.w * exp(-max(n.y, 0.) * 9.));
  let a = acos(min(mu, 1.)); c += F.disc.rgb * smoothstep(.0062, .0042, a) + F.fogs.rgb * (.9 * exp(-a * 26.) + .25 * exp(-a * 7.)); return vec4f(min(c, vec3f(900.)), 0.);
}

// ---- shadow maps ----
fn light(p: vec3f) -> vec4f { if (cascade.x == 0u) { return F.light0 * vec4f(p, 1.); } return F.light1 * vec4f(p, 1.); }
struct ShOut { @builtin(position) clip: vec4f, @location(0) uv: vec2f }
@vertex fn vs_sh_mesh(i: MeshIn) -> ShOut { var o: ShOut; o.clip = light(place(i).wp); o.uv = i.uv; return o; }
@fragment fn fs_sh_leaf(i: ShOut) { if (textureSample(tBase, sFine, i.uv).a < .4) { discard; } }
@vertex fn vs_sh_cliff(@location(0) p: vec3f) -> @builtin(position) vec4f { return light(p); }
@vertex fn vs_sh_imp(@builtin(vertex_index) vi: u32, @location(0) pos: vec4f, @location(1) im: vec4f) -> ShOut {
  let q = QUAD[vi]; let h = normalize(F.sun.xz); let p = pos.xyz + vec3f(h.y, 0., -h.x) * q.x * im.z * pos.w + vec3f(0., q.y * im.w * pos.w, 0.);
  let a = (atan2(h.x, h.y) - im.y) / 6.2831853 * I.p.x + I.p.x * 4.5; let c = floor(a - floor(a / I.p.x) * I.p.x); var o: ShOut; o.clip = light(p);
  o.uv = vec2f((c + clamp(q.x + .5, .01, .99)) / I.p.x, (floor(im.x + .5) + 1. - clamp(q.y, .004, .996)) / I.p.y); return o;
}
@fragment fn fs_sh_imp(i: ShOut) { if (textureSample(tBase, sFine, i.uv).a < .4) { discard; } }
