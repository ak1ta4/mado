#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Akita Shell main binary entrypoint.

mod app;
mod home_client;
mod icon_extract;
mod keyboard_battery;
mod local_ai_manager;
mod smooth_app;
mod tray_capture;
mod wallpaper_rotator;

use std::fs::OpenOptions;
use std::path::PathBuf;
use std::process::ExitCode;

use akita_ai_runtime::local_controller::LocalAiController;
use akita_audio::AudioManager;
use akita_core::config::AkitaConfig;
use akita_core::theme::{ThemeManager, extract_adaptive_palette};
use akita_search::SearchIndex;
use akita_win32::wallpaper::sample_wallpaper_rgb;
use akita_win32::{GlazeWmClient, SystemStatsSampler};
use akita_wm_layout::import_glazewm_yaml;
use serde_json::json;
use tracing_subscriber::EnvFilter;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

fn main() -> ExitCode {
    // Enable Per-Monitor V2 DPI awareness BEFORE creating any window or WebView2
    // so text and UI render at crisp native resolution (zero blurry bitmap scaling).
    // SAFETY: `SetProcessDpiAwarenessContext` is safe to call once at process startup.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--switch-delay") {
        std::thread::sleep(std::time::Duration::from_millis(450));
    }

    if args.iter().any(|a| a == "--version") {
        println!("mado {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    if args.iter().any(|a| a == "--check-config") {
        return run_check_config();
    }

    if args.iter().any(|a| a == "--restore") {
        akita_win32::restore_all_taskbars();
        println!("Windows taskbars restored.");
        return ExitCode::SUCCESS;
    }

    if args.iter().any(|a| a == "--smoke-test") {
        return run_smoke_test();
    }

    init_logging();

    let config = match AkitaConfig::load_or_default() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("failed to load akita-shell config: {err}");
            return ExitCode::FAILURE;
        }
    };

    let cli_theme = args
        .windows(2)
        .find_map(|w| (w[0] == "--theme").then(|| w[1].to_ascii_lowercase()))
        .or_else(|| {
            args.iter()
                .find_map(|a| a.strip_prefix("--theme=").map(str::to_ascii_lowercase))
        });
    let use_notch = args.iter().any(|a| a == "--classic")
        || match cli_theme.as_deref() {
            Some("notch" | "classic") => true,
            Some("islands" | "smooth") => false,
            _ => config.layout_theme.eq_ignore_ascii_case("notch"),
        };
    let try_mode = args.iter().any(|a| a == "--try");

    let run_result = if use_notch {
        app::run(config)
    } else {
        smooth_app::run(config, try_mode)
    };

    if let Err(err) = run_result {
        eprintln!("akita-shell runtime error: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn init_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log_path = std::env::temp_dir().join("mado.log");

    if let Ok(file) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(file)
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .try_init();
    }
}

fn run_check_config() -> ExitCode {
    let config = match AkitaConfig::load_or_default() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("config error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let path = AkitaConfig::default_path()
        .map_or_else(|_| "<unknown>".to_owned(), |p| p.display().to_string());
    let model_names: Vec<&str> = config
        .local_ai
        .models
        .iter()
        .map(|m| m.name.as_str())
        .collect();

    println!("akita-shell config: {path}");
    println!("  theme:          {}", config.theme);
    println!("  autostart:      {}", config.autostart);
    println!(
        "  app_bar:        {} (height={}px)",
        config.app_bar, config.app_bar_height
    );
    println!(
        "  hotkeys:        launcher={}, soundswitch={}, theme_cycle={}",
        config.hotkeys.launcher, config.hotkeys.soundswitch, config.hotkeys.theme_cycle
    );
    println!("  local_ai:       {model_names:?}");
    println!("  wm.enabled:     {}", config.wm.enabled);
    if config.has_kairos() {
        println!("  reminders:      Kairos ({})", config.kairos_url);
    } else {
        println!("  reminders:      home_server fallback ({})", config.home_server);
    }

    ExitCode::SUCCESS
}

fn run_smoke_test() -> ExitCode {
    let config = match AkitaConfig::load_or_default() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("smoke-test config error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let mut theme_manager = ThemeManager::new(&config.theme);
    let wallpaper_samples = sample_wallpaper_rgb(256);
    let adaptive_palette = extract_adaptive_palette(&wallpaper_samples);
    theme_manager.register(adaptive_palette.clone());

    let audio_snapshot = AudioManager::new().snapshot_filtered(&config.audio.allowed_outputs);
    let filtered_device_names: Vec<&str> = audio_snapshot
        .devices
        .iter()
        .map(|d| d.name.as_str())
        .collect();

    let mut stats_sampler = SystemStatsSampler::new();
    let sys_stats = stats_sampler.sample();

    let search_index = SearchIndex::new();
    let calc_results = search_index.query("=18% of 240", 4);

    let mut local_ai = LocalAiController::new();
    let local_status = local_ai.refresh_status_passive();

    let glazewm_workspaces = GlazeWmClient::default().query_workspaces();

    let glazewm_yaml_summary = glazewm_config_path().and_then(|path| {
        if !path.exists() {
            return None;
        }
        let raw = std::fs::read_to_string(&path).ok()?;
        let imported = import_glazewm_yaml(&raw).ok()?;
        Some(json!({
            "path": path.display().to_string(),
            "workspaces": imported.workspaces.len(),
            "window_rules": imported.window_rules.len(),
            "keybindings": imported.keybindings.len(),
            "binding_modes": imported.binding_modes.len(),
            "inner_gap": imported.inner_gap,
        }))
    });

    let report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "config": {
            "theme": config.theme,
            "app_bar": config.app_bar,
            "app_bar_height": config.app_bar_height,
            "wm_enabled": config.wm.enabled,
            "local_ai_models": config.local_ai.models.len(),
        },
        "theme": {
            "active": theme_manager.active().name,
            "wallpaper_samples": wallpaper_samples.len(),
            "adaptive_accent": adaptive_palette.accent.to_hex(),
        },
        "audio": {
            "active_device": audio_snapshot.active_device_name,
            "master_volume_percent": audio_snapshot.master_volume_percent,
            "master_muted": audio_snapshot.master_muted,
            "allowed_outputs": config.audio.allowed_outputs,
            "render_devices": audio_snapshot.devices.len(),
            "render_device_names": filtered_device_names,
            "sessions": audio_snapshot.sessions.len(),
        },
        "system": {
            "cpu_percent": sys_stats.cpu_percent,
            "ram_used_gb": sys_stats.ram_used_gb,
            "ram_total_gb": sys_stats.ram_total_gb,
        },
        "search": {
            "builtin_entries": search_index.entries().len(),
            "calc_query": "=18% of 240",
            "calc_top_result": calc_results.first().map(|r| r.title.as_str()),
        },
        "local_ai": {
            "passive_status": format!("{local_status:?}"),
        },
        "glazewm": {
            "live_workspaces": glazewm_workspaces.len(),
            "imported_yaml": glazewm_yaml_summary,
        }
    });

    match serde_json::to_string_pretty(&report) {
        Ok(pretty) => println!("{pretty}"),
        Err(err) => {
            eprintln!("failed to serialize smoke-test report: {err}");
            return ExitCode::FAILURE;
        }
    }

    ExitCode::SUCCESS
}

fn glazewm_config_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|home| home.join(".glzr").join("glazewm").join("config.yaml"))
}
