//! What goes over the line: locked packets, and where a car is.
use super::PROTO;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

const HEAD: [u8; 3] = [b'F', b'K', PROTO];
/// Letters and digits that are not mistaken for others.
const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
pub const CODE: usize = 8;
/// Trying out codes takes this much longer.
const ROUNDS: u32 = 200_000;

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("random numbers");
    b
}
pub fn new_code() -> String {
    random::<CODE>().iter().map(|b| LETTERS[*b as usize % 32] as char).collect()
}
/// As it is typed: small letters, spaces and dashes do not matter.
pub fn tidy(code: &str) -> String {
    let up = code.chars().map(|c| c.to_ascii_uppercase());
    up.filter(|c| c.is_ascii() && LETTERS.contains(&(*c as u8))).take(CODE).collect()
}

/// What follows from the code: the lock for everything sent, and the place in the table.
#[derive(Clone)]
pub struct Keys {
    lock: XChaCha20Poly1305,
    pub place: [u8; 32],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Me,
    Room,
    Pose,
    Poses,
    Bye,
    Full,
    /// Opens the way through a router.
    Knock,
    /// A guest lacks the host's car or road and asks for pieces of it.
    Want,
    Piece,
}
const KINDS: [Kind; 9] = [Kind::Me, Kind::Room, Kind::Pose, Kind::Poses, Kind::Bye, Kind::Full, Kind::Knock, Kind::Want, Kind::Piece];

pub struct Packet {
    pub from: u32,
    pub seq: u32,
    pub kind: Kind,
    pub body: Vec<u8>,
}
/// What came in cannot be read.
#[derive(Debug, PartialEq)]
pub enum Bad {
    /// From another version of the game.
    Version,
    Other,
}

impl Keys {
    pub fn new(code: &str) -> Keys {
        let mut b = [0; 64];
        pbkdf2::pbkdf2_hmac::<sha2::Sha512>(code.as_bytes(), b"scandinavian flick", ROUNDS, &mut b);
        let (lock, place) = b.split_at(32);
        Keys { lock: XChaCha20Poly1305::new_from_slice(lock).unwrap(), place: place.try_into().unwrap() }
    }
    pub fn lock(&self, plain: &[u8]) -> Vec<u8> {
        let n: [u8; 24] = random();
        let mut o = [&HEAD[..], &n].concat();
        o.extend(self.lock.encrypt(&XNonce::from(n), Payload { msg: plain, aad: &HEAD }).expect("short enough"));
        o
    }
    pub fn unlock(&self, b: &[u8]) -> Result<Vec<u8>, Bad> {
        let b = match b.strip_prefix(&HEAD) {
            Some(b) => b,
            None if b.starts_with(&HEAD[..2]) => return Err(Bad::Version),
            None => return Err(Bad::Other),
        };
        let (n, b) = b.split_at_checked(24).ok_or(Bad::Other)?;
        let n: [u8; 24] = n.try_into().unwrap();
        self.lock.decrypt(&XNonce::from(n), Payload { msg: b, aad: &HEAD }).map_err(|_| Bad::Other)
    }
    pub fn seal(&self, from: u32, seq: u32, kind: Kind, body: &[u8]) -> Vec<u8> {
        self.lock(&[&from.to_le_bytes()[..], &seq.to_le_bytes(), &[kind as u8], body].concat())
    }
    pub fn open(&self, b: &[u8]) -> Result<Packet, Bad> {
        let b = self.unlock(b)?;
        let (h, body) = b.split_at_checked(9).ok_or(Bad::Other)?;
        let n = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
        Ok(Packet { from: n(0), seq: n(4), kind: *KINDS.get(h[8] as usize).ok_or(Bad::Other)?, body: body.into() })
    }
}

/// Where a car is, by its own clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Seconds driven since its game went to the start.
    pub t: f32,
    pub pos: [f32; 3],
    pub quat: [f32; 4],
    pub steer: f32,
    pub hands: Pedals,
}
/// What the driver does and how the engine turns, for those who watch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pedals {
    pub rpm: f32,
    pub gas: f32,
    pub brake: f32,
    /// -1 is reverse.
    pub gear: i8,
    pub hand: bool,
    pub lamps: bool,
}
impl Pedals {
    fn bytes(&self) -> [u8; 5] {
        let [a, b] = (self.rpm.clamp(0.0, 20000.0) as u16).to_le_bytes();
        let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let gear = (self.gear.clamp(-1, 14) + 1) as u8;
        [a, b, part(self.gas), part(self.brake), gear | (self.hand as u8) << 4 | (self.lamps as u8) << 5]
    }
    fn read(b: &[u8; 5]) -> Pedals {
        Pedals {
            rpm: (u16::from_le_bytes([b[0], b[1]]) as f32).min(20000.0),
            gas: b[2] as f32 / 255.0,
            brake: b[3] as f32 / 255.0,
            // A car has six at most.
            gear: ((b[4] & 15) as i8 - 1).min(6),
            hand: b[4] & 16 != 0,
            lamps: b[4] & 32 != 0,
        }
    }
}
impl Pose {
    pub const SIZE: usize = 31;
    pub fn bytes(&self) -> [u8; Pose::SIZE] {
        let mut o = [0; Pose::SIZE];
        for (i, v) in [self.t, self.pos[0], self.pos[1], self.pos[2]].iter().enumerate() {
            o[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        let small = |v: f32| ((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes();
        for (i, q) in self.quat.iter().enumerate() {
            o[16 + i * 2..18 + i * 2].copy_from_slice(&small(*q));
        }
        o[24..26].copy_from_slice(&small(self.steer));
        o[26..].copy_from_slice(&self.hands.bytes());
        o
    }
    pub fn read(b: &[u8]) -> Option<Pose> {
        let b: &[u8; Pose::SIZE] = b.try_into().ok()?;
        let f = |i: usize| f32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let s = |i: usize| i16::from_le_bytes([b[i], b[i + 1]]) as f32 / 32767.0;
        let p = Pose { t: f(0), pos: [f(4), f(8), f(12)], quat: [s(16), s(18), s(20), s(22)], steer: s(24), hands: Pedals::read(b[26..].try_into().unwrap()) };
        let sane = p.t.is_finite() && p.pos.iter().all(|v| v.abs() < 1e6) && p.quat.iter().map(|q| q * q).sum::<f32>() > 0.5;
        sane.then_some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codes() {
        let c = new_code();
        assert_eq!((c.len(), tidy(&c)), (CODE, c.clone()));
        assert_eq!(tidy(" abcd-efgh9 "), "ABCDEFGH");
        assert_eq!(tidy("öä01io"), "");
    }
    #[test]
    fn locks() {
        let (a, b) = (Keys::new("ABCDEFGH"), Keys::new("ABCDEFGJ"));
        let p = a.seal(7, 9, Kind::Room, b"hello");
        let o = a.open(&p).unwrap();
        assert_eq!((o.from, o.seq, o.kind, &o.body[..]), (7, 9, Kind::Room, &b"hello"[..]));
        assert_eq!(b.open(&p).err(), Some(Bad::Other));
        for i in 0..p.len() {
            let mut q = p.clone();
            q[i] ^= 1;
            assert!(a.open(&q).is_err(), "{i}");
            assert!(a.open(&p[..i]).is_err(), "{i}");
        }
        let mut q = p.clone();
        q[2] += 1;
        assert_eq!(a.open(&q).err(), Some(Bad::Version));
    }
    #[test]
    fn poses() {
        let hands = Pedals { rpm: 6543.0, gas: 1.0, brake: 0.0, gear: -1, hand: true, lamps: true };
        let p = Pose { t: 12.5, pos: [1234.5, -3.25, 9000.0], quat: [0.5, -0.5, 0.5, 0.5], steer: -0.3, hands };
        let q = Pose::read(&p.bytes()).unwrap();
        assert_eq!((q.t, q.pos, q.hands), (p.t, p.pos, hands));
        assert!(p.quat.iter().zip(&q.quat).all(|(a, b)| (a - b).abs() < 1e-4) && (p.steer - q.steer).abs() < 1e-4);
        assert_eq!(Pose::read(&[0; Pose::SIZE]), None);
        assert_eq!(Pose::read(&Pose { t: f32::NAN, ..p }.bytes()), None);
        assert_eq!(Pose::read(&Pose { pos: [f32::INFINITY; 3], ..p }.bytes()), None);
        assert_eq!(Pose::read(&[1; 5]), None);
    }
}
