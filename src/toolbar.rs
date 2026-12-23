//! The floating toolbar: layout, icons and tooltips.

use crate::gdip::{F, Gfx};
use crate::geom::{P, R};
use crate::lang::tr;
use crate::shapes::Kind;

pub const COLORS: [u32; 8] =
    [0xE5342B, 0xF28C28, 0xF7D038, 0x34A853, 0x2F80ED, 0xE64FA0, 0xFFFFFF, 0x161616];
pub const WIDTHS: [i32; 3] = [2, 4, 8];

const PANEL: u32 = 0xFF24211F;
const EDGE: u32 = 0xFF4A4440;
const INK: u32 = 0xFFF1ECE7;
const FADED: u32 = 0xFF7D756F;
const HOVER: u32 = 0xFF3A3532;
pub const ACCENT: u32 = 0xFFD9572B;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Btn {
    /// `None` moves and resizes the selection.
    Tool(Option<Kind>),
    Fill,
    Undo,
    Redo,
    Color(usize),
    Width(usize),
    Copy,
    Save,
    Close,
}

/// Tools in toolbar order; the index is also the number key.
pub const TOOLS: [Kind; 10] = [
    Kind::Blur, Kind::Pen, Kind::Marker, Kind::Line, Kind::Arrow,
    Kind::Rect, Kind::Ellipse, Kind::Triangle, Kind::Diamond, Kind::Text,
];

/// What the toolbar needs to know to draw itself.
pub struct Look {
    pub tool: Option<Kind>,
    pub color: u32,
    pub width: i32,
    pub fill: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub hot: Option<usize>,
}

pub struct Bar {
    pub panel: R,
    pub cells: Vec<(Btn, R)>,
    scale: f32,
    mon: R,
}

fn rows() -> [Vec<Option<Btn>>; 2] {
    let mut a = vec![Some(Btn::Tool(None))];
    a.extend(TOOLS[1..].iter().map(|&k| Some(Btn::Tool(Some(k)))));
    a.extend([Some(Btn::Tool(Some(Kind::Blur))), None, Some(Btn::Fill), None, Some(Btn::Undo), Some(Btn::Redo)]);
    let mut b: Vec<_> = (0..COLORS.len()).map(|i| Some(Btn::Color(i))).collect();
    b.push(None);
    b.extend((0..WIDTHS.len()).map(|i| Some(Btn::Width(i))));
    b.extend([None, Some(Btn::Copy), Some(Btn::Save), Some(Btn::Close)]);
    [a, b]
}

impl Bar {
    /// Places the bar below the selection, else above it, else inside it.
    pub fn new(sel: &R, mon: &R, scale: f32) -> Bar {
        let px = |n: f32| (n * scale).round() as i32;
        let (cell, sep, pad, gap) = (px(32.0), px(9.0), px(5.0), px(8.0));
        let w = cell * 14 + sep * 2 + pad * 2;
        let h = cell * 2 + pad * 2;
        let vis = sel.clip(mon);
        let y = if vis.b + gap + h <= mon.b {
            vis.b + gap
        } else if vis.t - gap - h >= mon.t {
            vis.t - gap - h
        } else {
            vis.b - gap - h
        };
        let panel = R::new(vis.r - w, y, vis.r, y + h).push_into(mon);
        let mut cells = Vec::with_capacity(28);
        for (i, row) in rows().into_iter().enumerate() {
            let y = panel.t + pad + i as i32 * cell;
            let mut x = panel.l + pad;
            for b in row {
                match b {
                    Some(b) => {
                        cells.push((b, R::new(x, y, x + cell, y + cell)));
                        x += cell;
                    }
                    None => x += sep,
                }
            }
        }
        Bar { panel, cells, scale, mon: *mon }
    }

    pub fn hit(&self, p: P) -> Option<usize> {
        self.cells.iter().position(|(_, r)| r.has(p))
    }

    /// The panel and the space its tooltips use.
    pub fn bounds(&self) -> R {
        let m = (40.0 * self.scale) as i32;
        R::new(self.panel.l - m * 3, self.panel.t - m, self.panel.r + m * 3, self.panel.b + m)
    }

    pub fn draw(&self, g: &Gfx, look: &Look) {
        let s = self.scale;
        g.fill_round(&self.panel, 8.0 * s, PANEL);
        g.round(&self.panel, 8.0 * s, EDGE, 1.0);
        for (i, (b, r)) in self.cells.iter().enumerate() {
            let on = match b {
                Btn::Tool(t) => *t == look.tool,
                Btn::Fill => look.fill,
                Btn::Width(n) => WIDTHS[*n] == look.width,
                _ => false,
            };
            let inner = r.grow(-(2.0 * s) as i32);
            if on {
                g.fill_round(&inner, 5.0 * s, ACCENT);
            } else if look.hot == Some(i) {
                g.fill_round(&inner, 5.0 * s, HOVER);
            }
            let dim = match b {
                Btn::Undo => !look.can_undo,
                Btn::Redo => !look.can_redo,
                Btn::Fill => !look.tool.is_some_and(Kind::is_closed) && !on,
                _ => false,
            };
            icon(g, *b, r, s, if dim { FADED } else { INK }, look);
        }
        if let Some((b, r)) = look.hot.and_then(|i| self.cells.get(i)) {
            self.tip(g, *b, r);
        }
    }

    fn tip(&self, g: &Gfx, b: Btn, r: &R) {
        let s = self.scale;
        let Some(text) = tip_text(b) else { return };
        let text: Vec<u16> = text.encode_utf16().collect();
        let size = 13.0 * s;
        let (w, h) = g.measure(&text, size);
        let (w, h) = (w as i32 + (14.0 * s) as i32, h as i32 + (8.0 * s) as i32);
        let gap = (5.0 * s) as i32;
        let x = r.center().0 - w / 2;
        let mut box_ = R::new(x, self.panel.b + gap, x + w, self.panel.b + gap + h);
        if box_.b > self.mon.b {
            box_ = box_.shift(0, self.panel.t - gap - box_.b);
        }
        let box_ = box_.push_into(&self.mon);
        g.fill_round(&box_, 4.0 * s, PANEL);
        g.round(&box_, 4.0 * s, EDGE, 1.0);
        g.text(&text, (box_.l as f32 + 7.0 * s, box_.t as f32 + 4.0 * s), size, INK);
    }
}

fn tip_text(b: Btn) -> Option<String> {
    let t = |en, t, key: &str| Some(format!("{}  ({key})", tr(en, t)));
    match b {
        Btn::Tool(None) => t("Move and resize", "Taşı ve boyutlandır", "V"),
        Btn::Tool(Some(k)) => {
            let (en, tu) = match k {
                Kind::Pen => ("Pen", "Kalem"),
                Kind::Marker => ("Highlighter", "Fosforlu kalem"),
                Kind::Line => ("Line", "Çizgi"),
                Kind::Arrow => ("Arrow", "Ok"),
                Kind::Rect => ("Rectangle", "Dikdörtgen"),
                Kind::Ellipse => ("Ellipse", "Elips"),
                Kind::Triangle => ("Triangle", "Üçgen"),
                Kind::Diamond => ("Diamond", "Eşkenar dörtgen"),
                Kind::Text => ("Text", "Yazı"),
                Kind::Blur => ("Pixelate", "Bulanıklaştır"),
            };
            let n = TOOLS.iter().position(|&x| x == k)?;
            t(en, tu, &n.to_string())
        }
        Btn::Fill => t("Fill shapes", "Şekillerin içini doldur", "F"),
        Btn::Undo => t("Undo", "Geri al", "Ctrl+Z"),
        Btn::Redo => t("Redo", "Yinele", "Ctrl+Y"),
        Btn::Copy => t("Copy", "Kopyala", "Enter"),
        Btn::Save => t("Save", "Kaydet", "Ctrl+S"),
        Btn::Close => t("Cancel", "İptal", "Esc"),
        Btn::Width(_) => t("Thickness", "Kalınlık", tr("wheel", "tekerlek")),
        Btn::Color(_) => None,
    }
}

/// Icons are drawn on a 20 by 20 grid centred in the cell.
fn icon(g: &Gfx, b: Btn, r: &R, s: f32, c: u32, look: &Look) {
    let (cx, cy) = r.center();
    let p = |x: f32, y: f32| -> F { (cx as f32 + (x - 10.0) * s, cy as f32 + (y - 10.0) * s) };
    let z = |n: f32| n * s;
    let w = 1.6 * s;
    match b {
        Btn::Tool(None) => {
            g.fill_poly(&[p(5.0, 3.0), p(5.0, 16.0), p(8.5, 12.8), p(13.5, 12.5)], c);
            g.line(&[p(9.0, 12.0), p(11.0, 16.5)], c, z(2.0));
        }
        Btn::Tool(Some(k)) => match k {
            Kind::Pen => {
                g.poly(&[p(3.5, 16.5), p(4.5, 12.5), p(13.5, 3.5), p(16.5, 6.5), p(7.5, 15.5)], c, w);
                g.line(&[p(11.5, 5.5), p(14.5, 8.5)], c, w);
            }
            Kind::Marker => {
                g.poly(&[p(6.5, 10.0), p(12.5, 3.0), p(16.5, 6.5), p(10.5, 13.5)], c, w);
                g.fill_poly(&[p(6.5, 10.0), p(10.5, 13.5), p(8.0, 14.5), p(5.0, 14.0)], c);
                g.line(&[p(3.5, 17.0), p(16.5, 17.0)], c, w);
            }
            Kind::Line => g.line(&[p(4.0, 16.0), p(16.0, 4.0)], c, z(2.0)),
            Kind::Arrow => {
                g.line(&[p(4.0, 16.0), p(15.5, 4.5)], c, z(2.0));
                g.line(&[p(8.5, 4.0), p(16.0, 4.0), p(16.0, 11.5)], c, z(2.0));
            }
            Kind::Rect => g.poly(&[p(3.5, 5.0), p(16.5, 5.0), p(16.5, 15.0), p(3.5, 15.0)], c, w),
            Kind::Ellipse => g.ellipse(p(3.0, 4.5), (z(14.0), z(11.0)), c, w),
            Kind::Triangle => g.poly(&[p(10.0, 3.5), p(17.0, 15.5), p(3.0, 15.5)], c, w),
            Kind::Diamond => g.poly(&[p(10.0, 3.0), p(17.0, 10.0), p(10.0, 17.0), p(3.0, 10.0)], c, w),
            Kind::Text => {
                g.line(&[p(4.5, 6.5), p(4.5, 4.5), p(15.5, 4.5), p(15.5, 6.5)], c, w);
                g.line(&[p(10.0, 4.5), p(10.0, 16.0)], c, w);
                g.line(&[p(8.0, 16.0), p(12.0, 16.0)], c, w);
            }
            Kind::Blur => {
                for (i, a) in [(0, 0xFF), (1, 0x60), (2, 0xB0), (3, 0x70), (4, 0xE0), (5, 0x50), (6, 0xA0), (7, 0x68), (8, 0xFF)] {
                    let (x, y) = (3.0 + (i % 3) as f32 * 4.8, 3.0 + (i / 3) as f32 * 4.8);
                    let q = [p(x, y), p(x + 4.2, y), p(x + 4.2, y + 4.2), p(x, y + 4.2)];
                    g.fill_poly(&q, (a as u32) << 24 | c & 0xFFFFFF);
                }
            }
        },
        Btn::Fill => {
            let q = [p(4.0, 4.0), p(16.0, 4.0), p(16.0, 16.0), p(4.0, 16.0)];
            g.fill_poly(&[p(4.0, 16.0), p(16.0, 4.0), p(16.0, 16.0)], c);
            g.poly(&q, c, w);
        }
        Btn::Undo | Btn::Redo => {
            let m = |x: f32, y: f32| if b == Btn::Undo { p(x, y) } else { p(20.0 - x, y) };
            g.line(&[m(7.5, 4.0), m(4.0, 7.5), m(7.5, 11.0)], c, w);
            g.line(&[m(4.0, 7.5), m(12.0, 7.5)], c, w);
            let at = if b == Btn::Undo { p(7.75, 7.5) } else { p(3.75, 7.5) };
            g.arc(at, z(8.5), 270.0, if b == Btn::Undo { 180.0 } else { -180.0 }, c, w);
            g.line(&[m(12.0, 16.0), m(8.0, 16.0)], c, w);
        }
        Btn::Color(i) => {
            g.dot(p(10.0, 10.0), z(7.0), 0xFF00_0000 | COLORS[i]);
            if COLORS[i] == 0x161616 {
                g.ellipse(p(3.0, 3.0), (z(14.0), z(14.0)), FADED, 1.0);
            }
            if COLORS[i] == look.color {
                g.ellipse(p(-0.5, -0.5), (z(21.0), z(21.0)), INK, z(1.8));
            }
        }
        Btn::Width(i) => g.dot(p(10.0, 10.0), z([1.8, 3.2, 5.2][i]), c),
        Btn::Copy => {
            g.poly(&[p(7.5, 7.5), p(16.5, 7.5), p(16.5, 16.5), p(7.5, 16.5)], c, w);
            g.line(&[p(4.5, 12.5), p(3.5, 12.5), p(3.5, 3.5), p(12.5, 3.5), p(12.5, 4.5)], c, w);
        }
        Btn::Save => {
            g.line(&[p(10.0, 3.0), p(10.0, 12.0)], c, w);
            g.line(&[p(6.0, 8.5), p(10.0, 12.5), p(14.0, 8.5)], c, w);
            g.line(&[p(3.5, 13.0), p(3.5, 16.5), p(16.5, 16.5), p(16.5, 13.0)], c, w);
        }
        Btn::Close => {
            g.line(&[p(5.0, 5.0), p(15.0, 15.0)], c, z(2.0));
            g.line(&[p(15.0, 5.0), p(5.0, 15.0)], c, z(2.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_on_the_monitor() {
        // A monitor to the left of the primary one, too.
        for mon in [R::new(0, 0, 1920, 1080), R::new(-1280, -200, 0, 824)] {
            let (l, t) = (mon.l, mon.t);
            for sel in [
                mon,
                R::new(l, t, l + 5, t + 5),
                R::new(mon.r - 5, mon.b - 5, mon.r, mon.b),
                R::new(l + 300, t + 10, l + 600, mon.b - 3),
            ] {
                for scale in [1.0, 1.25, 1.5, 2.0] {
                    let b = Bar::new(&sel, &mon, scale);
                    assert_eq!(b.panel.clip(&mon), b.panel, "{sel:?} {scale}");
                    assert_eq!(b.cells.len(), 28);
                    assert!(b.cells.iter().all(|(_, r)| r.clip(&b.panel) == *r));
                }
            }
        }
    }

    #[test]
    fn hit_finds_each_button() {
        let b = Bar::new(&R::new(0, 0, 900, 500), &R::new(0, 0, 1920, 1080), 1.0);
        for (i, (_, r)) in b.cells.iter().enumerate() {
            assert_eq!(b.hit(r.center()), Some(i));
        }
        assert_eq!(b.hit((1900, 1000)), None);
    }
}
