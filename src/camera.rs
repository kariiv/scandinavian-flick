//! Driving cameras: chase (near and far), bonnet, cockpit and bumper.
use crate::jsmath::*;
use crate::stage::{Ground, Stage};
use crate::vehicle::Vehicle;
use glam::{DQuat, DVec3, EulerRot, Mat3, Quat, Vec3};
use std::f64::consts::PI;

#[derive(Clone, Copy)]
pub(crate) struct Spring {
    pub w: f64,
    z: f64,
    pub x: f64,
    pub v: f64,
}
impl Spring {
    pub const fn new(w: f64, z: f64) -> Spring {
        Spring { w, z, x: 0.0, v: 0.0 }
    }
    pub fn start(&mut self, x: f64, v: f64) {
        (self.x, self.v) = (x, v);
    }
    /// Towards something that moves at `rate`.
    pub fn chase(&mut self, t: f64, dt: f64, rate: f64) -> f64 {
        if dt > 0.0 {
            let n = (dt * 240.0).ceil().clamp(1.0, 40.0);
            let r = dt / n;
            let (o, a) = (self.w * self.w, 2.0 * self.z * self.w);
            for l in 0..n as usize {
                let h = t - rate * dt * (1.0 - (l + 1) as f64 / n);
                self.v += (o * (h - self.x) + a * (rate - self.v)) * r / (1.0 + a * r + o * r * r);
                self.x += self.v * r;
            }
        }
        self.x
    }
    pub fn set(&mut self, x: f64) {
        self.x = x;
        self.v = 0.0;
    }
    pub fn to(&mut self, t: f64, dt: f64) -> f64 {
        if dt > 0.0 {
            let n = (dt * 240.0).ceil().clamp(1.0, 40.0);
            let r = dt / n;
            let (o, a) = (self.w * self.w, 2.0 * self.z * self.w);
            for _ in 0..n as usize {
                self.v += (o * (t - self.x) - a * self.v) * r / (1.0 + a * r + o * r * r);
                self.x += self.v * r;
            }
        }
        self.x
    }
    pub fn turn(&mut self, t: f64, dt: f64) -> f64 {
        let t = self.x + wrap(t - self.x);
        self.to(t, dt)
    }
}
pub(crate) fn wrap(a: f64) -> f64 {
    (a + PI).rem_euclid(2.0 * PI) - PI
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Chase,
    Far,
    Bonnet,
    Cockpit,
    Bumper,
    /// For replays: beside the front wheels, and looking back over the boot.
    WheelLeft,
    WheelRight,
    Rear,
}
impl Mode {
    pub const ALL: [Mode; 5] = [Mode::Chase, Mode::Far, Mode::Bonnet, Mode::Cockpit, Mode::Bumper];
    pub fn next(self) -> Mode {
        use Mode::*;
        match self {
            Chase => Far,
            Far => Bonnet,
            Bonnet => Cockpit,
            Cockpit => Bumper,
            _ => Chase,
        }
    }
}

/// What the renderer needs to know.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub pos: Vec3,
    /// Columns: right, up, forward.
    pub axes: Mat3,
    pub fov: f32,
    pub near: f32,
    pub inside: bool,
}

pub struct Camera {
    pub mode: Mode,
    /// Looks this way at once as long as it is set: radians to the right, a half turn is back.
    pub snap: Option<f64>,
    /// A stick that looks around the car: right and forward are positive.
    pub look: [f64; 2],
    /// How far it has turned, to the right.
    around: Spring,
    cut: bool,
    s: Option<f64>,
    y0: f64,
    /// Side of the car the camera was last on, along the road.
    side: f64,
    yaw: Spring,
    dy: Spring,
    slope: Spring,
    acc: Spring,
    lat: Spring,
    lift: Spring,
    fov: Spring,
    roll: Spring,
    pitch: Spring,
    arm: Spring,
    rise: Spring,
    slow: [f64; 3],
    shake: [Spring; 3],
    head: [Spring; 6],
    rigid: DQuat,
}

/// The angle to the right that buttons for left, back and right ask for; two together look between them.
pub fn snap([left, back, right]: [bool; 3]) -> Option<f64> {
    let (x, y) = (right as i8 - left as i8, back as i8);
    (x != 0 || y != 0).then(|| (x as f64).atan2(-y as f64))
}

/// The angle to the right that a stick asks for: the way it is pushed, less if only a little.
fn glance([x, y]: [f64; 2]) -> f64 {
    let push = hypot2(x, y).min(1.0);
    let a = x.atan2(y);
    a * lerp(push, 1.0, smooth(1.6, 2.6, a.abs())) * smooth(0.02, 0.2, push)
}

fn unit(v: f64, a: f64, b: f64) -> f64 {
    smooth(a, b, v)
}

impl View {
    /// Looks at the car from outside; the angle is in radians from behind it.
    pub fn round(self, v: &Vehicle, angle: f32, far: f32) -> View {
        let q = Quat::from_array(v.quat.map(|x| x as f32)) * Quat::from_rotation_y(angle);
        let to = Vec3::from(v.pos.map(|x| x as f32)) + Vec3::Y * 0.3;
        let pos = to + q * Vec3::new(0.0, 0.9, -5.5) * far;
        let f = (to - pos).normalize();
        let r = f.cross(Vec3::Y).normalize();
        View { pos, axes: Mat3::from_cols(r, r.cross(f), f), fov: 0.8, near: 0.1, inside: false, ..self }
    }
}

impl View {
    /// For a picture that is much wider or higher than a screen: what is lost on one side is won on the other.
    pub fn fit(mut self, wide: f32) -> View {
        let k = (16.0 / 9.0 / wide).clamp(0.4, 2.5).sqrt();
        self.fov = 2.0 * ((self.fov / 2.0).tan() * k).atan();
        self
    }
    /// Turns away a little, so that what was in the middle stands `part` of the half width to the right.
    pub fn aside(mut self, part: f32, wide: f32) -> View {
        let a = (part * wide * (self.fov / 2.0).tan()).atan();
        let (r, f) = (self.axes.x_axis, self.axes.z_axis);
        self.axes.x_axis = r * a.cos() + f * a.sin();
        self.axes.z_axis = f * a.cos() - r * a.sin();
        self
    }
}

impl View {
    /// Turns down a little, so that what was in the middle stands `part` of the half height higher.
    pub fn raise(mut self, part: f32) -> View {
        let a = (part * (self.fov / 2.0).tan()).atan();
        let (u, f) = (self.axes.y_axis, self.axes.z_axis);
        self.axes.y_axis = u * a.cos() + f * a.sin();
        self.axes.z_axis = f * a.cos() - u * a.sin();
        self
    }
}

/// The camera that goes round the car while pages are open.
#[derive(Default)]
pub struct Showroom {
    turned: f64,
    spin: f64,
    time: f64,
    /// Seconds since the page was opened.
    since: f64,
}
impl Showroom {
    /// A new look from the front.
    pub fn enter(&mut self) {
        (self.turned, self.spin, self.since) = (0.0, 0.1, 0.0);
    }
    /// Round the car in the garage; `push` turns it by hand, from -1 to 1.
    pub fn view(&mut self, st: &Stage, v: &Vehicle, push: f64, dt: f64) -> View {
        self.time += dt;
        let want = if push.abs() > 0.02 { push * 1.6 } else { 0.1 };
        self.spin += (want - self.spin) * (1.0 - (-3.0 * dt).exp());
        self.turned += self.spin * dt;
        circle(st, v, 0.75 + self.turned, 8.6, 1.35 + 0.25 * (self.time * 0.13).sin(), 29.0, 0.62)
    }
    /// Close to the car that waits at the start.
    pub fn line(&mut self, st: &Stage, v: &Vehicle, dt: f64) -> View {
        self.since += dt;
        let b = self.since;
        let far = 7.4 - 1.1 * (b * 0.07).sin();
        circle(st, v, 0.42 + 0.3 * (b * 0.11).sin(), far, 0.85 + 0.35 * smooth(0.0, 14.0, b), 33.0, 0.75)
    }
    /// In front of the car at the end of the rally.
    pub fn podium(&mut self, st: &Stage, v: &Vehicle, dt: f64) -> View {
        (self.time, self.since) = (self.time + dt, self.since + dt);
        let t = self.time;
        let far = 9.5 - 1.2 * smooth(0.0, 9.0, self.since);
        circle(st, v, 0.32 * (t * 0.1).sin(), far, 1.5 + 0.4 * (t * 0.08).sin(), 34.0, 0.15)
    }
}
/// The car from outside: angle from its nose, distance, height of the camera and of what it looks at.
fn circle(st: &Stage, v: &Vehicle, angle: f64, far: f64, high: f64, fov: f64, aim: f64) -> View {
    let ahead = DQuat::from_array(v.quat) * DVec3::Z;
    let a = ahead.x.atan2(ahead.z) + angle;
    let (mut x, mut z) = (v.pos[0] + a.sin() * far, v.pos[2] + a.cos() * far);
    let y = f64::max(v.pos[1] + high, st.ground(x, z).h + 0.45);
    // Not inside a tree.
    let near = |s: &&crate::stage::Solid| {
        (s.x - x).hypot(s.z - z) < s.r + 0.5 && y > s.y - 0.5 && y < s.y + s.h + 0.5 && !s.down.get()
    };
    if let Some(s) = st.solids.iter().find(near) {
        let (dx, dz) = (x - s.x, z - s.z);
        let k = (s.r + 0.5) / dx.hypot(dz).max(0.01);
        (x, z) = (s.x + dx * k, s.z + dz * k);
    }
    let (dx, dz) = (v.pos[0] - x, v.pos[2] - z);
    level(DVec3::new(x, y, z), dx.atan2(dz), (v.pos[1] + aim - y).atan2(dx.hypot(dz)), 0.0, fov, 0.12)
}

impl Vehicle {
    /// The same picture taken from just behind the car.
    pub(crate) fn beside(&self, v: View) -> View {
        View { inside: false, near: 0.1, ..v.round(self, 0.0, 1.4) }
    }
}

impl Camera {
    pub fn new(mode: Mode) -> Camera {
        Camera {
            mode,
            snap: None,
            look: [0.0; 2],
            around: Spring::new(9.0, 1.0),
            cut: true,
            s: None,
            y0: 0.0,
            side: -1.0,
            yaw: Spring::new(7.5, 1.0),
            dy: Spring::new(9.0, 1.0),
            slope: Spring::new(4.0, 1.0),
            acc: Spring::new(4.5, 0.9),
            lat: Spring::new(9.0, 1.0),
            lift: Spring::new(12.0, 1.0),
            fov: Spring::new(2.6, 1.0),
            roll: Spring::new(5.0, 1.0),
            pitch: Spring::new(6.0, 1.0),
            arm: Spring::new(7.0, 1.0),
            rise: Spring::new(3.0, 1.0),
            slow: [0.0; 3],
            shake: [Spring::new(38.0, 0.5), Spring::new(32.0, 0.5), Spring::new(30.0, 0.5)],
            head: [
                Spring::new(15.0, 0.5),
                Spring::new(17.0, 0.5),
                Spring::new(13.0, 0.55),
                Spring::new(5.0, 1.0),
                Spring::new(9.0, 0.7),
                Spring::new(11.0, 0.6),
            ],
            rigid: DQuat::IDENTITY,
        }
    }

    /// Next frame starts fresh instead of moving from the last position.
    pub fn cut(&mut self) {
        self.cut = true;
        self.s = None;
    }

    pub fn update(&mut self, st: &Stage, v: &Vehicle, dt: f64) -> View {
        let c = [v.wheels[0].comp, v.wheels[1].comp, v.wheels[2].comp, v.wheels[3].comp];
        let now = [(c[0] + c[1] + c[2] + c[3]) / 4.0, (c[0] + c[1] - c[2] - c[3]) / 2.0, (c[0] + c[2] - c[1] - c[3]) / 2.0];
        if self.cut {
            self.slow = now;
            self.shake.iter_mut().for_each(|s| s.set(0.0));
        }
        let k = 1.0 - (-12.0 * dt).exp();
        for i in 0..3 {
            self.slow[i] += (now[i] - self.slow[i]) * k;
            let lim = if i == 0 { 0.04 } else { 0.05 };
            self.shake[i].to(clamp(now[i] - self.slow[i], -lim, lim), dt);
        }
        let want = glance(self.look);
        self.around.turn(want, dt);
        self.around.x = wrap(self.around.x);
        let out = match self.mode {
            Mode::Chase => self.chase(st, v, dt, false),
            Mode::Far => self.chase(st, v, dt, true),
            _ => self.mounted(st, v, dt),
        };
        self.cut = false;
        out
    }

    /// Where the camera is turned to, radians to the left, and how much of a look back that is.
    fn turned(&self) -> (f64, f64) {
        let a = wrap(-self.snap.unwrap_or(self.around.x));
        (a, (1.0 - a.cos()) / 2.0)
    }

    fn chase(&mut self, st: &Stage, v: &Vehicle, dt: f64, far: bool) -> View {
        let (reach, high) = if far { (7.9, 2.45) } else { (5.7, 2.1) };
        let (look, back) = self.turned();
        // The road is no guide for a camera beside the car.
        let ahead_only = 1.0 - unit(look.abs(), 0.15, 0.9);
        let q = DQuat::from_array(v.quat);
        let (f, u, l) = (q * DVec3::Z, q * DVec3::Y, q * DVec3::X);
        let (p, vel) = (v.pos, v.vel);
        let vh = hypot2(vel[0], vel[2]);
        let along = v.forward_speed;
        let car_yaw = if hypot2(f.x, f.z) > 0.35 { f.x.atan2(f.z) } else { self.yaw.x };
        let vel_yaw = if vh > 0.5 { vel[0].atan2(vel[2]) } else { car_yaw };
        let (s, d) = st.project(p[0], p[2], self.s);
        self.s = Some(s);
        let dir = if vh > 3.0 { clamp(along / vh * 2.0, -1.0, 1.0) } else { 1.0 };
        let drift = clamp(wrap(vel_yaw - car_yaw), -1.1, 1.1) * unit(along, 3.0, 11.0);
        let want = car_yaw + drift * 0.58;
        let grade = |lim: f64| {
            if vh > 3.0 { clamp(vel[1] / vh, -0.35, 0.35) * dir } else { clamp(f.y, -lim, lim).asin() }
        };
        let fov = (if far { 47.0 } else { 50.0 }) + 15.0 * unit(vh, 4.0, 56.0);
        self.yaw.w = lerp(5.0, 8.5, unit(vh, 0.0, 14.0));
        if self.cut {
            self.yaw.set(want);
            self.slope.set(grade(0.5));
            for s in [&mut self.dy, &mut self.acc, &mut self.lat, &mut self.lift, &mut self.roll, &mut self.pitch, &mut self.rise] {
                s.set(0.0);
            }
            self.fov.set(fov);
            self.arm.set(1.0);
            self.y0 = p[1];
        }
        self.yaw.turn(want, dt);
        let e = wrap(self.yaw.x - want);
        if e.abs() > 0.55 {
            self.yaw.x = want + sign(e) * 0.55;
        }
        let yaw = self.yaw.x + look;
        let (sn, cs) = (yaw.sin(), yaw.cos());
        let slope = self.slope.to(grade(0.35), dt);
        let facing = (yaw - car_yaw).cos();
        if dt > 0.0 {
            self.dy.x += clamp(p[1] - self.y0 - slope * dir * vh * dt, -0.5, 0.5);
            self.dy.to(0.0, dt);
        }
        self.y0 = p[1];
        let base = p[1] - clamp(self.dy.x, -0.45, 0.6);
        let acc = self.acc.to(clamp(v.accel[2], -11.0, 9.0), dt);
        let r = reach + acc * 0.055 + unit(vh, 8.0, 50.0) * if far { 0.7 } else { 0.45 };
        let (mut x, mut z) = (p[0] - sn * r, p[2] - cs * r);
        let up = high - slope * r * facing * if slope * facing > 0.0 { 0.7 } else { 1.0 };
        let mut y = base + up;
        let at = |s: f64| clamp(round(s), 0.0, (st.n - 1) as f64) as usize;
        let hw = |i: usize| st.hw[i] as f64;

        // Rise to see over a crest.
        let i = at(s);
        let (tx, tz) = (st.tx[i] as f64, st.tz[i] as f64);
        let aligned = sn * tx + cs * tz;
        let w = unit(aligned.abs(), 0.5, 0.9) * (1.0 - unit(d.abs(), hw(i) + 1.0, hw(i) + 5.0));
        let mut rise = 0.0;
        if w > 0.0 {
            let way = if aligned < 0.0 { -1.0 } else { 1.0 };
            let road = |s: f64| {
                let s = clamp(s, 0.0, st.n as f64 - 1.001);
                let k = s as usize;
                lerp(st.y[k] as f64, st.y[k + 1] as f64, s - k as f64)
            };
            let y0 = road(s);
            let eye = 1.64 + (road(s - way * 4.0) - y0) * 0.49;
            let mut need = 0.0f64;
            for k in (12..=44).step_by(4) {
                let k = k as f64;
                need = need.max(eye + (eye - road(s + way * k) + y0) * (r - 1.95) / (k + 1.95));
            }
            rise = w * clamp(need - up, 0.0, 0.9);
        }
        if self.cut {
            self.rise.set(rise);
        }
        let rise = self.rise.to(rise, dt);
        y += rise;

        // Stay over the road.
        if ahead_only > 0.0 {
            let (cs2, cd) = st.project(x, z, Some(s));
            if (cs2 - s).abs() < 40.0 {
                let i = at(cs2);
                let edge = f64::max(hw(i) + 0.35, d.abs() + 0.5) - 1.3;
                if cd.abs() > edge {
                    let m = sign(cd) * (edge + 1.3 * ((cd.abs() - edge) / 1.3).tanh() - cd.abs()) * ahead_only;
                    x -= st.tz[i] as f64 * m;
                    z += st.tx[i] as f64 * m;
                }
            }
        }
        // Keep the distance after that move.
        let (ex, ez) = (x - p[0], z - p[2]);
        let least = r * 0.86;
        if ex * ex + ez * ez < least * least {
            let a = ex * tx + ez * tz;
            let off = f64::max(0.0, ex * ex + ez * ez - a * a);
            if self.cut || a.abs() > 0.6 {
                self.side = if a < 0.0 { -1.0 } else { 1.0 };
            }
            let m = f64::max(0.0, least * least - off).sqrt() * self.side - a;
            x += tx * m;
            z += tz * m;
        }

        // Slide sideways past trees and posts.
        let n = if vh > 2.0 { (vel[0] / vh, vel[2] / vh) } else { (sn, cs) };
        let ahead = 1.6 + vh * 0.22;
        let (mut left, mut right) = (0.0f64, 0.0f64);
        st.solids_near(x, z, ahead, |_, o| {
            if o.down.get() || o.y + o.h < y - 0.5 || o.y > y + 1.2 {
                return;
            }
            let (a, b) = (o.x - x, o.z - z);
            let t = (a * n.0 + b * n.1) / ahead;
            let w = 1.0 - t * t;
            let c = a * n.1 - b * n.0;
            let m = o.r + if o.r > 0.1 { 0.85 } else { 0.4 } - c.abs();
            if w > 0.0 && m > 0.0 {
                let m = m * w * w * (3.0 - 2.0 * w);
                if c > 0.0 { right = right.max(m) } else { left = left.max(m) }
            }
        });
        let push = (left - right) * if left > 0.05 && right > 0.05 { 0.5 } else { 1.0 };
        let push = self.lat.to(clamp(push, -1.8, 1.8), dt);
        x += n.1 * push;
        z -= n.0 * push;

        // Never into the ground, nor with a bank in the way.
        let land = |x: f64, z: f64| -> f64 {
            let g: Ground = st.ground(x, z);
            g.h.max(st.water)
        };
        let floor = land(x, z) + if far { 0.85 } else { 0.7 };
        let mut need = f64::max(0.0, floor - y);
        for k in 1..4 {
            let t = k as f64 / 4.0;
            let g = land(lerp(x, p[0], t), lerp(z, p[2], t)) + 0.32;
            need = need.max((g - lerp(y, p[1] + 1.15, t)) / (1.0 - t));
        }
        self.lift.w = if need > self.lift.x { 22.0 } else { 5.0 };
        y = (y + self.lift.to(need, dt).max(0.0)).max(floor - 0.3);
        let blocked = |x: f64, y: f64, z: f64, r: f64| {
            let mut hit = false;
            st.solids_near(x, z, r + 1.5, |_, o| {
                hit |= !o.down.get()
                    && o.y + o.h >= y - 0.35
                    && o.y <= y + 0.6
                    && hypot2(o.x - x, o.z - z) - o.r < r;
            });
            hit
        };
        let mut arm = 1.0;
        for _ in 0..30 {
            if !blocked(lerp(p[0], x, arm), y, lerp(p[2], z, arm), 0.5) {
                break;
            }
            arm -= 0.026;
        }
        let arm = f64::max(arm, lerp(0.7, 0.45, (look.sin()).abs()));
        self.arm.w = if arm < self.arm.x { 26.0 } else { 5.0 };
        let arm = self.arm.to(arm, dt).min(1.0);
        x = lerp(p[0], x, arm);
        z = lerp(p[2], z, arm);
        y = y.max(land(x, z) + 0.4);
        let e = DVec3::new(x - p[0], y - p[1], z - p[2]);
        let over = (1.0 - unit(l.dot(e).abs(), 1.3, 1.9)) * (1.0 - unit(f.dot(e).abs(), 2.6, 3.3));
        if over > 0.0 {
            y = y.max(p[1] + 2.3 * over);
        }

        let m = 1.0 - back;
        y += self.shake[0].x * 0.22 * m;
        let aim = lerp(lerp(1.2, 3.4, unit(vh, 0.0, 25.0)), if far { -1.5 } else { 0.5 }, back);
        let (ax, az) = (p[0] + sn * aim, p[2] + cs * aim);
        let ay = base + 1.12 + rise * 0.5 + slope * aim * facing;
        let yaw = (ax - x).atan2(az - z);
        let pitch = (ay - y).atan2(hypot2(ax - x, az - z))
            + self.pitch.to(-acc * 0.0016, dt)
            + self.shake[1].x * 0.055 * m;
        let lean = l.y.atan2(f64::max(0.2, u.y));
        let roll = self.roll.to(clamp(-lean * 0.22 - clamp(v.accel[0], -12.0, 12.0) * 0.0016, -0.06, 0.06), dt)
            + self.shake[2].x * 0.05 * m;
        let fov = self.fov.to(fov, dt);
        view(DVec3::new(x, y, z), DQuat::from_euler(EulerRot::YXZ, yaw, -pitch, -roll), fov, 0.14, false)
    }

    fn mounted(&mut self, st: &Stage, v: &Vehicle, dt: f64) -> View {
        let q = DQuat::from_array(v.quat);
        self.rigid = if self.cut { q } else { self.rigid.slerp(q, 1.0 - (-13.0 * dt).exp()) };
        let vh = hypot2(v.vel[0], v.vel[2]);
        let id = v.car.id.as_str();
        let (look, back) = self.turned();
        let (mut at, follow, yaw, pitch, roll, fov, near) = match self.mode {
            Mode::Cockpit => {
                let c = &crate::data::style(id).cockpit;
                let (eye, seat) = (c.eye, c.seat);
                let s = st.project(v.pos[0], v.pos[2], self.s).0;
                self.s = Some(s);
                let k = |a: f64| st.k[clamp(round(s + a), 0.0, (st.n - 1) as f64) as usize] as f64;
                let bend = (k(8.0 + vh * 0.55) + k(4.0 + vh * 0.25)) * 0.5;
                let look = clamp(
                    bend * lerp(5.0, 11.0, unit(vh, 5.0, 25.0))
                        + clamp(v.beta, -0.7, 0.7) * 0.3 * unit(v.forward_speed, 4.0, 10.0),
                    -0.3,
                    0.3,
                );
                let a = [clamp(v.accel[0], -14.0, 14.0), clamp(v.accel[1], -26.0, 26.0), clamp(v.accel[2], -14.0, 14.0)];
                let want = [
                    -a[0] * 0.003,
                    -a[1] * 0.0013,
                    -a[2] * 0.0032,
                    look,
                    clamp(a[0] * 0.0032, -0.04, 0.04),
                    clamp(a[1], -20.0, 20.0) * -9e-4 - clamp(a[2], -12.0, 12.0) * 0.0011,
                ];
                for (i, h) in self.head.iter_mut().enumerate() {
                    if self.cut {
                        h.set(if i == 3 { look } else { 0.0 });
                    }
                    h.to(want[i], dt);
                }
                let h = &self.head;
                (
                    DVec3::new(
                        eye[0] + clamp(h[0].x, -0.06, 0.06),
                        eye[1] + seat[0] + clamp(h[1].x, -0.045, 0.035),
                        eye[2] + seat[1] + clamp(h[2].x, -0.05, 0.06) + 0.12 * back,
                    ),
                    0.55,
                    -h[3].x,
                    seat[2] + h[5].x,
                    h[4].x,
                    54.0 + 5.0 * unit(vh, 15.0, 50.0),
                    0.05,
                )
            }
            Mode::Bonnet => {
                let e = crate::data::style(id).bonnet;
                let y = e[1] + self.shake[0].x * 0.1;
                (DVec3::new(e[0], y, e[2]), 0.35, 0.0, -0.03 + self.shake[1].x * 0.05, 0.0, 58.0 + 8.0 * unit(vh, 10.0, 52.0), 0.06)
            }
            Mode::WheelLeft | Mode::WheelRight => {
                let side = if self.mode == Mode::WheelLeft { 1.0 } else { -1.0 };
                let mut at = DVec3::new(side * (v.car.body.w / 2.0 + 0.4), 0.6, -0.18);
                let p = DVec3::from(v.pos) + q * at;
                at.y += (st.ground(p.x, p.z).h.max(st.water) + 0.28 - p.y).max(0.0);
                (at, 0.15, -side * 0.12, -0.09 + self.shake[1].x * 0.08, self.shake[2].x * 0.1, 58.0, 0.05)
            }
            Mode::Rear => (DVec3::new(0.0, v.car.body.h + 0.16, -0.72), 0.25, PI, -0.13, 0.0, 62.0, 0.06),
            _ => (
                DVec3::new(0.0, 0.52, v.car.body.l / 2.0 + 0.08),
                0.3,
                0.0,
                self.shake[1].x * 0.05,
                0.0,
                62.0 + 8.0 * unit(vh, 10.0, 52.0),
                0.06,
            ),
        };
        if matches!(self.mode, Mode::Bonnet | Mode::Bumper) {
            // Over the roof to look back, not through the car.
            let t = unit(look.abs(), 0.9, 2.2);
            let up = if self.mode == Mode::Bumper { (t * PI).sin() * 0.7 } else { 0.0 };
            at = at.lerp(DVec3::new(0.0, 1.62, -0.35), t) + DVec3::Y * up;
        }
        let yaw = yaw + look;
        let rot = q.slerp(self.rigid, follow) * DQuat::from_euler(EulerRot::YXZ, yaw, -pitch, -roll);
        view(DVec3::from(v.pos) + q * at, rot, fov, near, self.mode == Mode::Cockpit)
    }
}

/// A view by its angles in radians, `fov` in degrees.
pub(crate) fn level(pos: DVec3, yaw: f64, pitch: f64, roll: f64, fov: f64, near: f32) -> View {
    view(pos, DQuat::from_euler(EulerRot::YXZ, yaw, -pitch, -roll), fov, near, false)
}

/// `rot` turns +z into the viewing direction.
fn view(pos: DVec3, rot: DQuat, fov: f64, near: f32, inside: bool) -> View {
    let q = Quat::from_array(rot.as_quat().to_array());
    View {
        pos: pos.as_vec3(),
        axes: Mat3::from_cols(-(q * Vec3::X), q * Vec3::Y, q * Vec3::Z),
        fov: (fov as f32).to_radians(),
        near,
        inside,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Course;

    /// The stick turns the picture its own way in every camera, and the car stays in sight.
    #[test]
    fn around() {
        assert_eq!(glance([0.0, 0.0]), 0.0);
        assert_eq!(glance([0.0, 1.0]), 0.0);
        assert!((glance([1.0, 0.0]) - PI / 2.0).abs() < 1e-9 && (glance([-1.0, 0.0]) + PI / 2.0).abs() < 1e-9);
        assert!((glance([0.0, -1.0]).abs() - PI).abs() < 1e-9);
        assert!(glance([0.3, 0.0]) < 0.6);
        let at = |l, b, r| snap([l, b, r]).map(|a| (a / PI * 4.0).round());
        assert_eq!([at(false, false, false), at(true, false, true)], [None, None]);
        assert_eq!([at(true, false, false), at(false, false, true)], [Some(-2.0), Some(2.0)]);
        assert_eq!([at(false, true, false), at(true, true, false), at(false, true, true)], [Some(4.0), Some(-3.0), Some(3.0)]);
        let st = Stage::build(Course::of("forest"), false, true);
        let mut v = Vehicle::new(crate::data::car("halden"), &st, Default::default());
        for s in [60.0, 900.0, 2500.0] {
            v.reset(&st, s, 0.0);
            for mode in Mode::ALL {
                let mut c = Camera::new(mode);
                let f = c.update(&st, &v, 0.01).axes.z_axis;
                let mut at = |look: [f64; 2]| {
                    c.look = look;
                    let mut last = c.update(&st, &v, 1.0 / 60.0);
                    for _ in 0..180 {
                        let w = c.update(&st, &v, 1.0 / 60.0);
                        assert!(w.pos.distance(last.pos) < 1.6, "{mode:?} {look:?} at {s} jumps {}", w.pos.distance(last.pos));
                        assert!(w.pos.y as f64 > st.ground(w.pos.x as f64, w.pos.z as f64).h, "{mode:?} in the ground");
                        last = w;
                    }
                    last
                };
                let right = f.cross(Vec3::Y).normalize();
                assert!(at([1.0, 0.0]).axes.z_axis.dot(right) > 0.75, "{mode:?} right at {s}");
                assert!(at([-1.0, 0.0]).axes.z_axis.dot(right) < -0.75, "{mode:?} left at {s}");
                assert!(at([0.0, -1.0]).axes.z_axis.dot(f) < -0.75, "{mode:?} back at {s}");
                let w = at([0.0, 0.0]);
                assert!(w.axes.z_axis.dot(f) > 0.95, "{mode:?} ahead at {s}");
                if matches!(mode, Mode::Chase | Mode::Far) {
                    for look in [[1.0, 0.0], [-1.0, 0.0], [0.7, -0.7], [0.0, -1.0]] {
                        let w = at(look);
                        let to = Vec3::from(v.pos.map(|x| x as f32)) + Vec3::Y * 0.6 - w.pos;
                        assert!(to.normalize().dot(w.axes.z_axis) > 0.85 && to.length() > 2.0, "{mode:?} {look:?} at {s}: {to}");
                    }
                }
            }
        }
    }
}
