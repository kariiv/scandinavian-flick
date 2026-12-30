//! The strip of buttons under a replay or a photograph.
use crate::menu::{chevron, key};
use crate::render::ui::{style, Align::*, Color, Ui, INK, PAPER, YELLOW};

const SOFT: Color = Color(0x55605f, 1.0);

pub struct Cell {
    pub id: &'static str,
    pub name: String,
    /// Changed with up and down.
    pub value: Option<(String, f32)>,
    /// Only tells something.
    pub still: bool,
}
impl Cell {
    pub fn act(id: &'static str, name: &str) -> Cell {
        Cell { id, name: name.into(), value: None, still: false }
    }
    pub fn dial(id: &'static str, name: &str, value: String, width: f32) -> Cell {
        Cell { value: Some((value, width)), ..Cell::act(id, name) }
    }
}
/// Under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Cell(usize),
    /// The left arrow of a value.
    Less(usize),
    /// This far along the timeline.
    Time(f64),
    Bar,
}
#[derive(Default)]
pub struct Bar {
    pub at: usize,
    spots: Vec<[f32; 4]>,
    line: Option<[f32; 4]>,
    top: f32,
}
pub type Hints<'a> = &'a [(&'a [&'a str], &'a str)];

impl Bar {
    pub fn go(&mut self, by: i32, cells: &[Cell]) {
        let n = cells.len() as i32;
        for _ in 0..n {
            self.at = (self.at as i32 + by).rem_euclid(n) as usize;
            if !cells[self.at].still {
                return;
            }
        }
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let inside = |r: &[f32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
        if let Some(l) = self.line.filter(inside) {
            return Some(Hit::Time(((x - l[0]) / l[2]) as f64));
        }
        if let Some(i) = self.spots.iter().position(inside) {
            let r = self.spots[i];
            return Some(if x < r[0] + r[2] * 0.6 { Hit::Less(i) } else { Hit::Cell(i) });
        }
        (y >= self.top).then_some(Hit::Bar)
    }
    /// Not shown: nothing to point at.
    pub fn hide(&mut self) {
        self.spots.clear();
        self.line = None;
        self.top = f32::MAX;
    }

    /// `time`: how far along, and the marks of the splits. The last cell goes to the right end.
    pub fn draw(&mut self, ui: &mut Ui, page: [f32; 2], cells: &[Cell], time: Option<(f64, Vec<f64>)>, hints: Hints) {
        let [w, h] = page;
        const ROW: f32 = 74.0;
        const HINT: f32 = 58.0;
        let line = if time.is_some() { 34.0 } else { 0.0 };
        let top = h - ROW - HINT - line;
        self.top = top;
        ui.fill([0.0, top, w, h - top], 0.0, PAPER);
        ui.fill([0.0, top, w, 4.0], 0.0, INK);
        self.line = None;
        if let Some((t, marks)) = time {
            let r = [0.0, top + 4.0, w, line - 4.0];
            ui.fill([0.0, r[1], w * t.clamp(0.0, 1.0) as f32, r[3]], 0.0, YELLOW);
            for (i, m) in marks.iter().enumerate() {
                let x = w * *m as f32;
                ui.fill([x, r[1], 3.0, r[3]], 0.0, INK);
                ui.text(&format!("Split {}", i + 1), x + 10.0, r[1], r[3], style(19.0, 650.0), Left, INK);
            }
            ui.fill([0.0, top + line, w, 3.0], 0.0, INK);
            self.line = Some(r);
        }
        let y = top + line + 3.0;
        self.spots.clear();
        let s = style(24.0, 600.0);
        let mut x = 0.0;
        for (i, c) in cells.iter().enumerate() {
            let nw = if c.name.is_empty() { 0.0 } else { ui.width(&c.name, &s) };
            let vw = c.value.as_ref().map_or(0.0, |v| v.1 + 62.0);
            let cw = nw + vw + 44.0;
            if i + 1 == cells.len() {
                x = w - cw;
            }
            let on = i == self.at && !c.still;
            ui.fill([x, y, cw, ROW - 3.0], 0.0, if on { YELLOW } else { PAPER });
            ui.fill([x + cw - 2.0, y, 2.0, ROW - 3.0], 0.0, Color(0xb8c0bc, 1.0));
            let soft = c.value.is_some() && !on;
            ui.text(&c.name, x + 21.0, y, ROW - 4.0, s, Left, if soft { SOFT } else { INK });
            if let Some((v, vw)) = &c.value {
                let a = x + 21.0 + nw + 18.0;
                chevron(ui, a, y + ROW / 2.0 - 13.0, true, INK);
                ui.text(v, a + 16.0 + vw / 2.0, y, ROW - 4.0, style(24.0, 720.0), Center, INK);
                chevron(ui, a + 20.0 + vw, y + ROW / 2.0 - 13.0, false, INK);
            }
            self.spots.push(if c.still { [-1.0, -1.0, 0.0, 0.0] } else { [x, y, cw, ROW - 3.0] });
            x += cw;
        }
        ui.fill([0.0, h - HINT, w, 3.0], 0.0, INK);
        let mut x = 24.0;
        for (k, what) in hints {
            for k in *k {
                x += key(ui, k, x, h - 43.0) + 4.0;
            }
            let s = style(21.0, 500.0);
            ui.text(what, x + 6.0, h - 43.0, 32.0, s, Left, INK);
            x += ui.width(what, &s) + 32.0;
        }
    }
}
/// A cup, for an achievement.
pub const CUP: &str = r##"<path d="M30 14h40v24a20 20 0 0 1-40 0zM30 20H14q0 24 20 26M70 20h16q0 24-20 26M50 58v18M32 84h36" fill="none" stroke="currentColor" stroke-width="8" stroke-linejoin="round" stroke-linecap="round"/>"##;
/// Something was achieved: at the top, for a few seconds.
pub fn feat(ui: &mut Ui, page: [f32; 2], f: &crate::feats::Feat) {
    let (a, b) = (style(32.0, 800.0).wide(118.0), style(22.0, 500.0));
    let w = 128.0 + ui.width(f.name, &a).max(ui.width(f.how, &b)) + 36.0;
    let (x, y) = ((page[0] - w) / 2.0, 40.0);
    ui.fill([x - 4.0, y - 4.0, w + 8.0, 118.0], 10.0, PAPER);
    ui.fill([x, y, w, 110.0], 7.0, INK);
    ui.fill([x, y, 100.0, 110.0], 7.0, YELLOW);
    ui.icon(CUP, [0.0, 0.0, 100.0, 100.0], [x + 14.0, y + 19.0, 72.0, 72.0], INK);
    ui.text(f.name, x + 128.0, y + 16.0, 42.0, a, Left, PAPER);
    ui.text(f.how, x + 128.0, y + 62.0, 30.0, b, Left, PAPER);
}
/// A short message at the top.
pub fn toast(ui: &mut Ui, page: [f32; 2], t: &str) {
    let s = style(26.0, 650.0);
    let w = ui.width(t, &s) + 64.0;
    ui.fill([(page[0] - w) / 2.0, 60.0, w, 62.0], 6.0, INK);
    ui.text(t, page[0] / 2.0, 60.0, 60.0, s, Center, PAPER);
}
