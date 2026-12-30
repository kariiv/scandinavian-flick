//! Gets a bundle from the host in pieces. The guest asks for as much as the way between them can take: a little
//! more each time all goes well, and half as much when something is lost.
use std::collections::BTreeMap;

/// Bytes in one piece; with what goes around it it passes every network.
pub const PIECE: usize = 1100;
/// No bundle is larger.
const MOST: usize = 64 << 20;
/// Pieces asked for in one packet.
const WORD: usize = 128;

/// What is wanted: a car (0) or a road (1), and the sum of what is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub which: u8,
    pub id: String,
    pub sum: u64,
}
pub struct Fetch {
    pub want: Want,
    /// Nothing is known of it before the first piece is here.
    size: Option<usize>,
    data: Vec<u8>,
    have: Vec<bool>,
    got: usize,
    /// The first piece that was never asked for.
    next: usize,
    /// When each piece on its way was asked for, and whether it was the first time.
    asked: BTreeMap<u16, (f64, bool)>,
    again: Vec<u16>,
    window: f64,
    /// It still grows quickly, as nothing was lost yet.
    fresh: bool,
    /// How long an answer takes, and when the window was cut last.
    trip: f64,
    cut: f64,
    /// It is complete and was handed over.
    given: bool,
}
impl Fetch {
    pub fn new(want: Want) -> Fetch {
        let again = vec![0];
        Fetch { want, size: None, data: vec![], have: vec![], got: 0, next: 1, asked: BTreeMap::new(), again, window: 16.0, fresh: true, trip: 0.3, cut: 0.0, given: false }
    }
    /// How much is here, 0 to 1.
    pub fn part(&self) -> f64 {
        self.size.map_or(0.0, |_| self.got as f64 / self.have.len() as f64)
    }
    /// All of it, once.
    pub fn take(&mut self) -> Option<Vec<u8>> {
        let whole = !self.given && self.size.is_some() && self.got == self.have.len();
        self.given |= whole;
        whole.then(|| std::mem::take(&mut self.data))
    }
    /// What to ask for now, with never more than `most` pieces on their way.
    pub fn ask(&mut self, now: f64, most: usize) -> Vec<Vec<u8>> {
        let late = (self.trip * 2.0 + 0.06).clamp(0.12, 2.0);
        let lost: Vec<u16> = self.asked.iter().filter(|a| now - a.1 .0 > late).map(|a| *a.0).collect();
        if !lost.is_empty() && now - self.cut > late {
            (self.window, self.cut, self.fresh) = ((self.window / 2.0).max(4.0), now, false);
        }
        for i in lost {
            self.asked.remove(&i);
            self.again.push(i);
        }
        let room = (self.window as usize).min(most).saturating_sub(self.asked.len());
        let mut l = vec![];
        while l.len() < room {
            if let Some(i) = self.again.pop() {
                self.asked.insert(i, (now, false));
                l.push(i);
            } else if self.next < self.have.len() {
                self.asked.insert(self.next as u16, (now, true));
                l.push(self.next as u16);
                self.next += 1;
            } else {
                break;
            }
        }
        let head = [&[self.want.which][..], &self.want.sum.to_le_bytes()].concat();
        l.chunks(WORD).map(|c| head.iter().copied().chain(c.iter().flat_map(|i| i.to_le_bytes())).collect()).collect()
    }
    /// A piece came in.
    pub fn hear(&mut self, b: &[u8], now: f64) {
        let Some((h, data)) = b.split_first_chunk::<15>() else { return };
        let sum = u64::from_le_bytes(h[1..9].try_into().unwrap());
        let size = u32::from_le_bytes(h[9..13].try_into().unwrap()) as usize;
        let i = u16::from_le_bytes([h[13], h[14]]);
        if (h[0], sum) != (self.want.which, self.want.sum) || size == 0 || size > MOST || self.given {
            return;
        }
        if self.size.is_none() {
            let n = size.div_ceil(PIECE);
            if n > u16::MAX as usize {
                return;
            }
            (self.size, self.data, self.have) = (Some(size), vec![0; size], vec![false; n]);
        }
        let k = i as usize;
        if self.size != Some(size) || k >= self.have.len() || data.len() != (size - k * PIECE).min(PIECE) {
            return;
        }
        if let Some((t, first)) = self.asked.remove(&i) {
            // Of one asked for twice nobody knows which answer this is.
            if first {
                self.trip += (now - t - self.trip) * 0.1;
            }
            self.window = (self.window + if self.fresh { 1.0 } else { 1.0 / self.window }).min(512.0);
        }
        self.again.retain(|a| *a != i);
        if !std::mem::replace(&mut self.have[k], true) {
            self.data[k * PIECE..][..data.len()].copy_from_slice(data);
            self.got += 1;
        }
    }
}

/// What a guest wants, read by the host: which, its sum and the pieces.
pub fn read(b: &[u8]) -> Option<(u8, u64, Vec<u16>)> {
    let (h, l) = b.split_first_chunk::<9>()?;
    let l: Vec<u16> = l.chunks_exact(2).take(WORD).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some((h[0], u64::from_le_bytes(h[1..].try_into().unwrap()), l))
}
/// One piece of a bundle, for the way.
pub fn piece(which: u8, sum: u64, all: &[u8], i: u16) -> Option<Vec<u8>> {
    let data = all.get(i as usize * PIECE..).filter(|d| !d.is_empty())?;
    let data = &data[..data.len().min(PIECE)];
    Some([&[which][..], &sum.to_le_bytes(), &(all.len() as u32).to_le_bytes(), &i.to_le_bytes(), data].concat())
}
