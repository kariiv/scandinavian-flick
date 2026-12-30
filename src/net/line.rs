//! The real network under a session: sockets, a thread that keeps talking while the game is busy, and the search
//! for games in the local network.
use super::*;
use std::net::{ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const ASK: &[u8] = b"FLICK?";
pub const TELL: &[u8] = b"FLICK!";
/// A host takes the first of these that is free.
const PORTS: std::ops::Range<u16> = 48621..48626;

/// A game in the local network.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub code: String,
    pub name: String,
    pub stage: String,
    /// What the stage is called; it may not be here.
    #[serde(default)]
    pub title: String,
    pub players: u8,
    pub proto: u8,
}

fn socket(any: bool) -> std::io::Result<UdpSocket> {
    let free = PORTS.filter(|_| !any).find_map(|p| UdpSocket::bind(("0.0.0.0", p)).ok());
    let s = free.map_or_else(|| UdpSocket::bind("0.0.0.0:0"), Ok)?;
    s.set_nonblocking(true)?;
    Ok(s)
}
/// Windows reports here that an earlier packet has not arrived; that is no reason to stop.
fn next(s: &UdpSocket, b: &mut [u8]) -> Option<(usize, SocketAddr)> {
    for _ in 0..64 {
        match s.recv_from(b) {
            Ok(r) => return Some(r),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return None,
            Err(_) => {}
        }
    }
    None
}

/// The addresses of this computer in its own network, and in the wide one if it has one there.
fn local(port: u16, port6: Option<u16>) -> Vec<SocketAddr> {
    // This sends nothing; it only finds out which address would be used.
    let own = |any: &str, far: &str| {
        let s = UdpSocket::bind(any).ok()?;
        s.connect(far).ok()?;
        Some(s.local_addr().ok()?.ip())
    };
    let v4 = own("0.0.0.0:0", "8.8.8.8:53").map(|ip| SocketAddr::new(ip, port));
    let wide = |ip: &IpAddr| matches!(ip, IpAddr::V6(a) if a.segments()[0] >> 13 == 1);
    let v6 = own("[::]:0", "[2001:4860:4860::8888]:53").filter(wide);
    v4.into_iter().chain(v6.zip(port6).map(|(ip, p)| SocketAddr::new(ip, p))).collect()
}

/// A session that is alive as long as this is kept.
pub struct Net {
    s: Arc<Mutex<Session>>,
    stop: Arc<AtomicBool>,
    began: Instant,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Net {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // It still says goodbye.
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
impl Net {
    pub fn host(lan: bool, name: &str, offer: Offer) -> std::io::Result<Net> {
        Net::new(Session::host(wire::new_code(), lan, name, offer, 0.0))
    }
    pub fn guest(code: &str, at: Option<SocketAddr>, name: &str) -> std::io::Result<Net> {
        Net::new(Session::guest(code.into(), at, name, 0.0))
    }
    fn new(mut s: Session) -> std::io::Result<Net> {
        let v4 = socket(!s.host)?;
        // Over IPv6 most routers only have to be opened, without guessing.
        let v6 = UdpSocket::bind("[::]:0").ok().filter(|v| s.wide() && v.set_nonblocking(true).is_ok());
        let port = |s: &UdpSocket| s.local_addr().map_or(0, |a| a.port());
        s.local(local(port(&v4), v6.as_ref().map(port)));
        let (tx, rx) = std::sync::mpsc::channel();
        if s.wide() {
            std::thread::spawn(move || {
                // Names are looked up again until there is a network; nobody listens any more once the game is left.
                loop {
                    let all = table::DOORS.iter().filter_map(|d| d.to_socket_addrs().ok()).flatten();
                    let l: Vec<_> = all.filter_map(|a| if let SocketAddr::V4(a) = a { Some(a) } else { None }).collect();
                    let good = !l.is_empty();
                    if tx.send(l).is_err() || good {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(3));
                }
            });
        }
        let (s, stop, began) = (Arc::new(Mutex::new(s)), Arc::new(AtomicBool::new(false)), Instant::now());
        let (s2, stop2) = (s.clone(), stop.clone());
        let thread = std::thread::Builder::new().name("net".into()).spawn(move || {
            let mut b = [0; 4096];
            loop {
                let last = stop2.load(Ordering::Relaxed);
                let mut out = {
                    let mut s = s2.lock().unwrap();
                    if let Ok(l) = rx.try_recv() {
                        s.doors(l);
                    }
                    let now = began.elapsed().as_secs_f64();
                    for sock in std::iter::once(&v4).chain(&v6) {
                        // Whatever is sent here, the game gets its turn.
                        for _ in 0..500 {
                            let Some((n, from)) = next(sock, &mut b) else { break };
                            s.hear(from, &b[..n], now);
                        }
                    }
                    if last {
                        s.leave();
                    }
                    s.tick(now)
                };
                for (to, b) in out.drain(..) {
                    // What cannot be sent now is said again anyway.
                    let _ = match (to, &v6) {
                        (SocketAddr::V4(_), _) => v4.send_to(&b, to),
                        (_, Some(s)) => s.send_to(&b, to),
                        _ => continue,
                    };
                }
                if last {
                    return;
                }
                std::thread::sleep(Duration::from_millis(3));
            }
        })?;
        Ok(Net { s, stop, began, thread: Some(thread) })
    }
    pub fn lock(&self) -> MutexGuard<'_, Session> {
        self.s.lock().unwrap()
    }
    pub fn now(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }
}

/// Looks for games in the local network while its page is open.
pub struct Finder {
    sock: Option<UdpSocket>,
    began: Instant,
    next: f64,
    /// With the time they were heard last.
    pub list: Vec<(SocketAddr, Found, f64)>,
}
impl Default for Finder {
    fn default() -> Finder {
        let sock = socket(true).ok().filter(|s| s.set_broadcast(true).is_ok());
        Finder { sock, began: Instant::now(), next: 0.0, list: vec![] }
    }
}
impl Finder {
    pub fn tick(&mut self) {
        let Some(s) = &self.sock else { return };
        let now = self.began.elapsed().as_secs_f64();
        if now >= self.next {
            self.next = now + 1.0;
            // The network as a whole, the usual size of one at home, and this computer.
            let home = local(0, None).first().and_then(|a| if let IpAddr::V4(a) = a.ip() { Some(a.octets()) } else { None });
            let home = home.filter(|h| Ipv4Addr::from(*h).is_private()).map(|[a, b, c, _]| Ipv4Addr::new(a, b, c, 255));
            for ip in [Some(Ipv4Addr::BROADCAST), home, Some(Ipv4Addr::LOCALHOST)].into_iter().flatten() {
                for p in PORTS {
                    let _ = s.send_to(ASK, (ip, p));
                }
            }
        }
        let mut b = [0; 2048];
        for _ in 0..100 {
            let Some((n, from)) = next(s, &mut b) else { break };
            let Some(f) = b[..n].strip_prefix(TELL).and_then(|b| serde_json::from_slice::<Found>(b).ok()) else { continue };
            let f = Found { code: wire::tidy(&f.code), name: tidy_name(&f.name), title: f.title.chars().filter(|c| !c.is_control()).take(24).collect(), ..f };
            if f.code.len() != wire::CODE {
                continue;
            }
            // The same game may answer from two addresses.
            if let Some(l) = self.list.iter_mut().find(|l| l.1.code == f.code) {
                (l.1, l.2) = (f, now);
            } else if self.list.len() < 5 {
                self.list.push((from, f, now));
            }
        }
        self.list.retain(|l| now - l.2 < 4.0);
    }
}
