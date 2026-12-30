// Runs the original engine synth and stores its settings and a thinned recording.
const fs = require('fs');
const src = fs.readFileSync(__dirname + '/../reference/bundle.pretty.js', 'utf8').split('\n').slice(48056, 48349).join('\n');
const end = src.lastIndexOf('`');
const code = eval('(' + src.slice(src.indexOf('`'), end + 1) + ')');
// The table of cars is local to the synth: hand it out as well.
const at = code.indexOf('_s={halden') + 3;
let depth = 0, i = at;
do { if (code[i] === '{') depth++; if (code[i] === '}') depth--; i++; } while (depth);
const cars = eval('(' + code.slice(at, i) + ')');
// `mix`, how loud each part is, is the game's own.
for (const [car, v] of Object.entries(cars)) {
  const f = `${__dirname}/../assets/cars/${car}/engine.json.br`, z = require('zlib');
  fs.writeFileSync(f, z.brotliCompressSync(JSON.stringify({ mix: JSON.parse(z.brotliDecompressSync(fs.readFileSync(f))).mix, ...v }, null, 1) + '\n'));
}
(0, eval)(code);
const { EngineCore } = globalThis.__rallyCores;
const SR = 48000, N = 128, BLOCKS = 1500, THIN = 16;
for (const car of Object.keys(cars)) {
  const e = new EngineCore(SR); e.setCar(car);
  const out = [];
  const [a, b, c] = [0, 1, 2].map(() => new Float32Array(N));
  for (let k = 0; k < BLOCKS; k++) {
    if (k % 6 === 0) e.set(script(k / BLOCKS, cars[car]));
    e.process(a, b, c, N);
    for (let s = 0; s < N; s += THIN) out.push(a[s], b[s], c[s]);
  }
  fs.writeFileSync(`${__dirname}/../tests/ref/engine_${car}.bin`, Buffer.from(new Float32Array(out).buffer));
}
// Idle, pull through three gears, limiter, lift off, a damaged stretch. Mirrored in tests/engine_parity.rs.
function script(t, car) {
  const p = { rpm: car.idle, thr: 0, load: 0, boost: 0, gear: 0, shifting: 0, limiter: 0, als: 0, shaft: 0, on: 1,
    idle: car.idle, redline: car.redline, ratio: 0, mis: 0, knk: 0, brk: 0, exh: 0, exl: 0, leak: 0, air: 0,
    gbx: 0, jam: 0, fan: 0, det: 0, dif: 0, crank: 0, lev: 1 };
  if (t > 0.15 && t < 0.6) {
    const g = Math.min(2, Math.floor((t - 0.15) / 0.15)), u = (t - 0.15 - g * 0.15) / 0.15;
    p.gear = g + 1; p.ratio = car.gears.ratio[g]; p.thr = 1; p.load = 0.9; p.boost = Math.min(1, u * 1.5);
    p.rpm = car.redline * (0.55 + 0.45 * u); p.shaft = p.rpm / p.ratio;
    if (u > 0.92) { p.shifting = 1; p.thr = 0.5; }
  } else if (t >= 0.6 && t < 0.66) {
    p.gear = 3; p.ratio = car.gears.ratio[2]; p.thr = 1; p.load = 1; p.boost = 1; p.rpm = car.redline; p.limiter = 1; p.shaft = p.rpm / p.ratio;
  } else if (t >= 0.66 && t < 0.8) {
    p.gear = 3; p.ratio = car.gears.ratio[2]; p.als = 1; p.boost = 0.5; p.rpm = car.redline * (0.95 - 2.5 * (t - 0.66)); p.shaft = p.rpm / p.ratio;
  } else if (t >= 0.8) {
    p.gear = 2; p.ratio = car.gears.ratio[1]; p.thr = 0.7; p.load = 0.6; p.boost = 0.6; p.rpm = car.redline * 0.6; p.shaft = p.rpm / p.ratio;
    p.mis = 0.5; p.knk = 0.7; p.brk = 0.5; p.exh = 0.8; p.exl = 0.6; p.leak = 0.6; p.air = 0.5; p.gbx = 0.6; p.fan = 0.6; p.det = 0.5; p.dif = 0.5; p.jam = t > 0.9 ? 1 : 0;
    if (t > 0.95) { p.on = 0; p.rpm = 0; p.crank = 0.8; p.thr = 0; }
  }
  return p;
}
