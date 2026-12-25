<div align="center">

<img src="assets/logo.svg" width="128" alt="RustyShot logo: a crab whose body is a camera lens">

# RustyShot

**A tiny, very fast screenshot tool for Windows.**

[Türkçe](README.md) · English

<img src="docs/images/edit.png" width="860" alt="A selected area with an arrow, an ellipse, text and pixelation, and the toolbar below it">

</div>

Press `Print Screen`, pick an area, draw on it, press `Enter` to copy. The rest of the time RustyShot
sits in the tray and uses next to nothing. The interface is English, or Turkish on a Turkish Windows.

## How light is it?

| | |
|---|---|
| Program size | **453 KB**, one file, no installer |
| RAM while waiting | **2–4 MB** (private memory) |
| CPU while waiting | **0%** |
| Hotkey to capture screen | **about 50 ms** |
| One frame while dragging | **about 0.5 ms** |
| Full screen to a saved PNG | **about 35 ms** |

<sub>Measured on one Windows 11 PC with a 2560×1440 screen. While the capture screen is open, RAM use
rises to about 55 MB and is released afterwards.</sub>

## Features

- Select an area, or click a window. A magnifier shows the exact pixel and its colour.
- Pen, highlighter, line, arrow, rectangle, ellipse, triangle, diamond and text.
- Pixelate private details. For secrets such as passwords, a filled rectangle is safer.
- Unlimited undo and redo.
- No account, no upload, no network access.

## Install

**[Download rusty-shot.exe](https://github.com/aclxkatirant/rusty-shot/releases/latest/download/rusty-shot.exe)** and run it. There is nothing to install.

The program is not digitally signed, so Windows may show a SmartScreen warning the first time.
You can also build it yourself with [Rust](https://rustup.rs):

```powershell
git clone https://github.com/aclxkatirant/rusty-shot.git
cd rusty-shot
cargo build --release
.\target\release\rusty-shot.exe
```

The first time it runs, RustyShot asks whether to start with Windows. You can change that later: right-click
the tray icon and choose **Start with Windows**. The icon waits among the hidden icons (**^**) next to the
clock; drag it to the taskbar to keep it visible.

## Shortcuts

| Key | Action |
|---|---|
| `Print Screen` | Select an area |
| `Ctrl` + `Print Screen` | Copy and save all screens |
| `Alt` + `Print Screen` | Copy and save the active window |
| `Enter` / `Ctrl` + `S` / `Esc` | Copy / save / cancel |
| `1`–`9`, `0` | Pen, highlighter, line, arrow, rectangle, ellipse, triangle, diamond, text, pixelate |
| `V`, `F` | Move and resize, fill shapes |
| `Ctrl` + `Z`, `Ctrl` + `Y` | Undo, redo |
| Mouse wheel | Thickness and text size |
| Hold `Shift` | Square, circle, 45° line |

Hotkeys, the save folder and more are in the settings file: right-click the tray icon and choose
**Edit settings**.

Windows 11 reserves plain `Print Screen` for the Snipping Tool. RustyShot then uses a keyboard hook that
only looks at that key; see [`src/prtsc.rs`](src/prtsc.rs).

## License

[MIT](LICENSE)
