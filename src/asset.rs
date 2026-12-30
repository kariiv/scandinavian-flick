//! Cars and roads are folders in `assets`: `assets/cars/ID` and `assets/roads/ID` hold all that belongs to one
//! of them, and the game finds by itself which there are. One with something missing is left out, and the
//! game says what is missing. What a host lends for a game together gets a name of its own (`tarn~SUM`): it is
//! only added, never put in place of something, is in no list to choose from, and is gone when the program ends. Instead of a folder there can be one file,
//! `ID.bundle`, with the same contents. A file `NAME.br` is the packed form of `NAME`.
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What a car must have, and what more it may have.
pub const CAR: [&str; 6] = ["car.json", "look.json", "engine.json", "damage.json", "body.model", "skin.bin"];
pub const CAR_MORE: [&str; 1] = ["times.json"];
/// The same for a road.
pub const ROAD: [&str; 4] = ["road.json", "times.json", "land.road", "things.json"];
pub const ROAD_MORE: [&str; 1] = [HILLS];
/// The land beyond the edge of a road, only to look at.
pub const HILLS: &str = "hills.road";

const MARK: &[u8; 4] = b"FLB1";
/// No file of a bundle is larger than this, packed or not.
const MOST: usize = 64 << 20;

enum From {
    Folder(PathBuf),
    Bundle(BTreeMap<String, Vec<u8>>),
}
/// All that belongs to one car or road.
pub struct Asset {
    pub id: String,
    from: From,
    /// Not 0 if it came with buildings of its own: their names get this number.
    pub lender: u64,
}
impl Asset {
    pub fn folder(path: &Path) -> Asset {
        Asset { id: path.file_name().unwrap_or_default().to_string_lossy().into(), from: From::Folder(path.into()), lender: 0 }
    }
    fn raw(&self, name: &str) -> Option<Vec<u8>> {
        match &self.from {
            From::Folder(p) => std::fs::read(p.join(name)).ok(),
            From::Bundle(b) => b.get(name).cloned(),
        }
    }
    pub fn has(&self, name: &str) -> bool {
        let is = |n: &str| match &self.from {
            From::Folder(p) => p.join(n).is_file(),
            From::Bundle(b) => b.contains_key(n),
        };
        is(name) || is(&format!("{name}.br"))
    }
    /// The contents of a file, unpacked.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        if let Some(b) = self.raw(name) {
            return Ok(b);
        }
        let b = self.raw(&format!("{name}.br")).ok_or(format!("{name} is missing"))?;
        crate::pack::open_most(&b, MOST).map_err(|e| format!("{name}: {e}"))
    }
    pub fn json<T: DeserializeOwned>(&self, name: &str) -> Result<T, String> {
        serde_json::from_slice(&self.read(name)?).map_err(|e| format!("{name}: {e}"))
    }
    pub fn needs(&self, names: &[&str]) -> Result<(), String> {
        let gone: Vec<_> = names.iter().copied().filter(|n| !self.has(n)).collect();
        if gone.is_empty() { Ok(()) } else { Err(format!("{} missing", gone.join(", "))) }
    }
}

fn names(kind: &str) -> Vec<&'static str> {
    if kind == "cars" { CAR.into_iter().chain(CAR_MORE).collect() } else { ROAD.into_iter().chain(ROAD_MORE).collect() }
}
/// What more there may be in the bundle of a road: its buildings and what they are made of.
fn extra(kind: &str, name: &str) -> bool {
    let p: Vec<&str> = name.split('/').collect();
    kind == "roads"
        && match p[..] {
            ["homes", id, f] => plain(id) && crate::stage::homes::FILES.contains(&f),
            ["surfaces", f] => f.strip_suffix(".webp").is_some_and(plain),
            _ => false,
        }
}
/// The sum of files with their names.
pub fn sum_of(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> u64 {
    let mut h = Sha256::new();
    for (n, b) in files {
        h.update(n);
        h.update((b.len() as u64).to_le_bytes());
        h.update(b);
    }
    u64::from_le_bytes(h.finalize()[..8].try_into().unwrap())
}
impl Asset {
    /// The buildings in the bundle of a road.
    pub fn homes(&self) -> Vec<String> {
        let From::Bundle(b) = &self.from else { return vec![] };
        b.keys().filter_map(|k| k.strip_prefix("homes/")?.strip_suffix("/home.json").map(String::from)).collect()
    }
    /// Two with the same sum drive the same. The rivals' times and the view do not matter for that.
    pub fn sum(&self, kind: &str) -> u64 {
        let files = names(kind).into_iter().filter(|n| !["times.json", HILLS].contains(n));
        sum_of(files.filter_map(|n| Some((n.to_string(), self.read(n).ok()?))))
    }
    /// The whole of it as one file, with everything as packed as it is here, and more files.
    pub fn whole(&self, kind: &str, more: Vec<(String, Vec<u8>)>) -> Vec<u8> {
        let files = names(kind).into_iter().filter_map(|n| {
            let br = format!("{n}.br");
            self.raw(n).map(|b| (n.to_string(), b)).or_else(|| self.raw(&br).map(|b| (br, b)))
        });
        bundle(kind, source(&self.id), &files.chain(more).collect::<Vec<_>>())
    }
}

/// The name that something lent has where it comes from; others keep theirs.
pub fn source(id: &str) -> &str {
    id.split('~').next().unwrap()
}
pub fn lent(id: &str) -> bool {
    id.contains('~')
}
pub fn lent_name(id: &str, sum: u64) -> String {
    format!("{id}~{sum:016x}")
}
/// Takes in what a host lends: `which` is 0 for a car and 1 for a road. It is read as a whole here, so that
/// a broken file is found now and not on the stage. This takes a moment.
pub fn borrow(b: &[u8], which: u8, id: &str, sum: u64) -> Result<(), String> {
    let (kind, mut a) = open(b)?;
    if kind != KINDS[which as usize & 1] || a.id != id {
        return Err("this is something else".into());
    }
    a.id = lent_name(id, sum);
    if a.lender != 0 {
        a.lender = sum;
    }
    let a: &'static Asset = Box::leak(Box::new(a));
    // Models and land are read by code that stops at a mistake.
    std::panic::catch_unwind(|| if which == 0 { crate::data::borrow(a, sum) } else { crate::rally::borrow(a, sum) }).map_err(|_| "it is damaged".to_string())?
}
pub const KINDS: [&str; 2] = ["cars", "roads"];

/// Whether it can be the name of a folder everywhere.
fn plain(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// Every complete car or road in a folder. `make` reads one and says what is wrong with it.
pub fn all<T>(dir: &Path, make: impl Fn(&'static Asset) -> Result<T, String>) -> Vec<T> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).collect();
    // Of a folder and a bundle with one name the folder counts: it comes first.
    paths.sort();
    let mut seen: Vec<String> = vec![];
    let mut to = vec![];
    for p in paths {
        let id = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let bundle = p.extension().is_some_and(|e| e == "bundle");
        if !(bundle || p.is_dir()) || id.starts_with('.') || seen.contains(&id) {
            continue;
        }
        let got = if !plain(&id) {
            Err("its name may have only a to z, 0 to 9 and _".into())
        } else if bundle {
            std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| open(&b)).and_then(|(_, a)| if a.id == id { Ok(a) } else { Err(format!("this is {}", a.id)) })
        } else {
            Ok(Asset::folder(&p))
        };
        match got.and_then(|a| make(Box::leak(Box::new(a)))) {
            Ok(t) => {
                seen.push(id);
                to.push(t);
            }
            Err(e) => eprintln!("{} is left out: {e}", p.display()),
        }
    }
    to
}

/// One file with all of a car (`cars`) or road (`roads`); each file goes in as it is, packed or not.
pub fn bundle(kind: &str, id: &str, files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut b = MARK.to_vec();
    let mut put = |v: &[u8]| {
        b.extend((v.len() as u32).to_le_bytes());
        b.extend(v);
    };
    put(kind.as_bytes());
    put(id.as_bytes());
    for (name, v) in files {
        put(name.as_bytes());
        put(v);
    }
    let sum = Sha256::digest(&b);
    b.extend(sum);
    b
}
/// Takes a bundle apart: its kind, `cars` or `roads`, and what is in it. Nothing in it is trusted.
pub fn open(b: &[u8]) -> Result<(&'static str, Asset), String> {
    let broken = || "the bundle is broken".to_string();
    let (body, sum) = b.len().checked_sub(32).map(|n| b.split_at(n)).ok_or_else(broken)?;
    if !body.starts_with(MARK) || Sha256::digest(body)[..] != *sum {
        return Err(broken());
    }
    let mut rest = &body[4..];
    let mut take = |most: usize| -> Result<Option<&[u8]>, String> {
        if rest.is_empty() {
            return Ok(None);
        }
        let (n, r) = rest.split_first_chunk::<4>().ok_or_else(broken)?;
        let n = u32::from_le_bytes(*n) as usize;
        if n > most || n > r.len() {
            return Err(broken());
        }
        rest = &r[n..];
        Ok(Some(&r[..n]))
    };
    let mut word = |most| take(most).and_then(|w| w.ok_or_else(broken)).and_then(|w| String::from_utf8(w.into()).map_err(|_| broken()));
    let (kind, id) = (word(8)?, word(32)?);
    let kind = KINDS.into_iter().find(|k| *k == kind).ok_or_else(broken)?;
    let known = names(kind);
    if !plain(&id) {
        return Err(broken());
    }
    let mut files = BTreeMap::new();
    while let Some(name) = take(80)? {
        let name = String::from_utf8(name.into()).map_err(|_| broken())?;
        let v = take(MOST)?.ok_or_else(broken)?;
        if !known.contains(&name.strip_suffix(".br").unwrap_or(&name)) && !extra(kind, &name) {
            return Err(format!("{name} does not belong in it"));
        }
        files.insert(name, v.to_vec());
    }
    let mut a = Asset { id, from: From::Bundle(files), lender: 0 };
    if !a.homes().is_empty() {
        a.lender = u64::from_le_bytes(sum[..8].try_into().unwrap());
    }
    Ok((kind, a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::cars_in, rally::places_in};

    /// The number a host would give for this.
    fn sum(b: &[u8]) -> u64 {
        let (kind, a) = open(b).unwrap();
        if kind == "cars" {
            return a.sum(kind);
        }
        let things: Vec<crate::stage::roads::Thing> = a.json("things.json").unwrap_or_default();
        let names: std::collections::BTreeSet<&str> = things.iter().map(|t| t.what.as_str()).collect();
        let homes: Vec<_> = names.into_iter().filter_map(crate::stage::homes::find).collect();
        crate::rally::sum(&a, &homes)
    }

    /// A road needs nothing but its files: the program knows neither its country nor what stands there.
    #[test]
    fn new_country() {
        use crate::stage::{Course, Stage};
        let mut files = files(Path::new("assets/roads/polgaste"));
        let mut put = |name: &str, text: String| {
            files.retain(|f| f.0 != format!("{name}.br"));
            files.retain(|f| f.0 != name);
            files.push((name.into(), text.into_bytes()));
            files.clone()
        };
        let road = String::from_utf8(crate::pack::read("assets/roads/polgaste/road.json").unwrap()).unwrap();
        put("road.json", road.replace("Estonia", "Atlantis"));
        let a = [r#"{"what":"house_es_two","x":0,"z":0,"yaw":1}"#, r#"{"what":"tractor","x":9,"z":0,"yaw":0,"clear":3}"#];
        let good = put("things.json", format!("[{}]", a.join(",")));
        let lend = |files: &[(String, Vec<u8>)]| {
            let b = bundle("roads", "polgaste", files);
            let sum = sum(&b);
            borrow(&b, 1, "polgaste", sum).map(|_| lent_name("polgaste", sum))
        };
        let id = lend(&good).unwrap();
        assert_eq!(crate::rally::place(&id).country, "Atlantis");
        for back in [false, true] {
            let st = Stage::build(Course::named(&id).unwrap(), back, true);
            let l: Vec<_> = st.items.iter().filter(|i| i.name == "house_es_two" || i.name == "tractor" && i.x == 9.0).collect();
            assert!(l.len() == 2 && l.iter().all(|i| !i.solids.is_empty()));
        }
        // What nobody knows, or what stands nowhere, is refused.
        for bad in [a[0].replace("house_es_two", "castle"), a[0].replace(r#""x":0"#, r#""x":1e9"#)] {
            assert!(lend(&put("things.json", format!("[{bad}]"))).is_err());
        }
    }
    /// Broken files in a bundle that is itself in order: refused, and everything else goes on.
    /// (What is lent stays for the other tests, too: those in `net` use other cars and roads.)
    #[test]
    fn broken_loans() {
        for (which, id, names) in [(0, "tarn", &CAR[..]), (1, "nouni", &["road.json", "times.json", "land.road", "things.json"][..])] {
            let kind = KINDS[which as usize];
            let files = files(&Path::new("assets").join(kind).join(id));
            let send = |files: &[(String, Vec<u8>)]| {
                let b = bundle(kind, id, files);
                let sum = sum(&b);
                (borrow(&b, which, id, sum), lent_name(id, sum))
            };
            let here = |name: &str| if which == 0 { crate::data::find(name).is_some() } else { crate::rally::find(name).is_some() };
            for n in names {
                let mut bad = files.clone();
                let f = bad.iter_mut().find(|f| f.0.strip_suffix(".br").unwrap_or(&f.0) == *n).unwrap();
                f.1.truncate(f.1.len() / 2);
                let (r, name) = send(&bad);
                assert!(r.is_err() && !here(&name), "{id}/{n}");
            }
            let (r, name) = send(&files);
            assert!(r.is_ok() && here(&name), "{r:?}");
        }
        crate::vehicle::skin::SkinData::get("halden");
    }

    fn copy(from: &Path, to: &Path, without: &str) {
        std::fs::create_dir_all(to).unwrap();
        for f in std::fs::read_dir(from).unwrap().flatten() {
            let n = f.file_name().to_string_lossy().to_string();
            if n.strip_suffix(".br").unwrap_or(&n) != without {
                std::fs::copy(f.path(), to.join(n)).unwrap();
            }
        }
    }
    fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let f = std::fs::read_dir(dir).unwrap().flatten();
        f.map(|f| (f.file_name().to_string_lossy().to_string(), std::fs::read(f.path()).unwrap())).filter(|f| f.0 != "low.model").collect()
    }

    /// A car or road lacking any one file is left out, and the others stay.
    #[test]
    fn whole_or_not_at_all() {
        let tmp = std::env::temp_dir().join(format!("flick-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        for (i, gone) in CAR.iter().enumerate() {
            copy(Path::new("assets/cars/strale"), &tmp.join(format!("cars/a{i}")), gone);
        }
        copy(Path::new("assets/cars/strale"), &tmp.join("cars/whole"), "");
        copy(Path::new("assets/cars/strale"), &tmp.join("cars/untimed"), "times.json");
        let ids: Vec<_> = cars_in(&tmp.join("cars")).iter().map(|c| c.car.id.clone()).collect();
        assert_eq!(ids, ["untimed", "whole"]);
        for (i, gone) in ["road.json", "times.json", "land.road"].iter().enumerate() {
            copy(Path::new("assets/roads/braus"), &tmp.join(format!("roads/a{i}")), gone);
        }
        copy(Path::new("assets/roads/braus"), &tmp.join("roads/whole"), "");
        assert_eq!(places_in(&tmp.join("roads")).keys().collect::<Vec<_>>(), ["whole"]);
        // Damaged tables count as missing.
        std::fs::write(tmp.join("cars/whole/engine.json"), "{").unwrap();
        assert_eq!(cars_in(&tmp.join("cars")).len(), 1);
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    /// Everything in `assets` is complete, and no file is there both packed and not.
    #[test]
    fn nothing_left_out() {
        let homes = crate::stage::homes::HOMES.len();
        for (dir, n) in [("assets/cars", crate::data::CARS.len()), ("assets/roads", crate::rally::PLACES.len()), ("assets/buildings", homes)] {
            let all: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().filter(|f| f.path().is_dir()).collect();
            assert_eq!(all.len(), n, "{dir}");
            for f in all.iter().flat_map(|d| std::fs::read_dir(d.path()).unwrap().flatten()) {
                let twin = f.path().with_file_name(format!("{}.br", f.file_name().to_string_lossy()));
                assert!(!twin.exists(), "{}", twin.display());
                assert!(f.path().extension().is_none_or(|e| e != "json"), "{} is still open", f.path().display());
            }
        }
        let rallies = std::fs::read_dir("assets/rallies").unwrap().flatten().filter(|f| f.file_name().to_string_lossy().ends_with(".json.br"));
        assert_eq!(rallies.count(), crate::rally::EVENTS.len());
    }

    /// A bundle is as good as the folder it was made from, and a changed one is refused.
    #[test]
    fn bundles() {
        let tmp = std::env::temp_dir().join(format!("flick-bundles-{}", std::process::id()));
        for (kind, id) in [("cars", "strale"), ("roads", "braus")] {
            let from = Path::new("assets").join(kind).join(id);
            let b = bundle(kind, id, &files(&from));
            let (k, a) = open(&b).unwrap();
            assert_eq!((k, a.id.as_str()), (kind, id));
            let same = Asset::folder(&from);
            let names: Vec<&str> = if kind == "cars" { CAR.into_iter().chain(CAR_MORE).collect() } else { ROAD.to_vec() };
            for n in names {
                assert!(a.read(n).unwrap() == same.read(n).unwrap(), "{n}");
            }
            for at in [0, 5, b.len() / 2, b.len() - 1] {
                let mut c = b.clone();
                c[at] ^= 1;
                assert!(open(&c).is_err());
            }
            assert!(open(&b[..b.len() - 9]).is_err() && open(&[]).is_err());
            std::fs::create_dir_all(tmp.join(kind)).unwrap();
            std::fs::write(tmp.join(kind).join(format!("{id}.bundle")), &b).unwrap();
        }
        assert_eq!(cars_in(&tmp.join("cars"))[0].car.name, "Strale 2000 K");
        assert_eq!(places_in(&tmp.join("roads"))["braus"].road.data().line.len() > 1000, true);
        std::fs::remove_dir_all(&tmp).unwrap();
        // Nothing gets out of its folder.
        for name in ["../x", "low.model", "car.json/.."] {
            assert!(open(&bundle("cars", "strale", &[(name.into(), vec![])])).is_err(), "{name}");
        }
        assert!(open(&bundle("cars", "../strale", &[])).is_err() && open(&bundle("other", "strale", &[])).is_err());
    }
}
