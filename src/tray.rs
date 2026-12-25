//! Tray icon, its menu, balloons and the "start with Windows" switch.

use crate::lang::{tr, wide};
use std::{mem, ptr};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 1;

pub const CMD_REGION: usize = 1;
pub const CMD_FULL: usize = 2;
pub const CMD_WINDOW: usize = 3;
pub const CMD_FOLDER: usize = 4;
pub const CMD_SETTINGS: usize = 5;
pub const CMD_RELOAD: usize = 6;
pub const CMD_AUTOSTART: usize = 7;
pub const CMD_QUIT: usize = 8;

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..unsafe { mem::zeroed() }
    }
}

/// Copies text into a fixed, zero-terminated field.
fn put(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    for (d, c) in dst[..n].iter_mut().zip(s.encode_utf16()) {
        *d = c;
    }
}

pub fn app_icon() -> HICON {
    unsafe {
        let i = LoadImageW(
            GetModuleHandleW(ptr::null()),
            1 as _,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        );
        if i.is_null() { LoadIconW(ptr::null_mut(), IDI_APPLICATION) } else { i }
    }
}

pub fn add(hwnd: HWND) {
    let mut d = data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = app_icon();
    put(&mut d.szTip, "RustyShot");
    unsafe { Shell_NotifyIconW(NIM_ADD, &d) };
}

pub fn remove(hwnd: HWND) {
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data(hwnd)) };
}

pub fn balloon(hwnd: HWND, title: &str, text: &str, warn: bool) {
    let mut d = data(hwnd);
    d.uFlags = NIF_INFO;
    d.dwInfoFlags = if warn { NIIF_WARNING } else { NIIF_NONE } | NIIF_NOSOUND;
    put(&mut d.szInfoTitle, title);
    put(&mut d.szInfo, text);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

/// Shows the menu and returns the chosen command, or 0.
pub fn menu(hwnd: HWND, hotkeys: &[String; 3]) -> usize {
    unsafe {
        let m = CreatePopupMenu();
        let item = |id: usize, text: &str, key: &str, flags: u32| {
            let t = if key.is_empty() { text.to_string() } else { format!("{text}\t{key}") };
            AppendMenuW(m, MF_STRING | flags, id, wide(&t).as_ptr());
        };
        let line = || AppendMenuW(m, MF_SEPARATOR, 0, ptr::null());
        item(CMD_REGION, tr("Capture region", "Alan seç"), &hotkeys[0], 0);
        item(CMD_FULL, tr("Capture full screen", "Tam ekran"), &hotkeys[1], 0);
        line();
        item(CMD_FOLDER, tr("Open screenshots folder", "Görüntü klasörünü aç"), "", 0);
        item(CMD_SETTINGS, tr("Edit settings", "Ayarları düzenle"), "", 0);
        item(CMD_RELOAD, tr("Reload settings", "Ayarları yenile"), "", 0);
        let on = if autostart() { MF_CHECKED } else { 0 };
        item(CMD_AUTOSTART, tr("Start with Windows", "Windows ile başlat"), "", on);
        line();
        item(CMD_QUIT, tr("Quit", "Çıkış"), "", 0);
        SetMenuDefaultItem(m, CMD_REGION as u32, 0);

        let mut p: POINT = mem::zeroed();
        GetCursorPos(&mut p);
        // Without this the menu stays open when the user clicks elsewhere.
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, ptr::null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
        id as usize
    }
}

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// Where Task Manager keeps its own on/off switch for the entry above.
const APPROVED: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";

fn read(key: &str, kind: u32) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 2048];
    let mut n = buf.len() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide("RustyShot").as_ptr(),
            kind,
            ptr::null_mut(),
            buf.as_mut_ptr() as _,
            &mut n,
        )
    };
    buf.truncate(n as usize);
    (r == 0).then_some(buf)
}

fn delete(key: &str) {
    unsafe {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide("RustyShot").as_ptr())
    };
}

/// Task Manager marks a disabled entry with an odd first byte.
fn disabled(approved: Option<&[u8]>) -> bool {
    approved.and_then(|b| b.first()).is_some_and(|b| b & 1 == 1)
}

pub fn autostart() -> bool {
    read(RUN, RRF_RT_REG_SZ).is_some() && !disabled(read(APPROVED, RRF_RT_REG_BINARY).as_deref())
}

fn register() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let v = wide(&format!("\"{}\" --startup", exe.display()));
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            wide("RustyShot").as_ptr(),
            REG_SZ,
            v.as_ptr() as _,
            (v.len() * 2) as u32,
        ) == 0
    }
}

pub fn set_autostart(on: bool) -> bool {
    delete(APPROVED);
    if on {
        return register();
    }
    delete(RUN);
    true
}

/// Keeps the entry pointing at this exe after it was moved or updated.
pub fn refresh_autostart() {
    if read(RUN, RRF_RT_REG_SZ).is_some() {
        register();
    }
}

/// Asks once whether RustyShot should start with Windows.
pub fn ask_autostart(hwnd: HWND) -> bool {
    let text = tr(
        "Start RustyShot automatically with Windows?\n\nIt waits quietly among the hidden icons (^) next to the clock. You can change this later: right-click its icon.",
        "RustyShot, Windows açılınca otomatik başlasın mı?\n\nSaatin yanındaki gizli simgelerde (^) sessizce bekler. Bunu sonra simgesine sağ tıklayıp değiştirebilirsin.",
    );
    unsafe {
        MessageBoxW(
            hwnd,
            wide(text).as_ptr(),
            wide("RustyShot").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND,
        ) == IDYES
    }
}

pub fn open(file: &str, args: &str) {
    let (f, a) = (wide(file), wide(args));
    let args = if args.is_empty() { ptr::null() } else { a.as_ptr() };
    unsafe {
        ShellExecuteW(ptr::null_mut(), ptr::null(), f.as_ptr(), args, ptr::null(), SW_SHOWNORMAL)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_manager_switch() {
        assert!(!disabled(None));
        assert!(!disabled(Some(&[])));
        assert!(!disabled(Some(&[2, 0, 0, 0])));
        assert!(disabled(Some(&[3, 0, 0, 0])));
    }
}
