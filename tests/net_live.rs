//! Uses the real public table, so it only runs when asked: cargo test --test net_live -- --ignored --nocapture
use flick::net::table::{Table, DOORS};
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

#[test]
#[ignore]
fn notes_in_the_public_table() {
    let secret = flick::net::wire::random();
    let doors: Vec<_> = DOORS.iter().filter_map(|d| d.to_socket_addrs().ok()).flatten().filter_map(|a| if let SocketAddr::V4(a) = a { Some(a) } else { None }).collect();
    let open = || {
        let s = UdpSocket::bind("0.0.0.0:0").unwrap();
        s.set_nonblocking(true).unwrap();
        let mut t = Table::new(&secret);
        t.doors = doors.clone();
        (s, t)
    };
    let mut two = [open(), open()];
    let (t, mut sent, mut hits) = (Instant::now(), 0, 0);
    two[0].1.search("host", Some(b"note 1".into()), 0.0);
    let mut wrote = 0;
    let mut reads = 0;
    while t.elapsed().as_secs() < 40 && reads < 4 {
        let now = t.elapsed().as_secs_f64();
        for i in 0..2 {
            let (s, tb) = &mut two[i];
            let mut b = [0; 2000];
            while let Ok((n, a)) = s.recv_from(&mut b) {
                tb.hear(a, &b[..n], now);
            }
            let done = tb.tick(now, &mut |to, b| {
                sent += b.len();
                let _ = s.send_to(b, to);
            });
            for o in done {
                println!("{now:.1} side {i}: found {:?}, kept by {}", o.found.map(|f| f.1.len()), o.kept);
                if i == 0 {
                    wrote = o.kept;
                } else {
                    reads += 1;
                    hits += 1;
                }
            }
        }
        if wrote > 0 && !two[1].1.busy("host") && reads < 4 {
            two[1].1.search("host", None, now);
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    for (s, tb) in &two {
        let a = tb.address().expect("our address");
        println!("own port {}, seen {:?}", s.local_addr().unwrap().port(), a.1);
    }
    println!("{sent} bytes sent, {hits} searches");
    assert!(wrote >= 4 && reads == 4);
}

/// Both ends on this computer: they find each other by the code alone, and then connect within the network at home.
#[test]
#[ignore]
fn a_game_by_its_code() {
    use flick::net::{line::Net, Link, Offer};
    let offer = Offer { plan: Default::default(), rules: Default::default(), gap: 120 };
    let host = Net::host(false, "Anna", offer).unwrap();
    let code = host.lock().code.clone();
    let t = Instant::now();
    let guest = Net::guest(&code, None, "Bruno").unwrap();
    let mut was = None;
    while t.elapsed().as_secs() < 60 {
        let now = { let (h, g) = (host.lock(), guest.lock()); (h.link, h.posted, g.link, g.posted, g.hard) };
        if was != Some(now) {
            println!("{:.1} {now:?}", t.elapsed().as_secs_f64());
            was = Some(now);
        }
        if now.2 == Link::On {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("not connected");
}
