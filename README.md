<p align="center">
  <img src="assets/mado-logo.svg" width="144" height="144" alt="Mado (窓) — Logo de ventana shōji" />
</p>

<h1 align="center">Mado (窓)</h1>

<p align="center">
  <strong>Shell de escritorio nativo en Rust para Windows 11</strong><br />
  Notch superior OLED · GlazeWM embebido · SoundSwitch nativo · Bandeja del sistema UIPI · Lanzador instantáneo · Control de IA local
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-11-0078D6?style=flat-square&logo=windows11&logoColor=white" alt="Windows 11" />
  <img src="https://img.shields.io/badge/Rust-2024-DEA584?style=flat-square&logo=rust&logoColor=black" alt="Rust" />
  <img src="https://img.shields.io/badge/WM-GlazeWM%20Embedded-DDC7A1?style=flat-square" alt="GlazeWM Embedded" />
  <img src="https://img.shields.io/badge/License-MIT-A9B665?style=flat-square" alt="MIT License" />
</p>

<p align="center">
  <img src="assets/mado-demo.gif" alt="Mado (窓) — Demostración interactiva de la barra superior y notch OLED" width="100%" />
</p>

---

**Mado** (*窓*, en japonés *ventana*, inspirado en los paneles deslizantes de papel *shōji* tradicionales) sustituye un conjunto de utilidades de escritorio independientes de Windows por un único binario GUI nativo en Rust, ligero (`mado.exe`): sin ventana de consola en segundo plano, con renderizado nítido Per-Monitor V2 HiDPI y respuesta instantánea.

## Características

- **Notch superior OLED y AppBar (`WebView2` / `wry`)** — Barra Gruvbox Material OLED con reserva nativa del área de trabajo (`SHAppBarMessage`), *click-through* a nivel de sistema operativo mediante `SetWindowRgn`, animación de apertura/cierre compuesta por GPU y un **menú de energía** directo en la esquina superior izquierda (`⏻`).
- **GlazeWM oficial embebido** — Ejecuta el motor oficial de mosaico (*tiling*) en Rust de GlazeWM directamente en proceso sobre un hilo dedicado, leyendo tu `%USERPROFILE%\.glzr\glazewm\config.yaml` con reglas `Ignore` automáticas para `mado` y `BlueStacks 5`.
- **SoundSwitch nativo y mezclador por aplicación (`CoreAudio` COM)** — Cambio de salida de audio con `IPolicyConfig` y lista de dispositivos permitidos, notificación OSD OLED limpia (`Playback Device`) y mezclador de volumen por aplicación mediante `IAudioSessionManager2` con iconos reales.
- **Captura completa de la bandeja del sistema (`Shell_TrayWnd` Proxy + UIPI)** — Captura todos los iconos de bandeja (tanto de aplicaciones elevadas como estándar mediante `ChangeWindowMessageFilterEx`), permite fijar iconos en la barra superior (`barTrayPins`) y ofrece el menú propio de Mado (**Abrir configuración**, **Recargar configuración**, **Reiniciar**, **Salir** sin interrumpir los servidores de IA local en ejecución).
- **Lanzador instantáneo (`Ctrl+Q`)** — Búsqueda difusa sobre aplicaciones del menú Inicio (iconos `.exe` limpios resueltos vía `IShellLinkW` sin la flecha superpuesta de acceso directo), juegos de la biblioteca de Steam (con iconos reales de Steam), archivos reales del usuario e historial persistente de **Más usados**.
- **Rendimiento y multimedia en tiempo real** — Telemetría fluida en tiempo real cada 1 segundo (CPU/núcleos, GPU/VRAM, RAM, discos, red y procesos principales vía `home-dashboard`) y controles multimedia GSMTC de Windows con fallback automático Win32 para **Spotify**, **YouTube**, **Twitch** y reproductores multimedia.
- **Telemetría de IA local y cuotas (`Alt+Q`)** — Arranque/parada pasivos y telemetría en vivo de Prometheus/VRAM para **Tintero** y **llama-server** (nunca despierta modelos en reposo), además de cuotas 5h/7d de Antigravity (`agy`), cuotas 5h/7d/30d de OpenCode Go y cuotas 5h/7d de Codex / plan ChatGPT (leídas localmente desde `%USERPROFILE%\.codex\auth.json` tras `codex login`; los tokens nunca se registran ni se guardan en la configuración), batería del ratón Razer Synapse y batería del teclado Bluetooth.
- **Rotación de fondos de pantalla (`Ctrl+Alt+W`)** — Rotación del fondo de escritorio con una sola tecla sobre cualquier carpeta (configurable en `config.toml` o mediante el selector nativo de carpetas dentro de Mado).

---

## Atajos configurables y ajustes

La configuración reside en **`%APPDATA%\mado\config.toml`** (se crea automáticamente en el primer arranque; puedes abrirla o recargarla en caliente en cualquier momento desde el icono de **Mado** en la bandeja). Consulta [config.example.toml](config.example.toml) para ver una plantilla completa.

| Acción | Clave en `config.toml` | Por defecto |
| --- | --- | --- |
| Lanzador instantáneo (apps, Steam, archivos) | `hotkeys.launcher` | `Ctrl+Q` |
| Panel de IA local | `hotkeys.ask_ai` | `Alt+Q` |
| Cambiar salida de audio (SoundSwitch) | `hotkeys.soundswitch` | `Ctrl+Alt+Z` |
| Siguiente fondo de pantalla | `hotkeys.next_wallpaper` | `Ctrl+Alt+W` |
| Cambiar tema | `hotkeys.theme_cycle` | `Ctrl+Alt+T` |

### Carpeta de fondos

Elige una carpeta directamente desde **`Mado` (arriba a la izquierda) → `Carpeta de fondos`**, o edita `[wallpaper]` en `%APPDATA%\mado\config.toml`:

```toml
[wallpaper]
folder = 'D:\OneDrive\Pictures\Wallpapers\Themes'
recursive = true
```

---

## Arquitectura del workspace

```text
mado/
├── assets/
│   ├── mado-logo.svg          # Logo vectorial de ventana shōji en papel
│   └── mado-logo.png          # Logo PNG 512×512
├── crates/
│   ├── akita-core/            # Configuración TOML (%APPDATA%\mado\config.toml), temas y estado
│   ├── akita-audio/           # CoreAudio COM: IPolicyConfig (SoundSwitch) y mezclador de sesiones
│   ├── akita-ai-core/         # Parsers de cuotas y métricas de IA local
│   ├── akita-ai-runtime/      # Recolector de cuotas y monitor pasivo de puertos TCP
│   ├── akita-search/          # Menú Inicio, biblioteca de Steam, búsqueda difusa y calculadora
│   ├── akita-win32/           # AppBar, atajos globales, multimedia GSMTC, icono de bandeja y utilidades Win32
│   ├── akita-wm-layout/       # Parser de configuración y reglas YAML de GlazeWM
│   └── akita-shell/           # Binario GUI principal (`mado.exe`): WebView2, captura de bandeja, Tintero/llama, fondos
├── vendor/glazewm/            # Gestor de ventanas en mosaico oficial GlazeWM embebido
└── config.example.toml        # Plantilla de configuración documentada
```

---

## Compilación y ejecución

**Requisitos:** Windows 11, toolchain de Rust (MSVC) y Microsoft Edge WebView2 Runtime (preinstalado en Windows 11).

```powershell
# Compilar binario release (target\release\mado.exe)
cargo build --release -p akita-shell

# Iniciar (se recomienda como administrador para que GlazeWM embebido pueda gestionar apps elevadas como el Administrador de tareas)
Start-Process ".\target\release\mado.exe" -Verb RunAs
```

### Pruebas y linting

```powershell
cargo test -p akita-core -p akita-search -p akita-win32 -p akita-shell
cargo clippy --no-deps -p akita-shell --all-targets -- -D warnings
```

---

## Licencia

MIT
