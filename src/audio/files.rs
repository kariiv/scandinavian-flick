//! The recordings: decoding and their indexes.
use super::crash::Takes;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Cursor;
use unsafe_libopus as opus;

pub const RATE: f64 = 48000.0;

/// One or two channels at 48 kHz.
#[derive(Default)]
pub struct Sound {
    pub ch: Vec<Vec<f32>>,
}
impl Sound {
    /// Value at a fractional position. A mono recording plays on both sides.
    #[inline]
    pub fn at(&self, c: usize, pos: f64) -> f32 {
        let d = &self.ch[c.min(self.ch.len() - 1)];
        let i = pos as usize;
        if i + 1 >= d.len() {
            return 0.0;
        }
        d[i] + (d[i + 1] - d[i]) * (pos - i as f64) as f32
    }
}

/// Samples in the longest packet, 120 ms.
const LONGEST: usize = 5760;

/// The reference decoder, translated from C, behind a safe interface.
struct Decoder {
    d: *mut opus::OpusDecoder,
    channels: usize,
}
impl Decoder {
    fn new(channels: usize) -> Result<Decoder, String> {
        if !(1..=2).contains(&channels) {
            return Err(format!("{channels} channels"));
        }
        let mut e = 0;
        // SAFETY: the arguments are valid, and the result is checked before use.
        let d = unsafe { opus::opus_decoder_create(RATE as i32, channels as i32, &mut e) };
        if e != 0 || d.is_null() { Err(format!("Opus error {e}")) } else { Ok(Decoder { d, channels }) }
    }
    /// Returns the number of samples for each channel.
    fn decode(&mut self, p: &[u8], out: &mut [f32]) -> Result<usize, String> {
        let room = (out.len() / self.channels) as i32;
        // SAFETY: `d` lives until drop; `room` keeps the decoder inside `out`.
        let n = unsafe { opus::opus_decode_float(self.d, p.as_ptr(), p.len() as i32, out.as_mut_ptr(), room, 0) };
        usize::try_from(n).map_err(|_| format!("Opus error {n}"))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: made by `opus_decoder_create` and not used again.
        unsafe { opus::opus_decoder_destroy(self.d) }
    }
}

pub fn decode(bytes: &[u8]) -> Result<Sound, String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let mut r = ogg::PacketReader::new(Cursor::new(bytes));
    let head = r.read_packet().map_err(|x| e(&x))?.ok_or("empty")?.data;
    if head.len() < 19 || &head[..8] != b"OpusHead" {
        return Err("not an Opus file".into());
    }
    let n = head[9] as usize;
    let skip = u16::from_le_bytes([head[10], head[11]]) as usize;
    let gain = 10f32.powf(i16::from_le_bytes([head[16], head[17]]) as f32 / 256.0 / 20.0);
    r.read_packet().map_err(|x| e(&x))?;
    let mut d = Decoder::new(n)?;
    let mut buf = vec![0f32; LONGEST * n];
    let mut ch = vec![Vec::new(); n];
    let mut end = 0;
    while let Some(p) = r.read_packet().map_err(|x| e(&x))? {
        let k = d.decode(&p.data, &mut buf)?;
        for f in buf[..k * n].chunks(n) {
            for (c, v) in ch.iter_mut().zip(f) {
                c.push(v * gain);
            }
        }
        end = p.absgp_page() as usize;
    }
    for c in &mut ch {
        c.truncate(end);
        c.drain(..skip.min(c.len()));
    }
    Ok(Sound { ch })
}

/// Start and length in seconds, and for speech which recording it is in.
#[derive(Clone, Copy, Debug)]
pub struct Clip {
    pub at: f64,
    pub len: f64,
    pub crew: bool,
}

/// Everything loaded from `assets/audio`.
pub struct Files {
    pub sfx: Sound,
    pub voice: Sound,
    pub crew: Sound,
    /// Name, recording, and the part that repeats, in samples.
    pub loops: Vec<(String, Sound, [f64; 2])>,
    pub sfx_index: BTreeMap<String, Clip>,
    pub voice_index: BTreeMap<String, Clip>,
    pub crash: BTreeMap<String, Clip>,
    crash_pcm: Vec<f32>,
}

fn clips(v: &Value) -> BTreeMap<String, Clip> {
    let f = |v: &Value| v.as_f64().unwrap_or(0.0);
    let o = v.as_object().into_iter().flatten();
    o.map(|(k, v)| (k.clone(), Clip { at: f(&v[0]), len: f(&v[1]), crew: v[2] == 1 })).collect()
}

impl Files {
    pub fn load(dir: &str) -> Result<Files, String> {
        const LOOPS: [&str; 5] = ["bed_forest", "bed_alpine", "bed_crowd", "music_menu", "music_replay"];
        let json = |n: &str| -> Result<Value, String> {
            let s = crate::pack::read(format!("{dir}/{n}")).map_err(|e| format!("{n}: {e}"))?;
            serde_json::from_slice(&s).map_err(|e| format!("{n}: {e}"))
        };
        let (index, crash) = (json("audio.json")?, json("crash.json")?);
        let names = ["sfx", "voice", "crew", "crash"].into_iter().chain(LOOPS);
        let mut all: Vec<Sound> = std::thread::scope(|s| {
            let t: Vec<_> = names
                .map(|n| {
                    s.spawn(move || {
                        let b = std::fs::read(format!("{dir}/{n}.ogg")).map_err(|e| format!("{n}.ogg: {e}"))?;
                        decode(&b).map_err(|e| format!("{n}.ogg: {e}"))
                    })
                })
                .collect();
            t.into_iter().map(|t| t.join().expect("decoder")).collect::<Result<_, String>>()
        })?;
        let loops = LOOPS
            .iter()
            .zip(all.split_off(4))
            .map(|(n, mut s)| {
                let [a, b] = [0, 1].map(|i| (index["loops"][n][i].as_f64().unwrap_or(0.0) * RATE).round() as usize);
                let len = s.ch[0].len();
                let (a, b) = if b > a && b <= len { (a, b) } else { (0, len) };
                // Fade the end into what comes before the start, so the joint is not heard.
                let p = a.min((0.012 * RATE) as usize);
                for c in &mut s.ch {
                    for d in 1..=p {
                        let v = 1.0 - (d - 1) as f32 / p as f32;
                        c[b - d] += (c[a - d] - c[b - d]) * v;
                    }
                }
                (n.to_string(), s, [a as f64, b as f64])
            })
            .collect();
        let crash_pcm = std::mem::take(&mut all.pop().unwrap().ch[0]);
        let (crew, voice, sfx) = (all.pop().unwrap(), all.pop().unwrap(), all.pop().unwrap());
        Ok(Files {
            sfx,
            voice,
            crew,
            loops,
            sfx_index: clips(&index["sfx"]),
            voice_index: clips(&index["voice"]),
            crash: clips(&crash),
            crash_pcm,
        })
    }

    /// Kinds of crash sounds; their places are the classes of `crash::Event::Play`.
    pub fn crash_names(&self) -> Vec<String> {
        let mut n: Vec<String> = vec![];
        for k in self.crash.keys() {
            let b = base(k);
            if !n.iter().any(|x| x == b) {
                n.push(b.to_string());
            }
        }
        n
    }

    /// The crash recordings, converted to the output's rate.
    pub fn takes(&self, sr: f64) -> Takes {
        let names = self.crash_names();
        let len = (self.crash_pcm.len() as f64 * sr / RATE) as usize;
        let src = Sound { ch: vec![self.crash_pcm.clone()] };
        let pcm = (0..len).map(|i| (src.at(0, i as f64 * RATE / sr) * 32767.0).clamp(-32767.0, 32767.0) as i16);
        let mut list = vec![vec![]; names.len()];
        for (k, c) in &self.crash {
            let at = (c.at * sr).round() as usize;
            let n = ((c.len * sr).round() as usize).min(len.saturating_sub(at));
            if n > 64 {
                list[names.iter().position(|x| x == base(k)).unwrap()].push([at, n]);
            }
        }
        Takes { pcm: pcm.collect(), names, list }
    }
}

/// `bang_3` without its number.
pub fn base(k: &str) -> &str {
    match k.rsplit_once('_') {
        Some((b, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => b,
        _ => k,
    }
}
