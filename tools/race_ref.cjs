// Runs the original stage rules over made-up drives; mirrored in tests/race_parity.rs.
const fs = require('fs'), path = require('path'), R = require('./ref.cjs');
let seed = 12345; const rnd = () => (seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff) / 0x7fffffff;
const out = [];
for (let n = 0; n < 24; n++) {
  const course = n % 2 ? 'snow' : 'forest', st = R.ix(course, { reverse: n % 4 > 1 }), r = R.U0({ stage: st }), steps = [], ev = [];
  let s = r.startSpot, d = 0, v = 0, up = 1, mode = 0, left = 0, aim = 0;
  const log = i => { for (const e of r.drain()) ev.push([i, e.type, e.kind ?? null, e.sec ?? e.n ?? e.time ?? null]); };
  for (let i = 0; i < 60 * 420 && r.phase !== 'done'; i++) {
    let reset = 0, jump = 0;
    if (r.phase === 'running') {
      if (left-- <= 0) { mode = [0, 0, 0, 1, 1, 2, 3, 4, 5, 6][Math.floor(rnd() * 10)]; left = 60 + rnd() * 400; aim = (rnd() - .5) * (mode === 1 ? 30 : 5);
        if (mode === 5 && n % 3) { jump = rnd() * 260; mode = 0; } if (mode === 6 && r.clock > 5) reset = 1; }
      const want = mode === 2 ? -8 : mode === 3 ? 0 : mode === 4 ? 1.2 : 34; up = mode === 3 && n % 5 === 0 ? 0.1 : 1;
      v += Math.max(-.2, Math.min(.12, want - v)); d += Math.max(-.12, Math.min(.12, aim - d)) * Math.min(1, Math.abs(v) / 5);
    } else if (r.phase === 'finished') v = Math.max(0, v - .1);
    else if (r.phase === 'countdown' && n % 6 === 5 && r.countdown < .8) v = 4;
    s = Math.max(5, Math.min(st.n - 5, s + v / 60 + jump));
    if (reset) { const p = r.reset({ s }); if (p) { s = p.s; d = p.d; v = 0; } }
    r.update(1 / 60, { s, d, speed: Math.abs(v), vs: v, up });
    steps.push(reset ? 1 : 0, s, d, Math.abs(v), v, up); log(i);
  }
  out.push({ course, reverse: n % 4 > 1, steps, ev, phase: r.phase, clock: r.clock, penalty: r.penalty, splits: r.splits.map(x => x.time), finish: r.finish ? r.finish.time : null, distance: r.distance, resets: r.resets });
}
const c = {}; for (const o of out) for (const e of o.ev) { const k = e[2] || e[1]; c[k] = (c[k] || 0) + 1; }
console.log(c, out.map(o => o.phase[0]).join(''));
fs.writeFileSync(path.join(__dirname, '../tests/ref/race.json'), JSON.stringify(out));
