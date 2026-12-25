#![windows_subsystem = "windows"]
//! RustyShot: a tiny screenshot tool that lives in the tray.
//!
//! While idle there is one hidden window and one thread blocked in `GetMessage`.

mod capture;
mod config;
mod export;
mod gdip;
mod geom;
mod lang;
mod overlay;
mod prtsc;
mod shapes;
mod toolbar;
mod tray;

use capture::Dib;
use config::Config;
use geom::R;
use lang::{tr, wide};
use overlay::Done;
use std::cell::RefCell;
use std::path::PathBuf;
use std::{mem, ptr};
use tray::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::NIN_BALLOONUSERCLICK;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Sent by a second instance; `wparam` is a `CMD_*` value.
const WM_COMMAND_LINE: u32 = WM_APP + 2;
/// Sent by the overlay; `wparam` is an `overlay::Done` value.
const WM_OVERLAY_DONE: u32 = WM_APP + 3;
/// Shows the one-time "start with Windows" question.
const WM_ASK_AUTOSTART: u32 = WM_APP + 4;
const CLASS: &str = "RustyShotMain";
const TIMER_AFTER_MENU: usize = 1;

struct App {
    config: Config,
    last_file: Option<PathBuf>,
    pending: usize,
    taskbar_created: u32,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app state. Never call a Windows function that can send
/// messages from inside `f`.
fn app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let arg = std::env::args().nth(1).unwrap_or_default();
        // Started by Windows at sign-in: stay quiet.
        let at_sign_in = arg == "--startup";
        let cmd = match arg.as_str() {
            "--full" => CMD_FULL,
            "--window" => CMD_WINDOW,
            "--quit" => CMD_QUIT,
            "--region" => CMD_REGION,
            _ => 0,
        };

        let class = wide(CLASS);
        CreateMutexW(ptr::null(), 0, wide("Local\\RustyShotInstance").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(class.as_ptr(), ptr::null());
            if !h.is_null() && !at_sign_in {
                let mut pid = 0;
                GetWindowThreadProcessId(h, &mut pid);
                AllowSetForegroundWindow(pid);
                // Starting the program again means "take a screenshot".
                PostMessageW(h, WM_COMMAND_LINE, if cmd == 0 { CMD_REGION } else { cmd }, 0);
            }
            return;
        }
        if cmd == CMD_QUIT {
            return;
        }

        let inst = GetModuleHandleW(ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: class.as_ptr(),
            ..mem::zeroed()
        };
        RegisterClassW(&wc);
        let (config, first_run) = Config::load();
        let asked = config.autostart_asked;
        APP.set(Some(App {
            config,
            last_file: None,
            pending: 0,
            taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        }));
        // A normal hidden window: message-only ones miss "TaskbarCreated".
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW, class.as_ptr(), wide("RustyShot").as_ptr(), WS_POPUP,
            0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), inst, ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        tray::add(hwnd);
        let all_set = register_hotkeys(hwnd);
        tray::refresh_autostart();
        let ask = !asked && arg.is_empty() && !tray::autostart() && Config::mark_asked();
        if ask {
            PostMessageW(hwnd, WM_ASK_AUTOSTART, 0, 0);
        }
        if first_run && all_set {
            tray::balloon(
                hwnd,
                tr("RustyShot is ready", "RustyShot hazır"),
                tr("Press Print Screen to select an area.", "Alan seçmek için Print Screen'e bas."),
                false,
            );
        }
        if cmd != 0 {
            PostMessageW(hwnd, WM_COMMAND_LINE, cmd, 0);
        }
        trim_memory();

        let mut m: MSG = mem::zeroed();
        while GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Hands unused pages back to Windows, after start-up and after each capture.
fn trim_memory() {
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

/// Returns false, and tells the user, when a hotkey is invalid or taken.
fn register_hotkeys(hwnd: HWND) -> bool {
    let keys = app(|a| a.config.hotkeys.clone()).unwrap_or_default();
    let mut failed = Vec::new();
    prtsc::remove();
    for (i, k) in keys.iter().enumerate() {
        let id = (i + 1) as i32;
        unsafe {
            UnregisterHotKey(hwnd, id);
            if k.is_empty() {
                continue;
            }
            let ok = match config::parse_hotkey(k) {
                Some((0, vk)) if vk == VK_SNAPSHOT as u32 && prtsc::taken_by_windows() => {
                    prtsc::install(hwnd, id as usize)
                }
                Some((m, vk)) => RegisterHotKey(hwnd, id, m | MOD_NOREPEAT, vk) != 0,
                None => false,
            };
            if !ok {
                failed.push(k.as_str());
            }
        }
    }
    if !failed.is_empty() {
        let text = format!(
            "{}\n{}",
            failed.join(", "),
            tr(
                "Another program may be using it. You can change it in the settings.",
                "Başka bir program kullanıyor olabilir. Ayarlardan değiştirebilirsin.",
            )
        );
        tray::balloon(hwnd, tr("Hotkey not available", "Kısayol kullanılamıyor"), &text, true);
    }
    failed.is_empty()
}

/// Copies and/or saves part of an image and reports problems.
fn deliver(hwnd: HWND, d: &Dib, r: R, copy: bool, save: bool) {
    let (dir, notify) =
        app(|a| (export::save_dir(&a.config), a.config.notify)).unwrap_or_default();
    if copy && !export::copy(d, r, hwnd) {
        tray::balloon(
            hwnd,
            tr("Could not copy", "Kopyalanamadı"),
            tr("Another program is using the clipboard.", "Panoyu başka bir program kullanıyor."),
            true,
        );
    }
    if save {
        match export::save(d, r, &dir) {
            Ok(p) => {
                if notify {
                    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    tray::balloon(hwnd, tr("Screenshot saved", "Ekran görüntüsü kaydedildi"), &name, false);
                }
                app(|a| a.last_file = Some(p));
            }
            Err(e) => tray::balloon(
                hwnd,
                tr("Could not save", "Kaydedilemedi"),
                &format!("{}\n{e}", dir.display()),
                true,
            ),
        }
    }
}

fn quick(hwnd: HWND, r: R) {
    let r = r.clip(&capture::virtual_screen());
    let Some(d) = capture::grab(r) else { return };
    let (copy, save) = app(|a| (a.config.quick_copy, a.config.quick_save)).unwrap_or((true, true));
    deliver(hwnd, &d, d.rect(), copy, save);
    drop(d);
    trim_memory();
}

fn turn_autostart(hwnd: HWND, on: bool) {
    if !tray::set_autostart(on) {
        tray::balloon(
            hwnd,
            tr("Could not turn on start with Windows", "Otomatik başlatma açılamadı"),
            tr("Windows refused the change.", "Windows değişikliği kabul etmedi."),
            true,
        );
    }
}

fn run(hwnd: HWND, cmd: usize) {
    match cmd {
        CMD_REGION => {
            overlay::open(hwnd, WM_OVERLAY_DONE);
        }
        CMD_FULL => quick(hwnd, capture::virtual_screen()),
        CMD_WINDOW => {
            let h = unsafe { GetForegroundWindow() };
            if !h.is_null() {
                quick(hwnd, capture::window_rect(h));
            }
        }
        CMD_FOLDER => {
            if let Some(d) = app(|a| export::save_dir(&a.config)) {
                let _ = std::fs::create_dir_all(&d);
                tray::open(&d.to_string_lossy(), "");
            }
        }
        CMD_SETTINGS => {
            let p = Config::path();
            if !p.exists() {
                Config::load();
            }
            tray::open("notepad.exe", &format!("\"{}\"", p.display()));
        }
        CMD_RELOAD => {
            let c = Config::load().0;
            app(|a| a.config = c);
            register_hotkeys(hwnd);
        }
        CMD_AUTOSTART => turn_autostart(hwnd, !tray::autostart()),
        CMD_QUIT => unsafe {
            DestroyWindow(hwnd);
        },
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_HOTKEY | WM_COMMAND_LINE => run(hwnd, wp),
            WM_ASK_AUTOSTART => {
                if tray::ask_autostart(hwnd) {
                    turn_autostart(hwnd, true);
                }
                trim_memory();
            }
            WM_OVERLAY_DONE => {
                // The overlay is gone from the screen before the slower work starts.
                if let Some((d, r)) = overlay::close() {
                    let copy = wp == Done::Copy as usize;
                    let save = wp == Done::Save as usize;
                    deliver(hwnd, &d, r, copy, save);
                }
                trim_memory();
            }
            WM_TRAY => match lp as u32 {
                WM_LBUTTONUP => run(hwnd, CMD_REGION),
                WM_RBUTTONUP => {
                    let keys = app(|a| a.config.hotkeys.clone()).unwrap_or_default();
                    let cmd = tray::menu(hwnd, &keys);
                    if cmd == CMD_REGION || cmd == CMD_FULL {
                        // Let the menu fade out so it is not in the picture.
                        app(|a| a.pending = cmd);
                        SetTimer(hwnd, TIMER_AFTER_MENU, 250, None);
                    } else {
                        run(hwnd, cmd);
                    }
                }
                NIN_BALLOONUSERCLICK => {
                    if let Some(p) = app(|a| a.last_file.clone()).flatten() {
                        tray::open("explorer.exe", &format!("/select,\"{}\"", p.display()));
                    }
                }
                _ => {}
            },
            WM_TIMER => {
                KillTimer(hwnd, wp);
                let cmd = app(|a| mem::take(&mut a.pending)).unwrap_or(0);
                run(hwnd, cmd);
            }
            WM_DESTROY => {
                prtsc::remove();
                tray::remove(hwnd);
                PostQuitMessage(0);
            }
            _ => {
                if app(|a| a.taskbar_created == msg).unwrap_or(false) {
                    tray::add(hwnd);
                }
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
        }
        0
    }
}

