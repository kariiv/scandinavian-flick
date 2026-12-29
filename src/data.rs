//! Tables exported from the original game by `tools/export.cjs`.
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Deserialize)]
pub struct PropDef {
    /// Mass in kg; zero is immovable.
    pub m: f64,
    pub h: f64,
    /// Collision cylinders: x, z, radius.
    pub s: Vec<[f64; 3]>,
}
#[derive(Deserialize)]
pub struct PersonDef {
    pub n: String,
    pub se: String,
    pub p: String,
}
#[derive(Deserialize)]
pub struct TreeDef {
    pub h: f64,
    pub r: f64,
    pub c: f64,
    pub sap: bool,
}
#[derive(Deserialize)]
pub struct RockDef {
    pub size: [f64; 3],
    pub r: f64,
    pub h: f64,
}

macro_rules! table {
    ($name:ident, $ty:ty, $file:literal) => {
        pub static $name: LazyLock<$ty> = LazyLock::new(|| {
            serde_json::from_slice(&crate::built_in!($file)).expect($file)
        });
    };
}
table!(PROPS, HashMap<String, PropDef>, "props.json");
table!(PEOPLE, Vec<PersonDef>, "people.json");
table!(TREES, HashMap<String, TreeDef>, "trees.json");
table!(ROCKS, HashMap<String, RockDef>, "rocks.json");

#[derive(Deserialize)]
pub struct Body {
    #[serde(rename = "L")]
    pub l: f64,
    #[serde(rename = "W")]
    pub w: f64,
    #[serde(rename = "H")]
    pub h: f64,
    pub clearance: f64,
    #[serde(rename = "wingY")]
    pub wing_y: f64,
    #[serde(rename = "wingZ")]
    pub wing_z: f64,
}
#[derive(Deserialize)]
pub struct Cg {
    pub y: f64,
    pub z: f64,
}
#[derive(Deserialize)]
pub struct Inertia {
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WheelDef {
    pub radius: f64,
    pub width: f64,
    pub inertia: f64,
    pub unsprung_f: f64,
    pub unsprung_r: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Susp {
    pub k_f: f64,
    pub k_r: f64,
    pub arb_f: f64,
    pub arb_r: f64,
    pub bump_f: f64,
    pub bump_r: f64,
    pub reb_f: f64,
    pub reb_r: f64,
    pub knee: f64,
    pub high: f64,
    pub bump: f64,
    pub droop: f64,
    pub stop_at: f64,
    pub stop_k: f64,
    pub stop_c: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TyreDef {
    pub kv: f64,
    pub cv: f64,
    pub grip_f: f64,
    pub grip_r: f64,
    pub rear_bite: f64,
    pub load_sens: f64,
}
#[derive(Deserialize)]
pub struct Steer {
    pub lock: f64,
    pub ratio: f64,
    pub rate: f64,
    pub counter: f64,
    pub ackermann: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineDef {
    pub idle: f64,
    pub redline: f64,
    pub limiter: f64,
    pub inertia: f64,
    pub axis: String,
    /// Torque curve: rpm, Nm.
    pub curve: Vec<[f64; 2]>,
    pub friction: [f64; 3],
    pub na: f64,
    pub turbo_lag: f64,
    pub als: f64,
    pub launch_rpm: f64,
    pub shift_rpm: f64,
    pub clutch: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gears {
    pub ratios: [f64; 6],
    pub reverse: f64,
    #[serde(rename = "final")]
    pub final_drive: f64,
    pub shift_up: f64,
    pub shift_down: f64,
    pub eff: f64,
}
#[derive(Deserialize)]
pub struct Lsd {
    pub preload: f64,
    pub ramp: f64,
    pub coast: f64,
}
#[derive(Deserialize)]
pub struct Diff {
    /// Share of torque to the front; zero for rear-wheel drive.
    pub split: f64,
    pub front: Lsd,
    pub centre: Lsd,
    pub rear: Lsd,
}
#[derive(Deserialize)]
pub struct Brakes {
    pub max: f64,
    pub bias: f64,
    pub hand: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Aero {
    pub cd_a: f64,
    pub cl_f: f64,
    pub cl_r: f64,
    pub y: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bars {
    pub difficulty: f64,
}
/// What the garage says about a car.
#[derive(Deserialize)]
pub struct Stats {
    pub power: String,
    pub torque: String,
    pub weight: String,
    pub drive: String,
    pub engine: String,
    pub gearbox: String,
    pub bars: Bars,
    pub blurb: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Car {
    pub id: String,
    pub name: String,
    pub year: String,
    pub stats: Stats,
    pub body: Body,
    pub wheelbase: f64,
    pub track_f: f64,
    pub track_r: f64,
    pub mass: f64,
    pub crew: f64,
    pub cg: Cg,
    pub inertia: Inertia,
    pub wheel: WheelDef,
    pub susp: Susp,
    pub tyre: TyreDef,
    pub steer: Steer,
    pub engine: EngineDef,
    pub gears: Gears,
    pub diff: Diff,
    pub brakes: Brakes,
    pub aero: Aero,
}
#[derive(Clone, Deserialize)]
pub struct TyreSet {
    pub id: String,
    pub name: String,
    pub course: String,
    pub about: String,
    /// Grip multiplier per surface.
    pub grip: [f64; 8],
    pub wear: f64,
    pub puncture: f64,
    /// How it copes with rain, next to the soft tyre.
    #[serde(default = "whole")]
    pub rain: f64,
    /// `grip` is that on a wet road.
    #[serde(skip)]
    pub wet: bool,
}
fn whole() -> f64 {
    1.0
}
/// What rain leaves of the grip of each surface.
const WET: [f64; 8] = [0.9, 0.93, 0.8, 1.0, 0.92, 1.0, 0.77, 0.94];
impl TyreSet {
    /// The same tyre in this weather. All that reads its grip, the car, the computer and the mixed
    /// ground, then finds the road as it is.
    pub fn on(&self, light: &str) -> TyreSet {
        let mut t = self.clone();
        if light == "rain" {
            t.wet = true;
            t.grip = std::array::from_fn(|i| self.grip[i] * WET[i] * self.rain);
        }
        t
    }
}
/// How a tyre behaves on a surface.
#[derive(Clone, Copy, Deserialize)]
pub struct TyreModel {
    pub px: f64,
    pub py: f64,
    pub a: f64,
    pub p: f64,
    pub plough: f64,
    pub ls: f64,
    pub lx: f64,
    pub ly: f64,
    pub bk: f64,
    pub bc: f64,
    pub bm: f64,
}
#[derive(Deserialize)]
pub struct SurfaceBase {
    pub loose: f64,
}
#[derive(Deserialize)]
pub struct Surfaces {
    pub model: [TyreModel; 8],
    pub base: [SurfaceBase; 8],
}
table!(CARS, Vec<Car>, "cars.json");
table!(TYRES, HashMap<String, TyreSet>, "tyres.json");
table!(SURFACES, Surfaces, "surfaces.json");

/// Looks a car up by id, falling back to the first.
pub fn car(id: &str) -> &'static Car {
    CARS.iter().find(|c| c.id == id).unwrap_or(&CARS[0])
}

/// A box in car axes: x left, y up, z forward.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Bounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}
#[derive(Deserialize)]
pub struct CellDef {
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// Normal and distance; inside when `n · p <= d`.
    pub planes: Vec<[f64; 4]>,
}
#[derive(Deserialize)]
pub struct CoreDef {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub block: Option<[f64; 2]>,
}
#[derive(Deserialize)]
pub struct MountDef {
    pub p: [f64; 3],
    pub to: String,
    /// In kN.
    pub strength: f64,
    pub kind: String,
}
#[derive(Deserialize)]
pub struct HingeDef {
    pub a: [f64; 3],
    pub b: [f64; 3],
    /// Degrees.
    pub open: [f64; 2],
    #[serde(rename = "axisSign")]
    pub axis_sign: f64,
}
#[derive(Deserialize)]
pub struct PartDef {
    pub parent: Option<String>,
    pub mass: f64,
    #[serde(rename = "box")]
    pub bounds: Bounds,
    pub kind: String,
    pub sheet: String,
    #[serde(default)]
    pub fold_m: f64,
    #[serde(default)]
    pub tear: f64,
    #[serde(default, rename = "yield")]
    pub yields: f64,
    #[serde(default)]
    pub mounts: Vec<MountDef>,
    #[serde(default)]
    pub behind: Vec<String>,
    #[serde(default)]
    pub drag: f64,
    pub hinge: Option<HingeDef>,
    #[serde(default)]
    pub latch: Vec<[f64; 3]>,
    pub core: Option<CoreDef>,
}
#[derive(Deserialize)]
pub struct SuspDef {
    #[serde(rename = "armIn")]
    pub arm_in: [[f64; 3]; 2],
    #[serde(rename = "strutTop")]
    pub strut_top: [f64; 3],
    #[serde(rename = "rodIn")]
    pub rod_in: [f64; 3],
    #[serde(rename = "rodOut")]
    pub rod_out: [f64; 3],
    pub ball: [f64; 3],
    pub hub: [f64; 3],
}
/// How a car is built, for crashes.
#[derive(Deserialize)]
pub struct Structure {
    pub cell: CellDef,
    pub parts: indexmap::IndexMap<String, PartDef>,
    pub susp: HashMap<String, SuspDef>,
}
pub fn structure(id: &str) -> &'static Structure {
    static ALL: LazyLock<HashMap<&str, Structure>> = LazyLock::new(|| {
        [
            ("halden", crate::built_in!("halden.damage.json")),
            ("tarn", crate::built_in!("tarn.damage.json")),
            ("vesper", crate::built_in!("vesper.damage.json")),
        ]
        .into_iter()
        .map(|(id, s)| (id, serde_json::from_slice(&s).expect(id)))
        .collect()
    });
    &ALL[id]
}
