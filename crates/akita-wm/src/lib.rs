//! Win32 tiling window manager runtime for `akita-shell`.

pub mod runtime;
pub mod win32_ops;

pub use runtime::{
    TilingWmRuntime, WinEvent, WinEventKind, WmActionOutcome, WmCommand, WmRuntimeError,
};
pub use win32_ops::{
    apply_layout_atomic, close_window, enumerate_manageable_windows, enumerate_monitors,
    focus_window, focus_window_reliable, foreground_window, get_dwm_border_delta, get_window_meta,
    get_window_monitor_index, get_window_rect, hwnd_from_id, id_from_hwnd, is_manageable_window,
    is_window_minimized, jump_cursor_to_rect_center, maximize_window, minimize_window,
    restore_window, set_window_border_color, set_window_cloaked,
};

#[cfg(test)]
mod tests {
    use akita_core::theme::ThemePalette;
    use akita_wm_layout::{
        Direction, LayoutEngine, MonitorId, MonitorRect, Rect, WindowId, WindowMode, WmAction,
        import_glazewm_yaml,
    };

    use super::*;

    #[test]
    fn runtime_from_imported_config_and_theme_borders() {
        let yaml = r##"
gaps:
  inner_gap: "6px"
  outer_gap: "12px"
window_effects:
  focused_window:
    border:
      color: "#112233"
workspaces:
  - name: "1"
    bind_to_monitor: 0
  - name: "2"
    bind_to_monitor: 1
"##;
        let cfg = import_glazewm_yaml(yaml).expect("valid yaml");
        let palette = ThemePalette::oriel();
        let mut runtime = TilingWmRuntime::from_imported_config(&cfg, &palette);

        let (focused, inactive) = runtime.border_colors();
        assert_eq!(focused, 0x0033_2211);
        assert_eq!(inactive, palette.border.to_colorref());

        let oled = ThemePalette::akita_oled();
        runtime.apply_theme_palette(&oled);
        let (focused2, inactive2) = runtime.border_colors();
        assert_eq!(focused2, oled.accent.to_colorref());
        assert_eq!(inactive2, oled.border.to_colorref());
    }

    #[test]
    fn runtime_handles_commands_and_win_events_cleanly() {
        let mut engine = LayoutEngine::new();
        engine.set_monitors(vec![MonitorRect {
            id: MonitorId(0),
            work_area: Rect::new(0, 0, 1920, 1080),
            dpi_scale: 1.0,
        }]);
        engine.insert_window(WindowId(101), WindowMode::Tiling);
        engine.insert_window(WindowId(102), WindowMode::Tiling);

        let mut runtime = TilingWmRuntime::new(engine, Vec::new());
        assert!(runtime.handle_command(WmCommand::SetReservedTopBarHeight(36)));
        assert_eq!(runtime.engine().reserved_top_bar_height(), 36);

        runtime.process_win_event(WinEventKind::SystemForeground, WindowId(101));
        assert_eq!(runtime.engine().focused_window(), Some(WindowId(101)));

        runtime.process_win_event(WinEventKind::MinimizeStart, WindowId(101));
        assert_eq!(
            runtime.engine().window_mode(WindowId(101)),
            Some(WindowMode::Minimized)
        );

        runtime.process_win_event(WinEventKind::MinimizeEnd, WindowId(101));
        assert_eq!(
            runtime.engine().window_mode(WindowId(101)),
            Some(WindowMode::Tiling)
        );

        assert!(runtime.handle_command(WmCommand::FocusDirection(Direction::Right)));
        assert_eq!(runtime.engine().focused_window(), Some(WindowId(102)));

        runtime.process_win_event(WinEventKind::ObjectDestroy, WindowId(102));
        assert_eq!(runtime.engine().all_windows(), vec![WindowId(101)]);
        assert_eq!(runtime.workspace_snapshots()[0].window_count, 1);
    }

    #[test]
    fn runtime_executes_glazewm_actions_and_modes() {
        let mut engine = LayoutEngine::new();
        engine.set_monitors(vec![MonitorRect {
            id: MonitorId(0),
            work_area: Rect::new(0, 0, 1920, 1080),
            dpi_scale: 1.0,
        }]);
        engine.insert_window(WindowId(101), WindowMode::Tiling);
        engine.insert_window(WindowId(102), WindowMode::Tiling);

        let mut runtime = TilingWmRuntime::new(engine, Vec::new());
        assert_eq!(runtime.active_binding_mode(), None);
        assert!(!runtime.is_paused());

        assert_eq!(
            runtime.execute_action(&WmAction::EnableBindingMode("resize".to_owned())),
            WmActionOutcome::ModeChanged(Some("resize".to_owned()))
        );
        assert_eq!(runtime.active_binding_mode(), Some("resize"));

        assert_eq!(
            runtime.execute_action(&WmAction::DisableBindingMode("resize".to_owned())),
            WmActionOutcome::ModeChanged(None)
        );
        assert_eq!(runtime.active_binding_mode(), None);

        assert_eq!(
            runtime.execute_action(&WmAction::TogglePause),
            WmActionOutcome::PausedChanged(true)
        );
        assert!(runtime.is_paused());
        assert_eq!(
            runtime.execute_action(&WmAction::FocusDirection(Direction::Left)),
            WmActionOutcome::Ignored
        );
        assert_eq!(
            runtime.execute_action(&WmAction::TogglePause),
            WmActionOutcome::PausedChanged(false)
        );

        assert_eq!(
            runtime.execute_action(&WmAction::ShellExec("cmd".to_owned())),
            WmActionOutcome::ShellExec("cmd".to_owned())
        );
        assert_eq!(
            runtime.execute_action(&WmAction::WmReloadConfig),
            WmActionOutcome::ReloadConfig
        );
        assert_eq!(
            runtime.execute_action(&WmAction::WmExit),
            WmActionOutcome::Exit
        );

        assert_eq!(
            runtime.execute_action(&WmAction::ToggleFloatingCentered),
            WmActionOutcome::Handled
        );
        assert_eq!(
            runtime.engine().window_mode(WindowId(102)),
            Some(WindowMode::Floating)
        );
        assert_eq!(
            runtime.execute_action(&WmAction::ToggleTiling),
            WmActionOutcome::Handled
        );
        assert_eq!(
            runtime.engine().window_mode(WindowId(102)),
            Some(WindowMode::Tiling)
        );
    }

    #[test]
    fn runtime_resize_width_uses_percentage_not_fraction_and_moves_across_monitors() {
        let mut engine = LayoutEngine::new();
        engine.configure_workspaces(&[("1".to_owned(), Some(0)), ("2".to_owned(), Some(1))]);
        engine.set_monitors(vec![
            MonitorRect {
                id: MonitorId(0),
                work_area: Rect::new(0, 0, 1000, 1000),
                dpi_scale: 1.0,
            },
            MonitorRect {
                id: MonitorId(1),
                work_area: Rect::new(1000, 0, 1000, 1000),
                dpi_scale: 1.0,
            },
        ]);
        engine.set_gaps(0, akita_wm_layout::EdgeInsets::all(0), false);
        engine.insert_window_on_monitor(WindowId(1), MonitorId(0), WindowMode::Tiling);
        engine.insert_window_on_monitor(WindowId(2), MonitorId(0), WindowMode::Tiling);
        engine.set_focused_window(WindowId(1));

        let mut runtime = TilingWmRuntime::new(engine, Vec::new());

        // ResizeWidth(2.0) => +2% => 500 + 20 = 520px, 500 - 20 = 480px.
        assert_eq!(
            runtime.execute_action(&WmAction::ResizeWidth(2.0)),
            WmActionOutcome::Handled
        );
        let layout_plus = runtime.engine().compute_layout(MonitorId(0));
        assert_eq!(layout_plus[0].1.width, 520);
        assert_eq!(layout_plus[1].1.width, 480);

        // ResizeWidth(-2.0) => -2% => back to 500px / 500px.
        assert_eq!(
            runtime.execute_action(&WmAction::ResizeWidth(-2.0)),
            WmActionOutcome::Handled
        );
        let layout_reset = runtime.engine().compute_layout(MonitorId(0));
        assert_eq!(layout_reset[0].1.width, 500);
        assert_eq!(layout_reset[1].1.width, 500);

        // MoveDirection(Right) from WindowId(2) (rightmost on Monitor 0) crosses to Monitor 1.
        runtime.engine_mut().set_focused_window(WindowId(2));
        assert_eq!(
            runtime.execute_action(&WmAction::MoveDirection(Direction::Right)),
            WmActionOutcome::Handled
        );
        assert_eq!(runtime.engine().focused_monitor(), MonitorId(1));
        assert!(
            runtime
                .engine()
                .active_workspace(MonitorId(1))
                .unwrap()
                .contains(WindowId(2))
        );
    }
}
