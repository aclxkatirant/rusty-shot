//! Screen pixels: a 32-bit top-down DIB, the screen grab, and window and monitor lists.

use crate::geom::R;
use std::{mem, ptr};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Pixels are `0xXXRRGGBB`; the top byte is meaningless.
pub struct Dib {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl Dib {
    pub fn new(w: i32, h: i32) -> Option<Dib> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let mut bi: BITMAPINFO = mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..mem::zeroed()
            };
            let dc = CreateCompatibleDC(ptr::null_mut());
            let mut bits = ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp as _);
            Some(Dib { dc, bmp, old, bits: bits as *mut u32, w, h })
        }
    }

    pub fn rect(&self) -> R {
        R::new(0, 0, self.w, self.h)
    }
    pub fn ptr(&self) -> *mut u32 {
        self.bits
    }
    pub fn px(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) }
    }
    pub fn px_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }
    /// Pixels `l..r` of row `y`.
    pub fn row(&self, y: i32, l: i32, r: i32) -> &[u32] {
        let o = (y * self.w) as usize;
        &self.px()[o + l as usize..o + r as usize]
    }
    pub fn row_mut(&mut self, y: i32, l: i32, r: i32) -> &mut [u32] {
        let o = (y * self.w) as usize;
        &mut self.px_mut()[o + l as usize..o + r as usize]
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp as _);
            DeleteDC(self.dc);
        }
    }
}

/// The rectangle that covers every monitor, in screen coordinates.
pub fn virtual_screen() -> R {
    unsafe {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        R::new(x, y, x + GetSystemMetrics(SM_CXVIRTUALSCREEN), y + GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}

/// Copies `r` (screen coordinates) from the screen.
pub fn grab(r: R) -> Option<Dib> {
    let d = Dib::new(r.w(), r.h())?;
    unsafe {
        let screen = GetDC(ptr::null_mut());
        let ok = BitBlt(d.dc, 0, 0, d.w, d.h, screen, r.l, r.t, SRCCOPY | CAPTUREBLT);
        ReleaseDC(ptr::null_mut(), screen);
        GdiFlush();
        (ok != 0).then_some(d)
    }
}

/// Visible frame of a window, without the invisible resize border and shadow.
pub fn window_rect(h: HWND) -> R {
    unsafe {
        let mut r: RECT = mem::zeroed();
        let hr = DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS as _,
            &mut r as *mut _ as _,
            mem::size_of::<RECT>() as u32,
        );
        if hr != 0 {
            GetWindowRect(h, &mut r);
        }
        R::new(r.left, r.top, r.right, r.bottom)
    }
}

/// Visible top-level windows, topmost first, in screen coordinates.
pub fn windows() -> Vec<R> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
                return 1;
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            if ex & WS_EX_TRANSPARENT != 0 {
                return 1;
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(h, DWMWA_CLOAKED as _, &mut cloaked as *mut _ as _, 4);
            let r = window_rect(h);
            if cloaked == 0 && r.w() > 8 && r.h() > 8 {
                (*(out as *mut Vec<R>)).push(r);
            }
            1
        }
    }
    let mut v: Vec<R> = Vec::new();
    unsafe { EnumWindows(Some(each), &mut v as *mut _ as LPARAM) };
    v
}

/// Monitor rectangles in screen coordinates.
pub fn monitors() -> Vec<R> {
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, out: LPARAM) -> BOOL {
        unsafe {
            let r = *r;
            (*(out as *mut Vec<R>)).push(R::new(r.left, r.top, r.right, r.bottom));
        }
        1
    }
    let mut v: Vec<R> = Vec::new();
    unsafe {
        EnumDisplayMonitors(ptr::null_mut(), ptr::null(), Some(each), &mut v as *mut _ as LPARAM)
    };
    v
}
