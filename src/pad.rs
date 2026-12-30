//! Gamepads and steering wheels.
use crate::vehicle::Input;
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs, GilrsBuilder};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A button of a gamepad, or the left stick pushed one way in a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    PrevShoulder,
    NextShoulder,
    Start,
    View,
}
const BUTTONS: [(Button, Press); 12] = [
    (Button::DPadUp, Press::Up),
    (Button::DPadDown, Press::Down),
    (Button::DPadLeft, Press::Left),
    (Button::DPadRight, Press::Right),
    (Button::South, Press::A),
    (Button::East, Press::B),
    (Button::West, Press::X),
    (Button::North, Press::Y),
    (Button::LeftTrigger, Press::PrevShoulder),
    (Button::RightTrigger, Press::NextShoulder),
    (Button::Start, Press::Start),
    (Button::Select, Press::View),
];

/// Every axis and button of every device by name and number, as last heard. Buttons are 0 or 1.
pub type Raw = BTreeMap<(String, u32), f64>;

/// One axis or button and its two ends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub device: String,
    pub code: u32,
    pub rest: f64,
    pub full: f64,
}
impl Control {
    fn raw(&self, r: &Raw) -> Option<f64> {
        r.get(&(self.device.clone(), self.code)).copied()
    }
    /// From 0 at rest to 1. What was never heard of is at rest.
    fn read(&self, r: &Raw) -> f64 {
        let v = self.raw(r).unwrap_or(self.rest);
        // The ends of a pedal are not quite the same every time.
        (((v - self.rest) / (self.full - self.rest)) * 1.06 - 0.03).clamp(0.0, 1.0)
    }
}
/// How a steering wheel and its pedals are read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wheel {
    /// `rest` is fully left, `full` fully right.
    pub steer: Control,
    pub centre: f64,
    pub gas: Control,
    pub brake: Control,
    pub hand: Option<Control>,
    pub up: Option<Control>,
    pub down: Option<Control>,
}
impl Wheel {
    /// −1 fully left, 1 fully right.
    pub fn angle(&self, r: &Raw) -> f64 {
        let v = self.steer.raw(r).unwrap_or(self.centre);
        let end = if (v - self.centre) * (self.steer.full - self.centre) > 0.0 { self.steer.full } else { self.steer.rest };
        let side = if end == self.steer.full { 1.0 } else { -1.0 };
        ((v - self.centre) / (end - self.centre)).clamp(0.0, 1.0) * side
    }
    /// `range`: how much of the wheel's way to one side is full lock, in percent.
    pub fn input(&self, r: &Raw, range: u8) -> Input {
        let on = |c: &Option<Control>| c.as_ref().map_or(0.0, |c| c.read(r));
        Input {
            steer: (self.angle(r) * 100.0 / range.max(10) as f64).clamp(-1.0, 1.0),
            throttle: self.gas.read(r),
            brake: self.brake.read(r),
            handbrake: on(&self.hand),
            gear_up: on(&self.up) > 0.5,
            gear_down: on(&self.down) > 0.5,
            analog: true,
            raw: true,
            ..Input::default()
        }
    }
    fn whole(&self) -> bool {
        let good = |c: &Control| c.rest.is_finite() && c.full.is_finite() && (c.full - c.rest).abs() > 0.05;
        let mid = (self.centre - self.steer.rest).abs() > 0.02 && (self.centre - self.steer.full).abs() > 0.02;
        good(&self.steer) && mid && good(&self.gas) && good(&self.brake)
            && [&self.hand, &self.up, &self.down].iter().all(|c| c.as_ref().is_none_or(good))
    }
}

/// Learns which axis is which by asking for one thing after another.
#[derive(Default)]
pub struct Setup {
    pub step: usize,
    /// Everything as it was at the end of the steps so far.
    left: Raw,
    right: Raw,
    rest: Raw,
    steer: Option<Control>,
    centre: f64,
    found: Vec<Option<Control>>,
    /// Why the last step has to be done again.
    pub again: &'static str,
}
pub const STEPS: [(&str, &str); 8] = [
    ("Turn the wheel fully left", "Hold it there and press Enter."),
    ("Turn the wheel fully right", "Hold it there and press Enter."),
    ("Set the wheel straight", "Press each pedal once and let it go. Then press Enter."),
    ("Press the accelerator", "Hold it all the way down and press Enter."),
    ("Press the brake", "Hold it all the way down and press Enter."),
    ("Pull the handbrake", "A lever or a button: hold it and press Enter. X skips it."),
    ("Gear up", "Hold the paddle or button and press Enter. X skips it."),
    ("Gear down", "Hold the paddle or button and press Enter. X skips it."),
];
impl Setup {
    /// What changed most between two moments.
    fn most(&self, a: &Raw, b: &Raw) -> Option<Control> {
        let used = |k: &(String, u32)| {
            let same = |c: &Control| c.device == k.0 && c.code == k.1;
            self.steer.as_ref().is_some_and(same) || self.found.iter().flatten().any(same)
        };
        b.iter()
            .filter(|(k, _)| !used(k))
            .map(|(k, v)| {
                // An axis heard for the first time was at its other end, a button was up.
                let was = a.get(k).copied().unwrap_or(if *v < 0.0 { 1.0 } else { 0.0 });
                Control { device: k.0.clone(), code: k.1, rest: was, full: *v }
            })
            .max_by(|a, b| (a.full - a.rest).abs().total_cmp(&(b.full - b.rest).abs()))
            .filter(|c| (c.full - c.rest).abs() > 0.3)
    }
    /// The step is done, or left out. Gives the wheel after the last.
    pub fn next(&mut self, now: &Raw, skip: bool) -> Option<Wheel> {
        self.again = "";
        match self.step {
            0 => self.left = now.clone(),
            1 => {
                self.right = now.clone();
                self.steer = self.most(&self.left, &self.right);
                if self.steer.is_none() {
                    self.again = "Nothing moved. Start again: fully left.";
                    self.step = 0;
                    return None;
                }
            }
            2 => {
                self.rest = now.clone();
                let s = self.steer.as_ref()?;
                self.centre = s.raw(now).unwrap_or((s.rest + s.full) / 2.0);
                let part = (self.centre - s.rest) / (s.full - s.rest);
                if !(0.25..=0.75).contains(&part) {
                    self.again = "The wheel is not straight yet.";
                    return None;
                }
            }
            _ => {
                let c = if skip && self.step > 4 { None } else { self.most(&self.rest, now) };
                if c.is_none() && !(skip && self.step > 4) {
                    self.again = "Nothing was pressed.";
                    return None;
                }
                self.found.push(c);
            }
        }
        self.step += 1;
        if self.step < STEPS.len() {
            return None;
        }
        let mut f = std::mem::take(&mut self.found).into_iter();
        let mut take = || f.next().flatten();
        let w = Wheel { steer: self.steer.clone()?, centre: self.centre, gas: take()?, brake: take()?, hand: take(), up: take(), down: take() };
        w.whole().then_some(w)
    }
}

/// What the gamepad or wheel says now.
#[derive(Clone, Debug, Default)]
pub struct Hands {
    pub drive: Input,
    /// Pressed since the last picture; directions repeat in menus.
    pub pressed: Vec<Press>,
    /// Left stick, right stick: right and up are positive. Then the two triggers.
    pub sticks: [f64; 4],
    pub triggers: [f64; 2],
    /// Held.
    pub view: bool,
    /// Left, down and right of the direction pad, held: to look that way.
    pub glance: [bool; 3],
    /// Something was touched.
    pub used: bool,
    /// The device in use went away.
    pub lost: bool,
}

/// A stick with a dead middle, finer near it.
pub fn stick(v: f64) -> f64 {
    const DEAD: f64 = 0.09;
    ((v.abs() - DEAD) / (1.0 - DEAD)).clamp(0.0, 1.0).powf(1.5) * v.signum()
}
fn trigger(v: f64) -> f64 {
    ((v - 0.05) / 0.95).clamp(0.0, 1.0)
}

/// Up, down, left and right of the direction pad. Some gamepads have buttons there, others two axes.
fn cross(p: &gilrs::Gamepad) -> [bool; 4] {
    let [x, y] = [Axis::DPadX, Axis::DPadY].map(|a| p.value(a));
    let button = [Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight].map(|b| p.is_pressed(b));
    let axis = [y > 0.5, y < -0.5, x < -0.5, x > 0.5];
    std::array::from_fn(|i| button[i] || axis[i])
}
/// What an axis of the direction pad presses when it goes from one value to another.
fn pushed(a: Axis, was: f64, now: f64) -> Option<Press> {
    let way = |v: f64| if v.abs() > 0.5 { v.signum() as i8 } else { 0 };
    if way(was) == way(now) {
        return None;
    }
    match (a, way(now)) {
        (Axis::DPadY, 1) => Some(Press::Up),
        (Axis::DPadY, -1) => Some(Press::Down),
        (Axis::DPadX, -1) => Some(Press::Left),
        (Axis::DPadX, 1) => Some(Press::Right),
        _ => None,
    }
}

/// How a gamepad is held now.
fn read(p: &gilrs::Gamepad) -> Hands {
    let axis = |a: Axis| p.value(a) as f64;
    let trig = |b: Button, z: Axis| {
        let v = p.button_data(b).map_or(0.0, |d| d.value() as f64);
        trigger(v.max(axis(z)))
    };
    let down = |b: Button| p.is_pressed(b);
    let [_, back, left, right] = cross(p);
    let triggers = [trig(Button::LeftTrigger2, Axis::LeftZ), trig(Button::RightTrigger2, Axis::RightZ)];
    Hands {
        sticks: [Axis::LeftStickX, Axis::LeftStickY, Axis::RightStickX, Axis::RightStickY].map(|a| stick(axis(a))),
        triggers,
        view: down(Button::Select),
        glance: [left, back, right],
        drive: Input {
            throttle: triggers[1],
            brake: triggers[0],
            handbrake: (down(Button::South) || down(Button::East)) as u8 as f64,
            gear_up: down(Button::RightTrigger),
            gear_down: down(Button::LeftTrigger),
            analog: true,
            ..Input::default()
        },
        ..Hands::default()
    }
}

pub struct Pads {
    g: Option<Gilrs>,
    active: Option<GamepadId>,
    pub raw: Raw,
    /// Values at the last time something was touched.
    calm: Raw,
    names: BTreeMap<usize, String>,
    /// Steering of a stick, which takes a moment.
    steer: f64,
    held: Option<(Press, f64)>,
    /// For two players: what each gamepad pressed since the last picture, and its steering.
    said: Vec<(usize, Press)>,
    steers: BTreeMap<usize, f64>,
}
impl Pads {
    pub fn new() -> Pads {
        // Wheels need every step of their axes, so nothing is filtered here.
        let g = GilrsBuilder::new().with_default_filters(false).build();
        let g = g.map_err(|e| eprintln!("no gamepads: {e}")).ok();
        Pads { g, active: None, raw: Raw::new(), calm: Raw::new(), names: BTreeMap::new(), steer: 0.0, held: None, said: vec![], steers: BTreeMap::new() }
    }
    /// Without looking for devices, for tests.
    pub fn none() -> Pads {
        Pads { g: None, active: None, raw: Raw::new(), calm: Raw::new(), names: BTreeMap::new(), steer: 0.0, held: None, said: vec![], steers: BTreeMap::new() }
    }
    /// Names of what is connected.
    pub fn list(&self) -> Vec<String> {
        self.g.iter().flat_map(|g| g.gamepads()).map(|(_, p)| p.name().to_string()).collect()
    }

    /// Once per picture. `menu`: directions repeat. `push`: the left stick gives directions too.
    pub fn update(&mut self, dt: f64, menu: bool, push: bool, wheel: Option<&Wheel>, range: u8) -> Hands {
        let mut h = Hands::default();
        self.said.clear();
        if let Some(g) = &mut self.g {
            while let Some(e) = g.next_event() {
                let id: usize = e.id.into();
                let name = self.names.entry(id).or_insert_with(|| {
                    let p = g.gamepad(e.id);
                    let u: String = p.uuid().iter().map(|b| format!("{b:02x}")).collect();
                    format!("{} {u}", p.os_name())
                });
                let mut set = |c: gilrs::ev::Code, v: f32| {
                    self.raw.insert((name.clone(), c.into_u32()), v as f64).unwrap_or(0.0)
                };
                match e.event {
                    EventType::ButtonPressed(b, c) => {
                        _ = set(c, 1.0);
                        self.active = Some(e.id);
                        h.used = true;
                        let p = BUTTONS.iter().find(|x| x.0 == b).map(|x| x.1);
                        h.pressed.extend(p);
                        self.said.extend(p.map(|p| (id, p)));
                    }
                    EventType::ButtonReleased(_, c) => _ = set(c, 0.0),
                    EventType::ButtonChanged(_, v, c) => _ = set(c, v),
                    EventType::AxisChanged(a, v, c) => {
                        if let Some(p) = pushed(a, set(c, v), v as f64) {
                            self.active = Some(e.id);
                            h.used = true;
                            h.pressed.push(p);
                            self.said.push((id, p));
                        }
                        if v.abs() > 0.4 && g.gamepad(e.id).mapping_source() != gilrs::MappingSource::None {
                            self.active = Some(e.id);
                        }
                    }
                    EventType::Disconnected => {
                        self.raw.retain(|k, _| k.0 != *name);
                        let own = wheel.is_some_and(|w| w.steer.device == *name);
                        h.lost |= own || self.active == Some(e.id);
                        if self.active == Some(e.id) {
                            self.active = None;
                        }
                        self.names.remove(&id);
                    }
                    _ => {}
                }
            }
        }
        // A resting stick or pedal that trembles is not a touch.
        let moved = |(k, v): (&(String, u32), &f64)| (v - self.calm.get(k).unwrap_or(&0.0)).abs() > 0.2;
        if self.raw.iter().any(moved) {
            h.used = true;
            self.calm = self.raw.clone();
        }
        let (mut push_now, mut by_stick) = (None, true);
        let pad = self.g.as_ref().zip(self.active).and_then(|(g, id)| g.connected_gamepad(id));
        if let Some(p) = pad {
            let r = read(&p);
            (h.sticks, h.triggers, h.view, h.glance, h.drive) = (r.sticks, r.triggers, r.view, r.glance, r.drive);
            let axis = |a: Axis| p.value(a) as f64;
            let held = cross(&p).iter().zip(&BUTTONS).find(|c| *c.0).map(|c| c.1 .1);
            let leant = || {
                let [x, y] = [axis(Axis::LeftStickX), axis(Axis::LeftStickY)];
                if x.abs().max(y.abs()) < 0.5 {
                    None
                } else if y.abs() > x.abs() {
                    Some(if y > 0.0 { Press::Up } else { Press::Down })
                } else {
                    Some(if x > 0.0 { Press::Right } else { Press::Left })
                }
            };
            by_stick = held.is_none();
            push_now = held.or_else(|| if push { leant() } else { None }).filter(|_| menu);
        }
        let gamepad = pad.is_some_and(|p| {
            let name = self.names.get(&p.id().into());
            wheel.is_none_or(|w| name != Some(&w.steer.device))
        });
        self.repeat(&mut h, push_now, by_stick, dt);
        self.steer += (h.sticks[0] - self.steer).clamp(-14.0 * dt, 14.0 * dt);
        h.drive.steer = self.steer;
        // A wheel that is set up comes first, unless a gamepad was the last thing touched.
        if let Some(w) = wheel.filter(|w| self.raw.keys().any(|k| k.0 == w.steer.device)) {
            if !gamepad {
                h.drive = w.input(&self.raw, range);
            }
        }
        h
    }

    /// Each gamepad for itself, without the steering wheel. After `update`.
    pub fn each(&mut self, dt: f64, wheel: Option<&Wheel>) -> Vec<Hands> {
        let Some(g) = &self.g else { return vec![] };
        let mut l = vec![];
        for (id, p) in g.gamepads() {
            let id: usize = id.into();
            if wheel.is_some_and(|w| self.names.get(&id) == Some(&w.steer.device)) {
                continue;
            }
            let mut h = read(&p);
            let steer = self.steers.entry(id).or_default();
            *steer += (h.sticks[0] - *steer).clamp(-14.0 * dt, 14.0 * dt);
            h.drive.steer = *steer;
            h.pressed = self.said.iter().filter(|s| s.0 == id).map(|s| s.1).collect();
            l.push(h);
        }
        l
    }
    /// The steering wheel alone, if it is there.
    pub fn wheel(&self, wheel: Option<&Wheel>, range: u8) -> Option<Input> {
        let w = wheel.filter(|w| self.raw.keys().any(|k| k.0 == w.steer.device))?;
        Some(w.input(&self.raw, range))
    }

    /// A direction that is kept pressed counts again and again.
    fn repeat(&mut self, h: &mut Hands, now: Option<Press>, stick: bool, dt: f64) {
        self.held = match (now, self.held) {
            (None, _) => None,
            (Some(p), Some((q, t))) if p == q => {
                let t = t - dt;
                if t <= 0.0 {
                    h.pressed.push(p);
                    Some((p, t + 0.11))
                } else {
                    Some((p, t))
                }
            }
            (Some(p), _) => {
                // The buttons have told of their first press themselves.
                if stick {
                    h.pressed.push(p);
                }
                Some((p, 0.38))
            }
        };
    }
}
impl Default for Pads {
    fn default() -> Pads {
        Pads::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(v: &[(&str, u32, f64)]) -> Raw {
        v.iter().map(|(d, c, v)| ((d.to_string(), *c), *v)).collect()
    }

    /// A direction pad made of two axes, which tell their values again and again.
    #[test]
    fn cross_of_axes() {
        use Axis::{DPadX, DPadY, LeftStickX};
        let say = |a, l: &[f64]| l.windows(2).map(|w| pushed(a, w[0], w[1])).collect::<Vec<_>>();
        assert_eq!(say(DPadX, &[0.0, -1.0, -1.0, 1.0, 0.0]), [Some(Press::Left), None, Some(Press::Right), None]);
        assert_eq!(say(DPadY, &[0.0, 1.0, 0.0, -1.0]), [Some(Press::Up), None, Some(Press::Down)]);
        assert_eq!(say(LeftStickX, &[0.0, 1.0]), [None]);
    }

    /// A wheel with its pedals on a box of their own, as they come from the factory: resting at
    /// 1 and going down to −1.
    #[test]
    fn wheel() {
        let mut s = Setup::default();
        let still = |x: f64| raw(&[("wheel", 1, x), ("wheel", 9, 0.0)]);
        assert!(s.next(&still(0.0), false).is_none());
        assert!(s.next(&still(0.0), false).is_none());
        assert_eq!((s.step, s.again.is_empty()), (0, false), "nothing moved");
        s.next(&still(-0.98), false);
        s.next(&still(1.0), false);
        s.next(&still(0.9), false);
        assert_eq!((s.step, s.again), (2, "The wheel is not straight yet."));
        let at = |gas: f64, brake: f64, up: f64, down: f64| {
            raw(&[("wheel", 1, 0.02), ("wheel", 9, up), ("wheel", 8, down), ("box", 1, gas), ("box", 2, brake)])
        };
        s.next(&at(1.0, 1.0, 0.0, 0.0), false);
        s.next(&at(-1.0, 1.0, 0.0, 0.0), false);
        s.next(&at(0.9, -0.8, 0.0, 0.0), false);
        s.next(&at(1.0, 1.0, 0.0, 0.0), true);
        s.next(&at(1.0, 1.0, 1.0, 0.0), false);
        let w = s.next(&at(1.0, 1.0, 0.0, 1.0), false).expect("a wheel");
        assert_eq!((w.gas.device.as_str(), w.gas.code, w.brake.code), ("box", 1, 2));
        assert_eq!((w.hand.is_none(), w.up.as_ref().unwrap().code, w.down.as_ref().unwrap().code), (true, 9, 8));
        let w: Wheel = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();

        let i = w.input(&at(1.0, 1.0, 0.0, 0.0), 60);
        assert_eq!((i.steer, i.throttle, i.brake, i.gear_up), (0.0, 0.0, 0.0, false));
        let mut r = at(-1.0, 0.1, 1.0, 0.0);
        r.insert(("wheel".into(), 1), -0.28);
        let i = w.input(&r, 60);
        assert!((i.steer + 0.5).abs() < 0.01, "{}", i.steer);
        assert!(i.throttle == 1.0 && (i.brake - 0.5).abs() < 0.01 && i.gear_up && i.raw);
        // Pedals that have not been touched since the start are not pressed.
        let i = w.input(&still(1.0), 60);
        assert_eq!((i.steer, i.throttle, i.brake), (1.0, 0.0, 0.0));
    }

    #[test]
    fn sticks() {
        assert_eq!((stick(0.05), stick(1.0), stick(-1.0)), (0.0, 1.0, -1.0));
        assert!(stick(0.5) < 0.4);
        let mut p = Pads::none();
        let mut h = Hands::default();
        for _ in 0..60 {
            p.repeat(&mut h, Some(Press::Down), true, 0.01);
        }
        // At once, after 0.38 s, and then every 0.11 s.
        assert_eq!(h.pressed.len(), 3);
        p.repeat(&mut h, None, true, 0.01);
        assert!(p.held.is_none());
    }
}
