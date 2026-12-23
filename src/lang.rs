//! Turkish on a Turkish Windows, English everywhere else.

use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

pub fn turkish() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x1F }
}

pub fn tr(en: &'static str, tr: &'static str) -> &'static str {
    if turkish() { tr } else { en }
}

/// Zero-terminated UTF-16 for Windows calls.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
