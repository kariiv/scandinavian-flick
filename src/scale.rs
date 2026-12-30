//! Automatic resolution: draws the scene smaller for a while when the game runs under 60 pictures a second.

/// Never smaller than this part of the render scale.
const LEAST: f64 = 0.5;

/// Watches the time between pictures, second by second.
pub struct Auto {
    /// Part of the render scale to draw at now.
    pub k: f64,
    /// Milliseconds between pictures and of work on the processor, and pictures, in this second.
    sum: [f64; 2],
    n: u32,
    /// Slow seconds and quick seconds in a row.
    slow: u32,
    quick: u32,
    /// Seconds to pass over, as the last change still shows in them.
    skip: u32,
    /// Quick seconds wanted before going larger. Grows when that turns out too much.
    wait: u32,
    /// The scale and time per picture before going smaller, until it is known whether that helped,
    /// and whether it was tried a second time.
    tried: Option<(f64, f64, bool)>,
    /// Seconds without going smaller, as it did not help.
    rest: u32,
    /// Seconds since going larger, and the scale before that.
    since: u32,
    back: Option<f64>,
    /// Very slow pictures in a row, and whether they count.
    long: u32,
    weak: bool,
}
impl Default for Auto {
    fn default() -> Auto {
        let (slow, quick, n, rest) = (0, 0, 0, 0);
        Auto { k: 1.0, sum: [0.0; 2], n, slow, quick, skip: 1, wait: 4, tried: None, rest, since: 9, back: None, long: 0, weak: false }
    }
}
impl Auto {
    /// For a weak graphics card: starts small and goes larger if there is time for it.
    pub fn small() -> Auto {
        Auto { k: LEAST, weak: true, ..Auto::default() }
    }
    fn to(&mut self, k: f64) -> bool {
        (self.k, self.skip) = (k, 1);
        true
    }
    /// One more picture: milliseconds since the last one and of work on the processor.
    /// True when the scale has changed.
    pub fn add(&mut self, ms: f64, work: f64) -> bool {
        // A stop, not a slow picture; unless a weak card makes them all like that.
        self.long = if ms > 250.0 { self.long + 1 } else { 0 };
        if ms > 250.0 && !(self.weak && self.long >= 4) {
            self.pause();
            return false;
        }
        self.sum = [self.sum[0] + ms, self.sum[1] + work];
        self.n += 1;
        if self.sum[0] < 1000.0 || self.n < 8 {
            return false;
        }
        let [mean, work] = self.sum.map(|x| x / self.n as f64);
        self.pause();
        self.since += 1;
        self.rest = self.rest.saturating_sub(1);
        if self.skip > 0 {
            self.skip -= 1;
            return false;
        }
        if let Some((k, was, twice)) = self.tried.take() {
            if mean > was * 0.97 {
                if was > 25.0 && !twice && self.k > LEAST {
                    self.tried = Some((k, was, true));
                    return self.to((self.k * 0.7).max(LEAST));
                }
                // Fewer pixels do not help here.
                (self.k, self.rest, self.slow) = (k, 60, 0);
                return true;
            }
        }
        if self.back.is_some() && self.since >= 6 {
            (self.back, self.wait) = (None, 4);
        }
        // Only when it is not the processor that is slow.
        if mean > 18.2 && work < mean * 0.7 {
            self.quick = 0;
            if let Some(k) = self.back.take() {
                self.slow = 0;
                self.wait = (self.wait * 2).min(240);
                return self.to(k);
            }
            if self.rest > 0 {
                return false;
            }
            self.slow += 1;
            if self.slow < 2 || self.k <= LEAST {
                return false;
            }
            self.slow = 0;
            self.tried = Some((self.k, mean, false));
            return self.to((self.k * (15.5 / mean).sqrt().clamp(0.7, 0.95)).clamp(LEAST, 1.0));
        }
        self.slow = 0;
        if self.k >= 1.0 || mean > 18.2 {
            self.quick = 0;
            return false;
        }
        self.quick += 1;
        if self.quick < if mean < 11.0 { 3 } else { self.wait } {
            return false;
        }
        (self.quick, self.since, self.back) = (0, 0, Some(self.k));
        self.to((self.k * if self.wait > 4 { 1.1 } else { 1.25 }).min(1.0))
    }
    /// Starts this second again, as nothing was drawn.
    pub fn pause(&mut self) {
        (self.sum, self.n) = ([0.0; 2], 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The browser game's own code gives these changes for the same times.
    #[test]
    fn like_the_original() {
        let want = [
            (132, 0.8209), (437, 1.0), (525, 0.8209), (1074, 0.903), (1423, 0.9933), (1933, 1.0),
            (4556, 0.7), (4685, 0.5673), (4985, 0.7091), (5069, 0.5673), (5609, 0.624), (5713, 0.5673),
            (7586, 0.5), (7670, 0.5673), (9075, 0.624), (9467, 0.6864), (9989, 0.858), (10309, 1.0),
            (10409, 0.858), (10985, 0.9438), (11095, 0.858), (12183, 0.9438), (12293, 0.858), (14892, 0.9438),
            (15336, 1.0),
        ];
        let mut a = Auto::default();
        let (mut n, mut got) = (0, vec![]);
        // Seconds; milliseconds that shrink with the picture, that do not, and of the processor.
        for [s, px, fix, cpu] in [
            [20.0, 20.0, 3.0, 2.0],
            [40.0, 9.0, 3.0, 2.0],
            [30.0, 40.0, 4.0, 2.0],
            [30.0, 2.0, 20.0, 15.0],
            [30.0, 1.0, 24.0, 2.0],
            [60.0, 16.0, 4.0, 2.0],
            [60.0, 12.0, 3.0, 2.0],
        ] {
            let mut t = 0.0;
            while t < s * 1000.0 {
                let ms = f64::max(px * a.k * a.k + fix, 8.0);
                t += ms;
                n += 1;
                if a.add(ms, cpu) {
                    got.push((n, (a.k * 1e4).round() / 1e4));
                }
            }
        }
        assert_eq!(got, want);
    }

    /// Slow because of the processor, or stopped: fewer pixels would not help.
    #[test]
    fn helps_the_very_slow() {
        let mut a = Auto { k: 1.0, ..Auto::small() };
        assert!(!a.add(3000.0, 5.0) && a.k == 1.0, "one stop");
        assert!((0..40).any(|_| a.add(600.0, 20.0)) && a.k < 1.0);
    }

    #[test]
    fn leaves_alone() {
        let mut a = Auto::default();
        assert!(!(0..2000).any(|_| a.add(25.0, 20.0)));
        assert!(!(0..200).any(|_| a.add(400.0, 1.0)));
        assert_eq!(a.k, 1.0);
    }
}
