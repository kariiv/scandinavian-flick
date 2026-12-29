//! Reads the words of a pace note into what its card shows.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Corner,
    Hairpin,
    Square,
    /// One of the drawings below.
    Sign(&'static str),
}
#[derive(Clone, Debug)]
pub struct Card {
    pub kind: Kind,
    pub left: bool,
    pub sev: Option<u8>,
    /// What it tightens or opens to.
    pub to: Option<u8>,
    pub mods: Vec<String>,
    pub features: Vec<&'static str>,
    /// Joined to the next note.
    pub link: bool,
    pub name: String,
    pub words: Vec<String>,
    pub text: String,
}

/// Drawing and words of what is on the road.
fn feature(w: &str) -> Option<(&'static str, &'static str)> {
    Some(match w {
        "jump" => ("jump", "jump"),
        "bigjump" => ("jump", "big jump"),
        "jumpmaybe" => ("jump", "jump, maybe"),
        "water" => ("water", "water"),
        "watersplash" => ("water", "water splash"),
        "bridge" => ("bridge", "bridge"),
        "narrows" => ("narrows", "narrows"),
        "gate" => ("narrows", "through gate"),
        "caution" => ("caution", "caution"),
        "doublecaution" => ("caution2", "double caution"),
        "triplecaution" => ("caution2", "triple caution"),
        "crest" => ("crest", "crest"),
        "overcrest" => ("crest", "over crest"),
        "flatovercrest" => ("crest", "flat over crest"),
        "finish" => ("finish", "finish"),
        "overfinish" => ("finish", "over finish"),
        "ice" => ("ice", "ice"),
        "slippery" => ("ice", "slippery"),
        "bumps" => ("bumps", "bumps"),
        "ruts" => ("bumps", "ruts"),
        "dip" => ("dip", "dip"),
        "keepleft" => ("keepleft", "keep left"),
        "keepright" => ("keepright", "keep right"),
        "keepmiddle" => ("straight", "keep middle"),
        _ => return None,
    })
}
fn spoken(w: &str) -> &str {
    match w {
        "dontcut" => "don't cut",
        "verylong" => "very long",
        "loosegravel" => "loose gravel",
        "asphalt" => "tarmac",
        "snow" => "deep snow",
        "rocks" => "rocks inside",
        "logs" => "logs inside",
        "trees" => "trees outside",
        "flat" => "flat out",
        w => w,
    }
}

pub fn read(tokens: &[&str]) -> Card {
    let mut c = Card {
        kind: Kind::Sign("straight"),
        left: false,
        sev: None,
        to: None,
        mods: vec![],
        features: vec![],
        link: false,
        name: String::new(),
        words: vec![],
        text: String::new(),
    };
    let (mut kind, mut dir, mut gap, mut link, mut rest) = (None, None, None, "", None);
    let mut said: Vec<&str> = vec![];
    for (i, w) in tokens.iter().enumerate() {
        let n = w.strip_prefix('d').unwrap_or(w).parse::<u32>().ok();
        let before = if i > 0 { tokens[i - 1] } else { "" };
        match *w {
            "left" | "right" => {
                dir = dir.or(Some(*w));
                kind = kind.or(Some(Kind::Corner));
            }
            "hairpin" => kind = Some(Kind::Hairpin),
            "square" => kind = Some(Kind::Square),
            "into" | "and" => {
                if kind.is_none() && c.mods.is_empty() && c.features.is_empty() {
                    continue;
                }
                link = w;
                if tokens[i + 1..].iter().any(|h| matches!(*h, "left" | "right")) {
                    rest = Some(read(&tokens[i + 1..]).text);
                    break;
                }
            }
            "over" | "to" | "" => {}
            w if w.len() == 1 && n.is_some_and(|n| (1..=6).contains(&n)) => {
                let n = n.map(|n| n as u8);
                if matches!(before, "tightens" | "opens") {
                    c.to = n;
                } else if c.sev.is_none() {
                    c.sev = n;
                    kind = kind.or(Some(Kind::Corner));
                }
            }
            _ if n.is_some() => gap = n,
            w => match feature(w) {
                Some((f, words)) => {
                    c.features.push(f);
                    said.push(words);
                }
                None => c.mods.push(w.into()),
            },
        }
    }
    if dir.is_none() && kind == Some(Kind::Corner) {
        kind = None;
    }
    let mods: Vec<String> = c
        .mods
        .iter()
        .map(|m| match (c.to, m.as_str()) {
            (Some(t), "tightens" | "opens") => format!("{m} to {t}"),
            _ => spoken(m).into(),
        })
        .collect();
    let side = dir.unwrap_or("");
    c.left = side == "left";
    match kind {
        Some(k) => {
            c.name = match k {
                Kind::Corner => format!("{side} {}", c.sev.map_or(String::new(), |s| s.to_string())),
                Kind::Hairpin => format!("hairpin {side}"),
                _ => format!("square {side}"),
            }
            .trim()
            .into();
            c.kind = k;
        }
        None => {
            let plain = c.mods.iter().all(|m| m == "flat" || m == "straight");
            if !c.features.is_empty() {
                c.kind = Kind::Sign(c.features.remove(0));
            } else if !c.mods.is_empty() && !plain {
                c.kind = Kind::Sign("text");
            }
            if c.kind != Kind::Sign("text") {
                c.name = if !said.is_empty() {
                    said.remove(0).into()
                } else if !mods.is_empty() {
                    String::new()
                } else {
                    gap.map_or("straight".into(), |g| format!("{g} m"))
                };
            }
        }
    }
    let first = std::iter::once(c.name.as_str()).chain(mods.iter().map(|m| m.as_str()));
    let first = first.filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let all: Vec<&str> = std::iter::once(first.as_str()).chain(said.iter().copied()).filter(|w| !w.is_empty()).collect();
    c.text = all.join(", ");
    match (rest, link) {
        (Some(n), l) => c.text += &format!(" {l} {n}"),
        (None, "") => {}
        (None, l) => c.text += &format!(", {l}"),
    }
    c.link = !link.is_empty();
    c.words = mods.into_iter().chain(said.iter().map(|s| s.to_string())).collect();
    c
}

type Pt = [f64; 2];
fn path(p: &[Pt]) -> String {
    p.iter().map(|p| format!("{:.1} {:.1}", p[0], p[1])).collect::<Vec<_>>().join("L")
}

/// The road through a corner and where it points at the end.
fn bend(deg: f64, radius: f64, tightens: bool, opens: bool, long: bool) -> (Vec<Pt>, f64) {
    let (a, l) = if deg >= 180.0 { (34.0, 26.0) } else { (30.0, 30.0) };
    let o = deg.to_radians();
    let (mut h, mut c, mut f) = (0.0, -a, 0.0f64);
    let mut p = vec![[0.0, 0.0], [h, c]];
    if radius == 0.0 {
        p.push([38.0, c]);
        return (p, std::f64::consts::FRAC_PI_2);
    }
    for i in 0..28 {
        let g = (i as f64 + 0.5) / 28.0;
        let mut m = radius * if long { 1.5 } else { 1.0 };
        if tightens {
            m *= 1.75 - 1.35 * g;
        }
        if opens {
            m *= 0.4 + 1.35 * g;
        }
        f += o / 28.0;
        let d = m * o / 28.0;
        h += (f - o / 56.0).sin() * d;
        c -= (f - o / 56.0).cos() * d;
        p.push([h, c]);
    }
    p.push([h + f.sin() * l, c - f.cos() * l]);
    (p, f)
}

/// An arrow along a road, fitted into a square of 100.
fn arrow(road: &[Pt], end: f64, left: bool) -> String {
    let (w, pad) = (13.0, 5.0);
    let t = if left { -end } else { end };
    let mut f: Vec<Pt> = road.iter().map(|p| [if left { -p[0] } else { p[0] }, p[1]]).collect();
    let (l, h, c) = (w * 2.05, w * 1.5, pad + w / 2.0);
    let head = |f: &[Pt]| {
        let [v, x] = f[f.len() - 1];
        [
            [v + t.sin() * l, x - t.cos() * l],
            [v + t.cos() * h, x + t.sin() * h],
            [v - t.cos() * h, x - t.sin() * h],
        ]
    };
    for d in 0..3 {
        let p = head(&f);
        let all = || f.iter().chain(&p);
        let lo = |i: usize| all().map(|p| p[i]).fold(f64::MAX, f64::min);
        let hi = |i: usize| all().map(|p| p[i]).fold(f64::MIN, f64::max);
        let (x0, x1, y0, y1) = (lo(0), hi(0), lo(1), hi(1));
        let room = 100.0 - 2.0 * c;
        let u = if d == 2 { 1.0 } else { f64::min(room / (x1 - x0), room / (y1 - y0)) };
        f = f.iter().map(|p| [50.0 + (p[0] - (x0 + x1) / 2.0) * u, 50.0 + (p[1] - (y0 + y1) / 2.0) * u]).collect();
    }
    format!(
        r#"<path d="M{}" fill="none" stroke="currentColor" stroke-width="{w}" stroke-linejoin="round"/><path d="M{}Z" fill="currentColor"/>"#,
        path(&f),
        path(&head(&f))
    )
}

fn line(d: &str, w: f64) -> String {
    format!(r#"<path d="{d}" fill="none" stroke="currentColor" stroke-width="{w}"/>"#)
}
fn solid(d: &str) -> String {
    format!(r#"<path d="{d}" fill="currentColor"/>"#)
}

/// A drawing in a square of 100.
pub fn sign(s: &str) -> String {
    match s {
        "crest" => line("M6 74C28 74 34 44 50 44S72 74 94 74", 11.) + &solid("M50 8l15 19H56v9H44v-9H35z"),
        "jump" => {
            line("M4 88C22 88 28 62 42 54", 11.)
                + &line("M64 88h32", 11.)
                + &line("M36 36C46 16 66 16 76 40", 10.)
                + &solid("M82 64L62 42l30-9z")
        }
        "water" => {
            line("M8 44q10.5-13 21 0t21 0 21 0 21 0", 9.)
                + &line("M8 64q10.5-13 21 0t21 0 21 0 21 0", 9.)
                + &line("M8 84q10.5-13 21 0t21 0 21 0 21 0", 9.)
                + &solid("M50 6c8 10 11 14 11 19a11 11 0 0 1-22 0c0-5 3-9 11-19z")
        }
        "bridge" => {
            line("M20 8q14 12 14 26v32q0 14-14 26", 9.)
                + &line("M80 8q-14 12-14 26v32q0 14 14 26", 9.)
                + &line("M50 92V34", 9.)
                + &solid("M50 12l14 24H36z")
        }
        "narrows" => {
            line("M16 94V66L36 42V8", 10.) + &line("M84 94V66L64 42V8", 10.) + &solid("M8 40l16-2-5 15zM92 40l-16-2 5 15z")
        }
        "caution" => solid("M41 8h18l-4 54H45z") + r#"<circle cx="50" cy="82" r="10" fill="currentColor"/>"#,
        "caution2" => {
            solid("M22 8h18l-4 54H26zM60 8h18l-4 54H64z")
                + r#"<circle cx="31" cy="82" r="10" fill="currentColor"/><circle cx="69" cy="82" r="10" fill="currentColor"/>"#
        }
        "ice" => {
            line("M50 8v84M13.6 29l72.8 42M86.4 29L13.6 71", 7.)
                + &line("M38 14l12 11 12-11M38 86l12-11 12 11M17 45l15-5-3-16M83 55l-15 5 3 16M83 45l-15-5 3-16M17 55l15 5-3 16", 6.)
        }
        "finish" => {
            solid("M16 6h9v88h-9z") + &line("M25 10h60v42H25z", 5.) + &solid("M25 10h20v21H25zM65 10h20v21H65zM45 31h20v21H45z")
        }
        "dontcut" => line("M22 92C22 52 42 34 84 30", 9.) + &line("M58 62l26 26M84 62L58 88", 9.),
        "dip" => line("M6 30C26 30 32 62 50 62S74 30 94 30", 11.) + &solid("M50 96L35 77h9V72h12v5h9z"),
        "keepleft" => line("M66 94V72L34 50V36", 13.) + &solid("M34 8l19 29H15z") + &line("M88 94V8", 7.),
        "keepright" => line("M34 94V72L66 50V36", 13.) + &solid("M66 8l19 29H47z") + &line("M12 94V8", 7.),
        "bumps" => line("M6 66q11-26 22 0t22 0 22 0 22 0", 11.),
        "uturn" => line("M30 92V40a20 20 0 0 1 40 0V60", 13.) + &solid("M70 90L50 58h40z"),
        _ => line("M50 94V34", 13.) + &solid("M50 8l19 27H31z"),
    }
}

impl Card {
    /// The large drawing of the card, in a square of 100.
    pub fn drawing(&self) -> String {
        let (deg, radius) = match (self.kind, self.sev) {
            (Kind::Sign(s), _) => return sign(s),
            (Kind::Hairpin, _) => (180.0, 17.0),
            (Kind::Square, _) => (90.0, 0.0),
            (_, Some(6)) => (20.0, 150.0),
            (_, Some(5)) => (36.0, 92.0),
            (_, Some(3)) => (76.0, 38.0),
            (_, Some(2)) => (98.0, 25.0),
            (_, Some(1)) => (124.0, 17.0),
            _ => (55.0, 58.0),
        };
        let has = |m: &str| self.mods.iter().any(|x| x == m);
        let (p, end) = bend(deg, radius, has("tightens"), has("opens"), has("long") || has("verylong"));
        arrow(&p, end, self.left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cards() {
        let c = read(&["left", "4", "tightens", "3", "dontcut", "into", "right", "2"]);
        assert_eq!((c.kind, c.left, c.sev, c.to, c.link), (Kind::Corner, true, Some(4), Some(3), true));
        assert_eq!(c.text, "left 4 tightens to 3 don't cut into right 2");
        assert_eq!(read(&["100"]).text, "100 m");
        assert_eq!(read(&["overcrest", "caution"]).text, "over crest, caution");
        let c = read(&["hairpin", "right", "narrows"]);
        assert_eq!((c.kind, c.text.as_str()), (Kind::Hairpin, "hairpin right, narrows"));
    }
}
