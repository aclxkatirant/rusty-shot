//! The capture screen: pick an area, adjust it, draw on it.
//!
//! `Overlay` holds plain state and draws into its own back buffer, so the
//! tests can drive it without showing a window.

use crate::capture::{self, Dib};
use crate::gdip::{Gdip, Gfx};
use crate::geom::{P, R, snap_line, snap_square};
use crate::lang::wide;
use crate::shapes::{Kind, Shape, font_size};
use crate::toolbar::{ACCENT, Bar, Btn, COLORS, Look, TOOLS, WIDTHS};
use std::cell::{Cell, RefCell};
use std::{mem, ptr};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Cancel,
    Copy,
    Save,
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    /// Selecting an area; true once the mouse really moved.
    New(P, bool),
    Move(P, R),
    /// Edges being dragged, see `edges_at`.
    Resize(u8, R),
    Draw,
}

const LEFT: u8 = 1;
const TOP: u8 = 2;
const RIGHT: u8 = 4;
const BOTTOM: u8 = 8;

/// Tool settings kept from one capture to the next.
#[derive(Clone, Copy)]
struct Prefs {
    color: u32,
    width: i32,
    fill: bool,
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
    static PREFS: Cell<Prefs> = const {
        Cell::new(Prefs { color: COLORS[0], width: WIDTHS[1], fill: false })
    };
}

pub struct Overlay {
    hwnd: HWND,
    shot: Dib,
    /// The picture with finished annotations; made on the first one.
    canvas: Option<Dib>,
    back: Dib,
    gp: Gdip,
    wins: Vec<R>,
    mons: Vec<R>,
    scale: f32,
    sel: Option<R>,
    /// The window under the cursor before anything is selected.
    hover: Option<R>,
    drag: Drag,
    mouse: P,
    shift: bool,
    tool: Option<Kind>,
    prefs: Prefs,
    shapes: Vec<Shape>,
    redo: Vec<Shape>,
    /// The shape being drawn, or the text being typed.
    cur: Option<Shape>,
    bar: Option<Bar>,
    hot: Option<usize>,
}

impl Overlay {
    fn new(shot: Dib, wins: Vec<R>, mons: Vec<R>, scale: f32) -> Option<Overlay> {
        let back = Dib::new(shot.w, shot.h)?;
        Some(Overlay {
            hwnd: ptr::null_mut(),
            back,
            canvas: None,
            gp: Gdip::load()?,
            wins,
            mons,
            scale,
            sel: None,
            hover: None,
            drag: Drag::None,
            mouse: (-1000, -1000),
            shift: false,
            tool: None,
            prefs: PREFS.get(),
            shapes: Vec::new(),
            redo: Vec::new(),
            cur: None,
            bar: None,
            hot: None,
            shot,
        })
    }

    fn base(&self) -> &Dib {
        self.canvas.as_ref().unwrap_or(&self.shot)
    }
    fn px(&self, n: f32) -> i32 {
        (n * self.scale).round() as i32
    }
    fn typing(&self) -> bool {
        self.cur.as_ref().is_some_and(|s| s.kind == Kind::Text)
    }
    /// No finished selection yet, or one being made: show the magnifier.
    fn picking(&self) -> bool {
        self.sel.is_none() || matches!(self.drag, Drag::New(..) | Drag::Resize(..))
    }

    fn invalidate(&self, r: R) {
        let r = r.clip(&self.shot.rect());
        if !self.hwnd.is_null() && !r.empty() {
            let r = RECT { left: r.l, top: r.t, right: r.r, bottom: r.b };
            unsafe { InvalidateRect(self.hwnd, &r, 0) };
        }
    }
    /// A selection with its border, handles and size label.
    fn invalidate_sel(&self, r: Option<R>) {
        if let Some(r) = r {
            let label = R::new(r.l, r.t, r.l + self.px(150.0), r.t + self.px(30.0));
            self.invalidate(r.union(&label).grow(self.px(30.0)));
        }
    }
    fn invalidate_bar(&self) {
        if let Some(b) = &self.bar {
            self.invalidate(b.bounds());
        }
    }

    fn lens(&self) -> R {
        let (w, h, d) = (self.px(146.0), self.px(170.0), self.px(20.0));
        let (x, y) = self.mouse;
        let mon = self.mon_at(self.mouse);
        let l = if x + d + w > mon.r { x - d - w } else { x + d };
        let t = if y + d + h > mon.b { y - d - h } else { y + d };
        R::new(l, t, l + w, t + h)
    }
    fn mon_at(&self, p: P) -> R {
        self.mons.iter().find(|m| m.has(p)).copied().unwrap_or(self.shot.rect())
    }

    // ---- state changes ----

    fn set_sel(&mut self, r: Option<R>) {
        if r == self.sel {
            return;
        }
        self.invalidate_sel(self.sel.or(self.hover));
        self.sel = r;
        self.invalidate_sel(r);
    }

    fn show_bar(&mut self, on: bool) {
        self.invalidate_bar();
        self.hot = None;
        self.bar = match self.sel {
            Some(s) if on => {
                let mon = self.mon_at((s.r - 1, s.b - 1));
                Some(Bar::new(&s, &mon, self.scale))
            }
            _ => None,
        };
        self.invalidate_bar();
    }

    fn update_hover(&mut self) {
        let h = if self.sel.is_none() && self.drag == Drag::None {
            let full = self.shot.rect();
            self.wins.iter().find(|w| w.has(self.mouse)).map(|w| w.clip(&full))
        } else {
            None
        };
        if h != self.hover {
            self.invalidate_sel(self.hover);
            self.hover = h;
            self.invalidate_sel(h);
        }
    }

    fn edges_at(&self, p: P) -> u8 {
        let (Some(s), None) = (self.sel, self.tool) else { return 0 };
        let m = self.px(7.0);
        if !s.grow(m).has(p) {
            return 0;
        }
        let near = |a: i32, b: i32| (a - b).abs() <= m;
        let (l, r) = (near(p.0, s.l), near(p.0, s.r));
        let (t, b) = (near(p.1, s.t), near(p.1, s.b));
        // On a tiny selection both edges are near: prefer right and bottom.
        (if r { RIGHT } else if l { LEFT } else { 0 })
            | (if b { BOTTOM } else if t { TOP } else { 0 })
    }

    fn set_tool(&mut self, t: Option<Kind>) {
        self.finish_text();
        self.tool = t;
        self.invalidate_bar();
        self.invalidate_sel(self.sel);
    }

    /// Applies a colour, width or fill change, also to the text being typed.
    fn set_prefs(&mut self, p: Prefs) {
        self.prefs = p;
        PREFS.set(p);
        if self.typing() {
            self.edit_text(|s| {
                s.color = p.color;
                s.width = p.width;
            });
        }
        self.invalidate_bar();
    }

    fn add(&mut self, s: Shape) {
        if s.is_empty() {
            return;
        }
        if self.canvas.is_none() {
            let Some(mut c) = Dib::new(self.shot.w, self.shot.h) else { return };
            c.px_mut().copy_from_slice(self.shot.px());
            self.canvas = Some(c);
        }
        self.bake(&s);
        self.shapes.push(s);
        self.redo.clear();
        self.invalidate_bar();
    }

    fn bake(&self, s: &Shape) {
        if let Some(c) = &self.canvas {
            if s.kind == Kind::Blur {
                s.pixelate(c, c.ptr(), &c.rect());
            } else {
                s.draw(&self.gp.on(c, c.rect()));
            }
            self.invalidate(s.bounds());
        }
    }

    fn undo(&mut self) {
        if self.cur.is_some() {
            self.drop_current();
            return;
        }
        let Some(s) = self.shapes.pop() else { return };
        if let Some(c) = &mut self.canvas {
            c.px_mut().copy_from_slice(self.shot.px());
        }
        for x in &self.shapes {
            self.bake(x);
        }
        self.invalidate(s.bounds());
        self.redo.push(s);
        self.invalidate_bar();
    }

    fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.bake(&s);
            self.shapes.push(s);
            self.invalidate_bar();
        }
    }

    fn drop_current(&mut self) {
        if let Some(s) = self.cur.take() {
            self.invalidate(s.bounds());
        }
        if self.drag == Drag::Draw {
            self.drag = Drag::None;
        }
    }

    // ---- text ----

    fn edit_text(&mut self, f: impl FnOnce(&mut Shape)) {
        let Some(mut s) = self.cur.take() else { return };
        self.invalidate(s.bounds());
        f(&mut s);
        let size = font_size(s.width);
        // The extra letter keeps the height right after a line break.
        let mut probe = s.text.clone();
        probe.push(b'|' as u16);
        let (w, h) = self.gp.on(&self.back, self.back.rect()).measure(&probe, size);
        let at = s.pts[0];
        s.pts[1] = (at.0 + w.ceil() as i32 + 2, at.1 + h.ceil() as i32);
        self.invalidate(s.bounds());
        self.cur = Some(s);
    }

    fn finish_text(&mut self) {
        if self.typing() {
            if let Some(s) = self.cur.take() {
                self.invalidate(s.bounds());
                self.add(s);
            }
        }
    }

    fn typed(&mut self, c: u16) {
        if !self.typing() {
            return;
        }
        match c {
            8 => self.edit_text(|s| {
                // An emoji is two units: remove both.
                if s.text.pop().is_some_and(|c| (0xDC00..0xE000).contains(&c)) {
                    s.text.pop();
                }
            }),
            13 => self.edit_text(|s| s.text.push(10)),
            c if c >= 32 && c != 127 => self.edit_text(|s| s.text.push(c)),
            _ => {}
        }
    }

    // ---- input ----

    fn down(&mut self, p: P) -> Option<Done> {
        self.mouse = p;
        if let Some(b) = &self.bar {
            if b.panel.has(p) {
                return b.hit(p).map(|i| b.cells[i].0).and_then(|b| self.press(b));
            }
        }
        let was_typing = self.typing();
        self.finish_text();
        let Some(sel) = self.sel else {
            self.drag = Drag::New(p, false);
            return None;
        };
        if let Some(kind) = self.tool {
            if kind == Kind::Text {
                // The first click outside a text only finishes it.
                if !was_typing {
                    let at = (p.0, p.1 - (font_size(self.prefs.width) * 0.65) as i32);
                    self.cur = Some(self.shape(kind, at));
                    self.edit_text(|_| {});
                }
            } else {
                self.cur = Some(self.shape(kind, p));
                self.drag = Drag::Draw;
            }
            return None;
        }
        let e = self.edges_at(p);
        self.drag = if e != 0 {
            Drag::Resize(e, sel)
        } else if sel.has(p) {
            Drag::Move(p, sel)
        } else {
            Drag::New(p, false)
        };
        if e != 0 {
            self.show_bar(false);
            self.invalidate(self.lens());
        }
        None
    }

    fn shape(&self, kind: Kind, p: P) -> Shape {
        let n = if matches!(kind, Kind::Pen | Kind::Marker) { 1 } else { 2 };
        Shape {
            kind,
            color: self.prefs.color,
            width: self.prefs.width,
            fill: self.prefs.fill,
            pts: vec![p; n],
            text: Vec::new(),
        }
    }

    fn moved(&mut self, p: P) {
        if p == self.mouse {
            return;
        }
        let lens = self.lens();
        self.mouse = p;
        if self.picking() {
            self.invalidate(lens);
            self.invalidate(self.lens());
        }
        let full = self.shot.rect();
        match self.drag {
            Drag::None => {
                self.update_hover();
                let hot = self.bar.as_ref().and_then(|b| b.hit(p));
                if hot != self.hot {
                    self.hot = hot;
                    self.invalidate_bar();
                }
            }
            Drag::New(a, real) => {
                if !real && (p.0 - a.0).abs().max((p.1 - a.1).abs()) < 4 {
                    return;
                }
                if !real {
                    self.show_bar(false);
                }
                self.drag = Drag::New(a, true);
                let q = if self.shift { snap_square(a, p) } else { p };
                let r = R::span(a, q);
                self.set_sel(Some(R::new(r.l, r.t, r.r + 1, r.b + 1).clip(&full)));
                self.hover = None;
            }
            Drag::Move(a, r) => {
                if self.bar.is_some() {
                    self.show_bar(false);
                }
                self.set_sel(Some(r.shift(p.0 - a.0, p.1 - a.1).push_into(&full)));
            }
            Drag::Resize(e, r) => {
                let a = (if e & LEFT != 0 { p.0 } else { r.l }, if e & TOP != 0 { p.1 } else { r.t });
                let b = (if e & RIGHT != 0 { p.0 } else { r.r }, if e & BOTTOM != 0 { p.1 } else { r.b });
                let mut n = R::span(a, b);
                n.r = n.r.max(n.l + 1);
                n.b = n.b.max(n.t + 1);
                let n = n.clip(&full);
                if !n.empty() {
                    self.set_sel(Some(n));
                }
            }
            Drag::Draw => self.draw_to(p),
        }
    }

    fn draw_to(&mut self, p: P) {
        let shift = self.shift;
        let Some(s) = &mut self.cur else { return };
        let dirty = if matches!(s.kind, Kind::Pen | Kind::Marker) {
            let last = s.pts[s.pts.len() - 1];
            if (p.0 - last.0).abs() + (p.1 - last.1).abs() < 3 {
                return;
            }
            s.pts.push(p);
            s.tail_bounds()
        } else {
            let old = s.bounds();
            let a = s.pts[0];
            s.pts[1] = match s.kind {
                Kind::Line | Kind::Arrow if shift => snap_line(a, p),
                _ if shift => snap_square(a, p),
                _ => p,
            };
            old.union(&s.bounds())
        };
        self.invalidate(dirty);
    }

    fn up(&mut self, p: P) {
        self.moved(p);
        match mem::replace(&mut self.drag, Drag::None) {
            Drag::New(_, false) => {
                // A click: take the window under the cursor.
                if self.sel.is_none() {
                    self.update_hover();
                    let w = self.hover.unwrap_or_else(|| self.mon_at(p));
                    self.set_sel(Some(w));
                    self.hover = None;
                }
                self.invalidate(self.lens());
                self.show_bar(true);
            }
            Drag::New(..) | Drag::Resize(..) => {
                self.invalidate(self.lens());
                self.show_bar(true);
            }
            Drag::Move(..) => self.show_bar(true),
            Drag::Draw => {
                if let Some(s) = self.cur.take() {
                    self.invalidate(s.bounds());
                    self.add(s);
                }
            }
            Drag::None => {}
        }
    }

    fn press(&mut self, b: Btn) -> Option<Done> {
        let p = self.prefs;
        match b {
            Btn::Tool(t) => self.set_tool(t),
            Btn::Fill => self.set_prefs(Prefs { fill: !p.fill, ..p }),
            Btn::Color(i) => self.set_prefs(Prefs { color: COLORS[i], ..p }),
            Btn::Width(i) => self.set_prefs(Prefs { width: WIDTHS[i], ..p }),
            Btn::Undo => self.undo(),
            Btn::Redo => self.redo(),
            Btn::Copy => return Some(Done::Copy),
            Btn::Save => return Some(Done::Save),
            Btn::Close => return Some(Done::Cancel),
        }
        None
    }

    fn wheel(&mut self, up: bool) {
        if self.sel.is_some() {
            let w = (self.prefs.width + if up { 1 } else { -1 }).clamp(1, 40);
            self.set_prefs(Prefs { width: w, ..self.prefs });
        }
    }

    /// Right click: one step back.
    fn back_out(&mut self) -> Option<Done> {
        if self.cur.is_some() {
            self.drop_current();
        } else if self.drag != Drag::None {
        } else if self.tool.is_some() {
            self.set_tool(None);
        } else if self.sel.is_some() {
            self.set_sel(None);
            self.show_bar(false);
            self.invalidate(self.lens());
            self.update_hover();
        } else {
            return Some(Done::Cancel);
        }
        None
    }

    fn key(&mut self, vk: u16, ctrl: bool) -> Option<Done> {
        let ready = self.sel.is_some() && self.drag == Drag::None;
        if ctrl {
            match vk {
                0x43 if ready => return Some(Done::Copy),
                0x53 if ready => return Some(Done::Save),
                0x5A if self.shift => self.redo(),
                0x5A => self.undo(),
                0x59 => self.redo(),
                0x41 if self.drag == Drag::None && !self.typing() => {
                    let m = self.mon_at(self.mouse);
                    self.set_sel(Some(m));
                    self.hover = None;
                    self.invalidate(self.lens());
                    self.show_bar(true);
                }
                _ => {}
            }
            return None;
        }
        if vk == VK_ESCAPE {
            if self.typing() {
                self.drop_current();
                return None;
            }
            return Some(Done::Cancel);
        }
        if self.typing() || !ready {
            return None;
        }
        match vk {
            VK_RETURN => return Some(Done::Copy),
            0x56 => self.set_tool(None),
            0x46 => return self.press(Btn::Fill),
            0x30..=0x39 => self.set_tool(Some(TOOLS[(vk - 0x30) as usize])),
            VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN => {
                let n = if self.shift { 10 } else { 1 };
                let (dx, dy) = match vk {
                    VK_LEFT => (-n, 0),
                    VK_RIGHT => (n, 0),
                    VK_UP => (0, -n),
                    _ => (0, n),
                };
                let r = self.sel.map(|s| s.shift(dx, dy).push_into(&self.shot.rect()));
                self.set_sel(r);
                self.show_bar(true);
            }
            _ => {}
        }
        None
    }

    // ---- drawing ----

    /// Rebuilds the `dirty` part of the back buffer.
    fn compose(&mut self, dirty: R) {
        let dirty = dirty.clip(&self.back.rect());
        if dirty.empty() {
            return;
        }
        let clear = self.sel.or(self.hover).unwrap_or_default().clip(&dirty);
        let base = self.canvas.as_ref().unwrap_or(&self.shot);
        for y in dirty.t..dirty.b {
            let src = base.row(y, dirty.l, dirty.r);
            let dst = self.back.row_mut(y, dirty.l, dirty.r);
            let (a, b) = if y >= clear.t && y < clear.b {
                ((clear.l - dirty.l) as usize, (clear.r - dirty.l) as usize)
            } else {
                (0, 0)
            };
            dim(&src[..a], &mut dst[..a]);
            dst[a..b].copy_from_slice(&src[a..b]);
            dim(&src[b..], &mut dst[b..]);
        }

        if let Some(s) = self.cur.as_ref().filter(|s| s.kind == Kind::Blur) {
            s.pixelate(self.base(), self.back.ptr(), &dirty);
        }
        let g = self.gp.on(&self.back, dirty);
        if let Some(s) = &self.cur {
            s.draw(&g);
            if s.kind == Kind::Text {
                self.draw_caret(&g, s);
            }
        }
        if let Some(r) = self.sel.or(self.hover) {
            self.draw_frame(&g, &r);
        }
        if let Some(b) = &self.bar {
            if !b.bounds().clip(&dirty).empty() {
                let look = Look {
                    tool: self.tool,
                    color: self.prefs.color,
                    width: self.prefs.width,
                    fill: self.prefs.fill,
                    can_undo: !self.shapes.is_empty() || self.cur.is_some(),
                    can_redo: !self.redo.is_empty(),
                    hot: self.hot,
                };
                b.draw(&g, &look);
            }
        }
        if self.picking() {
            let lens = self.lens();
            if !lens.clip(&dirty).empty() {
                self.draw_lens(&g, lens);
            }
        }
    }

    fn draw_caret(&self, g: &Gfx, s: &Shape) {
        let start = s.text.iter().rposition(|&c| c == 10).map_or(0, |i| i + 1);
        let size = font_size(s.width);
        let line = g.measure(&s.text[start..], size).0;
        let height = size * 1.33;
        let (x, b) = (s.pts[0].0 as f32 + line + 1.0, s.pts[1].1 as f32);
        g.line(&[(x, b - height + 2.0), (x, b - 2.0)], 0xFF00_0000 | s.color, 1.5 * self.scale);
        let q = [s.pts[0], (s.pts[1].0, s.pts[0].1), s.pts[1], (s.pts[0].0, s.pts[1].1)];
        g.poly(&q.map(|p| (p.0 as f32, p.1 as f32)), 0x80FFFFFF, 1.0);
    }

    fn draw_frame(&self, g: &Gfx, r: &R) {
        let w = (self.scale * 2.0).round();
        let (l, t, rr, b) = (r.l as f32, r.t as f32, r.r as f32, r.b as f32);
        let h = w / 2.0;
        // The frame goes around the area, but stays on the monitor: at a screen
        // edge, as with a maximised window, it moves just inside.
        let mon = self.mons.iter().find(|m| r.clip(m) == *r).copied().unwrap_or(self.shot.rect());
        let (fl, ft) = ((l - h).max(mon.l as f32 + h), (t - h).max(mon.t as f32 + h));
        let (fr, fb) = ((rr + h).min(mon.r as f32 - h), (b + h).min(mon.b as f32 - h));
        g.poly(&[(fl, ft), (fr, ft), (fr, fb), (fl, fb)], ACCENT, w);
        if self.sel.is_some() && self.tool.is_none() {
            let (cx, cy) = ((l + rr) / 2.0, (t + b) / 2.0);
            let s = 4.0 * self.scale;
            for c in [(l, t), (cx, t), (rr, t), (rr, cy), (rr, b), (cx, b), (l, b), (l, cy)] {
                g.dot(c, s + 1.0, ACCENT);
                g.dot(c, s - 0.5, 0xFFFFFFFF);
            }
        }
        let text: Vec<u16> = format!("{} × {}", r.w(), r.h()).encode_utf16().collect();
        let size = 13.0 * self.scale;
        let (tw, th) = g.measure(&text, size);
        let (bw, bh) = (tw as i32 + self.px(12.0), th as i32 + self.px(5.0));
        let y = if r.t >= bh + self.px(8.0) { r.t - bh - self.px(7.0) } else { r.t + self.px(7.0) };
        let x = if y > r.t { r.l + self.px(7.0) } else { r.l };
        let tag = R::new(x, y, x + bw, y + bh);
        g.fill_round(&tag, 4.0 * self.scale, 0xE0242120);
        let at = (x as f32 + 6.0 * self.scale, y as f32 + 2.5 * self.scale);
        g.text(&text, at, size, 0xFFFFFFFF);
    }

    /// The magnifier: 17 by 17 pixels, position and colour.
    fn draw_lens(&self, g: &Gfx, r: R) {
        const N: i32 = 17;
        let s = self.scale;
        g.fill_round(&r, 6.0 * s, 0xFF24211F);
        let cell = (r.w() - self.px(8.0)) / N;
        let inset = (r.w() - cell * N) / 2;
        let (x0, y0) = (r.l + inset, r.t + inset);
        let full = self.shot.rect();
        let clip = self.back.rect();
        let base = self.base();
        for j in 0..N {
            for i in 0..N {
                let p = (self.mouse.0 + i - N / 2, self.mouse.1 + j - N / 2);
                let c = if full.has(p) { base.row(p.1, p.0, p.0 + 1)[0] } else { 0 };
                let q = R::new(x0 + i * cell, y0 + j * cell, x0 + (i + 1) * cell, y0 + (j + 1) * cell)
                    .clip(&clip);
                for y in q.t..q.b {
                    for x in q.l..q.r {
                        // In range: `q` is clipped to the back buffer.
                        unsafe { *self.back.ptr().add((y * self.back.w + x) as usize) = c };
                    }
                }
            }
        }
        let m = N / 2 * cell;
        let (a, b) = ((x0 + m) as f32, (y0 + m) as f32);
        let e = cell as f32;
        let q = [(a, b), (a + e, b), (a + e, b + e), (a, b + e)];
        g.poly(&q, 0xFF000000, 3.0 * s);
        g.poly(&q, 0xFFFFFFFF, 1.5 * s);
        let c = if full.has(self.mouse) {
            base.row(self.mouse.1, self.mouse.0, self.mouse.0 + 1)[0] & 0xFFFFFF
        } else {
            0
        };
        let text: Vec<u16> =
            format!("{}, {}  #{c:06X}", self.mouse.0, self.mouse.1).encode_utf16().collect();
        let size = 12.0 * s;
        let (tw, th) = g.measure(&text, size);
        let foot = (r.b - (y0 + cell * N)) as f32;
        let at = (r.l as f32 + (r.w() as f32 - tw) / 2.0, r.b as f32 - (foot + th) / 2.0);
        g.text(&text, at, size, 0xFFF1ECE7);
        g.round(&r, 6.0 * s, 0xFF4A4440, 1.0);
    }

    fn cursor(&self) -> *const u16 {
        let p = self.mouse;
        if self.bar.as_ref().is_some_and(|b| b.panel.has(p)) {
            return IDC_ARROW;
        }
        match self.tool {
            Some(Kind::Text) => return IDC_IBEAM,
            Some(_) => return IDC_CROSS,
            None => {}
        }
        let e = match self.drag {
            Drag::Resize(e, _) => e,
            Drag::New(..) => 0,
            _ => self.edges_at(p),
        };
        match e {
            LEFT | RIGHT => IDC_SIZEWE,
            TOP | BOTTOM => IDC_SIZENS,
            0 if matches!(self.drag, Drag::New(..)) => IDC_CROSS,
            0 if self.sel.is_some_and(|s| s.has(p)) => IDC_SIZEALL,
            0 => IDC_CROSS,
            _ if e == LEFT | TOP || e == RIGHT | BOTTOM => IDC_SIZENWSE,
            _ => IDC_SIZENESW,
        }
    }

    /// The finished picture and the selected part of it.
    fn finish(mut self) -> Option<(Dib, R)> {
        self.finish_text();
        let sel = self.sel?;
        Some((self.canvas.take().unwrap_or(self.shot), sel))
    }
}

/// Darkens to about 45 %. Written so the compiler can vectorise it.
fn dim(src: &[u32], dst: &mut [u32]) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d = ((s >> 2) & 0x3F3F3F) + ((s >> 3) & 0x1F1F1F) + ((s >> 4) & 0x0F0F0F);
    }
}

// ---- window ----

const CLASS: &str = "RustyShotOverlay";

/// Freezes the screen and shows the overlay. When the user is done, `owner`
/// receives `msg` with a `Done` value; then call `close`.
pub fn open(owner: HWND, msg: u32) -> bool {
    if OVERLAY.with(|o| o.try_borrow().map_or(true, |o| o.is_some())) {
        return false;
    }
    unsafe {
        let vs = capture::virtual_screen();
        let Some(shot) = capture::grab(vs) else { return false };
        let local = |v: Vec<R>| v.iter().map(|r| r.shift(-vs.l, -vs.t)).collect::<Vec<_>>();
        let (wins, mons) = (local(capture::windows()), local(capture::monitors()));

        let inst = GetModuleHandleW(ptr::null());
        let class = wide(CLASS);
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: class.as_ptr(),
            ..mem::zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class.as_ptr(), wide("RustyShot").as_ptr(), WS_POPUP,
            vs.l, vs.t, vs.w(), vs.h(), owner, ptr::null_mut(), inst, msg as usize as _,
        );
        if hwnd.is_null() {
            return false;
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, msg as isize);
        let on: i32 = 1;
        DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED as _, &on as *const _ as _, 4);

        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let Some(mut o) = Overlay::new(shot, wins, mons, scale) else {
            DestroyWindow(hwnd);
            return false;
        };
        let mut p: POINT = mem::zeroed();
        GetCursorPos(&mut p);
        o.mouse = (p.x - vs.l, p.y - vs.t);
        o.update_hover();
        o.hwnd = hwnd;
        OVERLAY.set(Some(o));
        ShowWindow(hwnd, SW_SHOW);
        // Windows only lets the process with the latest input take the
        // keyboard focus. An empty mouse event counts and does nothing else.
        let nothing = INPUT { r#type: INPUT_MOUSE, ..mem::zeroed() };
        SendInput(1, &nothing, mem::size_of::<INPUT>() as i32);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        UpdateWindow(hwnd);
        true
    }
}

/// Removes the overlay and returns the picture, if an area was selected.
pub fn close() -> Option<(Dib, R)> {
    let o = OVERLAY.with(|o| o.borrow_mut().take())?;
    unsafe { DestroyWindow(o.hwnd) };
    o.finish()
}

fn mouse_at(lp: LPARAM) -> P {
    (lp as i16 as i32, (lp >> 16) as i16 as i32)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Windows may call back while the state is in use; the default handling
    // is right for those messages.
    let handled = OVERLAY.with(|cell| {
        let mut o = cell.try_borrow_mut().ok()?;
        unsafe { handle(o.as_mut()?, hwnd, msg, wp, lp) }
    });
    unsafe {
        match handled {
            Some(done) => {
                if let Some(d) = done {
                    let owner = GetWindow(hwnd, GW_OWNER);
                    let msg = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as u32;
                    PostMessageW(owner, msg, d as usize, 0);
                }
                (msg == WM_SETCURSOR || msg == WM_ERASEBKGND) as LRESULT
            }
            None => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// `None`: not handled. `Some(Some(_))`: the user is done.
unsafe fn handle(o: &mut Overlay, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<Option<Done>> {
    unsafe {
        let down = |k: u16| GetKeyState(k as i32) < 0;
        o.shift = down(VK_SHIFT);
        let mut done = None;
        match msg {
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = mem::zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                let r = ps.rcPaint;
                o.compose(R::new(r.left, r.top, r.right, r.bottom));
                BitBlt(
                    dc, r.left, r.top, r.right - r.left, r.bottom - r.top,
                    o.back.dc, r.left, r.top, SRCCOPY,
                );
                EndPaint(hwnd, &ps);
            }
            WM_ERASEBKGND => {}
            WM_MOUSEMOVE => o.moved(mouse_at(lp)),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let p = mouse_at(lp);
                let on_bar = o.bar.as_ref().is_some_and(|b| b.panel.has(p));
                if msg == WM_LBUTTONDBLCLK && !on_bar && o.tool.is_none() && o.sel.is_some_and(|s| s.has(p)) {
                    done = Some(Done::Copy);
                } else {
                    SetCapture(hwnd);
                    done = o.down(p);
                }
            }
            WM_LBUTTONUP => {
                o.up(mouse_at(lp));
                ReleaseCapture();
            }
            WM_RBUTTONDOWN => done = o.back_out(),
            WM_MOUSEWHEEL => o.wheel((wp >> 16) as i16 > 0),
            WM_KEYDOWN => done = o.key(wp as u16, down(VK_CONTROL)),
            WM_CHAR => o.typed(wp as u16),
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(ptr::null_mut(), o.cursor()));
            }
            // The frozen picture no longer matches the screen.
            WM_DISPLAYCHANGE | WM_CLOSE => done = Some(Done::Cancel),
            _ => return None,
        }
        Some(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Dib {
        let mut d = Dib::new(1280, 800).unwrap();
        for (i, p) in d.px_mut().iter_mut().enumerate() {
            let (x, y) = (i as u32 % 1280, i as u32 / 1280);
            *p = (90 + x / 16) << 16 | (120 + y / 10) << 8 | 170;
        }
        d
    }
    fn overlay() -> Overlay {
        let full = R::new(0, 0, 1280, 800);
        PREFS.set(Prefs { color: COLORS[0], width: 4, fill: false });
        Overlay::new(screen(), vec![R::new(100, 100, 500, 400), R::new(-50, 50, 900, 700)], vec![full], 1.0)
            .unwrap()
    }
    fn drag(o: &mut Overlay, a: P, b: P) {
        o.moved(a);
        assert_eq!(o.down(a), None);
        o.moved(((a.0 + b.0) / 2, (a.1 + b.1) / 2));
        o.up(b);
    }
    fn kind(o: &mut Overlay, k: Kind) {
        o.press(Btn::Tool(Some(k)));
    }
    fn write(o: &mut Overlay, s: &str) {
        s.encode_utf16().for_each(|c| o.typed(c));
    }

    #[test]
    fn dragging_in_any_direction_selects_the_same_area() {
        let (mut a, mut b) = (overlay(), overlay());
        drag(&mut a, (200, 150), (600, 450));
        drag(&mut b, (600, 450), (200, 150));
        assert_eq!(a.sel, Some(R::new(200, 150, 601, 451)));
        assert_eq!(a.sel, b.sel);
        assert!(a.bar.is_some());
    }

    #[test]
    fn clicking_takes_the_topmost_window_cut_to_the_screen() {
        let mut o = overlay();
        drag(&mut o, (150, 150), (150, 150));
        assert_eq!(o.sel, Some(R::new(100, 100, 500, 400)));
        let mut o = overlay();
        drag(&mut o, (50, 600), (50, 600));
        assert_eq!(o.sel, Some(R::new(0, 50, 900, 700)));
    }

    /// A maximised window touches three screen edges; its frame must show there too.
    #[test]
    fn frame_is_visible_on_all_sides_at_the_screen_edge() {
        // Alone on the screen, and on the right one of two monitors.
        for (mons, win) in [
            (vec![R::new(0, 0, 1280, 800)], R::new(0, 0, 1280, 760)),
            (vec![R::new(0, 0, 640, 800), R::new(640, 0, 1280, 800)], R::new(640, 0, 1280, 760)),
        ] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let mut o = Overlay::new(screen(), vec![win], mons.clone(), scale).unwrap();
                o.moved((900, 300));
                assert_eq!(o.hover, Some(win));
                let full = o.back.rect();
                o.compose(full);
                let red = |x: i32, y: i32| o.back.row(y, x, x + 1)[0] & 0xFFFFFF == ACCENT & 0xFFFFFF;
                assert!(red(1000, 0), "top {scale}");
                assert!(red(win.l, 600), "left {scale}");
                assert!(red(1279, 600), "right {scale}");
                assert!(red(1000, 760), "bottom {scale}");
                assert!(win.l == 0 || !red(win.l - 1, 600), "spills onto the other monitor");
            }
        }
    }

    #[test]
    fn move_resize_and_arrow_keys() {
        let mut o = overlay();
        drag(&mut o, (200, 150), (599, 449));
        drag(&mut o, (300, 300), (310, 280));
        assert_eq!(o.sel, Some(R::new(210, 130, 610, 430)));
        drag(&mut o, (610, 430), (100, 500));
        assert_eq!(o.sel, Some(R::new(100, 130, 210, 500)));
        drag(&mut o, (150, 300), (-900, 300));
        assert_eq!(o.sel, Some(R::new(0, 130, 110, 500)));
        o.key(VK_RIGHT, false);
        assert_eq!(o.sel, Some(R::new(1, 130, 111, 500)));
    }

    #[test]
    fn undo_restores_every_pixel_and_redo_brings_it_back() {
        let mut o = overlay();
        drag(&mut o, (200, 150), (900, 600));
        for k in TOOLS {
            if k != Kind::Text {
                kind(&mut o, k);
                drag(&mut o, (300, 200), (500, 400));
            }
        }
        assert_eq!(o.shapes.len(), 9);
        let drawn = o.base().px().to_vec();
        for _ in 0..9 {
            o.undo();
        }
        assert!(o.base().px() == o.shot.px());
        for _ in 0..9 {
            o.redo();
        }
        assert!(o.base().px().iter().zip(&drawn).all(|(a, b)| a & 0xFFFFFF == b & 0xFFFFFF));
    }

    #[test]
    fn typing_text() {
        let mut o = overlay();
        drag(&mut o, (200, 150), (900, 600));
        kind(&mut o, Kind::Text);
        o.down((300, 300));
        o.up((300, 300));
        write(&mut o, "çok\r5x😀\u{8}\u{8}");
        assert_eq!(String::from_utf16_lossy(&o.cur.as_ref().unwrap().text), "çok\n5");
        // Digits are text here, not tool keys, and Enter does not copy.
        assert_eq!(o.key(VK_RETURN, false), None);
        o.key(0x35, false);
        assert_eq!(o.tool, Some(Kind::Text));
        o.down((700, 500));
        o.up((700, 500));
        assert_eq!((o.shapes.len(), o.cur.is_some()), (1, false));
    }

    #[test]
    fn export_includes_unfinished_text() {
        let mut o = overlay();
        drag(&mut o, (200, 150), (900, 600));
        kind(&mut o, Kind::Text);
        o.down((300, 300));
        write(&mut o, "abc");
        let clean = o.shot.px().to_vec();
        let (d, r) = o.finish().unwrap();
        assert_eq!(r, R::new(200, 150, 901, 601));
        assert!(d.px() != &clean[..]);
    }

    #[test]
    fn escape_and_right_click_step_back() {
        let mut o = overlay();
        drag(&mut o, (200, 150), (900, 600));
        kind(&mut o, Kind::Pen);
        assert_eq!(o.back_out(), None);
        assert_eq!(o.tool, None);
        assert_eq!(o.back_out(), None);
        assert_eq!(o.sel, None);
        assert_eq!(o.back_out(), Some(Done::Cancel));
        assert_eq!(o.key(VK_RETURN, false), None);
        assert_eq!(o.key(VK_ESCAPE, false), Some(Done::Cancel));
    }

    /// A partial repaint must give the same pixels as a full one.
    #[test]
    fn partial_repaint_matches_full_repaint() {
        let mut o = overlay();
        drag(&mut o, (200, 150), (900, 600));
        kind(&mut o, Kind::Blur);
        o.moved((300, 200));
        o.down((300, 200));
        o.moved((500, 400));
        let full = o.back.rect();
        o.compose(full);
        let want = o.back.px().to_vec();
        o.compose(R::new(333, 211, 480, 377));
        o.compose(R::new(880, 590, 1000, 700));
        let bad = o.back.px().iter().zip(&want).filter(|(a, b)| *a & 0xFFFFFF != *b & 0xFFFFFF).count();
        assert_eq!(bad, 0);
    }

    /// `cargo test --release bench -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the real screen and prints timings"]
    fn bench() {
        let time = |name: &str, f: &mut dyn FnMut()| {
            let mut v: Vec<f64> = (0..15)
                .map(|_| {
                    let t = std::time::Instant::now();
                    f();
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            v.sort_by(f64::total_cmp);
            println!("{name:28} {:6.1} ms", v[7]);
        };
        let vs = capture::virtual_screen();
        time("grab the screen", &mut || drop(capture::grab(vs)));
        time("list windows", &mut || drop(capture::windows()));
        time("load GDI+", &mut || drop(Gdip::load()));
        let mut o = Overlay::new(capture::grab(vs).unwrap(), vec![], vec![vs], 1.0).unwrap();
        let full = o.back.rect();
        time("compose the whole screen", &mut || o.compose(full));
        time("compose 200 x 200", &mut || o.compose(R::new(500, 500, 700, 700)));
        time("encode a full PNG", &mut || crate::export::write_png(&o.shot, full, std::io::sink()).unwrap());
    }

    /// Reads an RGB or RGBA picture of 1440 by 900 pixels.
    fn load_scene(path: &str) -> Dib {
        let f = std::io::BufReader::new(std::fs::File::open(path).unwrap());
        let mut r = png::Decoder::new(f).read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        let i = r.next_frame(&mut buf).unwrap();
        let mut d = Dib::new(i.width as i32, i.height as i32).unwrap();
        for (p, c) in d.px_mut().iter_mut().zip(buf.chunks_exact(i.color_type.samples())) {
            *p = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
        }
        d
    }

    /// Makes the README pictures in `docs/images` from `RUSTYSHOT_SCENE`.
    #[test]
    #[ignore = "needs a scene picture"]
    fn readme_images() {
        let scene = std::env::var("RUSTYSHOT_SCENE").unwrap();
        let shot = |o: &mut Overlay, name: &str| {
            let full = o.back.rect();
            o.compose(full);
            let f = std::fs::File::create(format!("docs/images/{name}")).unwrap();
            crate::export::write_png(&o.back, full, f).unwrap();
        };
        PREFS.set(Prefs { color: COLORS[0], width: 4, fill: false });
        let full = R::new(0, 0, 1440, 900);
        let win = R::new(170, 70, 1270, 770);
        let mut o = Overlay::new(load_scene(&scene), vec![win], vec![full], 1.0).unwrap();
        o.moved((345, 158));
        shot(&mut o, "select.png");

        drag(&mut o, (200, 120), (1240, 740));
        kind(&mut o, Kind::Ellipse);
        drag(&mut o, (668, 360), (772, 432));
        kind(&mut o, Kind::Arrow);
        drag(&mut o, (560, 252), (668, 356));
        kind(&mut o, Kind::Text);
        o.down((386, 232));
        write(&mut o, "Perşembe ne oldu?");
        kind(&mut o, Kind::Blur);
        drag(&mut o, (514, 540), (740, 662));
        o.press(Btn::Color(2));
        kind(&mut o, Kind::Marker);
        drag(&mut o, (226, 558), (290, 558));
        o.press(Btn::Color(4));
        kind(&mut o, Kind::Rect);
        drag(&mut o, (870, 580), (1230, 614));
        let tip = o.bar.as_ref().unwrap().cells[5].1.center();
        o.moved(tip);
        shot(&mut o, "edit.png");
    }
}
