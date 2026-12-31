// The car: bent and torn bodywork, loose parts, cracked glass, flat tyres. Follows the shared
// part of scene.wgsl.

struct Mat { color: vec4f, p: vec4f, q: vec4f } // as in scene.wgsl; kind 6 is paint
@group(1) @binding(0) var tBase: texture_2d<f32>;
@group(1) @binding(1) var tNorm: texture_2d<f32>;
@group(1) @binding(2) var<uniform> M: Mat; // q.w of paint: how far it has turned into the next
@group(1) @binding(3) var tNext: texture_2d<f32>;

struct Car { a: vec4f, crack: array<vec4f, 3>, soil: vec4f, dirt: vec4f, size: vec4f, wipe: array<vec4f, 2>, sweep: vec4f, shell: vec4f, lamp: array<vec4f, 9>, head: vec4f, seat: vec4f, axle: vec4f, joint: array<vec4f, 24>, rest: array<vec4f, 2>, glass: vec4f } // a: bent, snow, wheel radius, height of the screen
struct Node { off: vec4f, turn: vec4f, wear: vec4f }         // wear: strain, scrape, torn off, earth
@group(2) @binding(0) var<uniform> C: Car;
// A picture and not a buffer: older graphics systems cannot read large buffers here. 256 in a row, three pixels each.
@group(2) @binding(1) var nodes: texture_2d<f32>;
// Some old drivers read zeros from it: then dents are missing. Where parts are comes with each draw.
fn node(i: u32) -> Node { let p = vec2i(i32(i & 255u) * 3, i32(i >> 8u)); return Node(textureLoad(nodes, p, 0), textureLoad(nodes, p + vec2i(1, 0), 0), textureLoad(nodes, p + vec2i(2, 0), 0)); }
@group(2) @binding(3) var tWear: texture_2d<f32>;

const LAMP = 2u; const TYRE = 16u; const RIM = 18u; const SCREEN = 20u; const INNER = 22u; const STRUCT = 23u;
const PANE = 24u; const GAUGE = 25u; const LIT = 32u; const POD = 40u; // lamps that shine: head, tail, brake, reverse, left and right of each; then the extra ones

struct In {
  @location(0) pos: vec3f, @location(1) nrm: vec3f, @location(2) uv: vec2f, @location(3) col: vec4f,
  @location(4) r0: vec4f, @location(5) r1: vec4f, @location(6) r2: vec4f, @location(7) ex: vec4f, // z: flat, w: tread gone
  @location(8) node: vec4u, @location(9) weight: vec4f, @location(10) kind: vec4u,
  @location(11) off: vec4f, @location(12) turn: vec4f, // how far the part has moved; off.w: over 1 crazed
}
struct Out {
  @builtin(position) @invariant clip: vec4f, @location(0) wp: vec3f, @location(1) @interpolate(perspective, centroid) n: vec3f, @location(2) uv: vec2f, @location(3) @interpolate(perspective, centroid) col: vec4f,
  @location(4) rest: vec3f, @location(5) no: vec3f, @location(6) wear: vec4f, // strain, scrape, torn off, state of the part
  @location(7) pl: vec2f, @location(8) @interpolate(flat) kind: vec2u, @location(9) shred: f32,
}

fn triW(x: f32) -> f32 { return abs(fract(x) * 2. - 1.) * 2. - 1.; }
fn tri3(v: vec3f) -> vec3f { return vec3f(triW(v.x), triW(v.y), triW(v.z)); }
fn folds(p: vec3f) -> vec3f { return p.yzx * vec3f(9.1, 11.3, 8.3) + p.zxy * vec3f(6.1, 5.3, 7.7) + vec3f(.3, 1.9, 4.1); }
const D1 = vec3f(2.1, 8.7, 6.3); const D2 = vec3f(5.1, 1.9, 9.3); const D3 = vec3f(8.9, 6.7, 1.3);
const E1 = vec3f(-4.3, 13.1, -17.9); const E2 = vec3f(16.7, 3.1, -14.9); const E3 = vec3f(-15.1, 18.3, 5.9);
fn crumple(p: vec3f) -> vec3f {
  let w = sin(folds(p));
  let a = tri3(vec3f(dot(p, D1), dot(p, D2), dot(p, D3)) + w * .8); let b = tri3(vec3f(dot(p, E1), dot(p, E2), dot(p, E3)) + w.yzx * .9);
  return max(a, a.yzx) + max(b, b.yzx) * .2 - .4;
}
fn foldW(x: f32, d: vec3f) -> vec3f { return d * (sign(fract(x) - .5) * 4. * min(1., (1. - abs(triW(x))) * 7.)); }
fn crumpleSlope(p: vec3f, n: vec3f) -> vec3f {
  let q = folds(p); let w = sin(q); let c = cos(q);
  let X = c.x * vec3f(0., 9.1, 6.1); let Y = c.y * vec3f(5.3, 0., 11.3); let Z = c.z * vec3f(8.3, 7.7, 0.);
  let ra = vec3f(dot(p, D1), dot(p, D2), dot(p, D3)) + w * .8; let rb = vec3f(dot(p, E1), dot(p, E2), dot(p, E3)) + w.yzx * .9;
  let A1 = foldW(ra.x, D1 + .8 * X); let A2 = foldW(ra.y, D2 + .8 * Y); let A3 = foldW(ra.z, D3 + .8 * Z);
  let B1 = foldW(rb.x, E1 + .9 * Y); let B2 = foldW(rb.y, E2 + .9 * Z); let B3 = foldW(rb.z, E3 + .9 * X);
  let a = tri3(ra); let b = tri3(rb);
  return n.x * (select(A2, A1, a.x > a.y) + .2 * select(B2, B1, b.x > b.y)) + n.y * (select(A3, A2, a.y > a.z) + .2 * select(B3, B2, b.y > b.z))
    + n.z * (select(A1, A3, a.z > a.x) + .2 * select(B1, B3, b.z > b.x));
}
fn turn(q: vec4f, v: vec3f) -> vec3f { let t = 2. * cross(q.xyz, v); return v + q.w * t + cross(q.xyz, t); }

const ARM_L = 2u; const ARM_R = 3u; const HEAD = 4u;
fn around(p: vec3f, a: f32) -> vec3f { let k = C.axle.xyz; let c = cos(a); let s = sin(a); return p * c + cross(k, p) * s + k * dot(k, p) * (1. - c); }

const SWEEP = 1.25; // seconds for both ways
fn swept(k: u32) -> f32 { let l = select(C.sweep.zw, C.sweep.xy, k == 0u); return l.x + (l.y - l.x) * (.5 - .5 * cos(F.cam.w / SWEEP * 6.28319)); }
fn sheet(s: vec2f) -> f32 { let x = s.x * s.x; return C.glass.x + C.glass.y * x + C.glass.z * s.y + C.glass.w * s.y * s.y + C.rest[0].w * x * s.y; }
fn spin(v: vec2f, a: f32) -> vec2f { let c = cos(a); let s = sin(a); return vec2f(v.x * c + v.y * s, v.y * c - v.x * s); } // from upright towards x
fn wiping(p: vec3f, j: u32) -> vec3f { // a wiper goes over the glass in the rain, as high above it as the model has it
  let k = j / 2u; if (F.fogs.w <= .9 || C.wipe[k].w <= 0.) { return p; } let q = C.rest[k]; let at = C.wipe[k].xy; let a = vec2f(p.x, (p.y - C.size.y) / C.a.w); var s = a;
  if (j % 2u == 1u) { let c = at + vec2f(sin(q.x), cos(q.x)) * q.y; s = c + spin(s - c, q.z); }
  s = at + spin(s - at, swept(k) - q.x); return vec3f(s.x, C.size.y + s.y * C.a.w, sheet(s) + p.z - sheet(a));
}

fn stand(i: In) -> Out {
  var o: Out; var p = i.pos; var n = i.nrm; let j = i.kind.w;
  if (j >= 20u) { p = wiping(p, j - 20u); }
  else if (j != 0u && C.seat.x > .5) { // the driver at work
    let at = C.joint[j * 2u]; let b = C.joint[j * 2u + 1u];
    if (j == HEAD) { p = vec3f(0., -1e4, 0.); }
    else if (j == ARM_L || j == ARM_R) { let a = C.axle.w * smoothstep(at.w, .8, dot(p - at.xyz, b.xyz) / max(dot(b.xyz, b.xyz), 1e-4)); let c = C.joint[2].xyz; p = c + around(p - c, a); n = around(n, a); }
    else { p = at.xyz + turn(b, p - at.xyz); n = turn(b, n); }
  } let c = i.kind.x; let k = c & 127u;
  o.rest = p; o.no = n; o.uv = i.uv; o.col = i.col; o.kind = vec2u(i.kind.y, i.kind.z & 1u); o.shred = i.ex.w; o.wear = vec4f(0., 0., 0., 1.); o.pl = vec2f(0.);
  if (k != 0u && C.a.x > .5) {
    var P = vec3f(0.); var N = vec3f(0.); var m = vec4f(0.); var s = 0.;
    for (var j = 0; j < 4; j++) {
      let w = i.weight[j]; if (w <= 0.) { continue; } let d = node(i.node[j]);
      P += w * (d.off.xyz + turn(d.turn, p)); N += w * turn(d.turn, n); m += w * d.wear; s += w;
    }
    if (k == 127u) { p = P + (1. - s) * p; n = normalize(N + (1. - s) * n); }
    else if (s > 0.) {
      let at = p; p = P / s; n = normalize(N); o.wear = vec4f(m.xyz / s, 1.); o.pl.y = m.w / s;
      if (o.wear.x > .02) { p += crumple(at) * .0105 * smoothstep(.35, 1., o.wear.x); }
    }
  }
  if (k != 0u && k != 127u) {
    o.wear.w = i.off.w; o.pl.x = f32(i.kind.z >> 1u); p = turn(i.turn, p) + i.off.xyz; n = turn(i.turn, n);
  }
  if (i.ex.z > .01) { // without air: flat where it meets the ground, the walls pushed out and folded there, the tread wandering on the rim
    var d = -vec2f(i.r1.y, i.r1.z); d /= max(length(d), .01); let R = C.a.z; let r = length(p.yz); let h = dot(p.yz, d);
    let g = R - .072 - .045 * sat((i.ex.w - .4) / .6); let wall = sat((r / R - .66) / .34); let low = smoothstep(g - .13, g + .02, h) * i.ex.z;
    p.x += select(1., -1., p.x < 0.) * low * (.042 * sin(3.1416 * wall) + .016 * wall * wall);
    p.x += .010 * i.ex.z * wall * sin(atan2(p.z, p.y) * 3. + 1.);
    let q = p.yz - d * max(h - g, 0.) * i.ex.z; p = vec3f(p.x, q);
  }
  let h = vec4f(p, 1.); o.wp = vec3f(dot(i.r0, h), dot(i.r1, h), dot(i.r2, h)); o.n = vec3f(dot(i.r0.xyz, n), dot(i.r1.xyz, n), dot(i.r2.xyz, n)); return o;
}
@vertex fn vs_car(i: In) -> Out { var o = stand(i); o.clip = F.vp * vec4f(o.wp, 1.);
  if (C.seat.x > .5 && o.kind.x == SCREEN) { o.clip.z *= .96; } // from the seat the sun strip hides what lies on the glass
  return o; }

// How far the metal under this pixel is stretched: the larger root of the metrics before and after.
fn stretched(a: vec3f, b: vec3f, c: vec3f, d: vec3f) -> f32 {
  let E = dot(a, a); let Fm = dot(a, b); let G = dot(b, b); let e = dot(c, c); let f = dot(c, d); let g = dot(d, d);
  let D = E * G - Fm * Fm; if (D < 1e-20) { return 1.; }
  let t = (G * e - 2. * Fm * f + E * g) / D; let q = max(e * g - f * f, 0.) / D; return sqrt(.5 * (t + sqrt(max(t * t - 4. * q, 0.))));
}
fn shining(i: Out, kind: u32) -> vec3f { // what a lamp shines towards the camera
  let v = normalize(F.w2c * vec4f(F.cam.xyz - i.wp, 0.)).xyz; var l = C.lamp[min(kind - LIT, 8u)].rgb; let f = max(v.z, 0.);
  if (kind < LIT + 2u) { // the reflector: brightest round the bulb, with ribs in the glass
    let q = (vec2f(abs(i.rest.x), i.rest.y) - C.head.xy) * C.head.z; l *= (.05 + .95 * exp(-dot(q, q) * 3.2)) * (.72 + .28 * sin(i.rest.x * 620.)) * (.8 + .2 * smoothstep(-.1, .1, q.y));
  }
  return l * select(.25 + .75 * max(-v.z, 0.), .05 + .95 * f * f * f, kind < LIT + 2u || kind == POD);
}
struct Plane { q: vec2f, x: vec2f, y: vec2f }
fn wearAt(p: Plane, k: vec2f, o: vec2f) -> vec4f { return textureSampleGrad(tWear, sRep, p.q * k + o, p.x * k, p.y * k); }
fn flatten(w: vec3f, v: vec3f) -> vec2f { if (w.x > max(w.y, w.z)) { return v.zy; } if (w.y > w.z) { return v.xz; } return v.xy; }

// What the ground leaves on a car that slid or rolled over it: clods and smears, a veil of dust around them.
struct Soil { a: f32, h: f32, c: vec3f }
fn soiled(p: Plane, s: f32) -> Soil {
  let f = wearAt(p, vec2f(1.35), vec2f(.31)); let g = wearAt(p, vec2f(3.1, 5.3), vec2f(.77)); let k = wearAt(p, vec2f(14.3), vec2f(0.));
  let v = f.r * .48 + g.r * .34 + k.g * .18; let t = .96 - s * .80; let m = smoothstep(t, t + .17, v + (k.b - .5) * .14);
  let film = min(s * 1.5, 1.) * (.30 + .52 * smoothstep(.2, .8, f.r * .65 + g.a * .35)) * (.94 + .12 * k.g);
  var dry = C.soil.rgb * (.80 + .10 * k.r + .08 * g.r); var wet = C.soil.rgb * vec3f(.50, .46, .41) * (.62 + .34 * k.r + .34 * f.r);
  if (C.a.y > .5) { dry = vec3f(.80, .84, .90); wet = vec3f(.86, .89, .94) * (.88 + .14 * k.r); }
  var o: Soil; o.a = clamp(max(film, m * (.80 + .18 * g.b)), 0., .97); o.c = mix(dry, wet, m);
  o.h = m * (.10 + .22 * k.r + .26 * g.r) * min(1., .0012 / max(length(abs(p.x) + abs(p.y)), 1e-5)); return o;
}

fn footprint(p: vec2f) -> f32 { let d = abs(p) - F.body.xz + .35; return length(max(d, vec2f(0.))) + min(max(d.x, d.y), 0.) - .35; } // distance to the outline of the car on the road

// What the road throws up: how much reaches a place, mostly behind the wheels, on the tail and down low.
fn exposed(p: vec3f, n: vec3f) -> f32 {
  var e = 0.; let side = smoothstep(.2, .8, abs(n.x));
  for (var k = 0; k < 2; k++) {
    let dz = select(-C.dirt.w, C.dirt.w, k == 0) - p.z; let top = .30 + select(.62, .5, k == 0) * smoothstep(-.1, 1.7, dz); let r = length(vec2f(p.y - .33, dz));
    e += side * .95 * smoothstep(top + .24, top - .32, p.y) * smoothstep(-.42, .3, dz) * exp(-max(dz, 0.) * .42) + .45 * side * smoothstep(.60, .37, r);
  }
  e = min(e, 1.1) + side * .4 * smoothstep(.62, .16, p.y); let back = smoothstep(.25, .85, -n.z) * smoothstep(-C.size.x * .3, -C.size.x * .8, p.z); e = max(e, back * (.60 + .55 * smoothstep(1.2, .35, p.y)));
  return min(e + smoothstep(.4, .9, n.z) * .38 * smoothstep(.8, .2, p.y) + .07 + .13 * max(n.y, 0.), 1.35);
}
fn grimed(p: Plane, e: f32) -> Soil {
  let s = wearAt(p, vec2f(.57), vec2f(.13)); let f = wearAt(p, vec2f(2.3), vec2f(.41)); let g = wearAt(p, vec2f(6.1), vec2f(0.)); let nb = s.r * .62 + f.r * .38; let d = C.dirt.x; let m = C.dirt.y * e; let o = C.dirt.z; var q: Soil;
  let thick = smoothstep(1.16 - d * .90, 1.50 - d * .80, e * .95 + (nb - .5) * .85); q.a = clamp(e * d * (.22 + .78 * nb) * .62 + thick * .50, 0., .92) * (.84 + .32 * f.g); q.c = C.soil.rgb * (.62 + .26 * g.r + .10 * thick); q.h = thick * nb * .35;
  if (m > .004) {
    let f2 = wearAt(p, vec2f(4.3), vec2f(.7)); let f3 = wearAt(p, vec2f(9.7), vec2f(.2)); let t = 1.13 - m * .80; let sp = max(f2.b * .92, max(f3.b * .80, f.b * smoothstep(.55, 1.1, m))) * .62 + nb * .34 + f2.r * .24; let k = smoothstep(t, t + .09, sp);
    q.a = max(q.a, k * (.80 + .18 * f3.g)); q.c = mix(q.c, C.soil.rgb * vec3f(.36, .33, .29) * (.65 + .7 * f3.r), k); q.h = max(q.h, k * (.25 + .6 * sp));
  }
  if (o > .004) {
    let t = 1.12 - o * .92; let k = smoothstep(t, t + .10, e * .80 + (nb - .5) * .95 + (g.r - .5) * .22); let pw = clamp(e * o * (.35 + .6 * f.r) * .55, 0., .7);
    q.a = max(max(q.a, pw), k); q.c = mix(vec3f(.80, .84, .90), vec3f(.88, .91, .95), k) * (.93 + .09 * g.r); q.h = k * (.5 + 1.1 * f.r + .5 * g.r);
  }
  return q;
}
fn thicker(a: f32, n: vec3f, v: vec3f) -> f32 { return 1. - pow(1. - min(a, .985), mix(1., 1. / max(abs(dot(n, v)), .28), .5)); } // seen along the surface

// Whether metal or rubber is torn away here. A shader that may leave out pixels makes the graphics card work on all that
// lies hidden behind the paint too, so only this small one does: it goes first over a car that is not whole, for the depth alone.
fn lacks(i: Out, front: bool) -> bool {
  let kind = i.kind.x; let ra = dpdx(i.rest); let rb = dpdy(i.rest); let dpx = dpdx(i.wp); let dpy = dpdy(i.wp);
  if (C.a.x > .5) {
    if ((kind == INNER || kind == STRUCT) && !front) { return true; } // the inner side lies 1 mm under the paint and would come through it in a bend
    let dent = select(0., sat(i.wear.x), i.wear.w <= 1.001);
    if (max(dent, i.wear.z) > .02 && i.wear.w < 1.001) {
      let nz = textureSampleLevel(tWear, sRep, i.rest.zy * 3.1 + i.rest.x * 2.3, 0.).r + .25 * textureSampleLevel(tWear, sRep, i.rest.xz * 11.7 + i.rest.y * 7., 0.).r;
      if (i.wear.z > .3 + .3 * nz || (dent > .35 && stretched(ra, rb, dpx, dpy) > 2.3 + .8 * nz)) { return true; }
    }
  }
  if (i.shred > .12 && kind == TYRE) { let t = tread(i); return t.x < t.y; }
  return false;
}
fn tread(i: Out) -> vec2f { // pieces of it go first, the wall with the bead last
  let an = atan2(i.rest.z, i.rest.y); let r = length(i.rest.yz) / C.a.z;
  let nz = textureSampleLevel(tWear, sRep, vec2f(an * .31831, i.rest.x * 1.4 + .3), 0.).r * .72 + textureSampleLevel(tWear, sRep, vec2f(an * 1.90986, i.rest.x * 6. + r * 3.), 0.).g * .28;
  return vec2f(nz, i.shred * 1.12 - .16 - .42 * (1. - smoothstep(.72, .93, r)) - .30 * (1. - smoothstep(.62, .72, r)));
}
@fragment fn fs_car_depth(i: Out, @builtin(front_facing) front: bool) -> @location(0) vec4f { if (lacks(i, front)) { discard; } return vec4f(0.); }
@fragment fn fs_car(i: Out, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  let dpx = dpdx(i.wp); let dpy = dpdy(i.wp); let dux = dpdx(i.uv); let duy = dpdy(i.uv); let ra = dpdx(i.rest); let rb = dpdy(i.rest);
  let bent = C.a.x > .5; var dent = 0.; var scr = 0.; let kind = i.kind.x;
  if (bent && i.wear.w <= 1.001) { dent = sat(i.wear.x); scr = sat(i.wear.y); }
  var alb = M.color.rgb; if (M.q.z > .5) { alb *= textureSampleGrad(tBase, sFine, i.uv, dux, duy).rgb; }
  if (M.p.w > 5.5 && M.q.w > 0.) { alb = mix(alb, M.color.rgb * textureSampleGrad(tNext, sFine, i.uv, dux, duy).rgb, M.q.w); }
  var ng = normalize(i.n); if (!front) { ng = -ng; } var n = ng;
  if (M.q.y > .5) { n = bend(ng, textureSampleGrad(tNorm, sFine, i.uv, dux, duy).xy * 2. - 1., i.wp, i.uv, dpx, dpy, dux, duy); }
  var rough = M.p.x; var metal = M.p.y; var coat = M.p.z; var ao = sat(i.col.r); if (kind == LAMP || kind >= LIT) { ao = max(ao, .8); } let paint = M.p.w > 5.5;
  if (kind == STRUCT) { // rails, inner wings and the backs of the panels: grimy, darkest down low and inside a fold
    let g = textureSampleLevel(tWear, sRep, i.rest.zy * .83 + i.rest.x * vec2f(.61, .37), 1.5).r * .6 + textureSampleLevel(tWear, sRep, i.rest.xz * 3.7 + i.rest.y * 2.9, 1.5).r * .4; let k = smoothstep(.30, .72, g + .28 - i.rest.y * .32);
    alb = mix(C.shell.rgb * .8, vec3f(.052, .046, .040) + C.shell.rgb * .06, k * .78) * (1. - .3 * dent); rough = mix(rough, .92, k);
  }
  if (i.shred > .12 && kind == TYRE) { let t = tread(i); if (t.x < t.y + .12) { alb = mix(alb, vec3f(.16, .15, .14), .6); } }
  if (i.shred > .45 && kind == RIM) { // running on the rim: ground down to dull metal
    let r = length(i.rest.yz) / C.a.z; let e = smoothstep(.45, .9, i.shred) * smoothstep(.555, .625, r + .03 * textureSampleLevel(tWear, sRep, vec2f(atan2(i.rest.z, i.rest.y) * .95493, i.rest.x * 3.), 0.).r);
    alb = mix(alb, vec3f(.33, .32, .30), e); metal = mix(metal, .75, e); rough = mix(rough, .5, e); coat *= 1. - e;
  }
  let w3 = abs(normalize(i.no)); let pl = Plane(flatten(w3, i.rest), flatten(w3, ra), flatten(w3, rb));
  var dirt = Soil(0., 0., vec3f(0.));
  if (i.kind.y > 0u && C.dirt.x + C.dirt.y + C.dirt.z > .001) {
    var e = 0.; if (kind == TYRE) { e = mix(.42, .16, smoothstep(.965, .99, length(i.rest.yz) / C.a.z)) + .55 * (1. - ao); } else if (kind == RIM) { e = .34 + .40 * (1. - ao); } else { e = exposed(i.rest, normalize(i.no)); }
    dirt = grimed(pl, e); if (kind >= LIT) { dirt.a *= .6; } dirt.a = thicker(dirt.a, ng, normalize(F.cam.xyz - i.wp));
  }
  if (bent && i.kind.y > 0u && i.pl.y > .01) { let s = soiled(pl, sat(i.pl.y)); let a = max(dirt.a, s.a); dirt = Soil(a, max(dirt.h, s.h), mix(dirt.c, s.c, sat(s.a / max(a, .001)))); }
  var hh = dirt.h * .0045; var slope = vec3f(0.);
  if (dent + scr > .01) {
    let cr = wearAt(pl, vec2f(1.7), vec2f(0.)); let c2 = wearAt(pl, vec2f(7.), vec2f(0.)); let c3 = wearAt(pl, vec2f(23.), vec2f(0.));
    let k = smoothstep(.35, 1., dent); slope = crumpleSlope(i.rest, normalize(i.no)) * k * .0105; hh += k * ((cr.r - .5) * .006 + (c2.r - .5) * .0016);
    // scratches run along the car and across the nose
    let across = w3.z > .6; let y = select(i.rest.y, i.rest.x, w3.y > .6); let yx = select(ra.y, ra.x, w3.y > .6); let yy = select(rb.y, rb.x, w3.y > .6);
    var sq = Plane(vec2f(i.rest.z, y * 15. + i.rest.z * .95), vec2f(ra.z, yx * 15. + ra.z * .95), vec2f(rb.z, yy * 15. + rb.z * .95));
    if (across) { sq = Plane(vec2f(i.rest.x * 1.1 + i.rest.y * .35, i.rest.y * 15. - i.rest.x * 2.3), vec2f(ra.x * 1.1 + ra.y * .35, ra.y * 15. - ra.x * 2.3), vec2f(rb.x * 1.1 + rb.y * .35, rb.y * 15. - rb.x * 2.3)); }
    let s1 = wearAt(sq, vec2f(1.), vec2f(0.)).r; let s2 = wearAt(sq, vec2f(2.3, 2.7), vec2f(.37)).a; let s3 = wearAt(sq, vec2f(4.1, 3.7), vec2f(.71)).g;
    let sl = scr * (.45 + .6 * cr.r + .2 * c2.r) + ((s1 - .5) * .7 + (s2 - .5) * .6 + (s3 - .5) * .7) * smoothstep(.02, .3, scr);
    let thin = smoothstep(.24, .66, sl); let deep = smoothstep(.56, .80, sl); let flake = smoothstep(.80, .90, dent * .60 + (c2.a - .5) * .45 + (cr.r - .5) * .30 + (c3.a - .5) * .55);
    if (paint) { // first the lacquer goes dull, then the paint is worn through: primer and steel under it, black plastic on a bumper
      let primer = mix(vec3f(.23, .235, .24), vec3f(.035), i.pl.x); let steel = mix(vec3f(.42, .41, .39), vec3f(.075), i.pl.x) * (.6 + .8 * s2);
      let bare = max(deep, flake * smoothstep(.62, .74, c2.g)); let off = max(smoothstep(.42, .70, sl) * .85, flake);
      alb = mix(alb, alb * .8 + .035, thin); alb = mix(alb, primer * (.8 + .4 * c2.r), off); alb = mix(alb, steel, bare); metal = mix(metal, .85 * (1. - i.pl.x), bare);
      rough = mix(mix(rough, .62, max(off, thin * .7)), .38 + .25 * s1 + .3 * i.pl.x, bare); coat *= (1. - max(max(off, bare), thin * .8)) * (1. - .55 * dent); hh -= max(off * .00015, bare * .0003);
    } else if (metal < .5) { alb = mix(alb, alb * .55 + .13, max(thin * .8, flake * .5)); rough = mix(rough, .8, max(thin, k * .4)); } // plastic and primer go pale and dull
  }
  let hx = dpdx(hh) + dot(slope, ra); let hy = dpdy(hh) + dot(slope, rb);
  if (abs(hx) + abs(hy) > 0.) {
    let R1 = cross(dpy, n); let R2 = cross(n, dpx); let det = dot(dpx, R1); let g = sign(det) * (hx * R1 + hy * R2) / max(abs(det), 1e-12); n = normalize(n - g / sqrt(1. + dot(g, g) * .7));
  }
  alb = mix(alb, vec3f(dot(alb, vec3f(.3, .5, .2))), min(i.pl.y * 1.5, 1.) * min(dirt.a, .7)); // dust greys the paint, it does not tint it
  alb = mix(alb, dirt.c, dirt.a); rough = mix(rough, select(.94, .72, C.dirt.z > .2), dirt.a); metal *= 1. - dirt.a; coat *= 1. - smoothstep(0., .75, dirt.a);
  var m: Lit; m.rough = rough; m.metal = metal; m.spec = 1.; 
  // the car stands over its own dark patch of road, and no sun gets to the bottom of a shut line
  let nw = (F.w2c * vec4f(n, 0.)).y; let cp = (F.w2c * vec4f(i.wp, 1.)).xyz; let hg = max(cp.y + F.wh.w, 0.); let ft = footprint(cp.xz); let under = 1. - .92 * (.5 - .5 * nw) * exp(-hg * 2.1) * smoothstep(.9, -.25, ft); let gap = select(1., smoothstep(.05, .35, ao), paint);
  m.ao = ao * under; m.aoDirect = 1.; m.wp = i.wp; m.alb = alb; m.n = n; m.cover = canopyAt(i.wp); m.sh = sunOn(i.wp, ng, n, m.cover) * gap;
  var c = shade(m);
  if (kind == PANE) { c += select(vec3f(.02, .3, .16) * 1.3, alb, M.q.z > .5) * C.seat.y; } else if (kind == GAUGE) { c += alb * C.seat.z; } else { c += alb * M.q.x; }
  if (C.seat.x > .5) { c += (min(alb, vec3f(.35)) + .015) * (1. - metal) * vec3f(1., .80, .58) * C.seat.w; } // a faint lamp in the roof at night
  if (kind >= LIT) { c += shining(i, kind) * (1. - dent * .8) * (1. - dirt.a * .8); }
  if (coat > 0.) {
    let v = normalize(F.cam.xyz - i.wp); let nv = max(dot(n, v), 1e-3); let open = ambientOpen(i.wp, m.cover); let f = (.04 + .96 * pow(1. - nv, 5.)) * coat;
    let q = reflect(-v, n); let below = select(1., mix(.25, 1., smoothstep(-.35, .75, ft + hg)), (F.w2c * vec4f(q, 0.)).y < 0.);
    c = c * (1. - f) + envSpec(q, .06) * f * open * sat(pow(nv + ao, .27) - 1. + ao) * sat(ao * 1.25 - .1) * below + F.sunc.rgb * m.sh * sat(dot(n, F.sun.xyz)) * ggx(n, v, F.sun.xyz, .09) * .04 * coat;
  }
  return vec4f(fog(c, i.wp), 0.);
}

fn beads(p: vec2f, age: f32) -> vec3f { // drops on the glass: how much, place in the drop
  let i = floor(p); let h = fract(sin(vec4f(dot(i, vec2f(127.1, 311.7)), dot(i, vec2f(269.5, 183.3)), dot(i, vec2f(419.2, 371.9)), dot(i, vec2f(83.7, 157.1)))) * 43758.5453);
  let n = floor(F.cam.w / (2. + 4. * h.x) + h.y); let g = fract(h * (n * .618 + 1.)); if (g.w > min(age * .4, .5)) { return vec3f(0.); }
  let r = .12 + .24 * g.z * g.z; let d = (p - i - .5 - (g.xy - .5) * (1. - 2. * r)) / (r * vec2f(1., 1.15)); return vec3f(smoothstep(1., .8, length(d)), d);
}
fn craze(p: vec2f) -> f32 { // distance to the nearest edge between crumbs
  let i = floor(p); let f = p - i; var a = 9.; var b = 9.;
  for (var y = -1; y < 2; y++) { for (var x = -1; x < 2; x++) {
    let g = vec2f(f32(x), f32(y)); let h = i + g; let o = fract(sin(vec2f(dot(h, vec2f(127.1, 311.7)), dot(h, vec2f(269.5, 183.3)))) * 43758.5453);
    let d = length(g + o - f); if (d < a) { b = a; a = d; } else { b = min(b, d); }
  } }
  return b - a;
}
fn rnd(x: f32) -> f32 { return fract(sin(x) * 4375.85); }
fn crackAt(d: vec2f, R: f32, px: f32) -> vec2f { // lines, haze: straight runs with a few sharp kinks; never thinner than a pixel, only fainter
  let r = length(d); if (r > R) { return vec2f(0.); } let a = atan2(d.y, d.x) / 6.28319 + .5; var l = 0.; let fade = smoothstep(R, R * .35, r);
  for (var k = 0; k < 3; k++) {
    let fk = f32(k); let n = array(11., 23., 41.)[k]; let id = floor(a * n); let h = rnd(id * 91.7 + fk * 37.1); let seg = r * (5. + 4. * h) / max(R, .3) + h * 7.; let s0 = floor(seg); let u = seg - s0;
    let k0 = rnd(s0 * 12.99 + id * 7.31 + fk); let k1 = rnd((s0 + 1.) * 12.99 + id * 7.31 + fk); let q = a * n - id - .5 + (mix(k0, k1, u) - .5) * .5;
    let f = abs(q) / n * 6.28319 * r; let w = select(.0007, .0011, k == 0); let reach = array(.5 + .5 * h, .25 + .5 * h, .08 + .3 * h)[k];
    l = max(l, (1. - smoothstep(w * .4, w + px, f)) * min(1., w * 1.6 / px) * select(.7, 1., k == 0) * step(r, R * reach));
  }
  let id = floor(a * 23.); let rr = r * 12. / R + .8 * rnd(id * 57.3); let ring = abs(fract(rr) - .5) * R / 12.;
  l = max(l, (1. - smoothstep(.0003, .0008 + px, ring)) * min(1., .0012 / px) * .8 * step(.45, rnd(floor(rr) * 17.1 + id * 5.3)) * smoothstep(R * .6, 0., r));
  return vec2f(l * fade, smoothstep(R * .13, 0., r) * .75 + .04 * fade);
}
@fragment fn fs_car_glass(i: Out, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  let fw = length(fwidth(i.rest)); let ra = dpdx(i.rest); let rb = dpdy(i.rest); var n = normalize(i.n); if (!front) { n = -n; } let v = normalize(F.cam.xyz - i.wp); let nv = max(dot(n, v), 1e-3);
  let f = .04 + .96 * pow(1. - nv, 5.); let cover = canopyAt(i.wp); let sh = sunShadow(i.wp, n, false, cover); let no = normalize(i.no); let lamp = i.kind.x == LAMP || i.kind.x == POD; let bent = C.a.x > .5;
  var gone = false; var tint = M.color.a; var crack = 0.; var haze = 0.; let R = vec2f(1., max(C.a.w, .3));
  if (lamp && bent && max(i.wear.x, i.wear.z) > .05) { // a lens breaks into shards: gone where its housing is crushed, crazed next to that
    let q = i.rest.xy * 34.; let k = craze(q); let t = .12 + .3 * textureSampleLevel(tWear, sRep, floor(q * .5) * .137, 0.).r; let d = max(i.wear.x, i.wear.z);
    if (d > t) { gone = true; } tint = max(tint, .5 * smoothstep(.06, 0., k) * smoothstep(t * .3, t, d));
  }
  if (!lamp) {
    let wide = clamp(fw * .7, .0005, .05); var far = 9.;
    for (var k = 0; k < 3; k++) {
      let c = C.crack[k]; if (c.w <= 0.) { continue; } let d = i.rest - c.xyz; far = min(far, length(d));
      if (abs(no.x) < .55 && dot(d, d) < 2.) { let s = crackAt(d.xy / R, c.w, wide); crack = max(crack, s.x); haze = max(haze, s.y); }
    }
    if (i.wear.w > 1.) { // a pane that has been bent: crazed all over, whitest where it broke
      var q = i.rest.xy / R; if (abs(no.x) > .55) { q = i.rest.zy; }
      let s = textureSampleLevel(tWear, sRep, q * .9, 0.).r; let m = smoothstep(0., .5, (i.wear.w - 1.) * 2.1 + .12 - far * .75 + (s - .5) * .7); let px = fw;
      if (m > 0.) {
        q += (textureSampleLevel(tWear, sRep, q * 2.3, 0.).rg - .5) * .05; var l = smoothstep(.05 + px * 26., 0., craze(q * 26.)) * .9 / (1. + px * 60.);
        l = max(l, smoothstep(.07 + px * 70., 0., craze(q * 70. + 9.)) * smoothstep(.45, 1., m) * .6 / (1. + px * 160.)); crack = max(crack, l * m); haze = max(haze, m * (.10 + .30 * m * s));
      }
    }
  }
  var grime = 0.; var gc = vec3f(0.);
  if (i.kind.y > 0u && C.dirt.x + C.dirt.y + C.dirt.z > .001) {
    if (i.kind.x == SCREEN) { // the arcs of the wipers stay clean, a thin film is left everywhere
      let s = vec2f(i.rest.x, (i.rest.y - C.size.y) / R.y); let much = sat(C.dirt.x * .9 + C.dirt.y * .8 + C.dirt.z * .8); let sm = textureSampleLevel(tWear, sRep, s * vec2f(.9, 1.3), 0.); let s2 = textureSampleLevel(tWear, sRep, s * 3.1, 0.); let s3 = textureSampleLevel(tWear, sRep, s * 9., 0.);
      var clean = 0.; var edge = 0.;
      for (var k = 0; k < 2; k++) {
        let w = C.wipe[k]; if (w.w < 0.) { continue; } let d = s - w.xy; let r = length(d); let an = atan2(d.x, d.y); let lim = select(C.sweep.zw, C.sweep.xy, k == 0); let j = (s2.r - .5) * .03;
        clean = max(clean, smoothstep(w.w + j, w.w - .022 + j, r) * smoothstep(w.z - .01, w.z + .03, r) * smoothstep(lim.x - .02, lim.x + .015, an) * smoothstep(lim.y + .02, lim.y - .015, an));
        edge = max(edge, smoothstep(.03, 0., abs(r - w.w)) * smoothstep(lim.x, lim.x + .1, an) * smoothstep(lim.y, lim.y - .1, an));
      }
      let arc = s - C.wipe[0].xy; let smear = textureSampleLevel(tWear, sRep, vec2f(atan2(arc.x, arc.y) * .25, length(arc) * 1.9), 0.).a;
      let base = much * (.55 + .6 * sm.r) * (.75 + .5 * s2.g); let sp = smoothstep(1. - much * .42, 1.06 - much * .42, max(s2.b, s3.b * .82) * .9 + sm.r * .25);
      grime = clamp(max(base * .62, sp * .8) * (1. - clean) + clean * much * (.035 + .11 * smear * smear + .22 * sp * step(.62, sm.g)) + edge * much * .32 * s2.r, 0., .92);
      gc = mix(C.soil.rgb * .9, vec3f(.82, .86, .92), sat(C.dirt.z * 2.)) * (.85 + .3 * s2.r);
    } else {
      let w3 = abs(no); let q = grimed(Plane(flatten(w3, i.rest), flatten(w3, ra), flatten(w3, rb)), exposed(i.rest, no) * .62); grime = thicker(q.a * select(1., .6, i.kind.x == POD), n, v); gc = q.c;
    }
  }
  var bead = vec3f(0.); var wiped = 9.;
  if (F.fogs.w > .9 && !lamp && i.wear.w <= 1.) { // rain, and the wipers that take it away
    var s = i.rest.zy; var age = 9.;
    if (i.kind.x == SCREEN) {
      s = vec2f(i.rest.x, (i.rest.y - C.size.y) / R.y); let T = SWEEP; let t = F.cam.w / T;
      for (var k = 0; k < 2; k++) {
        let w = C.wipe[k]; if (w.w < 0.) { continue; } let d = s - w.xy; let r = length(d); let an = atan2(d.x, d.y); let lim = select(C.sweep.zw, C.sweep.xy, k == 0);
        if (r > w.w || r < w.z || an < lim.x || an > lim.y) { continue; }
        let x = (an - lim.x) / (lim.y - lim.x); let at = acos(clamp(1. - 2. * x, -1., 1.)) / 6.28319; age = min(age, min(fract(t - at), fract(t + at)) * T);
      }
    }
    wiped = age; let far = smoothstep(.0035, .0012, fw); let b0 = beads(s * 46., age); let b1 = beads(s * 91. + 7., age); bead = select(b1, b0, b0.x > .01); bead.x *= mix(.25, 1., far);
  }
  var film = 0.;
  if (C.size.w > .02 && i.kind.x == SCREEN && F.fogs.w > .9) { // a puddle over the windscreen: it runs up in streaks, and the wipers cut through
    let s = vec2f(i.rest.x, i.rest.y - C.size.y); let n = textureSampleLevel(tWear, sRep, vec2f(s.x * 1.7, s.y * .35 - F.cam.w * .9), 0.).r * .6 + textureSampleLevel(tWear, sRep, vec2f(s.x * 5.3, s.y * .9 - F.cam.w * 1.7), 0.).g * .4;
    film = smoothstep(1.02 - C.size.w * .85, 1.25 - C.size.w * .8, n + .35 * C.size.w) * min(1., C.size.w * 1.4) * mix(.35, 1., smoothstep(0., .35, wiped));
  }
  if (gone) { discard; }
  if (film > 0.) { haze = max(haze, film * .75); }
  let seat = select(C.size.z, 0., lamp); tint *= 1. - .84 * seat; // seen from inside the glass is nearly clear, from outside it is dark and mirrors the trees
  let open = ambientOpen(i.wp, cover); let sun = F.sunc.rgb * sh * sat(dot(n, F.sun.xyz));
  var c = M.color.rgb * irradiance(n) * tint + envSpec(reflect(-v, n), .04) * f * (1. - .9 * seat) * open + sun * ggx(n, v, F.sun.xyz, .08) * .04;
  var a = mix(tint, 1., f * (1. - .7 * seat)); let lit = (irradiance(n) * open + sun / PI * .25) * .5; let white = mix(vec3f(dot(lit, vec3f(.3, .59, .11))), lit, .3);
  // the sun shines through the dirt: it glows when you look towards the light
  let glow = gc * (irradiance(n) * open + sun / PI + F.sunc.rgb * sh * (.10 + .9 * pow(max(dot(-v, F.sun.xyz), 0.), 9.)) * .32);
  let k = clamp(crack * .75 + haze * mix(.55, .4, seat), 0., .9); let all = 1. - (1. - a) * (1. - grime) * (1. - k); c = (c * a * (1. - grime) * (1. - k) + glow * grime * (1. - k) + white * 2. * k) / max(all, 1e-3);
  if (bead.x > .005) { // a drop shows the world upside down: the sky below, the ground above
    let low = -bead.z; let look = mix(irradiance(vec3f(0., -1., 0.)) * .5, irradiance(vec3f(0., 1., 0.)) * 1.15, smoothstep(-.5, .9, low)); let edge = dot(bead.yz, bead.yz);
    let q = bead.x * (.22 + .5 * edge); let cc = look * q; let sum = 1. - (1. - all) * (1. - q);
    c = (c * all * (1. - q) + cc) / max(sum, 1e-3); return vec4f(fog(c, i.wp), sum);
  }
  if (i.kind.x == POD) { c += shining(i, POD) / max(all, 1e-3); }
  return vec4f(fog(c, i.wp), all);
}

// ---- its shadow ----
fn light(p: vec3f) -> vec4f { if (cascade.x == 0u) { return F.light0 * vec4f(p, 1.); } return F.light1 * vec4f(p, 1.); }
struct ShOut { @builtin(position) clip: vec4f, @location(0) torn: f32 }
@vertex fn vs_sh_car(i: In) -> ShOut { let s = stand(i); var o: ShOut; o.clip = light(s.wp); o.torn = s.wear.z; return o; }
@fragment fn fs_sh_car(i: ShOut) { if (i.torn > .5) { discard; } }

// ---- the best drive so far or another player, as a ghost; shell is its colour ----
@fragment fn fs_ghost(i: Out) -> @location(0) vec4f {
  let v = F.cam.xyz - i.wp; let d = length(v); let f = pow(1. - abs(dot(normalize(i.n), v / d)), 2.2);
  let a = (.10 + .55 * f) * C.head.w * smoothstep(2., 7., d) * exp(-fogOD(F.cam.xyz, -v, d)); return vec4f(C.shell.rgb * a * (.5 + f) * C.head.x, a * .55);
}
@fragment fn fs_ghost_depth(i: Out) -> @location(0) vec4f { return vec4f(0.); }
