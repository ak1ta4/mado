//! Tiling window manager runtime integrating `akita-wm-layout` with Win32 events and DWM.

use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use akita_core::state::WorkspaceInfo;
use akita_core::theme::{Color, ThemePalette};
use akita_wm_layout::{
    Direction, HideMethod, ImportedWmConfig, LayoutEngine, MonitorId, RuleAction, WindowId,
    WindowMode, WindowRule, WmAction, evaluate_rules,
};
use thiserror::Error;
use tracing::{debug, warn};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, IsWindow,
    OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::win32_ops::{
    apply_layout_atomic, close_window, enumerate_manageable_windows, enumerate_monitors,
    focus_window_reliable, get_window_meta, get_window_monitor_index, get_window_rect,
    hwnd_from_id, id_from_hwnd, is_manageable_window, is_window_minimized,
    jump_cursor_to_rect_center, maximize_window, minimize_window, restore_window,
    set_window_border_color, set_window_cloaked,
};

/// `WinEvent` categories handled by [`TilingWmRuntime`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinEventKind {
    ObjectShow,
    ObjectDestroy,
    SystemForeground,
    MinimizeStart,
    MinimizeEnd,
    MoveSizeEnd,
}

/// Queued `WinEvent` notification from `SetWinEventHook`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinEvent {
    pub kind: WinEventKind,
    pub window: WindowId,
}

/// Commands dispatched to [`TilingWmRuntime`].
#[derive(Debug, Clone, PartialEq)]
pub enum WmCommand {
    FocusDirection(Direction),
    SwapDirection(Direction),
    ResizeFocused {
        direction: Direction,
        delta_percent: f32,
    },
    ToggleFloating,
    ToggleSplitAxis,
    SwitchWorkspace(String),
    MoveFocusedToWorkspace(String),
    SetReservedTopBarHeight(i32),
    Sync,
}

/// Outcome returned by [`TilingWmRuntime::execute_action`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WmActionOutcome {
    Handled,
    Ignored,
    ShellExec(String),
    ReloadConfig,
    Exit,
    ModeChanged(Option<String>),
    PausedChanged(bool),
}

/// Errors returned by [`TilingWmRuntime`] lifecycle operations.
#[derive(Debug, Error)]
pub enum WmRuntimeError {
    #[error("failed to register Win32 SetWinEventHook")]
    HookRegistrationFailed,
}

static EVENT_SENDER: OnceLock<Mutex<Option<Sender<WinEvent>>>> = OnceLock::new();

fn event_sender_slot() -> &'static Mutex<Option<Sender<WinEvent>>> {
    EVENT_SENDER.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF.cast_signed() || hwnd.0.is_null() {
        return;
    }

    let kind = match event {
        EVENT_OBJECT_SHOW => WinEventKind::ObjectShow,
        EVENT_OBJECT_DESTROY => WinEventKind::ObjectDestroy,
        EVENT_SYSTEM_FOREGROUND => WinEventKind::SystemForeground,
        EVENT_SYSTEM_MINIMIZESTART => WinEventKind::MinimizeStart,
        EVENT_SYSTEM_MINIMIZEEND => WinEventKind::MinimizeEnd,
        EVENT_SYSTEM_MOVESIZEEND => WinEventKind::MoveSizeEnd,
        _ => return,
    };

    if let Ok(guard) = event_sender_slot().lock()
        && let Some(tx) = guard.as_ref()
    {
        let _ = tx.send(WinEvent {
            kind,
            window: id_from_hwnd(hwnd),
        });
    }
}

/// Live Win32 tiling window manager runtime.
pub struct TilingWmRuntime {
    engine: LayoutEngine,
    rules: Vec<WindowRule>,
    hide_method: HideMethod,
    focused_border_color: u32,
    inactive_border_color: u32,
    cloaked_windows: HashSet<WindowId>,
    ignored_windows: HashSet<WindowId>,
    passthrough_windows: HashSet<WindowId>,
    hooks: Vec<isize>,
    event_rx: Option<Receiver<WinEvent>>,
    running: bool,
    active_binding_mode: Option<String>,
    paused: bool,
}

impl Drop for TilingWmRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}

impl TilingWmRuntime {
    /// Creates a new [`TilingWmRuntime`] with the given layout engine and window rules.
    pub fn new(engine: LayoutEngine, rules: Vec<WindowRule>) -> Self {
        let default_palette = ThemePalette::oriel();
        Self {
            engine,
            rules,
            hide_method: HideMethod::Cloak,
            focused_border_color: default_palette.accent.to_colorref(),
            inactive_border_color: default_palette.border.to_colorref(),
            cloaked_windows: HashSet::new(),
            ignored_windows: HashSet::new(),
            passthrough_windows: HashSet::new(),
            hooks: Vec::new(),
            event_rx: None,
            running: false,
            active_binding_mode: None,
            paused: false,
        }
    }

    /// Constructs a [`TilingWmRuntime`] from an imported `GlazeWM` configuration and theme palette.
    pub fn from_imported_config(cfg: &ImportedWmConfig, palette: &ThemePalette) -> Self {
        let mut engine = LayoutEngine::new();
        engine.set_gaps(cfg.inner_gap, cfg.outer_gap, cfg.scale_with_dpi);

        let bindings: Vec<(String, Option<usize>)> = cfg
            .workspaces
            .iter()
            .map(|w| (w.name.clone(), w.bind_to_monitor))
            .collect();
        if !bindings.is_empty() {
            engine.configure_workspaces(&bindings);
        }

        let focused_colorref = cfg
            .focused_border_color
            .as_deref()
            .and_then(|hex| Color::from_hex(hex).ok())
            .unwrap_or(palette.accent)
            .to_colorref();

        let inactive_colorref = cfg
            .other_border_color
            .as_deref()
            .and_then(|hex| Color::from_hex(hex).ok())
            .unwrap_or(palette.border)
            .to_colorref();

        let mut runtime = Self::new(engine, cfg.window_rules.clone());
        runtime.hide_method = cfg.hide_method;
        runtime.focused_border_color = focused_colorref;
        runtime.inactive_border_color = inactive_colorref;
        runtime
    }

    /// Returns a reference to the underlying [`LayoutEngine`].
    pub const fn engine(&self) -> &LayoutEngine {
        &self.engine
    }

    /// Returns a mutable reference to the underlying [`LayoutEngine`].
    pub const fn engine_mut(&mut self) -> &mut LayoutEngine {
        &mut self.engine
    }

    /// Returns `true` if the runtime is currently active.
    pub const fn is_running(&self) -> bool {
        self.running
    }

    /// Returns the name of the currently active binding mode (e.g. `"resize"` or `"passthrough"`),
    /// if any.
    pub fn active_binding_mode(&self) -> Option<&str> {
        self.active_binding_mode.as_deref()
    }

    /// Returns `true` if window management and non-pause keybindings are currently paused.
    pub const fn is_paused(&self) -> bool {
        self.paused
    }

    /// Returns the currently configured `(focused, inactive)` `COLORREF` border colors.
    pub const fn border_colors(&self) -> (u32, u32) {
        (self.focused_border_color, self.inactive_border_color)
    }

    /// Starts the WM runtime, synchronizes monitors/windows, and installs `SetWinEventHook`
    /// listeners.
    pub fn start(&mut self) -> Result<(), WmRuntimeError> {
        if self.running {
            return Ok(());
        }

        let (tx, rx) = mpsc::channel();
        if let Ok(mut guard) = event_sender_slot().lock() {
            *guard = Some(tx);
        }
        self.event_rx = Some(rx);

        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        // SAFETY: `win_event_proc` is a valid `WINEVENTPROC` function pointer and `flags` uses
        // `WINEVENT_OUTOFCONTEXT`.
        let sys_hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_MINIMIZEEND,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            )
        };
        if sys_hook.0.is_null() {
            self.cleanup_hooks();
            return Err(WmRuntimeError::HookRegistrationFailed);
        }
        self.hooks.push(sys_hook.0 as isize);

        // SAFETY: Same preconditions as `sys_hook`.
        let obj_hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_DESTROY,
                EVENT_OBJECT_SHOW,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            )
        };
        if obj_hook.0.is_null() {
            self.cleanup_hooks();
            return Err(WmRuntimeError::HookRegistrationFailed);
        }
        self.hooks.push(obj_hook.0 as isize);

        self.running = true;
        self.sync_monitors_and_windows();
        Ok(())
    }

    /// Stops the WM runtime, unhooks `WinEvent` listeners, and uncloaks all cloaked windows so no
    /// user window is ever left hidden.
    pub fn stop(&mut self) {
        self.cleanup_hooks();

        let to_uncloak: Vec<WindowId> = self.cloaked_windows.drain().collect();
        for win in to_uncloak {
            let hwnd = hwnd_from_id(win);
            // SAFETY: `IsWindow` safely validates any HWND before DWM uncloaking.
            if unsafe { IsWindow(hwnd) }.as_bool()
                && let Err(err) = set_window_cloaked(hwnd, false)
            {
                warn!(window = win.0, error = %err, "failed to uncloak window during WM stop");
            }
        }

        if let Ok(mut guard) = event_sender_slot().lock() {
            *guard = None;
        }
        self.event_rx = None;
        self.running = false;
    }

    /// Drains any pending `WinEvent` notifications from the hook channel and updates state/layout.
    pub fn poll_events(&mut self) -> usize {
        let mut events = Vec::new();
        if let Some(rx) = &self.event_rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        let count = events.len();
        for ev in events {
            self.process_win_event(ev.kind, ev.window);
        }
        count
    }

    /// Processes a single `WinEvent` notification.
    pub fn process_win_event(&mut self, kind: WinEventKind, window: WindowId) {
        match kind {
            WinEventKind::ObjectShow => {
                if !self.engine.all_windows().contains(&window)
                    && !self.ignored_windows.contains(&window)
                    && is_manageable_window(hwnd_from_id(window))
                {
                    self.try_manage_window(window);
                    self.apply_visibility_and_layout();
                }
            }
            WinEventKind::ObjectDestroy => {
                self.ignored_windows.remove(&window);
                self.passthrough_windows.remove(&window);
                self.cloaked_windows.remove(&window);
                if self.engine.remove_window(window) {
                    self.apply_visibility_and_layout();
                }
            }
            WinEventKind::SystemForeground => {
                if self.engine.set_focused_window(window) {
                    self.apply_border_colors();
                }
            }
            WinEventKind::MinimizeStart => {
                if self.engine.set_window_mode(window, WindowMode::Minimized) {
                    self.apply_visibility_and_layout();
                }
            }
            WinEventKind::MinimizeEnd => {
                if self.engine.set_window_mode(window, WindowMode::Tiling) {
                    self.apply_visibility_and_layout();
                }
            }
            WinEventKind::MoveSizeEnd => {
                if self.engine.window_mode(window) == Some(WindowMode::Floating)
                    && let Some(rect) = get_window_rect(hwnd_from_id(window))
                {
                    self.engine
                        .set_floating_size(window, rect.width, rect.height);
                    let mon_idx =
                        get_window_monitor_index(hwnd_from_id(window), self.engine.monitors());
                    if let Some(mon) = self.engine.monitors().get(mon_idx).copied() {
                        let already_on_mon = self
                            .engine
                            .active_workspace(mon.id)
                            .is_some_and(|ws| ws.contains(window));
                        if !already_on_mon
                            && let Some(target_ws) = self
                                .engine
                                .active_workspace(mon.id)
                                .map(|ws| ws.name.clone())
                        {
                            self.engine.remove_window(window);
                            self.engine
                                .set_floating_size(window, rect.width, rect.height);
                            self.engine.insert_window_on_workspace(
                                window,
                                &target_ws,
                                WindowMode::Floating,
                            );
                            self.engine.set_focused_monitor(mon.id);
                        }
                    }
                }
            }
        }
    }

    /// Updates DWM border colors for focused and inactive windows and applies them immediately.
    pub fn apply_theme_borders(&mut self, focused_colorref: u32, inactive_colorref: u32) {
        self.focused_border_color = focused_colorref;
        self.inactive_border_color = inactive_colorref;
        self.apply_border_colors();
    }

    /// Updates DWM border colors from a [`ThemePalette`] (`accent` + `border`).
    pub fn apply_theme_palette(&mut self, palette: &ThemePalette) {
        self.apply_theme_borders(palette.accent.to_colorref(), palette.border.to_colorref());
    }

    /// Handles a [`WmCommand`] and updates Win32 window placements/visibility accordingly.
    pub fn handle_command(&mut self, cmd: WmCommand) -> bool {
        let changed = match cmd {
            WmCommand::FocusDirection(dir) => {
                let prev_monitor = self.engine.focused_monitor();
                let target = self.engine.focus_direction(dir);
                if let Some(win) = target {
                    let _ = focus_window_reliable(hwnd_from_id(win));
                }
                if self.engine.focused_monitor() != prev_monitor {
                    self.jump_cursor_to_focused(target);
                }
                target.is_some() || self.engine.focused_monitor() != prev_monitor
            }
            WmCommand::SwapDirection(dir) => self.engine.move_direction(dir),
            WmCommand::ResizeFocused {
                direction,
                delta_percent,
            } => self.engine.resize_focused(direction, delta_percent),
            WmCommand::ToggleFloating => {
                if let Some(focused) = self.engine.focused_window() {
                    self.engine.toggle_floating(focused).is_some()
                } else {
                    false
                }
            }
            WmCommand::ToggleSplitAxis => self.engine.toggle_split_axis(),
            WmCommand::SwitchWorkspace(name) => self.engine.switch_workspace(&name),
            WmCommand::MoveFocusedToWorkspace(name) => self.engine.move_focused_to_workspace(&name),
            WmCommand::SetReservedTopBarHeight(height) => {
                self.engine.set_reserved_top_bar_height(height);
                true
            }
            WmCommand::Sync => {
                self.sync_monitors_and_windows();
                return true;
            }
        };

        if changed {
            self.apply_visibility_and_layout();
        }
        changed
    }

    /// Executes a `GlazeWM`-compatible [`WmAction`] against the runtime.
    pub fn execute_action(&mut self, action: &WmAction) -> WmActionOutcome {
        if let WmAction::TogglePause = action {
            self.paused = !self.paused;
            return WmActionOutcome::PausedChanged(self.paused);
        }

        if self.paused {
            return WmActionOutcome::Ignored;
        }

        match action {
            WmAction::TogglePause => unreachable!(),
            WmAction::EnableBindingMode(name) => {
                self.active_binding_mode = Some(name.clone());
                WmActionOutcome::ModeChanged(self.active_binding_mode.clone())
            }
            WmAction::DisableBindingMode(name) => {
                if self.active_binding_mode.as_deref() == Some(name.as_str()) {
                    self.active_binding_mode = None;
                    WmActionOutcome::ModeChanged(None)
                } else {
                    WmActionOutcome::Handled
                }
            }
            WmAction::FocusDirection(dir) => {
                let prev_monitor = self.engine.focused_monitor();
                let target = self.engine.focus_direction(*dir);
                if let Some(win) = target {
                    let _ = focus_window_reliable(hwnd_from_id(win));
                    self.apply_border_colors();
                }
                if self.engine.focused_monitor() != prev_monitor {
                    self.jump_cursor_to_focused(target);
                }
                WmActionOutcome::Handled
            }
            WmAction::MoveDirection(dir) => {
                let prev_monitor = self.engine.focused_monitor();
                if self.engine.move_direction(*dir) {
                    self.apply_visibility_and_layout();
                    let focused = self.engine.focused_window();
                    if let Some(win) = focused {
                        let _ = focus_window_reliable(hwnd_from_id(win));
                    }
                    if self.engine.focused_monitor() != prev_monitor {
                        self.jump_cursor_to_focused(focused);
                    }
                }
                WmActionOutcome::Handled
            }
            WmAction::MoveToWorkspace(name) => {
                let prev_monitor = self.engine.focused_monitor();
                if self.engine.move_focused_to_workspace(name) {
                    self.apply_visibility_and_layout();
                    let focused = self.engine.focused_window();
                    if let Some(win) = focused {
                        let _ = focus_window_reliable(hwnd_from_id(win));
                    }
                    if self.engine.focused_monitor() != prev_monitor {
                        self.jump_cursor_to_focused(focused);
                    }
                }
                WmActionOutcome::Handled
            }
            WmAction::FocusWorkspace(name) => {
                let prev_monitor = self.engine.focused_monitor();
                if self.engine.switch_workspace(name) {
                    self.apply_visibility_and_layout();
                    let focused = self.engine.focused_window();
                    if let Some(win) = focused {
                        let _ = focus_window_reliable(hwnd_from_id(win));
                    }
                    if self.engine.focused_monitor() != prev_monitor {
                        self.jump_cursor_to_focused(focused);
                    }
                }
                WmActionOutcome::Handled
            }
            WmAction::ResizeWidth(delta_percent) => {
                if self
                    .engine
                    .resize_focused(Direction::Right, *delta_percent / 100.0)
                {
                    self.apply_visibility_and_layout();
                }
                WmActionOutcome::Handled
            }
            WmAction::ResizeHeight(delta_percent) => {
                if self
                    .engine
                    .resize_focused(Direction::Down, *delta_percent / 100.0)
                {
                    self.apply_visibility_and_layout();
                }
                WmActionOutcome::Handled
            }
            WmAction::ToggleTilingDirection => {
                if self.engine.toggle_split_axis() {
                    self.apply_visibility_and_layout();
                }
                WmActionOutcome::Handled
            }
            WmAction::CycleFocus => {
                self.cycle_focus_on_active_workspace();
                WmActionOutcome::Handled
            }
            WmAction::ToggleFloatingCentered => {
                if let Some(focused) = self.engine.focused_window()
                    && self.engine.toggle_floating(focused).is_some()
                {
                    self.apply_visibility_and_layout();
                }
                WmActionOutcome::Handled
            }
            WmAction::ToggleTiling => {
                if let Some(focused) = self.engine.focused_window() {
                    match self.engine.window_mode(focused) {
                        Some(WindowMode::Floating) => {
                            if self.engine.toggle_floating(focused).is_some() {
                                self.apply_visibility_and_layout();
                            }
                        }
                        Some(WindowMode::Fullscreen | WindowMode::Minimized) => {
                            let _ = restore_window(hwnd_from_id(focused));
                            if self.engine.set_window_mode(focused, WindowMode::Tiling) {
                                self.apply_visibility_and_layout();
                            }
                        }
                        Some(WindowMode::Tiling) | None => {}
                    }
                }
                WmActionOutcome::Handled
            }
            WmAction::ToggleFullscreen => {
                if let Some(focused) = self.engine.focused_window() {
                    let hwnd = hwnd_from_id(focused);
                    if self.engine.window_mode(focused) == Some(WindowMode::Fullscreen) {
                        let _ = restore_window(hwnd);
                        self.engine.set_window_mode(focused, WindowMode::Tiling);
                    } else {
                        let _ = maximize_window(hwnd);
                        self.engine.set_window_mode(focused, WindowMode::Fullscreen);
                    }
                    self.apply_visibility_and_layout();
                }
                WmActionOutcome::Handled
            }
            WmAction::ToggleMinimized => {
                if let Some(focused) = self.engine.focused_window() {
                    let hwnd = hwnd_from_id(focused);
                    let currently_min = self.engine.window_mode(focused)
                        == Some(WindowMode::Minimized)
                        || is_window_minimized(hwnd);
                    if currently_min {
                        let _ = restore_window(hwnd);
                        self.engine.set_window_mode(focused, WindowMode::Tiling);
                    } else {
                        let _ = minimize_window(hwnd);
                        self.engine.set_window_mode(focused, WindowMode::Minimized);
                    }
                    self.apply_visibility_and_layout();
                }
                WmActionOutcome::Handled
            }
            WmAction::CloseFocused => {
                if let Some(focused) = self.engine.focused_window() {
                    let _ = close_window(hwnd_from_id(focused));
                }
                WmActionOutcome::Handled
            }
            WmAction::WmExit => WmActionOutcome::Exit,
            WmAction::WmReloadConfig => WmActionOutcome::ReloadConfig,
            WmAction::WmRedraw => {
                self.apply_visibility_and_layout();
                WmActionOutcome::Handled
            }
            WmAction::ShellExec(cmd) => WmActionOutcome::ShellExec(cmd.clone()),
        }
    }

    fn cycle_focus_on_active_workspace(&mut self) {
        let Some(ws) = self.engine.active_workspace(self.engine.focused_monitor()) else {
            return;
        };
        let windows = ws.all_windows();
        if windows.is_empty() {
            return;
        }
        let next = match ws
            .focused
            .and_then(|f| windows.iter().position(|&w| w == f))
        {
            Some(idx) => windows[(idx + 1) % windows.len()],
            None => windows[0],
        };
        if self.engine.set_focused_window(next) {
            let _ = focus_window_reliable(hwnd_from_id(next));
            self.apply_border_colors();
        }
    }

    fn jump_cursor_to_focused(&self, focused: Option<WindowId>) {
        if let Some(rect) = focused
            .and_then(|w| self.engine.window_rect_on_active_monitor(w))
            .or_else(|| self.engine.monitor_center(self.engine.focused_monitor()))
        {
            jump_cursor_to_rect_center(rect);
        }
    }

    /// Enumerates monitors and manageable windows, reconciles the layout tree, and applies layout.
    pub fn sync_monitors_and_windows(&mut self) {
        let monitors = enumerate_monitors();
        if !monitors.is_empty() {
            self.engine.set_monitors(monitors);
        }

        // Prune dead windows that are no longer valid HWNDs.
        let tracked = self.engine.all_windows();
        for win in tracked {
            let hwnd = hwnd_from_id(win);
            // SAFETY: `IsWindow` safely validates any HWND value.
            if !unsafe { IsWindow(hwnd) }.as_bool() {
                self.engine.remove_window(win);
                self.cloaked_windows.remove(&win);
                self.passthrough_windows.remove(&win);
            }
        }

        // Discover new manageable windows.
        for win in enumerate_manageable_windows() {
            if !self.engine.all_windows().contains(&win) && !self.ignored_windows.contains(&win) {
                self.try_manage_window(win);
            }
        }

        self.apply_visibility_and_layout();
    }

    /// Returns workspace snapshots for UI consumption.
    pub fn workspace_snapshots(&self) -> Vec<WorkspaceInfo> {
        self.engine.workspace_snapshots()
    }

    fn try_manage_window(&mut self, win: WindowId) {
        let hwnd = hwnd_from_id(win);
        let meta = get_window_meta(hwnd);
        let actions = evaluate_rules(&self.rules, &meta);

        let mut ignore = false;
        let mut mode = if is_window_minimized(hwnd) {
            WindowMode::Minimized
        } else {
            WindowMode::Tiling
        };

        for action in actions {
            match action {
                RuleAction::Ignore => ignore = true,
                RuleAction::SetFloating => {
                    if mode != WindowMode::Minimized {
                        mode = WindowMode::Floating;
                    }
                }
                RuleAction::SetTiling => {
                    if mode != WindowMode::Minimized {
                        mode = WindowMode::Tiling;
                    }
                }
                RuleAction::EnablePassthrough => {
                    self.passthrough_windows.insert(win);
                }
                RuleAction::DisablePassthrough => {
                    self.passthrough_windows.remove(&win);
                }
            }
        }

        if ignore {
            self.ignored_windows.insert(win);
            debug!(process = %meta.process, title = %meta.title, "ignoring window per rule");
            return;
        }

        if let Some(rect) = get_window_rect(hwnd)
            && rect.width >= 64
            && rect.height >= 64
        {
            self.engine.set_floating_size(win, rect.width, rect.height);
        }

        let mon_idx = get_window_monitor_index(hwnd, self.engine.monitors());
        let mon_id = self
            .engine
            .monitors()
            .get(mon_idx)
            .map_or(MonitorId(0), |m| m.id);
        if !self.engine.insert_window_on_monitor(win, mon_id, mode) {
            self.engine.insert_window(win, mode);
        }
    }

    fn apply_visibility_and_layout(&mut self) {
        let visible: HashSet<WindowId> = self.engine.visible_windows().into_iter().collect();
        let all = self.engine.all_windows();

        for win in all {
            let hwnd = hwnd_from_id(win);
            let should_show = visible.contains(&win);
            if should_show {
                if self.cloaked_windows.remove(&win)
                    && let Err(err) = set_window_cloaked(hwnd, false)
                {
                    warn!(window = win.0, error = %err, "failed to uncloak window");
                }
            } else if !self.cloaked_windows.contains(&win) {
                if self.hide_method == HideMethod::Cloak
                    && let Err(err) = set_window_cloaked(hwnd, true)
                {
                    warn!(window = win.0, error = %err, "failed to cloak window");
                } else {
                    self.cloaked_windows.insert(win);
                }
            }
        }

        let mut placements = Vec::new();
        for mon in self.engine.monitors() {
            placements.extend(self.engine.compute_layout(mon.id));
        }

        if let Err(err) = apply_layout_atomic(&placements) {
            warn!(error = %err, "atomic layout application failed");
        }

        self.apply_border_colors();
    }

    fn apply_border_colors(&self) {
        let focused = self.engine.focused_window();
        for win in self.engine.visible_windows() {
            let color = if Some(win) == focused {
                self.focused_border_color
            } else {
                self.inactive_border_color
            };
            let _ = set_window_border_color(hwnd_from_id(win), color);
        }
    }

    fn cleanup_hooks(&mut self) {
        for raw_hook in self.hooks.drain(..) {
            let hook = HWINEVENTHOOK(raw_hook as *mut std::ffi::c_void);
            // SAFETY: `hook` was returned by `SetWinEventHook` on this thread.
            let _ = unsafe { UnhookWinEvent(hook) };
        }
    }
}
