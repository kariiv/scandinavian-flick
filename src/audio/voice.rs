//! Puts spoken pace notes together from recorded phrases and queues them.
use super::dsp::one;
use super::files::Clip;
use super::mix::{Bus, Msg, Shot, Tape};
use std::collections::{BTreeMap, HashMap};

const DISTANCES: [f64; 16] =
    [30., 40., 50., 60., 70., 80., 90., 100., 120., 150., 180., 200., 250., 300., 400., 500.];

/// Words as they are recorded.
fn words(tokens: &[&str]) -> Vec<String> {
    let e: Vec<&str> = tokens
        .iter()
        .map(|t| match *t {
            "l" => "left",
            "r" => "right",
            "over" => "overcrest",
            "splash" | "ford" => "watersplash",
            "bump" => "bumps",
            "flatout" => "flat",
            t => t,
        })
        .collect();
    let mut o: Vec<String> = vec![];
    let mut n = 0;
    while n < e.len() {
        let r = e[n];
        n += 1;
        if r == "to" && matches!(o.last().map(|s| s.as_str()), Some("tightens" | "opens")) {
            continue;
        }
        if matches!(r, "square" | "hairpin") && n < e.len() && matches!(e[n], "left" | "right") {
            o.push(e[n].into());
            o.push(r.into());
            n += 1;
            continue;
        }
        let d = r.strip_prefix('d').unwrap_or(r);
        match d.parse::<f64>() {
            Ok(l) if l <= 6.0 && d == r => o.push(d.into()),
            Ok(l) if l < 25.0 => {}
            Ok(l) => {
                let near = |a: f64, b: f64| if (b - l).abs() < (a - l).abs() { b } else { a };
                o.push(format!("d{}", DISTANCES.into_iter().reduce(near).unwrap()));
            }
            Err(_) => o.push(r.into()),
        }
    }
    o
}

struct Part {
    clip: Clip,
    t: f64,
}
struct Queued {
    shot: Shot,
    end: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct Said {
    /// Seconds from now.
    pub start: f64,
    pub duration: f64,
}
#[derive(Clone, Copy, Default)]
pub struct How<'a> {
    pub urgent: bool,
    /// Longest wait behind other speech, seconds; 0 for the usual.
    pub wait: f64,
    pub not: &'a [&'a str],
}

pub struct Voice {
    /// Each phrase with its recorded variants.
    clips: BTreeMap<String, Vec<(String, Clip)>>,
    last: HashMap<String, usize>,
    seed: i32,
    queue: Vec<Queued>,
    end: f64,
}
impl Voice {
    pub fn new(index: &BTreeMap<String, Clip>) -> Voice {
        let mut clips: BTreeMap<String, Vec<(String, Clip)>> = BTreeMap::new();
        for (k, c) in index {
            clips.entry(k.split('~').next().unwrap().into()).or_default().push((k.clone(), *c));
        }
        Voice { clips, last: HashMap::new(), seed: 90210, queue: vec![], end: 0.0 }
    }

    /// The fewest recordings that say it, leaving out what was never recorded.
    fn phrases(&self, tokens: &[&str]) -> Vec<String> {
        let e = words(tokens);
        let n = e.len();
        let mut r: Vec<(u32, Option<String>, usize)> = vec![(0, None, 0); n + 1];
        for a in (0..n).rev() {
            let mut l = (100 + r[a + 1].0, None, a + 1);
            for h in (1..=5.min(n - a)).rev() {
                let c = e[a..a + h].join(" ");
                if self.clips.contains_key(&c) && 1 + r[a + h].0 < l.0 {
                    l = (1 + r[a + h].0, Some(c), a + h);
                }
            }
            r[a] = l;
        }
        let (mut o, mut a) = (vec![], 0);
        while a < n {
            o.extend(r[a].1.clone());
            a = r[a].2;
        }
        o
    }

    fn pick(&mut self, k: &str, not: &[&str]) -> Clip {
        let all = &self.clips[k];
        let mut v: Vec<&(String, Clip)> = all.iter().filter(|c| !not.contains(&c.0.as_str())).collect();
        if v.is_empty() {
            v = all.iter().collect();
        }
        if v.len() == 1 {
            return v[0].1;
        }
        let mut n = (one(&mut self.seed) * v.len() as f64) as usize % v.len();
        if self.last.get(k) == Some(&n) {
            n = (n + 1) % v.len();
        }
        self.last.insert(k.into(), n);
        v[n].1
    }

    fn plan(&mut self, tokens: &[&str], not: &[&str]) -> (Vec<Part>, f64) {
        let dist = |s: &str| s.starts_with('d') && s[1..].starts_with(|c: char| c.is_ascii_digit());
        let side = |s: &str| s.starts_with("left") || s.starts_with("right") || s.starts_with("into");
        let (mut list, mut n, mut before) = (vec![], 0.0, None::<String>);
        for k in self.phrases(tokens) {
            let clip = self.pick(&k, not);
            n += match &before {
                None => 0.0,
                Some(b) if b == "into" || b == "and" => -0.015,
                Some(_) if dist(&k) => 0.07,
                Some(b) if side(&k) => if dist(b) { 0.05 } else { 0.09 },
                Some(_) => 0.015,
            };
            list.push(Part { clip, t: n });
            n += clip.len;
            before = Some(k);
        }
        (list, n)
    }

    /// Seconds it takes to say; 0 if it cannot be said.
    pub fn estimate(&mut self, tokens: &[&str]) -> f64 {
        self.plan(tokens, &[]).1
    }

    /// Queues speech; times are on the mixer's clock.
    pub fn say(&mut self, now: f64, tokens: &[&str], how: How, out: &mut Vec<Msg>) -> Option<Said> {
        let (list, len) = self.plan(tokens, how.not);
        if list.is_empty() {
            return None;
        }
        let rate = if how.urgent { 1.05 } else { 1.0 };
        let wait = if how.wait > 0.0 { how.wait } else { 2.2 };
        self.queue.retain(|q| q.end > now);
        let mut c = (now + 0.015).max(if self.end > now { self.end + 0.11 } else { 0.0 });
        if how.urgent && c > now + 0.1 || c - now > wait {
            self.clear(now, out);
            c = now + 0.06;
        }
        for p in list {
            let start = c + p.t / rate;
            let shot = Shot {
                tape: if p.clip.crew { Tape::Crew } else { Tape::Voice },
                at: p.clip.at,
                len: p.clip.len,
                rate,
                gain: 1.0,
                start,
                low: 0.0,
                pan: 0.0,
                to: Bus::Ui,
            };
            out.push(Msg::Shot(shot));
            self.queue.push(Queued { shot, end: start + p.clip.len / rate });
        }
        self.end = c + len / rate;
        out.push(Msg::Duck(c, self.end));
        Some(Said { start: c - now, duration: len / rate })
    }

    pub fn clear(&mut self, now: f64, out: &mut Vec<Msg>) {
        if self.queue.iter().any(|q| q.end > now || q.shot.start > now) {
            out.push(Msg::Hush);
        }
        self.queue.clear();
        self.end = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn joins_words() {
        assert_eq!(words(&["hairpin", "left", "tightens", "to", "2", "155", "10"]), ["left", "hairpin", "tightens", "2", "d150"]);
    }
}
