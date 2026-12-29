//! Crash damage in a form that can be kept between stages, the same as the original writes.
use serde::{Deserialize, Serialize};
use indexmap::IndexMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Wreck {
    pub v: u32,
    pub frame: Option<Metal>,
    pub faults: Machinery,
    /// How far each zone is pushed in, metres.
    pub zones: Vec<f64>,
    pub parts: IndexMap<String, Mark>,
    /// Packed nodes, broken fixings as bits, stress in thousandths.
    pub skin: IndexMap<String, (String, u64, i64)>,
}
/// The structure, in thousandths.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Metal {
    pub u: Vec<i32>,
    #[serde(rename = "L")]
    pub l: Vec<i32>,
    pub dead: Vec<usize>,
    pub gone: Vec<usize>,
    pub home: Vec<i32>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Machinery {
    pub h: IndexMap<String, f64>,
    pub flat: [f64; 4],
    pub lost: [f64; 4],
    pub gear: Vec<u8>,
    pub rub: [f64; 4],
    pub shred: [f64; 4],
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub base: IndexMap<String, f64>,
    pub temp: f64,
    pub coolant: f64,
    pub oil: f64,
    pub goil: f64,
    pub fuel: f64,
    pub fluid: f64,
    pub gasket: f64,
    pub bearing: f64,
    /// Empty, `smashed`, `seized` or `fuel`.
    pub dead: String,
    pub open: f64,
    pub wing: f64,
    pub view: f64,
    #[serde(rename = "gearLost")]
    pub gear_lost: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Mark {
    /// 1 hangs on, 2 gone, 3 crazed glass.
    Is(u8),
    Crack(Vec<f64>),
}

/// Jobs that also straighten metal: the zone, and the block of the engine or gearbox.
pub(super) fn zone_of(job: &str) -> Option<u8> {
    ["front", "rear", "side_L", "side_R", "roof"].iter().position(|j| *j == job).map(|i| i as u8)
}
/// The machinery a job puts right.
pub(super) fn machinery(job: &str) -> Vec<String> {
    let list = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    match job {
        "radiator" => list(&["radiator", "fan"]),
        "driveline" => list(&["driveshaft", "diff_R"]),
        "lights" => list(&["lamp_HL", "lamp_HR", "lamp_TL", "lamp_TR"]),
        "front" | "rear" | "side_L" | "side_R" | "roof" | "glass" => vec![],
        j => match j.strip_prefix("corner_") {
            Some(w) => ["arm", "strut", "rod", "shaft", "brake", "tyre"].iter().map(|k| format!("{k}_{w}")).collect(),
            None => list(&[j]),
        },
    }
}
pub(super) fn wheel_of(job: &str) -> Option<usize> {
    ["corner_FL", "corner_FR", "corner_RL", "corner_RR"].iter().position(|j| *j == job)
}

/// To a number of thousandths.
pub(super) fn mil(x: f64) -> f64 {
    crate::jsmath::round(x * 1e3) / 1e3
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub(super) fn to_text(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            s.push(if k <= c.len() { LETTERS[(n >> (18 - 6 * k)) as usize & 63] as char } else { '=' });
        }
    }
    s
}
pub(super) fn from_text(s: &str) -> Vec<u8> {
    let (mut out, mut n, mut bits) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for c in s.bytes() {
        let Some(v) = LETTERS.iter().position(|l| *l == c) else { continue };
        n = n << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn text() {
        for (b, t) in [("", ""), ("M", "TQ=="), ("Ma", "TWE="), ("Man", "TWFu"), ("Many hands", "TWFueSBoYW5kcw==")] {
            assert_eq!(super::to_text(b.as_bytes()), t);
            assert_eq!(super::from_text(t), b.as_bytes());
        }
    }
}
