//! Embedded GlazeWM library entrypoint for `akita-shell`.
#![allow(clippy::all, clippy::pedantic)]

use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::oneshot;
use wm_common::{InvokeCommand, WmEvent};
use wm_platform::{
  DisplayListener, EventLoop, KeybindingListener, MouseEventKind,
  MouseListener, PlatformEvent, SingleInstance, WindowListener,
};

use crate::{
  ipc_server::IpcServer, user_config::UserConfig, wm::WindowManager,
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

/// Handle to a running embedded GlazeWM instance inside `akita-shell`.
/// Dropping the handle triggers a clean shutdown and uncloaks all windows.
pub struct EmbeddedGlazeWm {
  shutdown_tx: Option<oneshot::Sender<()>>,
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
      thread_handle: Some(thread_handle),
    })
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
      Some(wm_event) = wm.event_rx.recv() => {
        if let WmEvent::PauseChanged { is_paused } = wm_event {
          let _ = mouse_listener.enable(!is_paused);
        }

        if matches!(
          wm_event,
          WmEvent::UserConfigChanged { .. }
            | WmEvent::BindingModesChanged { .. }
            | WmEvent::PauseChanged { .. }
        ) {
          keybinding_listener.update(
            &config
              .active_keybinding_configs(&wm.state.binding_modes, false)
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
