//! BitTorrent's public table (BEP 5 and 44), as far as two players need it to find each other: search for the nodes
//! nearest to a place, read a signed note there and leave one. Every answer also says from which address our
//! packets come, which is where others have to send to. It neither sends nor waits; that is done by the owner.
use super::wire::random;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

/// Where to enter the table.
pub const DOORS: [&str; 5] = [
    "router.bittorrent.com:6881",
    "dht.libtorrent.org:25401",
    "dht.transmissionbt.com:6881",
    "router.utorrent.com:6881",
    "relay.pkarr.org:6881",
];
type Id = [u8; 20];
/// Nodes that keep a note.
const KEEP: usize = 12;
/// Questions open at once, for each search.
const OPEN: usize = 12;

/// A value as the table writes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Ben {
    Int(i64),
    Text(Vec<u8>),
    List(Vec<Ben>),
    Map(BTreeMap<Vec<u8>, Ben>),
}
impl Ben {
    pub fn map(l: &[(&str, Ben)]) -> Ben {
        Ben::Map(l.iter().map(|(k, v)| (k.as_bytes().to_vec(), v.clone())).collect())
    }
    pub fn text(b: impl AsRef<[u8]>) -> Ben {
        Ben::Text(b.as_ref().to_vec())
    }
    pub fn write(&self, o: &mut Vec<u8>) {
        let text = |o: &mut Vec<u8>, t: &[u8]| {
            o.extend(format!("{}:", t.len()).bytes());
            o.extend(t);
        };
        match self {
            Ben::Int(i) => o.extend(format!("i{i}e").bytes()),
            Ben::Text(t) => text(o, t),
            Ben::List(l) => {
                o.push(b'l');
                l.iter().for_each(|v| v.write(o));
                o.push(b'e');
            }
            Ben::Map(m) => {
                o.push(b'd');
                for (k, v) in m {
                    text(o, k);
                    v.write(o);
                }
                o.push(b'e');
            }
        }
    }
    pub fn bytes(&self) -> Vec<u8> {
        let mut o = vec![];
        self.write(&mut o);
        o
    }
    pub fn read(b: &[u8]) -> Option<Ben> {
        Ben::part(&mut { b }, 6)
    }
    fn part(b: &mut &[u8], deep: u8) -> Option<Ben> {
        let number = |b: &mut &[u8], end: u8| {
            let i = b.iter().take(21).position(|c| *c == end)?;
            let n = std::str::from_utf8(&b[..i]).ok()?.parse::<i64>().ok()?;
            *b = &b[i + 1..];
            Some(n)
        };
        let deep = deep.checked_sub(1)?;
        match b.first()? {
            b'i' => {
                *b = &b[1..];
                number(b, b'e').map(Ben::Int)
            }
            b'l' => {
                *b = &b[1..];
                let mut l = vec![];
                while *b.first()? != b'e' {
                    l.push(Ben::part(b, deep)?);
                }
                *b = &b[1..];
                Some(Ben::List(l))
            }
            b'd' => {
                *b = &b[1..];
                let mut m = BTreeMap::new();
                while *b.first()? != b'e' {
                    let Ben::Text(k) = Ben::part(b, deep)? else { return None };
                    m.insert(k, Ben::part(b, deep)?);
                }
                *b = &b[1..];
                Some(Ben::Map(m))
            }
            b'0'..=b'9' => {
                let n = usize::try_from(number(b, b':')?).ok()?;
                let (t, rest) = b.split_at_checked(n)?;
                *b = rest;
                Some(Ben::Text(t.into()))
            }
            _ => None,
        }
    }
    pub fn get(&self, k: &str) -> Option<&Ben> {
        if let Ben::Map(m) = self { m.get(k.as_bytes()) } else { None }
    }
    pub fn str(&self, k: &str) -> Option<&[u8]> {
        if let Ben::Text(t) = self.get(k)? { Some(t) } else { None }
    }
    pub fn int(&self, k: &str) -> Option<i64> {
        if let Ben::Int(i) = self.get(k)? { Some(*i) } else { None }
    }
}

pub fn place(key: &[u8; 32], salt: &str) -> Id {
    sha1_smol::Sha1::from([key, salt.as_bytes()].concat()).digest().bytes()
}
/// What is signed.
pub fn signed(salt: &str, seq: i64, value: &[u8]) -> Vec<u8> {
    [format!("4:salt{}:{salt}3:seqi{seq}e1:v{}:", salt.len(), value.len()).as_bytes(), value].concat()
}

#[derive(Clone, Debug, PartialEq)]
enum Stage {
    New,
    Asked(f64),
    /// With what it wants to hear again before it keeps something.
    Answered(Option<Vec<u8>>),
    Dead,
}
struct Node {
    at: SocketAddrV4,
    stage: Stage,
}
/// A search under way, and what to leave there.
struct Job {
    salt: &'static str,
    target: Id,
    /// By distance.
    nodes: BTreeMap<Id, Node>,
    asked: Vec<SocketAddrV4>,
    found: Option<(i64, Vec<u8>)>,
    /// Nodes that have just that one.
    agree: usize,
    leave: Option<Vec<u8>>,
    /// Since when it is being left, and how many nodes have taken it.
    left: Option<(f64, usize)>,
    began: f64,
}
/// How a search has ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub salt: &'static str,
    /// The newest note there, with its number.
    pub found: Option<(i64, Vec<u8>)>,
    /// Nodes that have taken ours.
    pub kept: usize,
}

pub struct Table {
    id: Id,
    key: SigningKey,
    /// Nodes that have answered.
    known: Vec<(Id, SocketAddrV4)>,
    pub doors: Vec<SocketAddrV4>,
    jobs: Vec<Job>,
    /// From where each node has seen us, and when.
    seen: BTreeMap<SocketAddrV4, (SocketAddrV4, f64)>,
    pinged: f64,
    turn: usize,
}

fn far(a: &Id, b: &Id) -> Id {
    std::array::from_fn(|i| a[i] ^ b[i])
}
/// An address that can belong to a node out there.
fn sane(a: &SocketAddrV4) -> bool {
    a.port() > 0 && !a.ip().is_unspecified() && !a.ip().is_multicast() && !a.ip().is_broadcast()
}

impl Table {
    /// `secret`: from the join code; it is the key to the places.
    pub fn new(secret: &[u8; 32]) -> Table {
        Table {
            id: random(),
            key: SigningKey::from_bytes(secret),
            known: vec![],
            doors: vec![],
            jobs: vec![],
            seen: BTreeMap::new(),
            pinged: f64::MIN,
            turn: 0,
        }
    }
    pub fn online(&self) -> bool {
        !self.known.is_empty()
    }
    pub fn busy(&self, salt: &str) -> bool {
        self.jobs.iter().any(|j| j.salt == salt)
    }
    /// Starts a search, and leaves a note where it ends.
    pub fn search(&mut self, salt: &'static str, leave: Option<Vec<u8>>, now: f64) {
        let target = place(&self.key.verifying_key().to_bytes(), salt);
        let mut near = self.known.clone();
        near.sort_by_key(|n| far(&n.0, &target));
        let mut j = Job { salt, target, nodes: BTreeMap::new(), asked: vec![], found: None, agree: 0, leave, left: None, began: now };
        near.iter().take(24).for_each(|n| j.add(n.0, n.1));
        // Whose number is not known yet are the farthest.
        if near.len() < 8 {
            for (i, d) in self.doors.iter().enumerate() {
                let mut id = far(&target, &[0xff; 20]);
                id[19] ^= i as u8;
                j.add(id, *d);
            }
        }
        self.jobs.push(j);
    }

    fn query(&self, what: &str, more: &[(&str, Ben)]) -> Vec<u8> {
        let mut a = vec![("id", Ben::text(self.id))];
        a.extend_from_slice(more);
        // "ro": we only ask and are no node ourselves.
        Ben::map(&[("t", Ben::text(b"fk")), ("y", Ben::text("q")), ("q", Ben::text(what)), ("a", Ben::map(&a)), ("ro", Ben::Int(1))]).bytes()
    }

    pub fn tick(&mut self, now: f64, send: &mut dyn FnMut(SocketAddr, &[u8])) -> Vec<Outcome> {
        // Asking now and then keeps the way through the router open, and shows whether our address is still the same.
        if now >= self.pinged && self.online() {
            self.seen.retain(|_, (_, t)| now - *t < 60.0);
            self.pinged = now + if self.seen.len() < 6 { 1.0 } else { 12.0 };
            let q = self.query("ping", &[]);
            for _ in 0..self.known.len().min(5) {
                self.turn += 1;
                send(self.known[self.turn % self.known.len()].1.into(), &q);
            }
        }
        let mut done = vec![];
        let mut jobs = std::mem::take(&mut self.jobs);
        jobs.retain_mut(|j| {
            if let Some((t, kept)) = j.left {
                let over = now - t > 1.5 || kept >= KEEP;
                if over {
                    done.push(Outcome { salt: j.salt, found: j.found.take(), kept });
                }
                return !over;
            }
            let mut open = 0;
            for n in j.nodes.values_mut() {
                if let Stage::Asked(t) = n.stage {
                    if now - t > 2.0 {
                        n.stage = Stage::Dead;
                    } else if now - t < 0.8 {
                        open += 1;
                    }
                }
            }
            let near = || j.nodes.iter().filter(|n| n.1.stage != Stage::Dead).take(KEEP).map(|n| *n.0);
            let ask: Vec<Id> = near().filter(|k| j.nodes[k].stage == Stage::New).collect();
            let waiting = near().any(|k| matches!(j.nodes[&k].stage, Stage::New | Stage::Asked(_)));
            for k in ask.into_iter().take(OPEN.saturating_sub(open)) {
                let n = j.nodes.get_mut(&k).unwrap();
                n.stage = Stage::Asked(now);
                send(n.at.into(), &self.query("get", &[("target", Ben::text(j.target))]));
            }
            let sure = j.agree >= 3 && j.leave.is_none();
            if waiting && !sure && now - j.began < 12.0 {
                return true;
            }
            let Some(value) = j.leave.take() else {
                done.push(Outcome { salt: j.salt, found: j.found.take(), kept: 0 });
                return false;
            };
            // Newer than what is there, even if the clock of another guest is ahead.
            let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_millis() as i64);
            let seq = clock.max(j.found.as_ref().map_or(0, |f| f.0.saturating_add(1)));
            let sig = self.key.sign(&signed(j.salt, seq, &value)).to_bytes();
            let k = self.key.verifying_key().to_bytes();
            let takers = j.nodes.values().filter_map(|n| if let Stage::Answered(Some(t)) = &n.stage { Some((n.at, t)) } else { None });
            for (at, token) in takers.take(KEEP) {
                let q = [
                    ("k", Ben::text(k)), ("salt", Ben::text(j.salt)), ("seq", Ben::Int(seq)), ("sig", Ben::text(sig)),
                    ("token", Ben::text(token)), ("v", Ben::text(&value)),
                ];
                send(at.into(), &self.query("put", &q));
            }
            j.left = Some((now, 0));
            true
        });
        jobs.append(&mut self.jobs);
        self.jobs = jobs;
        done
    }

    /// Whether the packet was from the table.
    pub fn hear(&mut self, from: SocketAddr, b: &[u8], now: f64) -> bool {
        if b.first() != Some(&b'd') {
            return false;
        }
        let (SocketAddr::V4(from), Some(m)) = (from, Ben::read(b)) else { return true };
        if m.str("t") != Some(b"fk") {
            return true;
        }
        if let Some(a) = m.str("ip").and_then(|a| <&[u8; 6]>::try_from(a).ok()) {
            let a = SocketAddrV4::new(Ipv4Addr::new(a[0], a[1], a[2], a[3]), u16::from_be_bytes([a[4], a[5]]));
            if sane(&a) && (self.seen.len() < 64 || self.seen.contains_key(&from)) {
                self.seen.insert(from, (a, now));
            }
        }
        let job = self.jobs.iter_mut().find(|j| j.asked(from));
        let Some(r) = m.get("r") else {
            // It does not know notes, or does not want ours.
            if let Some(n) = job.and_then(|j| j.nodes.values_mut().find(|n| n.at == from)) {
                n.stage = Stage::Dead;
            }
            return true;
        };
        let Some(id) = r.str("id").and_then(|i| Id::try_from(i).ok()) else { return true };
        if !self.known.iter().any(|k| k.1 == from) {
            if self.known.len() >= 200 {
                self.known.remove(0);
            }
            self.known.push((id, from));
        }
        let key = self.key.verifying_key();
        for j in self.jobs.iter_mut().filter(|j| j.asked(from)) {
            if let Some((_, kept)) = &mut j.left {
                *kept += r.str("token").is_none() as usize;
                continue;
            }
            // An answer to a search has a token or nodes; others are answers to a ping.
            let (token, nodes) = (r.str("token"), r.str("nodes"));
            if token.is_none() && nodes.is_none() {
                continue;
            }
            j.nodes.retain(|_, n| n.at != from);
            j.nodes.insert(far(&id, &j.target), Node { at: from, stage: Stage::Answered(token.map(Into::into)) });
            for n in nodes.unwrap_or(&[]).chunks_exact(26).take(20) {
                let at = SocketAddrV4::new(Ipv4Addr::new(n[20], n[21], n[22], n[23]), u16::from_be_bytes([n[24], n[25]]));
                if sane(&at) && !j.asked(at) {
                    j.add(n[..20].try_into().unwrap(), at);
                }
            }
            if let (Some(v), Some(seq), Some(sig)) = (r.str("v"), r.int("seq"), r.str("sig")) {
                let ours = Signature::from_slice(sig).is_ok_and(|s| key.verify(&signed(j.salt, seq, v), &s).is_ok());
                let have = j.found.as_ref().map(|f| f.0);
                if ours && have.is_none_or(|f| f < seq) {
                    (j.found, j.agree) = (Some((seq, v.into())), 1);
                } else if ours && have == Some(seq) {
                    j.agree += 1;
                }
            }
        }
        true
    }

    /// Our address as the nodes see it. The ports are different if the router takes another one for everybody we talk to.
    pub fn address(&self) -> Option<(Ipv4Addr, Vec<u16>)> {
        let mut n: BTreeMap<Ipv4Addr, usize> = BTreeMap::new();
        self.seen.values().for_each(|(a, _)| *n.entry(*a.ip()).or_default() += 1);
        let (ip, votes) = n.into_iter().max_by_key(|x| x.1)?;
        if votes < 3 {
            return None;
        }
        // The latest first. One node alone may be wrong.
        let mut l: Vec<_> = self.seen.values().filter(|(a, _)| *a.ip() == ip).map(|(a, t)| (a.port(), *t)).collect();
        l.sort_by(|a, b| b.1.total_cmp(&a.1));
        let count = |p: u16| l.iter().filter(|x| x.0 == p).count();
        let best = l.iter().map(|x| x.0).max_by_key(|p| count(*p)).unwrap();
        if count(best) * 2 > l.len() {
            return Some((ip, vec![best]));
        }
        let mut ports: Vec<u16> = vec![];
        for (p, _) in l {
            if !ports.contains(&p) && ports.len() < 16 {
                ports.push(p);
            }
        }
        Some((ip, ports))
    }
}
impl Job {
    fn asked(&self, a: SocketAddrV4) -> bool {
        self.asked.contains(&a)
    }
    fn add(&mut self, id: Id, at: SocketAddrV4) {
        if self.asked.len() < 400 {
            self.asked.push(at);
            self.nodes.entry(far(&id, &self.target)).or_insert(Node { at, stage: Stage::New });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writing() {
        let b = b"d1:ad2:id3:abce1:lli-5e0:e1:q4:pinge";
        let m = Ben::read(b).unwrap();
        assert_eq!((m.bytes(), m.str("q"), m.get("a").unwrap().str("id")), (b.to_vec(), Some(&b"ping"[..]), Some(&b"abc"[..])));
        for i in 0..b.len() {
            assert_eq!(Ben::read(&b[..i]), None);
        }
        for bad in [&b"99999999999999999999:a"[..], b"-1:a", b"i5", b"llllllllllllllllle", b"di1ei2ee", b"5:ab", b"ixe"] {
            assert_eq!(Ben::read(bad), None);
        }
    }
    /// The example of BEP 44.
    #[test]
    fn place_and_signature() {
        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() };
        let k: [u8; 32] = hex("77ff84905a91936367c01360803104f92432fcd904a43511876df5cdf3e7e548").try_into().unwrap();
        assert_eq!(place(&k, "foobar").to_vec(), hex("411eba73b6f087ca51a3795d9c8c938d365e32c1"));
        assert_eq!(signed("foobar", 1, b"Hello World!"), b"4:salt6:foobar3:seqi1e1:v12:Hello World!");
        let sig = hex("6834284b6b24c3204eb2fea824d82f88883a3d95e8b4a21b8c0ded553d17d17ddf9a8a7104b1258f30bed3787e6cb896fca78c58f8e03b5f18f14951a87d9a08");
        let k = ed25519_dalek::VerifyingKey::from_bytes(&k).unwrap();
        assert!(k.verify(&signed("foobar", 1, b"Hello World!"), &Signature::from_slice(&sig).unwrap()).is_ok());
    }
}
