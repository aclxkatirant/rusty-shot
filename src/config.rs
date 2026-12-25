//! Settings: a plain `key = value` file.
//! `config.ini` next to the exe wins (portable use), otherwise `%APPDATA%\RustyShot`.

use std::path::PathBuf;

pub const MOD_ALT: u32 = 1;
pub const MOD_CTRL: u32 = 2;
pub const MOD_SHIFT: u32 = 4;
pub const MOD_WIN: u32 = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Region, full screen, active window. Empty text turns a hotkey off.
    pub hotkeys: [String; 3],
    /// Empty means `Pictures\RustyShot`.
    pub save_dir: String,
    pub quick_copy: bool,
    pub quick_save: bool,
    pub notify: bool,
    /// The "start with Windows" question was shown before.
    pub autostart_asked: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkeys: ["PrintScreen".into(), "Ctrl+PrintScreen".into(), "Alt+PrintScreen".into()],
            save_dir: String::new(),
            quick_copy: true,
            quick_save: true,
            notify: true,
            autostart_asked: false,
        }
    }
}

pub const TEMPLATE: &str = "\
# RustyShot
# Tray menu > Reload settings applies changes. / Degisiklikler icin: tepsi menusu > Ayarlari yenile

# Examples / Ornekler: PrintScreen, Ctrl+Shift+S, Win+F9. Empty = off / Bos = kapali
hotkey_region = PrintScreen
hotkey_full = Ctrl+PrintScreen
hotkey_window = Alt+PrintScreen

# Empty / Bos = Pictures\\RustyShot
save_dir =

# Full screen and window captures / Tam ekran ve pencere: both, copy, save
quick_action = both

# true, false
notify = true
";

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.starts_with(['#', ';']) {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "hotkey_region" => c.hotkeys[0] = v.into(),
                "hotkey_full" => c.hotkeys[1] = v.into(),
                "hotkey_window" => c.hotkeys[2] = v.into(),
                "save_dir" => c.save_dir = v.trim_matches('"').into(),
                "quick_action" => {
                    c.quick_copy = v != "save";
                    c.quick_save = v != "copy";
                }
                "notify" => c.notify = v != "false",
                "autostart_asked" => c.autostart_asked = v == "true",
                _ => {}
            }
        }
        c
    }

    pub fn path() -> PathBuf {
        if let Ok(exe) = std::env::current_exe() {
            let p = exe.with_file_name("config.ini");
            if p.exists() {
                return p;
            }
        }
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
        base.join("RustyShot").join("config.ini")
    }

    /// Remembers that the question was shown. False if the file is read-only.
    pub fn mark_asked() -> bool {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(Self::path())
            .and_then(|mut f| f.write_all(b"\nautostart_asked = true\n"))
            .is_ok()
    }

    /// Loads the settings; the flag is true on the very first start.
    pub fn load() -> (Config, bool) {
        let p = Self::path();
        match std::fs::read(&p) {
            Ok(b) => (Self::parse(&String::from_utf8_lossy(&b)), false),
            Err(e) => {
                let first = e.kind() == std::io::ErrorKind::NotFound;
                if first {
                    if let Some(d) = p.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let _ = std::fs::write(&p, TEMPLATE);
                }
                (Config::default(), first)
            }
        }
    }
}

/// "Ctrl+Shift+S" -> (modifiers, virtual key).
pub fn parse_hotkey(s: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut key = None;
    for part in s.split('+') {
        let p = part.trim().to_ascii_lowercase();
        match p.as_str() {
            "ctrl" | "control" => mods |= MOD_CTRL,
            "shift" => mods |= MOD_SHIFT,
            "alt" => mods |= MOD_ALT,
            "win" => mods |= MOD_WIN,
            _ if key.is_some() => return None,
            "printscreen" | "prtsc" | "prtscn" => key = Some(0x2C),
            "space" => key = Some(0x20),
            "insert" => key = Some(0x2D),
            "home" => key = Some(0x24),
            "end" => key = Some(0x23),
            "pause" => key = Some(0x13),
            _ => {
                let b = p.as_bytes();
                key = Some(match b {
                    [c] if c.is_ascii_alphanumeric() => c.to_ascii_uppercase() as u32,
                    [b'f', ..] => match p[1..].parse::<u32>() {
                        Ok(n @ 1..=24) => 0x6F + n,
                        _ => return None,
                    },
                    _ => return None,
                });
            }
        }
    }
    key.map(|k| (mods, k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys() {
        assert_eq!(parse_hotkey("PrintScreen"), Some((0, 0x2C)));
        assert_eq!(parse_hotkey(" ctrl + Shift+s"), Some((MOD_CTRL | MOD_SHIFT, 0x53)));
        assert_eq!(parse_hotkey("Win+F9"), Some((MOD_WIN, 0x78)));
        for bad in ["", "Ctrl", "A+B", "F25", "F0", "Ctrl+Foo", "ş"] {
            assert_eq!(parse_hotkey(bad), None, "{bad}");
        }
    }
    #[test]
    fn template_equals_defaults() {
        assert_eq!(Config::parse(TEMPLATE), Config::default());
    }
    #[test]
    fn question_is_remembered() {
        assert!(!Config::parse(TEMPLATE).autostart_asked);
        assert!(Config::parse(&format!("{TEMPLATE}\nautostart_asked = true\n")).autostart_asked);
    }
    #[test]
    fn reads_values_and_ignores_junk() {
        let c = Config::parse("\u{feff}hotkey_full=\nsave_dir = \"D:\\a = b\"\nquick_action=copy\nnotify=false\njunk\nx=1");
        assert_eq!(c.hotkeys[1], "");
        assert_eq!(c.save_dir, "D:\\a = b");
        assert!(c.quick_copy && !c.quick_save && !c.notify);
    }
}
