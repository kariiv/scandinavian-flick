//! Pace notes, read off the road's curvature and height.
use super::{box_blur, Feat, FeatKind, Stage};
use crate::jsmath::round;

#[derive(Clone, Debug)]
pub struct Corner {
    pub a: usize,
    pub b: usize,
    /// Station of the tightest point.
    pub mi: usize,
    pub grade: u8,
    pub sev: &'static str,
    pub right: bool,
    pub mods: Vec<&'static str>,
    pub deg: f64,
    pub radius: f64,
    pub dont_cut: bool,
}

#[derive(Clone, Debug)]
pub struct Note {
    pub s: f64,
    pub end: f64,
    pub tokens: Vec<&'static str>,
    pub corner: Option<Corner>,
    pub event: Option<&'static str>,
}

const GRADES: [(u8, f64); 6] = [(1, 23.5), (2, 37.0), (3, 57.0), (4, 88.0), (5, 135.0), (6, 260.0)];
const NAMES: [&str; 7] = ["", "1", "2", "3", "4", "5", "6"];
const DISTANCES: [(f64, &str); 16] = [
    (30.0, "30"), (40.0, "40"), (50.0, "50"), (60.0, "60"), (70.0, "70"), (80.0, "80"),
    (90.0, "90"), (100.0, "100"), (120.0, "120"), (150.0, "150"), (180.0, "180"),
    (200.0, "200"), (250.0, "250"), (300.0, "300"), (400.0, "400"), (500.0, "500"),
];

struct Entry {
    s: f64,
    e: f64,
    corner: Option<Corner>,
    ev: Option<&'static str>,
}

pub fn build(st: &Stage) -> Vec<Note> {
    let (t, i, n) = (st.n, st.start_s, st.finish_s);
    let r = box_blur(&box_blur(&st.k, 3), 3);
    let k = |a: usize| r[a] as f64;
    let mut list: Vec<Entry> = Vec::new();
    let mut a = i;
    while a < n {
        if k(a).abs() < 1.0 / 300.0 {
            a += 1;
            continue;
        }
        let u = if k(a) > 0.0 { 1.0 } else { -1.0 };
        let p = a;
        let (mut g, mut m, mut d) = (0.0, 0.0, a);
        while a < (t - 1).min(n + 30) && k(a) * u > 1.0 / 300.0 {
            g += k(a).abs();
            if k(a).abs() > m {
                m = k(a).abs();
                d = a;
            }
            a += 1;
        }
        if g < 0.075 {
            // A stretch that never cleared the threshold must still advance.
            continue;
        }
        let Some(v) = GRADES.iter().find(|x| 1.0 / m < x.1).map(|x| x.0) else { continue };
        let x = g * 57.3;
        let y = (a - p) as f64;
        let mut sev = NAMES[v as usize];
        if v <= 1 && x > 125.0 {
            sev = "hairpin";
        } else if v <= 2 && x > 72.0 && y < 48.0 {
            sev = "square";
        }
        let mean = |from: f64, to: f64| {
            let (mut sum, mut c) = (0.0, 0.0);
            let mut q = round(from);
            while q < to {
                sum += k(q as usize).abs();
                c += 1.0;
                q += 1.0;
            }
            sum / c
        };
        let mut mods = Vec::new();
        if sev != "hairpin" && sev != "square" {
            let pf = p as f64;
            let first = mean(pf + y * 0.15, pf + y * 0.4);
            let last = mean(pf + y * 0.6, pf + y * 0.85);
            if y > 55.0 && x > 48.0 - v as f64 * 3.0 {
                mods.push("long");
            }
            if v > 1 && last > first * 1.5 && d as f64 > pf + y * 0.55 && y > 34.0 {
                mods.push("tightens");
            } else if first > last * 1.6 && (d as f64) < pf + y * 0.42 && y > 34.0 && mods.is_empty() {
                mods.push("opens");
            }
        }
        list.push(Entry {
            s: p as f64,
            e: a as f64,
            ev: None,
            corner: Some(Corner {
                a: p, b: a, mi: d, grade: v, sev, right: u > 0.0, mods, deg: x, radius: 1.0 / m, dont_cut: false,
            }),
        });
    }

    let y64: Vec<f64> = st.y.iter().map(|v| *v as f64).collect();
    let l = box_blur(&box_blur(&y64, 3), 3);
    let curve = |u: usize| (l[u + 7] - 2.0 * l[u] + l[u - 7]) / 49.0;
    let mut events: Vec<(f64, &'static str)> = Vec::new();
    let mut u = i + 40;
    while u < n - 30 {
        let p = curve(u);
        if p < -1.0 / 120.0 {
            let (mut g, mut m) = (u, p);
            while g < n && curve(g) < -1.0 / 170.0 {
                let d = curve(g);
                if d < m {
                    m = d;
                    u = g;
                }
                g += 1;
            }
            events.push((u as f64, "overcrest"));
            u = g + 25;
        }
        u += 1;
    }
    for f in &st.feats {
        let Feat { i: at, kind } = *f;
        if at <= i + 20 || at >= n - 10 {
            continue;
        }
        let at = at as f64;
        match kind {
            FeatKind::Jump => match events.iter_mut().find(|g| (g.0 - at).abs() < 30.0) {
                Some(p) => p.1 = "jump",
                None => events.push((at, "jump")),
            },
            FeatKind::Water => events.push((at, "water")),
            FeatKind::Ice => events.push((at - 24.0, "ice")),
            FeatKind::Asphalt => {
                events.push((at - 95.0, "asphalt"));
                events.push((at + 95.0, "loosegravel"));
            }
        }
    }
    list.extend(events.into_iter().map(|(s, t)| Entry { s, e: s, corner: None, ev: Some(t) }));
    list.sort_by(|a, b| a.s.total_cmp(&b.s));

    let mut out = Vec::new();
    let mut u = 0;
    while u < list.len() {
        let mut g: Vec<&'static str> = Vec::new();
        let (s, end, ev) = (list[u].s, list[u].e, list[u].ev);
        let mut corner = list[u].corner.take();
        if let Some(x) = &mut corner {
            if x.grade <= 1 && x.sev != "hairpin" && x.deg > 60.0 {
                g.push("caution");
            }
            g.push(if x.right { "right" } else { "left" });
            g.push(x.sev);
            g.extend(&x.mods);
            if let Some(b) = list.get(u + 1) {
                if let Some(t) = b.ev {
                    if b.s < x.b as f64 - 3.0 && t != "loosegravel" {
                        g.push(t);
                        list.remove(u + 1);
                    }
                }
            }
            x.dont_cut = x.grade <= 4 && x.deg > 32.0 && (x.a as f64 * 7.3).floor() % 3.0 == 0.0;
            if x.dont_cut {
                g.push("dontcut");
            }
        } else {
            g.push(ev.unwrap());
        }
        if let Some(d) = list.get(u + 1) {
            let v = d.s - end;
            if v < 22.0 {
                g.push("into");
            } else if v >= 27.0 {
                let mut x = DISTANCES[0];
                for b in DISTANCES {
                    if (b.0 - v).abs() < (x.0 - v).abs() {
                        x = b;
                    }
                }
                g.push(x.1);
            }
        } else {
            g.push("finish");
        }
        out.push(Note { s, end, tokens: g, corner, event: ev });
        u += 1;
    }
    out
}
