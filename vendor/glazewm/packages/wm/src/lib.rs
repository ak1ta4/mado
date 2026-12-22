//! Embedded GlazeWM library entrypoint for `akita-shell`.
#![allow(clippy::all, clippy::pedantic)]

use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use wm_common::{
  ContainerDto, FloatingStateConfig, InvokeCommand, WindowState, WmEvent,
};
#[cfg(target_os = "windows")]
use wm_platform::NativeWindowWindowsExt;
use wm_platform::{
  DisplayListener, EventLoop, KeybindingListener, MouseEventKind,
  MouseListener, PlatformEvent, SingleInstance, WindowListener,
};

use crate::{
  commands::{general::platform_sync, window::update_window_state},
  events::handle_display_settings_changed,
  ipc_server::IpcServer,
  traits::{CommonGetters, WindowGetters},
  user_config::UserConfig,
  wm::WindowManager,
};

mod commands;
mod events;
mod ipc_server;
mod models;
mod pending_sync;
mod traits;
mod user_config;
mod wm;
mod wm_state;

#[derive(Debug, Clone, Copy)]
enum EmbeddedControl {
  SetGamingMode(bool),
  RefreshWorkArea { follow_up: bool },
  DelayedRedraw,
}

/// Handle to a running embedded GlazeWM instance inside `akita-shell`.
/// Dropping the handle triggers a clean shutdown and uncloaks all windows.
pub struct EmbeddedGlazeWm {
  shutdown_tx: Option<oneshot::Sender<()>>,
  control_tx: mpsc::UnboundedSender<EmbeddedControl>,
  thread_handle: Option<std::thread::JoinHandle<()>>,
}

impl EmbeddedGlazeWm {
  /// Spawns the real GlazeWM engine asynchronously on a dedicated background thread.
  ///
  /// Returns immediately (never blocks the caller's Win32 UI thread, preventing
  /// `SendMessageW` / `GetWindowTextW` deadlocks during window enumeration).
  /// Uses `~/.glzr/glazewm/config.yaml` (or `config_path` if provided),
  /// automatically ignoring `akita-shell` windows. If another GlazeWM instance
  /// is already running, the background thread exits cleanly without disturbing it.
  pub fn spawn(config_path: Option<PathBuf>) -> anyhow::Result<Self> {
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let (control_tx, control_rx) = mpsc::unbounded_channel::<EmbeddedControl>();
    let control_tx_inner = control_tx.clone();

    let thread_handle = std::thread::Builder::new()
      .name("glazewm-embedded".to_owned())
      .spawn(move || {
        // Brief yield so the host UI thread enters its Win32 message loop before
        // GlazeWM enumerates windows (avoids cross-thread SendMessageW stalls).
        std::thread::sleep(Duration::from_millis(120));

        let rt = match tokio::runtime::Runtime::new() {
          Ok(rt) => rt,
          Err(err) => {
            tracing::error!("Embedded GlazeWM tokio runtime error: {err}");
            return;
          }
        };

        let (event_loop, dispatcher) = match EventLoop::new() {
          Ok(pair) => pair,
          Err(err) => {
            tracing::error!("Embedded GlazeWM EventLoop error: {err}");
            return;
          }
        };

        let dispatcher_clone = dispatcher.clone();
        let task_handle = std::thread::spawn(move || {
          rt.block_on(async move {
            let res = run_embedded_wm(
              config_path,
              &dispatcher_clone,
              shutdown_rx,
              control_tx_inner,
              control_rx,
            )
            .await;

            if let Err(err) = &res {
              tracing::warn!("Embedded GlazeWM exited: {err}");
            }

            if let Err(err) = dispatcher_clone.stop_event_loop() {
              tracing::error!("Failed to stop GlazeWM event loop: {err}");
            }
          });
        });

        if let Err(err) = event_loop.run() {
          tracing::error!("GlazeWM event loop exited with error: {err}");
        }

        let _ = task_handle.join();
      })?;

    Ok(Self {
      shutdown_tx: Some(shutdown_tx),
      control_tx,
      thread_handle: Some(thread_handle),
    })
  }

  /// Toggles Gaming Mode (suspends automatic tiling & game-conflicting hotkeys
  /// while keeping floating windows functional and cleanly resyncing work area on exit).
  pub fn set_gaming_mode(&self, enabled: bool) {
    let _ = self.control_tx.send(EmbeddedControl::SetGamingMode(enabled));
  }

  /// Requests an immediate monitor work-area refresh and container redraw, plus
  /// short delayed follow-ups in case Windows commits `ABM_SETPOS` / `SPI_SETWORKAREA`
  /// asynchronously after the call.
  pub fn refresh_work_area(&self) {
    let _ = self
      .control_tx
      .send(EmbeddedControl::RefreshWorkArea { follow_up: true });
  }

  /// Requests a single immediate monitor work-area refresh and container redraw
  /// (used when responding to an OS `SPI_SETWORKAREA` broadcast).
  pub fn refresh_work_area_once(&self) {
    let _ = self
      .control_tx
      .send(EmbeddedControl::RefreshWorkArea { follow_up: false });
  }

  /// Requests a graceful shutdown and waits for GlazeWM to uncloak/restore windows.
  pub fn shutdown(&mut self) {
    if let Some(tx) = self.shutdown_tx.take() {
      let _ = tx.send(());
    }
    if let Some(handle) = self.thread_handle.take() {
      let _ = handle.join();
    }
  }
}

impl Drop for EmbeddedGlazeWm {
  fn drop(&mut self) {
    self.shutdown();
  }
}

#[allow(clippy::too_many_lines)]
async fn run_embedded_wm(
  config_path: Option<PathBuf>,
  dispatcher: &wm_platform::Dispatcher,
  mut shutdown_rx: oneshot::Receiver<()>,
  control_tx: mpsc::UnboundedSender<EmbeddedControl>,
  mut control_rx: mpsc::UnboundedReceiver<EmbeddedControl>,
) -> anyhow::Result<()> {
  let _single_instance = SingleInstance::new()
    .map_err(|err| anyhow::anyhow!("GlazeWM already running: {err}"))?;

  let mut config = UserConfig::new(config_path)?;
  let mut wm = WindowManager::new(&mut config, dispatcher.clone())?;
  let mut ipc_server = IpcServer::start().await?;

  let mut window_listener = WindowListener::new(dispatcher)?;
  let mut display_listener = DisplayListener::new(dispatcher)?;
  let mut mouse_listener = MouseListener::new(
    if config.value.general.focus_follows_cursor {
      &[MouseEventKind::Move, MouseEventKind::LeftButtonUp]
    } else {
      &[MouseEventKind::LeftButtonUp]
    },
    dispatcher,
  )?;
  let mut keybinding_listener = KeybindingListener::new(
    &config
      .active_keybinding_configs(&[], false)
      .flat_map(|kb| kb.bindings)
      .collect::<Vec<_>>(),
    dispatcher,
  )?;

  if let Err(err) = wm.process_commands(
    &config.value.general.startup_commands.clone(),
    None,
    &mut config,
  ) {
    tracing::error!("GlazeWM startup_commands error: {err:?}");
  }

  tracing::info!("Embedded GlazeWM engine active and managing windows.");

  let mut cleanup_interval = tokio::time::interval(Duration::from_secs(5));
  cleanup_interval
    .set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

  loop {
    let res = tokio::select! {
      _ = &mut shutdown_rx => {
        tracing::info!("Embedded GlazeWM received shutdown signal.");
        break;
      },
      Some(()) = wm.exit_rx.recv() => {
        tracing::info!("Embedded GlazeWM exiting through WM command.");
        break;
      },
      Some(event) = mouse_listener.next_event() => {
        wm.process_event(PlatformEvent::Mouse(event), &mut config)
      },
      Some(event) = window_listener.next_event() => {
        wm.process_event(PlatformEvent::Window(event), &mut config)
      },
      Some(()) = display_listener.next_event() => {
        wm.process_event(PlatformEvent::DisplaySettingsChanged, &mut config)
      },
      Some(event) = keybinding_listener.next_event() => {
        wm.process_event(PlatformEvent::Keybinding(event), &mut config)
      },
      _ = cleanup_interval.tick() => {
        if wm.state.is_paused {
          Ok(())
        } else {
          wm.state.cleanup_invalid_windows()
        }
      },
      Some((message, response_tx, disconnection_tx)) = ipc_server.message_rx.recv() => {
        if let Err(err) = ipc_server.process_message(
          message,
          &response_tx,
          &disconnection_tx,
          &mut wm,
          &mut config,
        ) {
          tracing::error!("GlazeWM IPC error: {err:?}");
        }
        Ok(())
      },
      Some(ctrl) = control_rx.recv() => {
        match ctrl {
          EmbeddedControl::SetGamingMode(enabled) => {
            tracing::info!("Embedded GlazeWM gaming mode -> {enabled}");
            wm.state.is_gaming_mode = enabled;
            wm.state.is_paused = false;

            let _ = mouse_listener.enable(!enabled);
            keybinding_listener.update(
              &config
                .active_keybinding_configs_for_mode(
                  &wm.state.binding_modes,
                  false,
                  enabled,
                )
                .flat_map(|kb| kb.bindings)
                .collect::<Vec<_>>(),
            );

            if enabled {
              wm.state.pending_sync.clear();
              // Keep existing floating windows usable & visible on top during Gaming Mode.
              for window in wm.state.windows() {
                if let WindowState::Floating(cfg) = window.state() {
                  if !cfg.shown_on_top {
                    wm.state.gaming_promoted_floating.insert(window.id());
                    window.set_state(WindowState::Floating(
                      FloatingStateConfig {
                        shown_on_top: true,
                        ..cfg
                      },
                    ));
                  }
                  wm.state.pending_sync.queue_container_to_redraw(window);
                }
              }
              if wm.state.pending_sync.has_changes() {
                let _ = platform_sync(&mut wm.state, &config);
              }
              Ok(())
            } else {
              let res = resync_after_gaming_mode(&mut wm, &mut config);
              // Follow-up sync in case Windows finished propagating ABM_SETPOS
              // / SPI_SETWORKAREA asynchronously a few milliseconds later.
              let tx = control_tx.clone();
              tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(180)).await;
                let _ = tx.send(EmbeddedControl::RefreshWorkArea {
                  follow_up: false,
                });
              });
              res
            }
          }
          EmbeddedControl::RefreshWorkArea { follow_up } => {
            if wm.state.is_gaming_mode || wm.state.is_paused {
              Ok(())
            } else {
              let res = refresh_work_area_and_sync(&mut wm, &config);
              if follow_up {
                // Explorer commits `ABM_SETPOS` / `ABM_REMOVE` -> `SPI_SETWORKAREA`
                // asynchronously; schedule short follow-up syncs so primary-monitor
                // windows always snap cleanly into the final `rcWork`.
                for delay_ms in [160u64, 360u64] {
                  let tx = control_tx.clone();
                  tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    let _ = tx.send(EmbeddedControl::RefreshWorkArea {
                      follow_up: false,
                    });
                  });
                }
              }
              res
            }
          }
          EmbeddedControl::DelayedRedraw => {
            if wm.state.is_gaming_mode || wm.state.is_paused {
              Ok(())
            } else {
              wm.state
                .pending_sync
                .queue_container_to_redraw(wm.state.root_container.clone());
              platform_sync(&mut wm.state, &config)
            }
          }
        }
      },
      Some(wm_event) = wm.event_rx.recv() => {
        if let WmEvent::PauseChanged { is_paused } = wm_event {
          let _ = mouse_listener.enable(!is_paused && !wm.state.is_gaming_mode);
        }

        // Windows 11 Task Manager (WinUI3) restores its saved geometry slightly
        // after initial creation; schedule a single clean redraw to snap it into place.
        if let WmEvent::WindowManaged {
          managed_window: ContainerDto::Window(ref win_dto),
        } = wm_event
        {
          if win_dto.process_name.eq_ignore_ascii_case("Taskmgr") {
            let tx = control_tx.clone();
            tokio::spawn(async move {
              tokio::time::sleep(Duration::from_millis(220)).await;
              let _ = tx.send(EmbeddedControl::DelayedRedraw);
            });
          }
        }

        if matches!(
          wm_event,
          WmEvent::UserConfigChanged { .. }
            | WmEvent::BindingModesChanged { .. }
            | WmEvent::PauseChanged { .. }
        ) {
          keybinding_listener.update(
            &config
              .active_keybinding_configs_for_mode(
                &wm.state.binding_modes,
                wm.state.is_paused,
                wm.state.is_gaming_mode,
              )
              .flat_map(|kb| kb.bindings)
              .collect::<Vec<_>>(),
          );

          mouse_listener.set_enabled_events(
            if config.value.general.focus_follows_cursor {
              &[MouseEventKind::Move, MouseEventKind::LeftButtonUp]
            } else {
              &[MouseEventKind::LeftButtonUp]
            },
          )?;
        }

        if let Err(err) = ipc_server.process_event(wm_event) {
          tracing::error!("GlazeWM event broadcast error: {err:?}");
        }
        Ok(())
      },
    };

    if let Err(err) = res {
      tracing::error!("Embedded GlazeWM loop error: {err:?}");
    }
  }

  tracing::info!("Embedded GlazeWM shutting down and restoring windows.");
  wm.cleanup(&mut config, &mut ipc_server);
  let _ = InvokeCommand::WmExit;
  Ok(())
}

fn refresh_work_area_and_sync(
  wm: &mut WindowManager,
  config: &UserConfig,
) -> anyhow::Result<()> {
  handle_display_settings_changed(&mut wm.state, config)?;
  for workspace in wm.state.workspaces() {
    wm.state.pending_sync.queue_workspace_to_reorder(workspace);
  }
  wm.state
    .pending_sync
    .queue_container_to_redraw(wm.state.root_container.clone());
  platform_sync(&mut wm.state, config)
}

fn resync_after_gaming_mode(
  wm: &mut WindowManager,
  config: &mut UserConfig,
) -> anyhow::Result<()> {
  // 1. Re-query Windows monitor working areas (so AppBar top reservation is exact).
  handle_display_settings_changed(&mut wm.state, config)?;

  // 2. Prune windows closed while Gaming Mode was active.
  wm.state.cleanup_invalid_windows()?;

  // 3. Refresh live native window state and clear any stale drags or bogus fullscreen flags.
  let promoted_ids: Vec<uuid::Uuid> =
    wm.state.gaming_promoted_floating.drain().collect();
  let default_shown_on_top = config
    .value
    .window_behavior
    .state_defaults
    .floating
    .shown_on_top;

  for window in wm.state.windows() {
    window.set_active_drag(None);

    let frame = window.native().frame().ok();
    let is_maximized = window.native().is_maximized().ok();
    let is_minimized = window.native().is_minimized().ok();
    #[cfg(target_os = "windows")]
    let shadow_borders = window.native().shadow_borders().ok();

    window.update_native_properties(|props| {
      if let Some(frame) = frame {
        props.frame = frame;
      }
      if let Some(is_max) = is_maximized {
        props.is_maximized = is_max;
      }
      if let Some(is_min) = is_minimized {
        props.is_minimized = is_min;
      }
      #[cfg(target_os = "windows")]
      if let Some(sb) = shadow_borders {
        if !props.is_maximized {
          props.shadow_borders = sb;
        }
      }
    });

    if promoted_ids.contains(&window.id()) {
      if let WindowState::Floating(cfg) = window.state() {
        window.set_state(WindowState::Floating(FloatingStateConfig {
          shown_on_top: default_shown_on_top,
          ..cfg
        }));
      }
    }

    if let WindowState::Fullscreen(_) = window.state() {
      let still_fullscreen = window
        .workspace()
        .and_then(|ws| window.should_fullscreen(&ws).ok())
        .unwrap_or(false)
        || window.native_properties().is_maximized;
      if !still_fullscreen {
        let next = window.toggled_state(window.state(), config);
        let _ = update_window_state(window, next, &mut wm.state, config);
      }
    }
  }

  // 4. Redraw entire container tree + effects + z-order inside the fresh working area.
  for workspace in wm.state.workspaces() {
    wm.state.pending_sync.queue_workspace_to_reorder(workspace);
  }
  wm.state
    .pending_sync
    .queue_container_to_redraw(wm.state.root_container.clone())
    .queue_all_effects_update();

  platform_sync(&mut wm.state, config)?;
  Ok(())
}
