# RustyShot Implementation Plan

> **For agentic workers:** executed inline, task by task (superpowers:executing-plans).

**Goal:** A tiny, fast Windows screenshot tool with annotation.
**Architecture:** A hidden window owns the tray icon and hotkeys and blocks in `GetMessage`. A capture copies the screen into a DIB; the overlay composes only dirty rectangles into a back buffer. Annotations are baked into a lazily created canvas, so the export is a plain crop.
**Tech Stack:** Rust 2024, `windows-sys`, `png`, GDI+ loaded at run time.
**Spec:** `docs/superpowers/specs/2026-12-23-rustyshot-design.md`

## Global Constraints
- Only `windows-sys` and `png` as dependencies. No threads or timers while idle.
- Every task: `cargo test` passes, then commit and push.

## Review Focus
- Monitors left of or above the primary (negative coordinates): coordinates stay correct.
- Selection touching a screen edge: the toolbar stays on the monitor.
- Two saves in one second: neither file is overwritten.
- Dragging up/left: gives the same selection as down/right.
- Save folder missing or invalid, clipboard busy: the user is told, the app keeps running.

## Tasks
- [ ] 1. `geom.rs`, `config.rs`: `R` rectangle maths, ini and hotkey parsing (unit tests)
- [ ] 2. `capture.rs`, `export.rs`: `Dib`, screen grab, window list, PNG, clipboard (unit tests)
- [ ] 3. `main.rs`, `tray.rs`, `lang.rs`: single instance, tray, hotkeys, quick captures, autostart
- [ ] 4. `gdip.rs`, `shapes.rs`: run-time GDI+ and annotation shapes (unit tests)
- [ ] 5. `toolbar.rs`, `overlay.rs`: selection, magnifier, drawing, text, undo (headless render tests)
- [ ] 6. Logo (SVG, exe and tray icon embedded by `build.rs`)
- [ ] 7. End-to-end run, latency and memory measurements, illustrated README
