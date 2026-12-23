//! Annotations: what the user draws on the picture.

use crate::capture::Dib;
use crate::gdip::{F, Gfx};
use crate::geom::{P, R};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pen,
    Marker,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Triangle,
    Diamond,
    Text,
    Blur,
}

impl Kind {
    /// Shapes that can be filled.
    pub fn is_closed(self) -> bool {
        matches!(self, Kind::Rect | Kind::Ellipse | Kind::Triangle | Kind::Diamond)
    }
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub kind: Kind,
    /// `0xRRGGBB`
    pub color: u32,
    pub width: i32,
    pub fill: bool,
    /// All points of a pen stroke; two corners for everything else.
    pub pts: Vec<P>,
    pub text: Vec<u16>,
}

fn f(p: P) -> F {
    (p.0 as f32, p.1 as f32)
}

pub fn font_size(width: i32) -> f32 {
    (12 + width * 3) as f32
}

/// Tip and the two back corners of an arrow head, and where the shaft ends.
fn arrow(a: F, b: F, w: f32) -> ([F; 3], F) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy).max(0.001);
    let (ux, uy) = (dx / len, dy / len);
    let head = (w * 3.0 + 8.0).min(len);
    let half = head * 0.5;
    let base = (b.0 - ux * head, b.1 - uy * head);
    let tri = [b, (base.0 - uy * half, base.1 + ux * half), (base.0 + uy * half, base.1 - ux * half)];
    (tri, (b.0 - ux * head * 0.8, b.1 - uy * head * 0.8))
}

fn corners(kind: Kind, r: &R) -> Vec<F> {
    let (l, t, rr, b) = (r.l as f32, r.t as f32, r.r as f32, r.b as f32);
    let (cx, cy) = ((l + rr) / 2.0, (t + b) / 2.0);
    match kind {
        Kind::Triangle => vec![(cx, t), (rr, b), (l, b)],
        Kind::Diamond => vec![(cx, t), (rr, cy), (cx, b), (l, cy)],
        _ => vec![(l, t), (rr, t), (rr, b), (l, b)],
    }
}

impl Shape {
    fn rect(&self) -> R {
        match (self.pts.first(), self.pts.last()) {
            (Some(&a), Some(&b)) => R::span(a, b),
            _ => R::default(),
        }
    }

    fn pad(&self) -> i32 {
        match self.kind {
            Kind::Blur => 1,
            Kind::Text => 6,
            _ => self.width * 3 + 12,
        }
    }

    /// Everything the shape may touch.
    pub fn bounds(&self) -> R {
        Self::around(&self.pts, self.pad())
    }

    /// The part that changes when a point is added to a pen stroke.
    pub fn tail_bounds(&self) -> R {
        let n = self.pts.len();
        Self::around(&self.pts[n.saturating_sub(4)..], self.pad())
    }

    fn around(pts: &[P], pad: i32) -> R {
        let Some(&p) = pts.first() else { return R::default() };
        let mut r = R::new(p.0, p.1, p.0, p.1);
        for p in pts {
            r = R::new(r.l.min(p.0), r.t.min(p.1), r.r.max(p.0), r.b.max(p.1));
        }
        r.grow(pad)
    }

    /// True when there is nothing worth keeping, such as a click without a drag.
    pub fn is_empty(&self) -> bool {
        match self.kind {
            Kind::Pen | Kind::Marker => self.pts.is_empty(),
            Kind::Text => self.text.iter().all(|&c| c == 32 || c == 10),
            _ => self.rect().w().max(self.rect().h()) < 3,
        }
    }

    /// Draws everything except `Blur`, which works on pixels: see `pixelate`.
    pub fn draw(&self, g: &Gfx) {
        let c = 0xFF00_0000 | self.color;
        let w = self.width as f32;
        let r = self.rect();
        match self.kind {
            Kind::Pen | Kind::Marker => {
                let (c, w) = match self.kind {
                    Kind::Marker => (0x6000_0000 | self.color, w * 4.0 + 6.0),
                    _ => (c, w),
                };
                let pts: Vec<F> = self.pts.iter().map(|&p| f(p)).collect();
                match pts.len() {
                    0 => {}
                    1 => g.dot(pts[0], w / 2.0, c),
                    _ => g.curve(&pts, c, w),
                }
            }
            Kind::Line => g.line(&[f(self.pts[0]), f(self.pts[1])], c, w),
            Kind::Arrow => {
                let (head, end) = arrow(f(self.pts[0]), f(self.pts[1]), w);
                g.line(&[f(self.pts[0]), end], c, w);
                g.fill_poly(&head, c);
            }
            Kind::Ellipse => {
                let (at, size) = ((r.l as f32, r.t as f32), (r.w() as f32, r.h() as f32));
                if self.fill {
                    g.fill_ellipse(at, size, c);
                } else {
                    g.ellipse(at, size, c, w);
                }
            }
            Kind::Rect | Kind::Triangle | Kind::Diamond => {
                let pts = corners(self.kind, &r);
                if self.fill {
                    g.fill_poly(&pts, c);
                } else {
                    g.poly(&pts, c, w);
                }
            }
            Kind::Text => g.text(&self.text, f(self.pts[0]), font_size(self.width), c),
            Kind::Blur => {}
        }
    }

    /// `Blur`: writes the mosaic of `base` into `out` (row-major pixels of the
    /// same size), but only inside `clip`.
    pub fn pixelate(&self, base: &Dib, out: *mut u32, clip: &R) {
        let r = self.rect().clip(&base.rect());
        let n = 8 + self.width * 2;
        let mut y = r.t;
        while y < r.b {
            let mut x = r.l;
            while x < r.r {
                let b = R::new(x, y, (x + n).min(r.r), (y + n).min(r.b));
                let vis = b.clip(clip);
                if !vis.empty() {
                    let mut sum = [0u32; 3];
                    for yy in b.t..b.b {
                        for p in base.row(yy, b.l, b.r) {
                            sum[0] += p >> 16 & 255;
                            sum[1] += p >> 8 & 255;
                            sum[2] += p & 255;
                        }
                    }
                    let k = (b.w() * b.h()) as u32;
                    let c = sum[0] / k << 16 | sum[1] / k << 8 | sum[2] / k;
                    for yy in vis.t..vis.b {
                        for xx in vis.l..vis.r {
                            // In range: `vis` is inside `base`, and `out` has its size.
                            unsafe { *out.add((yy * base.w + xx) as usize) = c };
                        }
                    }
                }
                x += n;
            }
            y += n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gdip::Gdip;

    fn shape(kind: Kind, pts: &[P]) -> Shape {
        Shape { kind, color: 0xFF0000, width: 4, fill: false, pts: pts.to_vec(), text: vec![] }
    }

    fn white(w: i32, h: i32) -> Dib {
        let mut d = Dib::new(w, h).unwrap();
        d.px_mut().fill(0xFFFFFF);
        d
    }

    /// Each shape must paint something, and only inside its bounds.
    #[test]
    fn shapes_stay_inside_their_bounds() {
        let gp = Gdip::load().unwrap();
        for kind in [
            Kind::Pen, Kind::Marker, Kind::Line, Kind::Arrow,
            Kind::Rect, Kind::Ellipse, Kind::Triangle, Kind::Diamond,
        ] {
            for fill in [false, true] {
                for width in [1, 4, 40] {
                    // Dragged up and to the left on purpose.
                    let mut s = shape(kind, &[(300, 280), (180, 200)]);
                    (s.fill, s.width) = (fill, width);
                    let d = white(500, 500);
                    s.draw(&gp.on(&d, d.rect()));
                    let b = s.bounds();
                    let mut painted = 0;
                    for y in 0..d.h {
                        for (x, p) in d.row(y, 0, d.w).iter().enumerate() {
                            if p & 0xFFFFFF != 0xFFFFFF {
                                painted += 1;
                                assert!(b.has((x as i32, y)), "{kind:?} {width} outside at {x},{y}");
                            }
                        }
                    }
                    assert!(painted > 50, "{kind:?} painted {painted}");
                }
            }
        }
    }

    #[test]
    fn text_with_turkish_letters() {
        let gp = Gdip::load().unwrap();
        let d = white(300, 100);
        let g = gp.on(&d, d.rect());
        let s: Vec<u16> = "ğüşiöçİ".encode_utf16().collect();
        assert!(g.measure(&s, 24.0).0 > 60.0);
        let trailing: Vec<u16> = "ğüşiöçİ  ".encode_utf16().collect();
        assert!(g.measure(&trailing, 24.0).0 > g.measure(&s, 24.0).0);
        let mut t = shape(Kind::Text, &[(10, 10), (10, 10)]);
        assert!(t.is_empty());
        t.text = s;
        t.draw(&g);
        assert!(d.px().iter().any(|p| p & 0xFFFFFF == 0xFF0000));
    }

    #[test]
    fn blur_averages_blocks_and_respects_clip() {
        let mut d = white(64, 64);
        for (i, p) in d.px_mut().iter_mut().enumerate() {
            *p = if i % 2 == 0 { 0 } else { 0xFFFFFF };
        }
        let mut out = vec![1u32; 64 * 64];
        // Reaches outside the picture on purpose.
        let s = shape(Kind::Blur, &[(-10, -10), (200, 32)]);
        s.pixelate(&d, out.as_mut_ptr(), &R::new(0, 0, 64, 8));
        assert_eq!(out[0], 0x7F7F7F);
        assert_eq!(out[64 * 7 + 63], 0x7F7F7F);
        assert_eq!(out[64 * 8], 1);
    }

    #[test]
    fn clicks_without_a_drag_are_dropped() {
        assert!(shape(Kind::Rect, &[(5, 5), (6, 6)]).is_empty());
        assert!(!shape(Kind::Line, &[(5, 5), (5, 50)]).is_empty());
        assert!(!shape(Kind::Pen, &[(5, 5)]).is_empty());
    }
}
