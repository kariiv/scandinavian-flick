// Records the original tyre, crash and mastering synths. Mirrored in tests/synth_parity.rs.
const fs = require('fs');
const src = fs.readFileSync(__dirname + '/../reference/bundle.pretty.js', 'utf8').split('\n').slice(48056, 48349).join('\n');
Math.random = () => 0.5;
(0, eval)(eval('(' + src.slice(src.indexOf('`'), src.lastIndexOf('`') + 1) + ')'));
const { SurfaceCore, CrashCore, MasterCore } = globalThis.__rallyCores;
const SR = 48000, N = 128, THIN = 16;
const save = (name, out) => fs.writeFileSync(`${__dirname}/../tests/ref/${name}.bin`, Buffer.from(new Float32Array(out).buffer));
const thin = (out, ch) => { for (let s = 0; s < N; s += THIN) for (const c of ch) out.push(c[s]); };
{
  const c = new SurfaceCore(SR), out = [], ch = Array.from({ length: 6 }, () => new Float32Array(N));
  for (let k = 0; k < 2400; k++) {
    if (k % 6 === 0) {
      const t = k / 2400, m = new Float32Array(60), sp = 40 * Math.min(1, t * 3), hurt = t > 0.75 ? 1 : 0;
      m[0] = sp; m[1] = t > 0.5 ? 0.6 : 0; m[2] = t > 0.6 ? 1 : 0; m[3] = 1;
      for (let w = 0; w < 4; w++) {
        const g = 4 + w * 9, r = 40 + w * 5;
        m[g] = Math.floor(t * 8); m[g + 1] = sp; m[g + 2] = 6 * ((k / 6 + w * 3) % 20) / 20; m[g + 3] = 0.8 + 0.1 * w; m[g + 4] = 1;
        m[g + 5] = (k / 6 + w) % 25 === 0 ? 1.5 : 0.1; m[g + 6] = (k / 6) % 60 > 40 ? 0.7 : 0; m[g + 7] = hurt && w === 1 ? 1 : 0; m[g + 8] = sp * 3;
        if (hurt) { m[r] = 0.5; m[r + 1] = w === 2 ? 0.5 : 0; m[r + 2] = 0.6; m[r + 3] = 0.6; }
      }
      c.set(m);
    }
    c.process(ch, N); thin(out, ch);
  }
  save('surface', out);
}
{
  const c = new CrashCore(SR), out = [], ch = Array.from({ length: 4 }, () => new Float32Array(N));
  const pcm = new Int16Array(48000); for (let i = 0; i < pcm.length; i++) pcm[i] = ((i * i * 31 + i * 977) % 40001) - 20000;
  c.msg({ bank: { pcm, names: ['gb', 'gm', 'gs', 'crush', 'bang'], list: [[0, 6000, 6000, 5000], [11000, 4000, 15000, 4000], [19000, 2000, 21000, 1500], [23000, 15000], [38000, 9000]] } });
  const at = {
    5: [1, 4, 0.8, 0.95, -0.3, 0.01, 2400, 0.7, 3, 0.9, 0.012, 0, 0, 0, 0, 0],
    40: [2, 900, 0.4, 1, 1, 0, 0, 0, 3, 0.5, 0.02, 0.04, 0, 0, 0, 0],
    200: [2, 6000, -0.2, 0.5, 0.8, 0, 0, 0, 1, 4, 0.5, 1.4, 0.5, 0, 0, -0.5],
    600: [4, 0, 0.55, 8, 0.8, 20, 0.3, 0.6, 4, 1, 3.4, 6, 0.6, 12, -0.4, 1],
    1100: [5, 0.8, 0.5, 0.9, 0.9, 0.8, 0.4, 0.3],
    1700: [5, 0, 0, 0, 0, 0, 0, 0],
  };
  for (let k = 0; k < 2000; k++) { if (at[k]) c.msg({ ev: new Float32Array(at[k]) }); c.process(ch, N); thin(out, ch); }
  save('crash', out);
}
{
  const c = new MasterCore(SR), out = [], [a, b, x, y] = [0, 1, 2, 3].map(() => new Float32Array(N));
  for (let k = 0; k < 600; k++) {
    for (let s = 0; s < N; s++) { const i = k * N + s, g = k > 200 && k < 350 ? 2 : 0.2; a[s] = g * Math.sin(i * 0.03); b[s] = g * Math.sin(i * 0.041 + 1); }
    c.process(a, b, x, y, N); thin(out, [x, y]);
  }
  save('master', out);
}
