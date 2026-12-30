//! Tables exported from the original game by `tools/export.cjs`, and the cars.
use crate::asset::Asset;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock, RwLock};

#[derive(Deserialize)]
pub struct PropDef {
    /// Mass in kg; zero is immovable.
    pub m: f64,
    /// Work it takes to bend its post and tear it out of the ground, in kJ.
    #[serde(default)]
    pub hold: f64,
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

/// Where a model touches the ground, and the box around it; written by `examples/check --feet`.
#[derive(Deserialize, serde::Serialize, Clone, Debug, PartialEq)]
pub struct Foot {
    pub feet: Vec<[f64; 3]>,
    pub lo: [f64; 3],
    pub hi: [f64; 3],
    /// Points all over a rock.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skin: Vec<[f64; 3]>,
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
table!(FEET, std::collections::BTreeMap<String, Foot>, "feet.json");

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
    /// The name of its folder.
    #[serde(skip)]
    pub id: String,
    /// Its place in the garage; steps of ten leave room between.
    pub order: u32,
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
table!(TYRES, HashMap<String, TyreSet>, "tyres.json");
table!(SURFACES, Surfaces, "surfaces.json");

/// Everything that belongs to a car, from its folder in `assets/cars`.
pub struct Kit {
    pub car: Car,
    pub style: Style,
    pub sound: crate::audio::engine::Spec,
    pub structure: Structure,
    /// The computer's times with it, by road (`braus-fwd`, `braus-rev-rain`) and tyre, where the road has none.
    pub times: HashMap<String, HashMap<String, [f64; 4]>>,
    asset: &'static Asset,
    sum: OnceLock<u64>,
    whole: OnceLock<Vec<u8>>,
}
impl Kit {
    fn new(asset: &'static Asset) -> Result<Kit, String> {
        asset.needs(&crate::asset::CAR)?;
        let mut car: Car = asset.json("car.json")?;
        car.id = asset.id.clone();
        let style: Style = asset.json("look.json")?;
        style.paint.check()?;
        let times = if asset.has("times.json") { asset.json("times.json")? } else { HashMap::new() };
        Ok(Kit { car, style, sound: asset.json("engine.json")?, structure: asset.json("damage.json")?, times, asset, sum: OnceLock::new(), whole: OnceLock::new() })
    }
    /// The large files, read when they are needed.
    pub fn read(&self, name: &str) -> Vec<u8> {
        self.asset.read(name).unwrap_or_else(|e| panic!("{}: {e}", self.car.id))
    }
    /// To compare with those of others, and to send.
    pub fn sum(&self) -> u64 {
        *self.sum.get_or_init(|| self.asset.sum("cars"))
    }
    pub fn whole(&self) -> &[u8] {
        self.whole.get_or_init(|| self.asset.whole("cars", vec![]))
    }
    pub fn body(&self) -> crate::render::glb::Model {
        crate::render::glb::Model::read(&self.read("body.model"))
    }
}
/// The complete cars of a folder, in order.
pub fn cars_in(dir: &std::path::Path) -> Vec<Kit> {
    let mut all = crate::asset::all(dir, Kit::new);
    all.sort_by(|a, b| (a.car.order, &a.car.id).cmp(&(b.car.order, &b.car.id)));
    all
}
static GARAGE: LazyLock<Vec<Kit>> = LazyLock::new(|| {
    let all = cars_in("assets/cars".as_ref());
    assert!(!all.is_empty(), "no complete car in assets/cars");
    all
});
pub static CARS: LazyLock<Vec<&'static Car>> = LazyLock::new(|| GARAGE.iter().map(|k| &k.car).collect());

static LENT: RwLock<Vec<&'static Kit>> = RwLock::new(vec![]);
/// Takes a car from somebody else.
pub(crate) fn borrow(a: &'static Asset, sum: u64) -> Result<(), String> {
    if a.sum("cars") != sum {
        return Err("this is something else".into());
    }
    let k: &'static Kit = Box::leak(Box::new(Kit::new(a)?));
    // Both are read before anything is locked: a mistake in them stops this thread.
    k.body();
    crate::vehicle::skin::SkinData::parse(&k.read("skin.bin"));
    LENT.write().unwrap().push(k);
    Ok(())
}
/// A car that is here, own or lent.
pub fn find(id: &str) -> Option<&'static Kit> {
    GARAGE.iter().find(|k| k.car.id == id).or_else(|| LENT.read().unwrap().iter().copied().find(|k| k.car.id == id))
}
/// Looks a car up by id, falling back to the first.
pub fn kit(id: &str) -> &'static Kit {
    find(id).unwrap_or(&GARAGE[0])
}
pub fn car(id: &str) -> &'static Car {
    &kit(id).car
}
pub fn style(id: &str) -> &'static Style {
    &kit(id).style
}

/// A colour, written `#rrggbb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Rgb(pub u32);
impl TryFrom<String> for Rgb {
    type Error = String;
    fn try_from(s: String) -> Result<Rgb, String> {
        let n = s.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
        n.map(Rgb).ok_or(format!("{s} is no colour like #c21d02"))
    }
}
impl Rgb {
    pub fn parts(self) -> [u8; 3] {
        [(self.0 >> 16) as u8, (self.0 >> 8) as u8, self.0 as u8]
    }
}
/// How a car looks, and what the pictures and views of it need to know.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Style {
    pub paint: crate::livery::Paint,
    pub cockpit: Cockpit,
    pub bonnet: [f64; 3],
    pub glass: Glass,
    /// For each wiper the middles of its arm and its blade in the model.
    pub wipers: Vec<[[f32; 3]; 2]>,
    pub pod: Lamps,
    /// Of the brake lamps.
    pub tail_height: f32,
    /// The tail lamps get brighter too when it brakes.
    pub brake_in_tail: bool,
    /// Compression after which the drawn suspension gives less, metres.
    pub bump: f32,
    pub shell: Rgb,
    /// Of the paint that flies off in a crash.
    pub chips: [Rgb; 2],
    /// Its picture's size, and whether it has a trip meter; none has no drawn dashboard.
    pub dash: Option<Panel>,
    /// How far the driver's elbows stand out.
    pub shoulder: f32,
    pub needles: Needles,
    /// Size of the flames from the exhaust.
    pub backfire: f32,
}
#[derive(Deserialize)]
pub struct Cockpit {
    pub eye: [f64; 3],
    /// Height, length and pitch for the seat.
    pub seat: [f64; 3],
}
/// Foot of the windscreen, and how high it goes for each metre along the glass.
#[derive(Deserialize)]
pub struct Glass {
    pub foot: f32,
    pub high: f32,
}
/// When it carries its extra lamps.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lamps {
    Always,
    Night,
}
#[derive(Deserialize)]
pub struct Panel {
    pub size: [u32; 2],
    pub tripmeter: bool,
}
#[derive(Deserialize)]
pub struct Needles {
    /// Angle at nothing, how far they go from there, and how much more at most.
    pub first: f32,
    pub sweep: f32,
    pub past: f32,
    /// Each lies turned in the model by an angle of its own.
    pub own: bool,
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
    &kit(id).structure
}
