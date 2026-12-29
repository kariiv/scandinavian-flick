//! Where the sun stands: from the place of a stage, the date of its rally and the clock.
use crate::store::Plan;

/// Where a stage is and when it is driven.
struct Spot {
    lat: f64,
    /// East.
    lon: f64,
    /// Hours the clocks are ahead of Greenwich.
    zone: f64,
    /// Month and day of the rally.
    date: (u32, u32),
}
fn spot(course: &str) -> Spot {
    let s = |lat, lon, zone, date| Spot { lat, lon, zone, date };
    match course {
        "ouninpohja" => s(61.75, 24.99, 3.0, (8, 1)),
        "lankamaa" => s(62.44, 26.18, 3.0, (8, 1)),
        "vargasen" => s(60.02, 13.32, 1.0, (2, 14)),
        "ransby" => s(60.03, 13.20, 1.0, (2, 14)),
        "turini" => s(43.96, 7.39, 1.0, (1, 24)),
        "braus" => s(43.87, 7.41, 1.0, (1, 24)),
        "prangli" => s(58.14, 26.77, 3.0, (7, 18)),
        "nouni" => s(58.12, 26.50, 3.0, (7, 18)),
        "postitee" => s(58.16, 26.87, 3.0, (7, 18)),
        "kintsli" => s(58.12, 26.49, 3.0, (7, 18)),
        "polgaste" => s(57.99, 26.90, 3.0, (7, 18)),
        "tabernas" => s(37.03, -2.41, 2.0, (10, 10)),
        "rambla" => s(37.06, -2.37, 2.0, (10, 10)),
        // The made-up ones: somewhere in Finland, and in the Alps.
        "snow" => s(45.8, 10.0, 1.0, (2, 5)),
        _ => s(62.0, 25.5, 3.0, (8, 1)),
    }
}

/// Height above the horizon and direction from north by east, degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    pub el: f64,
    pub az: f64,
}
fn stand(s: &Spot, minutes: f64) -> Sun {
    let (m, d) = s.date;
    let day = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][m as usize - 1] + d;
    let utc = minutes / 60.0 - s.zone;
    // Days since noon of the first of January 2000, for the year 2026.
    let n = 9496.5 + (day - 1) as f64 + utc / 24.0;
    let mean = (280.460 + 0.9856474 * n).to_radians();
    let g = (357.528 + 0.9856003 * n).to_radians();
    let along = mean + (1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
    let tilt = 23.437f64.to_radians();
    let right = (tilt.cos() * along.sin()).atan2(along.cos());
    let dec = (tilt.sin() * along.sin()).asin();
    let stars = (280.46062 + 360.98564737 * n + s.lon).to_radians();
    let hour = stars - right;
    let lat = s.lat.to_radians();
    let el = (lat.sin() * dec.sin() + lat.cos() * dec.cos() * hour.cos()).asin();
    let az = (-hour.sin()).atan2(dec.tan() * lat.cos() - lat.sin() * hour.cos());
    // The air lifts it a little near the horizon.
    let e = el.to_degrees();
    let lift = if e > -1.0 { 0.0167 / (e + 7.31 / (e + 4.4)).to_radians().tan() } else { 0.0 };
    Sun { el: e + lift, az: az.to_degrees().rem_euclid(360.0) }
}
/// The sun over a stage at so many minutes after midnight.
pub fn over(course: &str, minutes: u32) -> Sun {
    stand(&spot(course), minutes as f64)
}
/// When it rises and sets, if it does.
pub fn times(course: &str) -> Option<[u32; 2]> {
    let up = |m: u32| over(course, m).el > -0.3;
    let rise = (1..1440).find(|m| up(*m) && !up(m - 1))?;
    let set = (1..1440).rev().find(|m| !up(*m) && up(m - 1))?;
    Some([rise, set])
}

impl Sun {
    /// Lamps are needed.
    pub fn low(&self) -> bool {
        self.el < 1.0
    }
    /// Really dark.
    pub fn dark(&self) -> bool {
        self.el < -4.0
    }
    fn way(&self) -> &'static str {
        const WAYS: [&str; 8] = ["north", "northeast", "east", "southeast", "south", "southwest", "west", "northwest"];
        WAYS[((self.az + 22.5) / 45.0) as usize % 8]
    }
}

/// The weather in a word. It says nothing of the hour, which is chosen by itself.
pub fn weather(light: &str) -> &'static str {
    match light {
        "mist" => "Mist",
        "rain" => "Rain",
        "night" => "Snowfall",
        "cloudy" => "Cloudy",
        _ => "Clear",
    }
}
/// The part of the day.
fn part(course: &str, minutes: u32) -> &'static str {
    let s = over(course, minutes);
    let am = s.az < 180.0;
    match s.el {
        e if e < -6.0 => "Night",
        e if e < -0.5 => if am { "Dawn" } else { "Dusk" },
        _ if (660..840).contains(&minutes) => "Midday",
        _ => if am { "Morning" } else if minutes >= 990 { "Evening" } else { "Afternoon" },
    }
}
/// What the player reads about the hour chosen.
pub fn about(course: &str, minutes: u32) -> String {
    let s = over(course, minutes);
    let clock = |m: u32| format!("{}:{:02}", m / 60, m % 60);
    let stands = if s.el > 0.5 {
        format!("The sun stands {:.0}° high in the {}.", s.el, s.way())
    } else if s.el > -0.6 {
        format!("The sun is on the horizon in the {}.", s.way())
    } else if s.dark() {
        "It is dark, with a full moon.".into()
    } else {
        "The sun is below the horizon.".into()
    };
    let day = times(course).map_or(String::new(), |[a, b]| format!(" It rises at {} and sets at {}.", clock(a), clock(b)));
    format!("{}. {stands}{day}", part(course, minutes))
}

/// All that the light on a stage comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Daylight {
    pub weather: String,
    pub sun: Sun,
    /// For the clouds.
    pub seed: u32,
}
impl Plan {
    pub fn sun(&self) -> Sun {
        over(&self.stage, self.hour())
    }
    pub fn daylight(&self) -> Daylight {
        // On these roads the clear sky of the afternoon is a warmer one.
        let warm = self.light == "clear" && self.place().conditions.contains_key("evening") && self.hour() >= 720;
        let light = if warm { "evening" } else { &self.light };
        let seed = self.stage.bytes().chain(light.bytes()).fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        Daylight { weather: light.into(), sun: self.sun(), seed: seed.wrapping_add(self.hour() / 30) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sun() {
        // At noon by the sun it is in the south, as high as the season says; the days have their known lengths.
        for (course, lat, dec, long) in
            [("ouninpohja", 61.75, 18.0, 17.0), ("vargasen", 60.02, -13.0, 9.3), ("turini", 43.96, -19.2, 9.6), ("prangli", 58.14, 21.0, 17.3)]
        {
            let top = (0..1440).max_by(|a, b| over(course, *a).el.total_cmp(&over(course, *b).el)).unwrap();
            let s = over(course, top);
            assert!((s.az - 180.0).abs() < 1.0 && (s.el - (90.0 - lat + dec)).abs() < 0.4, "{course}: {s:?}");
            let [a, b] = times(course).unwrap();
            println!("{course}: up {}:{:02}, highest {}:{:02} at {:.1}, down {}:{:02}", a / 60, a % 60, top / 60, top % 60, s.el, b / 60, b % 60);
            assert!(((b - a) as f64 / 60.0 - long).abs() < 0.35);
            assert!(over(course, a + 5).az < 180.0 && over(course, b - 5).az > 180.0);
        }
        // What the legs of all rallies say about the light is true.
        for e in crate::rally::EVENTS.iter() {
            for l in e.legs() {
                let s = over(&l.course, l.clock);
                println!("{} {} {}:{:02}: {:.1} high, {:.0}: {}", e.id, l.course, l.clock / 60, l.clock % 60, s.el, s.az, weather(&l.light));
                assert_eq!(l.light == "night", s.dark(), "{} at {}", l.course, l.clock);
            }
        }
    }
}
