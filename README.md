# Mado (窓)

Shell de escritorio nativo para **Windows 11** escrito en **Rust** (*mado* = ventana en japonés) que unifica en un único binario ligero (`mado.exe`) sin ventana de consola:

- **Notch + Barra superior OLED (Gruvbox Material)** renderizada en WebView2 nativo (`wry`) con conciencia DPI Per-Monitor V2, reserva de área de trabajo (`AppBar`) y recorte de ventana `SetWindowRgn` click-through.
- **Tiling Window Manager oficial (GlazeWM embebido)** directamente desde su motor Rust en segundo plano, leyendo tu `%USERPROFILE%\.glzr\glazewm\config.yaml` (con excepciones automáticas para `mado` y `BlueStacks 5`).
- **SoundSwitch nativo (`CoreAudio` / `IPolicyConfig`)** con lista blanca de salidas de audio, toast OSD al conmutar y mezclador de volumen por aplicación (`IAudioSessionManager2`) con iconos reales.
- **Bandeja del sistema completa (`Shell_TrayWnd` proxy con filtro UIPI)** con iconos fijables en la barra superior (`barTrayPins`) y menú propio en la bandeja (abrir config, recargar config en caliente, reiniciar, salir sin interrumpir IA local).
- **Control de IA Local (`Tintero` y `llama-server`)** con arranque/parada, telemetría Prometheus/slots y VRAM en tiempo real (`nvidia-smi`), sin despertar modelos en reposo.
- **Buscador instantáneo (`Ctrl+Q`)** con iconos reales HiDPI e historial persistente (`Lo que más usas`), **panel de rendimiento en tiempo real (1 s)**, **menú rápido de energía arriba a la izquierda**, cuotas de Antigravity (`agy`), batería de ratón Razer / teclado Bluetooth y **rotación de fondos de pantalla por atajo**.

---

## Atajos configurables

Todos los atajos y rutas se configuran en **`%APPDATA%\mado\config.toml`** (se crea automáticamente al primer arranque y puedes abrirlo o recargarlo en caliente desde el icono de **Mado** en la bandeja; consulta [config.example.toml](config.example.toml)):

| Acción | Clave en `config.toml` | Por defecto |
| --- | --- | --- |
| Buscador rápido (apps, Steam, archivos) | `hotkeys.launcher` | `Ctrl+Q` |
| Panel de IA Local | `hotkeys.ask_ai` | `Alt+Q` |
| Conmutar salida de audio (SoundSwitch) | `hotkeys.soundswitch` | `Ctrl+Alt+Z` |
| Cambiar al siguiente fondo de pantalla | `hotkeys.next_wallpaper` | `Ctrl+Alt+W` |
| Ciclar tema visual | `hotkeys.theme_cycle` | `Ctrl+Alt+T` |

### Rotación de fondos de pantalla

Puedes cambiar la carpeta de fondos directamente desde **`秋田` / menú superior → `Carpeta de fondos`** (abre el selector nativo de Windows) o editando `[wallpaper]` en `%APPDATA%\mado\config.toml`:

```toml
[wallpaper]
folder = 'D:\OneDrive\Pictures\Wallpapers\Themes'
recursive = true
```

---

## Compilación e instalación

Requisitos: **Windows 11**, **Rust toolchain (MSVC)** y **Microsoft Edge WebView2 Runtime** (preinstalado en Windows 11).

```powershell
# Compilar en release
cargo build --release -p akita-shell

# Ejecutar en segundo plano (recomendado elevado para que GlazeWM gestione apps admin)
Start-Process ".\target\release\mado.exe" -Verb RunAs
```

### Tests y comprobación de calidad

```powershell
cargo test -p akita-core -p akita-win32 -p akita-shell
cargo clippy --no-deps -p akita-shell --all-targets -- -D warnings
```

---

## Licencia

MIT
