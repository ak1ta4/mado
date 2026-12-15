# Akita Shell (秋田)

Shell de escritorio nativo para **Windows 11** escrito en **Rust** que unifica en un único binario ligero sin ventana de consola:

- **Notch + Barra superior OLED (Gruvbox Material)** renderizada en WebView2 nativo (`wry`) con conciencia DPI Per-Monitor V2, reserva de área de trabajo (`AppBar`) y recorte de ventana `SetWindowRgn` click-through.
- **Tiling Window Manager oficial (GlazeWM embebido)** directamente desde su motor Rust en segundo plano, leyendo tu `%USERPROFILE%\.glzr\glazewm\config.yaml` sin procesos externos.
- **SoundSwitch nativo (`CoreAudio` / `IPolicyConfig`)** con lista blanca de salidas de audio, toast OSD al conmutar y mezclador de volumen por aplicación (`IAudioSessionManager2`) con iconos reales.
- **Bandeja del sistema completa (`Shell_TrayWnd` proxy con filtro UIPI)** con soporte para fijar iconos en la barra superior (`barTrayPins`).
- **Control de IA Local (`Tintero` y `llama-server`)** con arranque/parada, telemetría Prometheus/slots y VRAM en tiempo real (`nvidia-smi`), sin despertar modelos en reposo.
- **Cuotas de Gemini (Antigravity `agy`)**, batería de ratón Razer Synapse, batería de teclado Bluetooth (`SetupAPI`), integración con `home-dashboard` (`CPU/RAM/GPU/Red` + tareas/recordatorios) y **rotación de fondos de pantalla por atajo**.

---

## Atajos configurables

Todos los atajos se configuran en **`%APPDATA%\akita-shell\config.toml`** (se genera automáticamente al primer arranque; consulta [config.example.toml](config.example.toml)):

| Acción | Clave en `config.toml` | Por defecto |
| --- | --- | --- |
| Buscador rápido (apps, Steam, archivos) | `hotkeys.launcher` | `Ctrl+Q` |
| Panel de IA Local | `hotkeys.ask_ai` | `Alt+Q` |
| Conmutar salida de audio (SoundSwitch) | `hotkeys.soundswitch` | `Ctrl+Alt+Z` |
| Cambiar al siguiente fondo de pantalla | `hotkeys.next_wallpaper` | `Ctrl+Alt+W` |
| Ciclar tema visual | `hotkeys.theme_cycle` | `Ctrl+Alt+T` |

### Rotación de fondos de pantalla

Edita la sección `[wallpaper]` en `%APPDATA%\akita-shell\config.toml` para elegir la carpeta con tus fondos (`.jpg`, `.jpeg`, `.png`, `.bmp`, `.webp`):

```toml
[wallpaper]
folder = 'D:\OneDrive\Pictures\Wallpapers\Themes'
recursive = true
```

Al pulsar `Ctrl+Alt+W` (o el atajo que elijas en `hotkeys.next_wallpaper`), `akita-shell` rota al siguiente fondo de la carpeta usando `SystemParametersInfoW` y muestra un toast OSD con el nombre del fondo aplicado.

---

## Arquitectura del workspace

```text
akita-shell/
├── crates/
│   ├── akita-core/        # Configuración TOML, temas y estado compartido
│   ├── akita-audio/       # CoreAudio COM: IPolicyConfig (SoundSwitch) y mezclador por app
│   ├── akita-ai-core/     # Parsers puros de cuotas (Antigravity/Claude/Codex) y métricas
│   ├── akita-ai-runtime/  # Colector de cuotas y monitor pasivo de puertos TCP
│   ├── akita-search/      # Índice difuso (Menú Inicio, Steam) y calculadora
│   ├── akita-win32/       # AppBar, hotkeys globales, GSMTC, fullscreen y utilidades Win32
│   ├── akita-wm-layout/   # Importador de reglas/atajos GlazeWM YAML
│   └── akita-shell/       # Binario GUI principal (WebView2, tray UIPI, Tintero/llama, wallpapers)
├── vendor/glazewm/        # Motor oficial GlazeWM embebido (sin dependencia externa)
└── config.example.toml    # Plantilla documentada de configuración
```

---

## Compilación e instalación

Requisitos: **Windows 11**, **Rust toolchain (MSVC)** y **Microsoft Edge WebView2 Runtime** (preinstalado en Windows 11).

```powershell
# Clonar y compilar en release
cargo build --release -p akita-shell

# Ejecutar en segundo plano (recomendado elevado para que GlazeWM gestione apps admin como el Administrador de tareas)
Start-Process ".\target\release\akita-shell.exe" -Verb RunAs
```

### Tests y comprobación de calidad

```powershell
cargo test -p akita-core -p akita-shell
cargo clippy --no-deps -p akita-shell --all-targets -- -D warnings
```

---

## Licencia

MIT
