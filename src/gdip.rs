//! The few GDI+ calls RustyShot needs. The DLL is loaded when the overlay
//! opens and released when it closes, so it costs nothing while idle.

use crate::capture::Dib;
use crate::geom::R;
use crate::lang::wide;
use std::ffi::c_void;
use std::{mem, ptr};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

type H = *mut c_void;

macro_rules! api {
    ($($name:ident($($t:ty),*);)*) => {
        #[allow(non_snake_case)]
        struct Api { $($name: unsafe extern "system" fn($($t),*) -> i32,)* }
        impl Api {
            unsafe fn load(m: HMODULE) -> Option<Api> {
                unsafe {
                    Some(Api { $($name: {
                        let p = GetProcAddress(m, concat!(stringify!($name), "\0").as_ptr())?;
                        mem::transmute::<unsafe extern "system" fn() -> isize,
                            unsafe extern "system" fn($($t),*) -> i32>(p)
                    },)* })
                }
            }
        }
    };
}

api! {
    GdiplusStartup(*mut usize, *const Startup, H);
    GdipCreateBitmapFromScan0(i32, i32, i32, i32, *mut u8, *mut H);
    GdipDisposeImage(H);
    GdipGetImageGraphicsContext(H, *mut H);
    GdipDeleteGraphics(H);
    GdipSetSmoothingMode(H, i32);
    GdipSetPixelOffsetMode(H, i32);
    GdipSetTextRenderingHint(H, i32);
    GdipSetClipRectI(H, i32, i32, i32, i32, i32);
    GdipCreatePen1(u32, f32, i32, *mut H);
    GdipDeletePen(H);
    GdipSetPenLineCap197819(H, i32, i32, i32);
    GdipSetPenLineJoin(H, i32);
    GdipCreateSolidFill(u32, *mut H);
    GdipDeleteBrush(H);
    GdipDrawLines(H, H, *const F, i32);
    GdipDrawCurve(H, H, *const F, i32);
    GdipDrawPolygon(H, H, *const F, i32);
    GdipFillPolygon(H, H, *const F, i32, i32);
    GdipDrawEllipse(H, H, f32, f32, f32, f32);
    GdipFillEllipse(H, H, f32, f32, f32, f32);
    GdipDrawArc(H, H, f32, f32, f32, f32, f32, f32);
    GdipCreatePath(i32, *mut H);
    GdipDeletePath(H);
    GdipAddPathArc(H, f32, f32, f32, f32, f32, f32);
    GdipClosePathFigure(H);
    GdipFillPath(H, H, H);
    GdipDrawPath(H, H, H);
    GdipCreateFontFamilyFromName(*const u16, H, *mut H);
    GdipDeleteFontFamily(H);
    GdipCreateFont(H, f32, i32, i32, *mut H);
    GdipDeleteFont(H);
    GdipStringFormatGetGenericTypographic(*mut H);
    GdipCloneStringFormat(H, *mut H);
    GdipDeleteStringFormat(H);
    GdipSetStringFormatFlags(H, i32);
    GdipDrawString(H, *const u16, i32, H, *const RectF, H, H);
    GdipMeasureString(H, *const u16, i32, H, *const RectF, H, *mut RectF, *mut i32, *mut i32);
}

pub type F = (f32, f32);

#[repr(C)]
struct Startup {
    version: u32,
    debug: H,
    no_thread: i32,
    no_codecs: i32,
}

#[repr(C)]
#[derive(Default)]
struct RectF {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

pub struct Gdip {
    module: HMODULE,
    token: usize,
    api: Api,
    family: H,
    format: H,
}

impl Gdip {
    pub fn load() -> Option<Gdip> {
        unsafe {
            let module = LoadLibraryExW(
                wide("gdiplus.dll").as_ptr(),
                ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if module.is_null() {
                return None;
            }
            let api = Api::load(module)?;
            let mut token = 0;
            let input = Startup { version: 1, debug: ptr::null_mut(), no_thread: 0, no_codecs: 0 };
            if (api.GdiplusStartup)(&mut token, &input, ptr::null_mut()) != 0 {
                return None;
            }
            let mut family = ptr::null_mut();
            (api.GdipCreateFontFamilyFromName)(wide("Segoe UI").as_ptr(), ptr::null_mut(), &mut family);
            let (mut generic, mut format) = (ptr::null_mut(), ptr::null_mut());
            (api.GdipStringFormatGetGenericTypographic)(&mut generic);
            (api.GdipCloneStringFormat)(generic, &mut format);
            // Measure trailing spaces, never wrap, never clip.
            (api.GdipSetStringFormatFlags)(format, 0x800 | 0x1000 | 0x4000);
            Some(Gdip { module, token, api, family, format })
        }
    }

    /// Starts drawing on `d`, limited to `clip`.
    pub fn on<'a>(&'a self, d: &'a Dib, clip: R) -> Gfx<'a> {
        let (mut img, mut g) = (ptr::null_mut(), ptr::null_mut());
        unsafe {
            const RGB32: i32 = 0x22009;
            (self.api.GdipCreateBitmapFromScan0)(d.w, d.h, d.w * 4, RGB32, d.ptr() as _, &mut img);
            (self.api.GdipGetImageGraphicsContext)(img, &mut g);
            (self.api.GdipSetSmoothingMode)(g, 4);
            (self.api.GdipSetPixelOffsetMode)(g, 4);
            (self.api.GdipSetTextRenderingHint)(g, 4);
            (self.api.GdipSetClipRectI)(g, clip.l, clip.t, clip.w(), clip.h(), 0);
        }
        Gfx { p: self, img, g }
    }
}

impl Drop for Gdip {
    fn drop(&mut self) {
        unsafe {
            (self.api.GdipDeleteStringFormat)(self.format);
            (self.api.GdipDeleteFontFamily)(self.family);
            // GdiplusShutdown returns nothing, so it is not in the table.
            if let Some(f) = GetProcAddress(self.module, c"GdiplusShutdown".as_ptr() as _) {
                let f: unsafe extern "system" fn(usize) = mem::transmute(f);
                f(self.token);
            }
            FreeLibrary(self.module);
        }
    }
}

pub struct Gfx<'a> {
    p: &'a Gdip,
    img: H,
    g: H,
}

impl Drop for Gfx<'_> {
    fn drop(&mut self) {
        unsafe {
            (self.p.api.GdipDeleteGraphics)(self.g);
            (self.p.api.GdipDisposeImage)(self.img);
        }
    }
}

/// Colours are `0xAARRGGBB`; widths and sizes are pixels.
impl Gfx<'_> {
    fn pen(&self, c: u32, w: f32, f: impl FnOnce(&Api, H)) {
        unsafe {
            let mut pen = ptr::null_mut();
            (self.p.api.GdipCreatePen1)(c, w, 2, &mut pen);
            (self.p.api.GdipSetPenLineCap197819)(pen, 2, 2, 2);
            (self.p.api.GdipSetPenLineJoin)(pen, 2);
            f(&self.p.api, pen);
            (self.p.api.GdipDeletePen)(pen);
        }
    }
    fn brush(&self, c: u32, f: impl FnOnce(&Api, H)) {
        unsafe {
            let mut b = ptr::null_mut();
            (self.p.api.GdipCreateSolidFill)(c, &mut b);
            f(&self.p.api, b);
            (self.p.api.GdipDeleteBrush)(b);
        }
    }

    pub fn line(&self, pts: &[F], c: u32, w: f32) {
        self.pen(c, w, |a, p| unsafe {
            (a.GdipDrawLines)(self.g, p, pts.as_ptr(), pts.len() as i32);
        });
    }
    /// A smooth line through all points.
    pub fn curve(&self, pts: &[F], c: u32, w: f32) {
        self.pen(c, w, |a, p| unsafe {
            (a.GdipDrawCurve)(self.g, p, pts.as_ptr(), pts.len() as i32);
        });
    }
    pub fn poly(&self, pts: &[F], c: u32, w: f32) {
        self.pen(c, w, |a, p| unsafe {
            (a.GdipDrawPolygon)(self.g, p, pts.as_ptr(), pts.len() as i32);
        });
    }
    pub fn fill_poly(&self, pts: &[F], c: u32) {
        self.brush(c, |a, b| unsafe {
            (a.GdipFillPolygon)(self.g, b, pts.as_ptr(), pts.len() as i32, 0);
        });
    }
    pub fn ellipse(&self, (x, y): F, (w, h): F, c: u32, pw: f32) {
        self.pen(c, pw, |a, p| unsafe {
            (a.GdipDrawEllipse)(self.g, p, x, y, w, h);
        });
    }
    pub fn fill_ellipse(&self, (x, y): F, (w, h): F, c: u32) {
        self.brush(c, |a, b| unsafe {
            (a.GdipFillEllipse)(self.g, b, x, y, w, h);
        });
    }
    pub fn dot(&self, c: F, radius: f32, color: u32) {
        self.fill_ellipse((c.0 - radius, c.1 - radius), (radius * 2.0, radius * 2.0), color);
    }
    pub fn arc(&self, (x, y): F, size: f32, from: f32, sweep: f32, c: u32, w: f32) {
        self.pen(c, w, |a, p| unsafe {
            (a.GdipDrawArc)(self.g, p, x, y, size, size, from, sweep);
        });
    }
    fn round_path(&self, (x, y): F, (w, h): F, radius: f32, f: impl FnOnce(H)) {
        let a = &self.p.api;
        let d = radius * 2.0;
        unsafe {
            let mut path = ptr::null_mut();
            (a.GdipCreatePath)(0, &mut path);
            (a.GdipAddPathArc)(path, x, y, d, d, 180.0, 90.0);
            (a.GdipAddPathArc)(path, x + w - d, y, d, d, 270.0, 90.0);
            (a.GdipAddPathArc)(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            (a.GdipAddPathArc)(path, x, y + h - d, d, d, 90.0, 90.0);
            (a.GdipClosePathFigure)(path);
            f(path);
            (a.GdipDeletePath)(path);
        }
    }
    pub fn fill_round(&self, r: &R, radius: f32, c: u32) {
        let (at, size) = ((r.l as f32, r.t as f32), (r.w() as f32, r.h() as f32));
        self.round_path(at, size, radius, |path| {
            self.brush(c, |a, b| unsafe {
                (a.GdipFillPath)(self.g, b, path);
            });
        });
    }
    /// A one-pixel outline drawn just inside `r`.
    pub fn round(&self, r: &R, radius: f32, c: u32, w: f32) {
        let half = w / 2.0;
        let at = (r.l as f32 + half, r.t as f32 + half);
        self.round_path(at, (r.w() as f32 - w, r.h() as f32 - w), radius, |path| {
            self.pen(c, w, |a, p| unsafe {
                (a.GdipDrawPath)(self.g, p, path);
            });
        });
    }

    fn font(&self, size: f32, f: impl FnOnce(&Api, H)) {
        unsafe {
            let mut font = ptr::null_mut();
            (self.p.api.GdipCreateFont)(self.p.family, size, 0, 2, &mut font);
            f(&self.p.api, font);
            (self.p.api.GdipDeleteFont)(font);
        }
    }
    pub fn text(&self, s: &[u16], (x, y): F, size: f32, c: u32) {
        self.font(size, |a, font| {
            self.brush(c, |_, b| unsafe {
                let r = RectF { x, y, w: 0.0, h: 0.0 };
                (a.GdipDrawString)(self.g, s.as_ptr(), s.len() as i32, font, &r, self.p.format, b);
            });
        });
    }
    pub fn measure(&self, s: &[u16], size: f32) -> F {
        let mut out = RectF::default();
        self.font(size, |a, font| unsafe {
            let r = RectF::default();
            (a.GdipMeasureString)(
                self.g, s.as_ptr(), s.len() as i32, font, &r, self.p.format,
                &mut out, ptr::null_mut(), ptr::null_mut(),
            );
        });
        (out.w, out.h)
    }
}
