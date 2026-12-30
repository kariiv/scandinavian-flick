//! Two players at one computer: who drives with what, who starts when, and their times.
use crate::net::party::Sheet;
use crate::net::{Doing, Drive, Link, Offer, Phase, Player, Room};
use serde::{Deserialize, Serialize};

/// What a player drives with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum By {
    /// The keyboard, or one side of it if both players use it.
    Keys,
    /// A gamepad, in the order they are found.
    Pad(u8),
    Wheel,
}
/// How two players share the screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Split {
    /// Side by side, not one above the other.
    pub beside: bool,
    pub by: [By; 2],
    /// Of the second player, with their camera.
    pub name: String,
    pub camera: u8,
}
impl Default for Split {
    fn default() -> Split {
        Split { beside: false, by: [By::Keys, By::Pad(0)], name: String::new(), camera: 0 }
    }
}
/// What is connected: the number of gamepads, and whether there is a steering wheel.
pub type Gear = (usize, bool);

impl Split {
    /// What each of them drives with now. Without the chosen gamepad or wheel it is the keyboard.
    pub fn who(&self, (pads, wheel): Gear) -> [By; 2] {
        let mut l = self.by.map(|b| match b {
            By::Pad(n) if n as usize >= pads => By::Keys,
            By::Wheel if !wheel => By::Keys,
            b => b,
        });
        if l[0] == l[1] {
            l[1] = By::Keys;
        }
        l
    }
    /// Another device for this player. If it is the other player's, they swap. Both may have the keyboard.
    pub fn next(&mut self, i: usize, by: i32, gear: Gear) {
        let now = self.who(gear);
        let mut l = vec![By::Keys];
        l.extend((0..gear.0 as u8).map(By::Pad));
        l.extend(gear.1.then_some(By::Wheel));
        let at = l.iter().position(|b| *b == now[i]).unwrap_or(0) as i32;
        self.by = now;
        self.by[i] = l[(at + by).rem_euclid(l.len() as i32) as usize];
        if self.by[i] == now[1 - i] && self.by[i] != By::Keys {
            self.by[1 - i] = now[i];
        }
    }
    pub fn device(&self, i: usize, gear: Gear) -> String {
        let l = self.who(gear);
        match l[i] {
            By::Keys if l[1 - i] != By::Keys => "Keyboard".into(),
            By::Keys => ["Keys W A S D", "Arrow keys"][i].into(),
            By::Pad(n) if gear.0 > 1 => format!("Gamepad {}", n + 1),
            By::Pad(_) => "Gamepad".into(),
            By::Wheel => "Steering wheel".into(),
        }
    }
    pub fn called(&self) -> String {
        let n = crate::net::tidy_name(&self.name);
        if n.is_empty() { "Player 2".into() } else { n }
    }
    /// The two parts of a page: x, y, width, height.
    pub fn parts(&self, w: u32, h: u32) -> [[u32; 4]; 2] {
        if self.beside {
            let k = (w / 2).max(1);
            [[0, 0, k, h], [w - k, 0, k, h]]
        } else {
            let k = (h / 2).max(1);
            [[0, 0, w, k], [0, h - k, w, k]]
        }
    }
}

/// The rounds two players drive, one after the other.
#[derive(Clone, Debug, Default)]
pub struct Round {
    n: u32,
    /// Seconds since both were ready. Stops while the game is paused.
    pub t: f64,
    start: [f64; 2],
    last: [Option<f64>; 2],
}
impl Round {
    /// `gap`: seconds between the starts. The first to start has `head` seconds.
    pub fn next(&mut self, gap: f64, head: f64) {
        self.n += 1;
        self.t = 0.0;
        // At first in order, later the slower one first, as at the rally.
        let slow = |i: usize| self.last[i].unwrap_or(f64::MAX);
        let second_first = self.n > 1 && slow(1) > slow(0);
        self.start = if second_first { [head + gap, head] } else { [head, head + gap] };
    }
    /// Seconds until this one starts.
    pub fn wait(&self, i: usize) -> f64 {
        self.start[i] - self.t
    }
    pub fn done(&mut self, times: [Option<f64>; 2]) {
        self.last = times;
    }
    /// The same table as in a game over the network, as player `me` sees it: 1 or 2, or 0 for both.
    pub fn sheet(&self, me: u32, names: [String; 2], offer: Offer, drives: [Drive; 2]) -> Sheet {
        let first = self.start[0] <= self.start[1];
        let mut room = Room::default();
        let racing = drives.iter().any(|d| d.doing.on_stage());
        (room.offer, room.round, room.phase) = (offer, self.n, if racing { Phase::Race } else { Phase::Lobby });
        room.players = names
            .into_iter()
            .zip(drives)
            .enumerate()
            .map(|(i, (name, d))| Player {
                id: i as u32 + 1,
                name,
                drive: Drive { round: self.n, ..d },
                start: Some(self.start[i]),
                no: if (i == 0) == first { 1 } else { 2 },
                ping: 0,
                got: None,
            })
            .collect();
        Sheet {
            room,
            link: Link::On,
            hard: false,
            posted: true,
            host: true,
            wide: false,
            id: me,
            code: String::new(),
            time: self.t,
            age: 0.0,
            got: None,
        }
    }
}
pub fn drive(doing: Doing, times: &[Option<f64>; 4], penalty: f64) -> Drive {
    Drive { round: 0, doing, splits: times[..3].iter().map_while(|t| *t).collect(), time: times[3], penalty }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn devices() {
        let mut s = Split::default();
        assert_eq!(s.who((1, false)), [By::Keys, By::Pad(0)]);
        assert_eq!([s.device(0, (1, false)), s.device(1, (1, false))], ["Keyboard", "Gamepad"]);
        // Without a gamepad both are at the keyboard, and the gamepad is not forgotten.
        assert_eq!([s.device(0, (0, false)), s.device(1, (0, false))], ["Keys W A S D", "Arrow keys"]);
        assert_eq!(s.by[1], By::Pad(0));
        // Nobody gets the gamepad of the other.
        for gear in [(0, false), (1, false), (1, true), (2, false), (3, true)] {
            for k in 0..40 {
                s.next(k / 3 % 2, if k % 5 == 0 { -1 } else { 1 }, gear);
                let [a, b] = s.who(gear);
                assert!(a != b || a == By::Keys, "{gear:?} {a:?}");
                assert_eq!([a, b], s.by);
            }
        }
        // Every device can be reached.
        let mut seen = vec![];
        s.by = [By::Keys, By::Keys];
        (0..4).for_each(|_| {
            s.next(0, 1, (2, true));
            seen.push(s.by[0]);
        });
        assert_eq!(seen, [By::Pad(0), By::Pad(1), By::Wheel, By::Keys]);
    }
    #[test]
    fn halves() {
        for (w, h) in [(3024, 1964), (1281, 721), (1, 1)] {
            for beside in [false, true] {
                for [x, y, a, b] in (Split { beside, ..Split::default() }).parts(w, h) {
                    assert!(a > 0 && b > 0 && x + a <= w && y + b <= h);
                }
            }
        }
    }
    #[test]
    fn rounds() {
        let mut r = Round::default();
        r.next(120.0, 12.0);
        assert_eq!([r.wait(0), r.wait(1)], [12.0, 132.0]);
        r.t = 20.0;
        assert_eq!(r.wait(1), 112.0);
        r.done([Some(200.0), Some(210.0)]);
        r.next(30.0, 12.0);
        assert_eq!([r.wait(0), r.wait(1)], [42.0, 12.0]);
        // Who gave up starts first.
        r.done([None, Some(210.0)]);
        r.next(30.0, 12.0);
        assert_eq!([r.wait(0), r.wait(1)], [12.0, 42.0]);
        let d = |t| drive(if t > 0.0 { Doing::Finished } else { Doing::Out }, &[Some(1.0), Some(2.0), Some(3.0), (t > 0.0).then_some(t)], 0.0);
        let s = r.sheet(0, ["A".into(), "B".into()], Offer::default(), [d(0.0), d(9.0)]);
        assert_eq!(s.table().iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["B", "A"]);
        assert!(!s.over() && s.room.phase == Phase::Lobby);
    }
}
