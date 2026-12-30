//! Achievements, just for fun. They change nothing about the drive and are the same on every road.
//!
//! For a new one, add a line to `ALL`; if it needs to know something new, add that to `Facts`.
use crate::stage::Stage;
use std::ops::Range;

pub struct Feat {
    /// Kept in the player's file, so it must stay the same.
    pub id: &'static str,
    pub name: &'static str,
    /// How to get it.
    pub how: &'static str,
    /// Not told before it is earned.
    pub secret: bool,
    won: fn(&Facts) -> bool,
}

/// What the game has seen on this drive.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    /// Crossed the finish line. Doors and wheels are counted there.
    pub finished: bool,
    pub doors_off: usize,
    pub wheels_off: usize,
    /// The engine will never run again.
    pub dead: bool,
    pub flick: bool,
    /// A whole rally weekend without damage.
    pub spotless: bool,
    /// Pictures shown on the way, and the seconds they took.
    pub pictures: u32,
    pub seconds: f64,
}
impl Facts {
    pub fn picture(&mut self, seconds: f64) {
        // A computer that slept is not a slow one.
        (self.pictures, self.seconds) = (self.pictures + 1, self.seconds + seconds.min(1.0));
    }
    fn slides(&self) -> bool {
        self.seconds > 20.0 && (self.pictures as f64) < 5.0 * self.seconds
    }
}

pub const ALL: [Feat; 6] = [
    Feat { id: "flick", name: "Scandinavian Flick", how: "Swing away from a hairpin, then slide through it without touching anything.", secret: false, won: |f| f.flick },
    Feat { id: "doors", name: "Who Needs Doors?", how: "Finish a stage with at least one door missing.", secret: false, won: |f| f.finished && f.doors_off > 0 },
    Feat { id: "three", name: "Three Is Enough", how: "Finish a stage with a wheel missing.", secret: false, won: |f| f.finished && f.wheels_off > 0 },
    Feat { id: "dead", name: "We're Both Okay", how: "Wreck the car so badly that the engine never runs again.", secret: false, won: |f| f.dead },
    Feat { id: "spotless", name: "Not a Scratch", how: "Finish a whole rally weekend without any damage.", secret: false, won: |f| f.spotless },
    Feat { id: "slides", name: "Slideshow Champion", how: "Finish a stage at under 5 pictures a second. The co-driver had time for coffee.", secret: true, won: |f| f.finished && f.slides() },
];

/// Those that are earned now and were not `had` before.
pub fn earned<'a>(f: &'a Facts, had: impl Fn(&str) -> bool + 'a) -> impl Iterator<Item = &'static Feat> + 'a {
    ALL.iter().filter(move |x| (x.won)(f) && !had(x.id))
}

/// Watches for a swing away from a hairpin and a slide into it.
#[derive(Clone, Debug, Default)]
pub struct Swing {
    /// Hairpins: where to watch, the tightest point, and 1 for left or -1 for right.
    bends: Vec<(Range<f64>, f64, f64)>,
    now: Option<usize>,
    out: bool,
    slid: bool,
    spoiled: bool,
}
/// Radians between where the car points and where it goes: swung out, sliding in, straight again.
const OUT: f64 = 0.10;
const IN: f64 = 0.42;
const STRAIGHT: f64 = 0.26;

impl Swing {
    pub fn new(s: &Stage) -> Swing {
        let all = s.notes.iter().filter_map(|n| n.corner.as_ref()).filter(|c| c.sev == "hairpin");
        let bend = |c: &crate::stage::notes::Corner| (c.a as f64 - 50.0..c.b as f64 + 15.0, c.mi as f64, if c.right { -1.0 } else { 1.0 });
        Swing { bends: all.map(bend).collect(), ..Swing::default() }
    }
    /// Something was hit, or the car was put back: this hairpin does not count.
    pub fn spoil(&mut self) {
        self.spoiled = true;
    }
    /// The car is `s` metres along the road. `beta` is over 0 while it points to the left of where it goes.
    /// True at the end of a proper flick.
    pub fn add(&mut self, s: f64, beta: f64, speed: f64) -> bool {
        // The next hairpin may begin before this one is quite over.
        let here = match self.now {
            Some(i) if self.bends[i].0.contains(&s) => self.now,
            _ => self.bends.iter().position(|b| b.0.contains(&s) && s < b.1),
        };
        let mut won = false;
        if here != self.now {
            won = self.now.is_some_and(|i| self.slid && !self.spoiled && s >= self.bends[i].0.end && beta.abs() < STRAIGHT);
            (self.now, self.out, self.slid, self.spoiled) = (here, false, false, false);
        }
        if let (Some(i), true) = (here, speed > 6.0) {
            let (_, tip, side) = self.bends[i];
            let turned = beta * side;
            self.out |= turned < -OUT && s < tip;
            self.slid |= self.out && turned > IN;
            // That was a spin.
            self.spoiled |= beta.abs() > 1.75;
        }
        won
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(f: &Facts) -> Vec<&str> {
        earned(f, |_| false).map(|f| f.id).collect()
    }

    #[test]
    fn earned_once_and_only_for_the_deed() {
        let mut f = Facts::default();
        assert!(ids(&f).is_empty());
        // On the way nothing counts yet that is about the finish.
        (f.doors_off, f.wheels_off) = (1, 1);
        (0..100).for_each(|_| f.picture(0.3));
        assert!(ids(&f).is_empty());
        f.finished = true;
        assert_eq!(ids(&f), ["doors", "three", "slides"]);
        assert_eq!(earned(&f, |id| id != "three").map(|f| f.id).collect::<Vec<_>>(), ["three"]);
        // A quick computer that slept for an hour.
        let mut f = Facts { finished: true, ..Facts::default() };
        (0..3000).for_each(|_| f.picture(1.0 / 60.0));
        f.picture(3600.0);
        assert!(ids(&f).is_empty());
        let mut all: Vec<_> = ALL.iter().map(|f| f.id).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), ALL.len());
    }

    #[test]
    fn every_car_has_doors_to_lose() {
        for c in crate::data::CARS.iter() {
            let n = crate::vehicle::skin::SkinData::get(&c.id).parts.iter().filter(|p| p.0.starts_with("door_")).count();
            assert!(n >= 2, "{}: {n}", c.id);
        }
    }

    /// Goes through a left hairpin from 100 to 130 m with these angles before, in and after it.
    fn through(side: f64, [before, inside, after]: [f64; 3], hit: bool) -> bool {
        let mut w = Swing { bends: vec![(50.0..145.0, 115.0, side)], ..Swing::default() };
        let mut won = false;
        for s in 0..200 {
            let b = if s < 95 { before } else if s < 135 { inside } else { after };
            if hit && s == 120 {
                w.spoil();
            }
            won |= w.add(s as f64, b, 15.0);
        }
        won
    }

    #[test]
    fn a_flick_swings_out_first() {
        assert!(through(1.0, [-0.2, 0.6, 0.0], false));
        assert!(through(-1.0, [0.2, -0.6, 0.0], false));
        // Only a slide, too little of it, still sideways, the wrong way, a spin, a tree.
        for (a, hit) in [([0.0, 0.6, 0.0], false), ([-0.2, 0.3, 0.0], false), ([-0.2, 0.6, 0.6], false), ([0.2, -0.6, 0.0], false), ([-0.2, 2.5, 0.0], false), ([-0.2, 0.6, 0.0], true)] {
            assert!(!through(1.0, a, hit), "{a:?}");
        }
    }

    #[test]
    fn there_are_hairpins_to_flick() {
        let n: Vec<usize> = crate::rally::PLACES.keys().map(|k| Swing::new(&Stage::build(crate::stage::Course::of(k), false, false)).bends.len()).collect();
        println!("{:?}", crate::rally::PLACES.keys().zip(&n).collect::<Vec<_>>());
        assert!(n.iter().filter(|n| **n > 0).count() >= 3);
    }
}
