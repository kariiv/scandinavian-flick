//! Where the car is drawn. Physics moves in fixed steps and pictures come at
//! any time, so each picture shows a blend of the last two steps.
use super::{Vehicle, Wheel};
use std::f64::consts::PI;

#[derive(Clone, Copy, Default)]
pub struct Pose {
    pos: [f64; 3],
    quat: [f64; 4],
    wheels: [Wheel; 4],
}
impl Pose {
    fn of(v: &Vehicle) -> Pose {
        Pose { pos: v.pos, quat: v.quat, wheels: v.wheels }
    }
    /// Exchanges this with the car's own; a second call puts everything back.
    pub fn swap(&mut self, v: &mut Vehicle) {
        std::mem::swap(&mut self.pos, &mut v.pos);
        std::mem::swap(&mut self.quat, &mut v.quat);
        std::mem::swap(&mut self.wheels, &mut v.wheels);
    }
}

/// The last two steps.
#[derive(Clone, Copy, Default)]
pub struct Trail {
    old: Pose,
    new: Pose,
}
impl Trail {
    /// After the car was put somewhere.
    pub fn snap(&mut self, v: &Vehicle) {
        self.new = Pose::of(v);
        self.old = self.new;
    }
    /// After each step.
    pub fn take(&mut self, v: &Vehicle) {
        self.old = self.new;
        self.new = Pose::of(v);
    }
    /// `t` is 0 at the step before the last and 1 at the last.
    pub fn blend(&self, t: f64) -> Pose {
        let (a, b) = (&self.old, &self.new);
        let far = (a.pos[0] - b.pos[0]).powi(2) + (a.pos[2] - b.pos[2]).powi(2) > 9.0;
        let t = if far { 1.0 } else { t.clamp(0.0, 1.0) };
        let mix = |a: f64, b: f64| a * (1.0 - t) + b * t;
        let dot: f64 = a.quat.iter().zip(&b.quat).map(|(a, b)| a * b).sum();
        let side = if dot < 0.0 { -1.0 } else { 1.0 };
        let q: [f64; 4] = std::array::from_fn(|i| mix(a.quat[i], b.quat[i] * side));
        let len = q.iter().map(|q| q * q).sum::<f64>().sqrt().max(1e-9);
        let wheels = std::array::from_fn(|i| {
            let (a, b) = (&a.wheels[i], &b.wheels[i]);
            let mut turn = b.spin - a.spin;
            if turn > PI {
                turn -= 2.0 * PI;
            } else if turn < -PI {
                turn += 2.0 * PI;
            }
            Wheel {
                comp: mix(a.comp, b.comp),
                steer: mix(a.steer, b.steer),
                camber: mix(a.camber, b.camber),
                spin: a.spin + turn * t,
                hub: std::array::from_fn(|k| mix(a.hub[k], b.hub[k])),
                pos: std::array::from_fn(|k| mix(a.pos[k], b.pos[k])),
                ..*b
            }
        });
        Pose { pos: std::array::from_fn(|i| mix(a.pos[i], b.pos[i])), quat: q.map(|q| q / len), wheels }
    }
}
