# RustShot

<p align="center">
  <img src="assets/demo.gif" width="900" alt="RustShot demo: freeze the screen, select an area, add rectangles, arrows, and step numbers, then copy">
</p>

**RustShot is a lightweight screenshot and annotation tool for Windows and GNOME.** Hit a hotkey to freeze the screen, pick the area you want, add boxes, arrows, text, or a mosaic, then copy or save it. On Windows it sits quietly in the system tray after launch; on GNOME it opens a small panel on demand, runs one-shot captures, and can also live in the tray when your desktop provides one—so it never interrupts your work, perfect for turning “what you see” into “what you mean.”

> **Linux / GNOME support is an early, unstable preview.** Expect rough edges; Windows remains the primary platform.

## Why RustShot

### Fast capture

- Windows: `F1` for area capture; `F2` for full-screen capture with annotation
- GNOME: `Ctrl+Alt+S` for area capture; `Ctrl+Alt+F` for full-screen capture (register them with `rust_shot --install-shortcuts`)
- Drag to select a region, or single-click to pick a window
- Move and resize the selection before you confirm it
- `Enter` or `Ctrl+C` to copy; `Ctrl+S` to save as PNG

### Just-right annotations

Seven built-in tools: Select, Rectangle, Arrow, Pen, Text, Mosaic, and Auto Number, with three line widths, six colors, and step-by-step undo. Write text directly onto the image, and mosaics are baked into the exported content—so names, phone numbers, and other sensitive details stay hidden before you hit send.

<p align="center">
  <img src="assets/screenshot-overlay.png" width="720" alt="RustShot annotation overlay: selection, toolbar, and annotations">
</p>

### Stays out of your way

On Windows it lives in the tray after startup—no main window, no Alt+Tab entry, and no second instance when you reopen it. When you need to adjust settings, open the main panel from the tray menu.

On GNOME, RustShot provides a StatusNotifierItem tray icon (pure Rust over D-Bus—no GTK or libappindicator), which your desktop shows when it has a tray host such as the AppIndicator / KStatusNotifierItem extension. Launches and hotkeys are forwarded to a single running instance, and a fresh `--capture` / `--full` run exits as soon as the image is on the clipboard. Closing the panel keeps RustShot running in the background; `rust_shot --tray` (or `--silent`) starts it hidden, and `rust_shot --panel` (also the default when you click the app icon) brings the panel back.

<p align="center">
  <img src="assets/screenshot-panel.png" width="300" alt="RustShot main panel">
</p>

### Handy settings

Chinese / English interface, light / dark theme, and an option to follow your system appearance. Save location, whether saving also happens on copy, and other everyday options are all in the panel.

### Always up to date

Check for new versions and open the releases page from within the app. The Windows installer supports one-click updates; on Linux, updates come through `apt` / the `.deb` package.

## Use cases

- **Bug reports**: Circle the error and number the reproduction steps.
- **Review walkthroughs**: Use arrows and text to tie a conclusion to the exact data.
- **Privacy cleanup**: Mosaic names, phone numbers, and internal addresses before sharing.
- **Docs and tutorials**: Save a series of images without overwriting files with the same name.

## Three steps to share

1. Press `F1` and drag over the area you want.
2. Press `1`–`7` to switch tools and add annotations.
3. Press `Enter` to copy, or `Ctrl+S` to save.

## Download

Get the Windows installer or the Debian package from [GitHub Releases](https://github.com/i314q159/rust_shot/releases).

**Windows 10 / 11** — run `RustShot-Setup-<version>.exe`.

**GNOME / Debian / Ubuntu** — install the `.deb`; apt pulls in `curl`, `wl-clipboard`, `xclip`, `libglib2.0-bin` and the GL/Wayland libraries:

```bash
sudo apt install ./rustshot_*.deb
rust_shot --install-shortcuts   # optional: Ctrl+Alt+S / Ctrl+Alt+F
```

`--install-shortcuts` writes two GNOME custom shortcuts that call the installed
binary. You can also bind them manually in Settings → Keyboard → Custom Shortcuts.

### GNOME Wayland

Wayland does not let ordinary apps read the global cursor position or place
windows. RustShot therefore grabs the whole desktop through the GNOME Shell
D-Bus screenshot interface (`gdbus`), shows a full-screen overlay on the current
monitor, and maps your selection back to the original pixels—exports keep full
resolution. If your GNOME build restricts that interface, run RustShot under an
X11 session instead.

On an X11 session RustShot uses X11 directly: it can find the monitor and the
window under the cursor, position the overlay exactly, and register `F1` / `F2` /
`Ctrl+Alt+S` / `Ctrl+Alt+Q` itself.

### Build the .deb

```bash
cargo install cargo-deb          # once
bash build.sh                    # dispatches to installer/debian/build.sh
# → outputs/rustshot_<version>-1_amd64.deb
```

On Windows, `bash build.sh` delegates to `installer/windows/build.ps1` (Inno Setup required).

---

<p align="center"><sub>If it saves you a few back-and-forths, a Star is always appreciated.</sub></p>
