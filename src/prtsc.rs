//! Plain Print Screen on Windows 11.
//!
//! Windows gives that key to the Snipping Tool. `RegisterHotKey` still
//! succeeds, but the hotkey never arrives. A low-level keyboard hook sees the
//! key first. It is installed only when it is needed, looks at nothing but
//! Print Screen, and leaves the Windows setting alone.

use crate::lang::wide;
use std::cell::Cell;
use std::ptr;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy)]
struct Hook {
    handle: HHOOK,
    hwnd: HWND,
    id: usize,
    held: bool,
}

thread_local! {
    static HOOK: Cell<Option<Hook>> = const { Cell::new(None) };
}

/// True unless the user turned the Windows shortcut off.
pub fn taken_by_windows() -> bool {
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide("Control Panel\\Keyboard").as_ptr(),
            wide("PrintScreenKeyForSnippingEnabled").as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            &mut v as *mut _ as _,
            &mut n,
        )
    };
    r != 0 || v != 0
}

/// From now on Print Screen without modifiers posts `WM_HOTKEY` with `id`.
pub fn install(hwnd: HWND, id: usize) -> bool {
    remove();
    let handle =
        unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), GetModuleHandleW(ptr::null()), 0) };
    if handle.is_null() {
        return false;
    }
    HOOK.set(Some(Hook { handle, hwnd, id, held: false }));
    true
}

pub fn remove() {
    if let Some(h) = HOOK.take() {
        unsafe { UnhookWindowsHookEx(h.handle) };
    }
}

unsafe extern "system" fn proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let key = (*(lp as *const KBDLLHOOKSTRUCT)).vkCode;
        if code == HC_ACTION as i32 && key == VK_SNAPSHOT as u32 {
            if let Some(mut h) = HOOK.get() {
                let up = wp as u32 == WM_KEYUP || wp as u32 == WM_SYSKEYUP;
                if up && h.held {
                    h.held = false;
                    HOOK.set(Some(h));
                    return 1;
                }
                let free = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
                    .iter()
                    .all(|&k| GetAsyncKeyState(k as i32) >= 0);
                if !up && (h.held || free) {
                    if !h.held {
                        PostMessageW(h.hwnd, WM_HOTKEY, h.id, 0);
                    }
                    h.held = true;
                    HOOK.set(Some(h));
                    return 1;
                }
            }
        }
        CallNextHookEx(ptr::null_mut(), code, wp, lp)
    }
}
