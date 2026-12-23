//! Clipboard and PNG output.

use crate::capture::Dib;
use crate::config::Config;
use crate::geom::R;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::{mem, ptr};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::Sleep;
use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath};

const HEADER: usize = mem::size_of::<BITMAPINFOHEADER>();
const CF_DIB: u32 = 8;

fn dib_stride(w: i32) -> usize {
    (w as usize * 3 + 3) & !3
}

/// Fills `out` with a 24-bit bottom-up DIB. 24 bits, because some programs
/// treat the unused byte of a 32-bit DIB as transparency.
fn write_dib(d: &Dib, r: R, out: &mut [u8]) {
    let h = BITMAPINFOHEADER {
        biSize: HEADER as u32,
        biWidth: r.w(),
        biHeight: r.h(),
        biPlanes: 1,
        biBitCount: 24,
        biCompression: 0,
        biSizeImage: (dib_stride(r.w()) * r.h() as usize) as u32,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let (head, body) = out.split_at_mut(HEADER);
    head.copy_from_slice(unsafe {
        std::slice::from_raw_parts(&h as *const _ as *const u8, HEADER)
    });
    for (line, y) in body.chunks_exact_mut(dib_stride(r.w())).zip((r.t..r.b).rev()) {
        for (o, p) in line.chunks_exact_mut(3).zip(d.row(y, r.l, r.r)) {
            o.copy_from_slice(&p.to_le_bytes()[..3]);
        }
    }
}

/// Puts the `r` part of the image on the clipboard.
pub fn copy(d: &Dib, r: R, owner: HWND) -> bool {
    let r = r.clip(&d.rect());
    if r.empty() {
        return false;
    }
    let size = HEADER + dib_stride(r.w()) * r.h() as usize;
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, size);
        if mem.is_null() {
            return false;
        }
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() {
            GlobalFree(mem);
            return false;
        }
        ptr::write_bytes(p, 0, size);
        write_dib(d, r, std::slice::from_raw_parts_mut(p, size));
        GlobalUnlock(mem);

        // Another program may hold the clipboard for a moment.
        let mut open = false;
        for _ in 0..10 {
            open = OpenClipboard(owner) != 0;
            if open {
                break;
            }
            Sleep(15);
        }
        let mut ok = false;
        if open {
            EmptyClipboard();
            ok = !SetClipboardData(CF_DIB, mem).is_null();
            CloseClipboard();
        }
        if !ok {
            GlobalFree(mem);
        }
        ok
    }
}

/// Encodes the `r` part of the image as PNG.
pub fn write_png(d: &Dib, r: R, out: impl Write) -> io::Result<()> {
    let r = r.clip(&d.rect());
    let mut rgb = Vec::with_capacity(r.w() as usize * r.h() as usize * 3);
    for y in r.t..r.b {
        rgb.extend(d.row(y, r.l, r.r).iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    }
    let mut e = png::Encoder::new(out, r.w() as u32, r.h() as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    let mut w = e.write_header()?;
    w.write_image_data(&rgb)?;
    w.finish()?;
    Ok(())
}

pub fn save_dir(c: &Config) -> PathBuf {
    if !c.save_dir.is_empty() {
        return PathBuf::from(&c.save_dir);
    }
    unsafe {
        let mut p = ptr::null_mut();
        let mut dir = PathBuf::new();
        if SHGetKnownFolderPath(&FOLDERID_Pictures, 0, ptr::null_mut(), &mut p) == 0 {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            dir = PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
        }
        CoTaskMemFree(p as _);
        dir.join("RustyShot")
    }
}

fn stamp() -> String {
    let mut t: SYSTEMTIME = unsafe { mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!(
        "RustyShot_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Creates a new file and never overwrites an existing one.
fn create_unique(dir: &Path, name: &str) -> io::Result<(std::fs::File, PathBuf)> {
    for n in 1.. {
        let p = dir.join(if n == 1 { format!("{name}.png") } else { format!("{name}_{n}.png") });
        match std::fs::File::create_new(&p) {
            Ok(f) => return Ok((f, p)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// Saves the `r` part of the image and returns the new file's path.
pub fn save(d: &Dib, r: R, dir: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let (f, p) = create_unique(dir, &stamp())?;
    let mut w = io::BufWriter::new(f);
    if let Err(e) = write_png(d, r, &mut w).and_then(|_| w.flush()) {
        drop(w);
        let _ = std::fs::remove_file(&p);
        return Err(e);
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Dib {
        let mut d = Dib::new(5, 4).unwrap();
        for (i, p) in d.px_mut().iter_mut().enumerate() {
            *p = 0xAA00_0000 | (i as u32) << 16 | 0x2200 | (100 + i as u32);
        }
        d
    }

    #[test]
    fn png_holds_the_cropped_pixels() {
        let d = sample();
        let mut out = Vec::new();
        write_png(&d, R::new(1, 1, 4, 3), &mut out).unwrap();
        let mut rd = png::Decoder::new(io::Cursor::new(out)).read_info().unwrap();
        let mut buf = vec![0; rd.output_buffer_size().unwrap()];
        let i = rd.next_frame(&mut buf).unwrap();
        assert_eq!((i.width, i.height), (3, 2));
        assert_eq!(&buf[..6], &[6, 0x22, 106, 7, 0x22, 107]);
        assert_eq!(&buf[9..12], &[11, 0x22, 111]);
    }

    #[test]
    fn clipboard_image_is_bottom_up_and_padded() {
        let d = sample();
        let mut out = vec![0; HEADER + dib_stride(3) * 2];
        write_dib(&d, R::new(1, 1, 4, 3), &mut out);
        assert_eq!(dib_stride(3), 12);
        assert_eq!(&out[HEADER..HEADER + 3], &[111, 0x22, 11]);
        assert_eq!(&out[HEADER + 12..HEADER + 15], &[106, 0x22, 6]);
    }

    #[test]
    fn saving_twice_keeps_both_files_and_bad_folder_fails() {
        let dir = std::env::temp_dir().join(format!("rustyshot-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (_, a) = create_unique(&dir, "x").unwrap();
        let (_, b) = create_unique(&dir, "x").unwrap();
        assert_ne!(a, b);
        assert!(b.ends_with("x_2.png"));
        assert!(save(&sample(), R::new(0, 0, 5, 4), &a).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
