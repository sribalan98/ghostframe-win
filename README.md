<div align="center">

# GhostFrame
### 100% Pure Rust Hardware-Level Screen Capture Cloaker for OBS, Discord & Windows
**Created by Sribalan (aka sriyogod)**

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20(x64)-blue.svg)](#system-requirements)
[![Language](https://img.shields.io/badge/Language-100%25%20Pure%20Rust-orange.svg)](#workspace-architecture)
[![UI](https://img.shields.io/badge/UI-eframe%20%2F%20egui-22D366.svg)](#features)
[![License](https://img.shields.io/badge/License-PolyForm%20Noncommercial-green.svg)](LICENSE)

*Keep sensitive apps, private chats, passwords, and background windows completely invisible on OBS, Discord, Zoom, and Teams screen shares — while keeping them 100% visible and interactive on your physical monitor.*

</div>

---

## Why GhostFrame

1. **Window Capture** misses popups, dropdowns, and breaks when windows minimize.
2. **Display Capture** exposes everything on your desktop — Discord DMs, WhatsApp, Telegram, credentials, and private code.

**GhostFrame** operates directly at the **Windows Desktop Window Manager (DWM)** hardware compositor level (`WDA_EXCLUDEFROMCAPTURE`). Cloaked windows vanish from all screen capture streams in real time while remaining crisp and interactive on your monitor.

---

## Features

- **Hardware-Level DWM Cloaking**: Excludes individual windows or entire processes from OBS Display Capture, Discord Go Live, Zoom, Teams, and standard capture tools with zero frame drops.
- **Focus Mode (Solo Streaming)**: Isolate **one** target application on stream while automatically cloaking all other desktop windows in real time.
- **Ghost This App (Self-Cloaking)**: Hide the GhostFrame dashboard itself from stream capture with a single toggle.
- **Floating Island Dock & Taskbar Privacy**:
  - Moves cloaked app icons off the real Windows taskbar (`ITaskbarList::DeleteTab`) into a hardware-excluded, draggable 32-bit ARGB frosted floating dock (`UpdateLayeredWindow`).
  - Collapses into a compact floating ghost bubble or expands into an icon shelf.
  - One-click **Cloak Real Taskbar** toggle to hide `Shell_TrayWnd` from stream capture.
- **Zero-Leak Screenshots & Stream-Safe Snipping**:
  - `PrtScn` / `F9` / `Ctrl+Shift+S`: Full-screen composite capture (copies to clipboard and saves PNG to `Pictures\GhostFrame\`).
  - `Win+Shift+S` / `F10`: Stream-safe interactive region snip overlay (`WDA_EXCLUDEFROMCAPTURE` applied to the snip overlay itself).
  - Auto-lifts cloaking briefly when Windows Snipping Tool launches and restores it immediately on close.
- **Auto-Hide Rules**: Persistent process rules (`%APPDATA%\GhostFrame\rules.txt`) with 1-click presets (`Discord`, `WhatsApp`, `Telegram`, `Chrome`, `Spotify`, `Notepad`) and live `SetWinEventHook` detection.
- **Modern Pure-Rust Desktop UI**: Layered obsidian dark theme built with `eframe` / `egui`, `Ctrl+K` quick search, `Comfy` / `Compact` row density toggle, accessible status pills, and Font Awesome 6 icons.

---

## Workspace Architecture

```text
GhostFrame/
├── Cargo.toml                  # Rust workspace manifest
├── build.bat                   # Automated release build & Authenticode signing
├── LICENSE
├── README.md
├── crates/
│   ├── ghostframe-core/        # Pure Rust Win32/DWM engine (WindowManager, AffinityController,
│   │                           # TaskbarOverlayManager, ScreenshotManager, ConfigManager)
│   ├── ghostframe-hook/        # cdylib WH_CALLWNDPROC hook DLL (ghostframe-hook64.dll)
│   ├── ghostframe-helper/      # Cross-process hook runner (ghostframe-helper64.exe)
│   └── ghostframe-cli/         # Standalone interactive CLI verifier (ghostframe-test.exe)
├── frontend/                   # Pure Rust eframe/egui desktop UI (ghostframe-gui.exe)
└── resources/                  # App icon, manifest, RC metadata, Font Awesome 6 font
```

---

## System Requirements

- **OS**: Windows 10 (Version 2004 / Build 19041+) or Windows 11 (64-bit x64).
- **Toolchain (to build from source)**:
  - **Rust** (`rustup` / `cargo`)
  - **MSVC Build Tools** (`x86_64-pc-windows-msvc`) **or** **LLVM-MinGW** (`x86_64-pc-windows-gnullvm`)

---

## Building & Running

1. Clone the repository:
   ```bat
   git clone https://github.com/sriyogod/GhostFrame.git
   cd GhostFrame
   ```

2. Build all release binaries:
   ```bat
   build.bat
   ```
   Outputs are staged and signed in `build\bin\Release\`:
   - `ghostframe-gui.exe`
   - `ghostframe-helper64.exe`
   - `ghostframe-hook64.dll` / `ghostframe-payload64.dll`
   - `ghostframe-test.exe`
   - `resources\`

3. Run GhostFrame:
   ```bat
   build\bin\Release\ghostframe-gui.exe
   ```

---

## License

Licensed under the [PolyForm Noncommercial License](LICENSE).
