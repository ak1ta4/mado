<p align="center">
  <img src="assets/mado-logo.svg" width="144" height="144" alt="Mado (窓) — Shōji Window Logo" />
</p>

<h1 align="center">Mado (窓)</h1>

<p align="center">
  <strong>Native Rust Desktop Shell for Windows 11</strong><br />
  OLED Top Notch · Embedded GlazeWM Tiling WM · Native SoundSwitch · UIPI System Tray · Instant Launcher · Local AI Control
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-11-0078D6?style=flat-square&logo=windows11&logoColor=white" alt="Windows 11" />
  <img src="https://img.shields.io/badge/Rust-2024-DEA584?style=flat-square&logo=rust&logoColor=black" alt="Rust" />
  <img src="https://img.shields.io/badge/WM-GlazeWM%20Embedded-DDC7A1?style=flat-square" alt="GlazeWM Embedded" />
  <img src="https://img.shields.io/badge/License-MIT-A9B665?style=flat-square" alt="MIT License" />
</p>

<p align="center">
  <img src="assets/mado-demo.gif" alt="Mado (窓) — Interactive OLED Top Bar & Notch Demo" width="100%" />
</p>

---

**Mado** (*窓*, Japanese for *window*, inspired by traditional *shōji* sliding paper panels) replaces a stack of separate Windows desktop utilities with a single, lightweight native Rust GUI binary (`mado.exe`) — zero background console window, crisp Per-Monitor V2 HiDPI rendering, and instant response.

## Features

- **OLED Top Notch & AppBar (`WebView2` / `wry`)** — Gruvbox Material OLED bar with native `SHAppBarMessage` work-area reservation, OS-level `SetWindowRgn` click-through, GPU-composited open/close animation, and a direct top-left **Power menu** (`⏻`).
- **Embedded Official GlazeWM** — Runs the official GlazeWM Rust tiling engine directly in-process on a dedicated thread, reading your `%USERPROFILE%\.glzr\glazewm\config.yaml` with automatic `Ignore` rules for `mado` and `BlueStacks 5`.
- **Native SoundSwitch & Per-App Mixer (`CoreAudio` COM)** — `IPolicyConfig` output switching with device allowlist, clean OLED OSD toast (`Playback Device`), and `IAudioSessionManager2` per-app volume mixer with real app icons.
- **Full System Tray Capture (`Shell_TrayWnd` Proxy + UIPI)** — Captures all tray icons (elevated and standard apps alike via `ChangeWindowMessageFilterEx`), supports pinning icons to the top bar (`barTrayPins`), and provides Mado's own tray menu (**Open config**, **Reload config**, **Restart**, **Exit** without interrupting running local AI servers).
- **Instant Launcher (`Ctrl+Q`)** — Fuzzy search over Start Menu apps (clean `.exe` icons resolved via `IShellLinkW` with zero shortcut arrow overlay), Steam library games (with real Steam icons), real user files, and persistent **Most Used** history.
- **Real-Time Performance & Media** — 1-second in-place smooth telemetry (CPU/cores, GPU/VRAM, RAM, disks, network, top processes via `home-dashboard`) and Windows GSMTC media controls with automatic Win32 fallback for **Spotify**, **YouTube**, **Twitch**, and media players.
- **Local AI & Quota Telemetry (`Alt+Q`)** — Passive start/stop & live Prometheus/VRAM telemetry for **Tintero** and **llama-server** (never wakes sleeping models), plus Antigravity (`agy`) 5h/7d quotas, OpenCode Go 5h/7d/30d quotas, and Codex / ChatGPT plan 5h/7d quotas (read locally from `%USERPROFILE%\.codex\auth.json` after `codex login`; tokens are never logged or stored in config), Razer Synapse mouse battery, and Bluetooth keyboard battery.
- **Wallpaper Rotation (`Ctrl+Alt+W`)** — One-key desktop wallpaper rotation over any folder (configurable in `config.toml` or via the native folder picker inside Mado).

---

## Configurable Hotkeys & Settings

Configuration lives in **`%APPDATA%\mado\config.toml`** (created automatically on first launch; open or hot-reload it anytime from the **Mado** tray icon). See [config.example.toml](config.example.toml) for a full template.

| Action | Key in `config.toml` | Default |
| --- | --- | --- |
| Instant Launcher (apps, Steam, files) | `hotkeys.launcher` | `Ctrl+Q` |
| Local AI Panel | `hotkeys.ask_ai` | `Alt+Q` |
| Cycle Audio Output (SoundSwitch) | `hotkeys.soundswitch` | `Ctrl+Alt+Z` |
| Next Wallpaper | `hotkeys.next_wallpaper` | `Ctrl+Alt+W` |
| Cycle Theme | `hotkeys.theme_cycle` | `Ctrl+Alt+T` |

### Wallpaper Folder

Pick a folder directly from **`Mado` (top-left) → `Carpeta de fondos`**, or edit `[wallpaper]` in `%APPDATA%\mado\config.toml`:

```toml
[wallpaper]
folder = 'D:\OneDrive\Pictures\Wallpapers\Themes'
recursive = true
```

---

## Workspace Architecture

```text
mado/
├── assets/
│   ├── mado-logo.svg          # Vector Shōji paper window logo
│   └── mado-logo.png          # 512×512 PNG logo
├── crates/
│   ├── akita-core/            # TOML config (%APPDATA%\mado\config.toml), themes & state
│   ├── akita-audio/           # CoreAudio COM: IPolicyConfig (SoundSwitch) & session mixer
│   ├── akita-ai-core/         # Quota & local AI metrics parsers
│   ├── akita-ai-runtime/      # Quota collector & passive TCP port monitor
│   ├── akita-search/          # Start Menu, Steam library, fuzzy search & calculator
│   ├── akita-win32/           # AppBar, global hotkeys, GSMTC media, tray icon & Win32 helpers
│   ├── akita-wm-layout/       # GlazeWM YAML config & rules parser
│   └── akita-shell/           # Main GUI binary (`mado.exe`): WebView2, tray capture, Tintero/llama, wallpapers
├── vendor/glazewm/            # Embedded official GlazeWM tiling window manager
└── config.example.toml        # Documented configuration template
```

---

## Build & Run

**Requirements:** Windows 11, Rust toolchain (MSVC), and Microsoft Edge WebView2 Runtime (preinstalled on Windows 11).

```powershell
# Build release binary (target\release\mado.exe)
cargo build --release -p akita-shell

# Launch (elevated recommended so embedded GlazeWM can tile admin apps like Task Manager)
Start-Process ".\target\release\mado.exe" -Verb RunAs
```

### Tests & Linting

```powershell
cargo test -p akita-core -p akita-search -p akita-win32 -p akita-shell
cargo clippy --no-deps -p akita-shell --all-targets -- -D warnings
```

---

## License

MIT
