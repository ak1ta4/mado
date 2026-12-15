//! Pure Rust BSP/split tiling layout engine and `GlazeWM` YAML importer for `akita-shell`.
#![forbid(unsafe_code)]

pub mod geometry;
pub mod rules;
pub mod tree;

pub use geometry::{Direction, EdgeInsets, Rect, SplitAxis, scale_gap, scale_insets, scale_px};
pub use rules::{
    HideMethod, ImportedWmConfig, ImportedWorkspaceConfig, RuleAction, StringMatcher, WindowMatch,
    WindowMeta, WindowRule, WmAction, WmBindingMode, WmConfigError, WmKeybinding,
    default_glazewm_binding_modes, default_glazewm_keybindings, evaluate_rules,
    import_glazewm_yaml,
};
pub use tree::{LayoutEngine, LayoutNode, MonitorId, MonitorRect, WindowId, WindowMode, Workspace};

#[cfg(test)]
mod tests {
    use super::*;

    fn two_monitor_engine() -> LayoutEngine {
        let mut engine = LayoutEngine::new();
        engine.set_monitors(vec![
            MonitorRect {
                id: MonitorId(0),
                work_area: Rect::new(0, 0, 1920, 1080),
                dpi_scale: 1.0,
            },
            MonitorRect {
                id: MonitorId(1),
                work_area: Rect::new(1920, 0, 2560, 1440),
                dpi_scale: 1.25,
            },
        ]);
        engine
    }

    #[test]
    fn bsp_split_and_layout_geometry_with_gaps_and_top_bar() {
        let mut engine = LayoutEngine::new();
        engine.set_monitors(vec![MonitorRect {
            id: MonitorId(0),
            work_area: Rect::new(0, 0, 1920, 1080),
            dpi_scale: 1.0,
        }]);
        engine.set_gaps(10, EdgeInsets::all(20), false);
        engine.set_reserved_top_bar_height(40);

        // Single window fills usable area:
        // x = 20, y = 40 + 20 = 60, w = 1920 - 40 = 1880, h = 1080 - 40 - 40 = 1000.
        assert!(engine.insert_window(WindowId(1), WindowMode::Tiling));
        let layout1 = engine.compute_layout(MonitorId(0));
        assert_eq!(layout1, vec![(WindowId(1), Rect::new(20, 60, 1880, 1000))]);

        // Second window splits horizontally with 10px inner gap:
        // (1880 - 10) / 2 = 935 each.
        assert!(engine.insert_window(WindowId(2), WindowMode::Tiling));
        let layout2 = engine.compute_layout(MonitorId(0));
        assert_eq!(layout2.len(), 2);
        assert_eq!(layout2[0], (WindowId(1), Rect::new(20, 60, 935, 1000)));
        assert_eq!(layout2[1], (WindowId(2), Rect::new(965, 60, 935, 1000)));

        // Third window splits focused WindowId(2) vertically (935 < 1000 -> Vertical):
        // (1000 - 10) / 2 = 495 each.
        assert!(engine.insert_window(WindowId(3), WindowMode::Tiling));
        let layout3 = engine.compute_layout(MonitorId(0));
        assert_eq!(layout3.len(), 3);
        assert_eq!(layout3[0], (WindowId(1), Rect::new(20, 60, 935, 1000)));
        assert_eq!(layout3[1], (WindowId(2), Rect::new(965, 60, 935, 495)));
        assert_eq!(layout3[2], (WindowId(3), Rect::new(965, 565, 935, 495)));
    }

    #[test]
    fn dpi_scaling_applies_to_gaps_when_enabled() {
        let mut engine = LayoutEngine::new();
        engine.set_monitors(vec![MonitorRect {
            id: MonitorId(0),
            work_area: Rect::new(0, 0, 2000, 1000),
            dpi_scale: 1.5,
        }]);
        engine.set_gaps(10, EdgeInsets::all(10), true);
        engine.insert_window(WindowId(1), WindowMode::Tiling);
        engine.insert_window(WindowId(2), WindowMode::Tiling);

        // outer_gap = 15 on each side -> usable width = 2000 - 30 = 1970
        // inner_gap = 15 -> (1970 - 15) / 2 = 977.5 -> 978 + 977
        let layout = engine.compute_layout(MonitorId(0));
        assert_eq!(layout[0].1.x, 15);
        assert_eq!(layout[0].1.y, 15);
        assert_eq!(layout[0].1.height, 970);
        assert_eq!(layout[0].1.width + layout[1].1.width + 15, 1970);
    }

    #[test]
    fn multi_monitor_pinned_workspaces_and_snapshots() {
        let mut engine = LayoutEngine::new();
        engine.configure_workspaces(&[
            ("1".to_owned(), Some(0)),
            ("2".to_owned(), Some(1)),
            ("3".to_owned(), Some(2)),
            ("4".to_owned(), Some(3)),
        ]);
        engine.set_monitors(vec![
            MonitorRect {
                id: MonitorId(0),
                work_area: Rect::new(0, 0, 1920, 1080),
                dpi_scale: 1.0,
            },
            MonitorRect {
                id: MonitorId(1),
                work_area: Rect::new(1920, 0, 1920, 1080),
                dpi_scale: 1.0,
            },
        ]);

        assert_eq!(engine.active_workspace(MonitorId(0)).unwrap().name, "1");
        assert_eq!(engine.active_workspace(MonitorId(1)).unwrap().name, "2");

        engine.insert_window(WindowId(10), WindowMode::Tiling);
        assert!(engine.switch_workspace("2"));
        assert_eq!(engine.focused_monitor(), MonitorId(1));
        engine.insert_window(WindowId(20), WindowMode::Tiling);

        let snaps = engine.workspace_snapshots();
        let ws1 = snaps.iter().find(|w| w.name == "1").unwrap();
        let ws2 = snaps.iter().find(|w| w.name == "2").unwrap();
        assert!(!ws1.is_focused);
        assert_eq!(ws1.window_count, 1);
        assert!(ws2.is_focused);
        assert_eq!(ws2.window_count, 1);
    }

    #[test]
    fn directional_focus_and_swap() {
        let mut engine = two_monitor_engine();
        engine.set_gaps(0, EdgeInsets::all(0), false);

        // 1 (left), 2 (top-right), 3 (bottom-right)
        engine.insert_window(WindowId(1), WindowMode::Tiling);
        engine.insert_window(WindowId(2), WindowMode::Tiling);
        engine.insert_window(WindowId(3), WindowMode::Tiling);
        assert_eq!(engine.focused_window(), Some(WindowId(3)));

        assert_eq!(engine.focus_direction(Direction::Up), Some(WindowId(2)));
        assert_eq!(engine.focus_direction(Direction::Left), Some(WindowId(1)));
        assert_eq!(engine.focus_direction(Direction::Right), Some(WindowId(2)));

        // Swap WindowId(2) with WindowId(1) on the left.
        assert!(engine.swap_direction(Direction::Left));
        let layout = engine.compute_layout(MonitorId(0));
        let rect2 = layout.iter().find(|(w, _)| *w == WindowId(2)).unwrap().1;
        let rect1 = layout.iter().find(|(w, _)| *w == WindowId(1)).unwrap().1;
        assert_eq!(rect2.x, 0);
        assert_eq!(rect1.x, 960);
    }

    #[test]
    fn floating_toggle_and_centering() {
        let mut engine = LayoutEngine::new();
        engine.set_monitors(vec![MonitorRect {
            id: MonitorId(0),
            work_area: Rect::new(0, 0, 1000, 1000),
            dpi_scale: 1.0,
        }]);
        engine.set_gaps(0, EdgeInsets::all(0), false);

        engine.insert_window(WindowId(1), WindowMode::Tiling);
        engine.set_floating_size(WindowId(1), 400, 200);
        assert_eq!(
            engine.toggle_floating(WindowId(1)),
            Some(WindowMode::Floating)
        );

        let layout = engine.compute_layout(MonitorId(0));
        assert_eq!(layout, vec![(WindowId(1), Rect::new(300, 400, 400, 200))]);

        assert_eq!(
            engine.toggle_floating(WindowId(1)),
            Some(WindowMode::Tiling)
        );
        let layout_tiled = engine.compute_layout(MonitorId(0));
        assert_eq!(
            layout_tiled,
            vec![(WindowId(1), Rect::new(0, 0, 1000, 1000))]
        );
    }

    #[test]
    fn resize_toggle_axis_and_move_workspace() {
        let mut engine = LayoutEngine::new();
        engine.set_monitors(vec![MonitorRect {
            id: MonitorId(0),
            work_area: Rect::new(0, 0, 1000, 1000),
            dpi_scale: 1.0,
        }]);
        engine.set_gaps(0, EdgeInsets::all(0), false);

        engine.insert_window(WindowId(1), WindowMode::Tiling);
        engine.insert_window(WindowId(2), WindowMode::Tiling);
        engine.set_focused_window(WindowId(1));

        assert!(engine.resize_focused(Direction::Right, 0.1));
        let layout = engine.compute_layout(MonitorId(0));
        assert_eq!(layout[0].1.width, 600);
        assert_eq!(layout[1].1.width, 400);

        assert!(engine.toggle_split_axis());
        let stacked = engine.compute_layout(MonitorId(0));
        assert_eq!(stacked[0].1.width, 1000);
        assert_eq!(stacked[0].1.height, 600);

        assert!(engine.move_focused_to_workspace("3"));
        assert_eq!(engine.compute_layout(MonitorId(0)).len(), 1);
        assert!(engine.switch_workspace("3"));
        assert_eq!(engine.compute_layout(MonitorId(0)).len(), 1);
    }

    #[test]
    fn import_realistic_glazewm_yaml_and_evaluate_rules() {
        let yaml = r##"
general:
  hide_method: cloak

gaps:
  scale_with_dpi: true
  inner_gap: "8px"
  outer_gap:
    top: "4px"
    right: "8px"
    bottom: "8px"
    left: "8px"

window_effects:
  focused_window:
    border:
      enabled: true
      color: "#6EA8FE"
  other_windows:
    border:
      enabled: true
      color: "#3A3F4B"

workspaces:
  - name: "1"
    bind_to_monitor: 0
  - name: "2"
    bind_to_monitor: 1
  - name: "3"
    bind_to_monitor: 2
  - name: "4"
    bind_to_monitor: 3

window_rules:
  - commands: ["ignore"]
    match:
      - window_process: { equals: "VALORANT-Win64-Shipping" }
      - window_process: { equals: "RiotClientServices" }
  - commands: ["set-floating"]
    match:
      - window_title: { regex: "(?i)picture[- ]in[- ]picture" }
  - commands: ["ignore", "enable-passthrough"]
    match:
      window_process: { equals: "Moonlight" }
      window_class: { not_regex: "^ConsoleWindowClass$" }
"##;

        let cfg = import_glazewm_yaml(yaml).expect("valid GlazeWM YAML");
        assert_eq!(cfg.hide_method, HideMethod::Cloak);
        assert!(cfg.scale_with_dpi);
        assert_eq!(cfg.inner_gap, 8);
        assert_eq!(cfg.outer_gap, EdgeInsets::new(4, 8, 8, 8));
        assert_eq!(cfg.focused_border_color.as_deref(), Some("#6EA8FE"));
        assert_eq!(cfg.other_border_color.as_deref(), Some("#3A3F4B"));
        assert_eq!(cfg.workspaces.len(), 4);
        assert_eq!(cfg.workspaces[0].bind_to_monitor, Some(0));
        assert_eq!(cfg.workspaces[3].bind_to_monitor, Some(3));
        assert_eq!(cfg.window_rules.len(), 3);

        let val_meta = WindowMeta {
            process: "VALORANT-Win64-Shipping".to_owned(),
            class: "UnrealWindow".to_owned(),
            title: "VALORANT  ".to_owned(),
        };
        assert_eq!(
            evaluate_rules(&cfg.window_rules, &val_meta),
            vec![RuleAction::Ignore]
        );

        let pip_meta = WindowMeta {
            process: "firefox".to_owned(),
            class: "MozillaDialogClass".to_owned(),
            title: "Picture-in-Picture".to_owned(),
        };
        assert_eq!(
            evaluate_rules(&cfg.window_rules, &pip_meta),
            vec![RuleAction::SetFloating]
        );

        let moonlight_meta = WindowMeta {
            process: "Moonlight".to_owned(),
            class: "SDL_app".to_owned(),
            title: "Moonlight".to_owned(),
        };
        assert_eq!(
            evaluate_rules(&cfg.window_rules, &moonlight_meta),
            vec![RuleAction::Ignore, RuleAction::EnablePassthrough]
        );
    }

    #[test]
    fn import_full_glazewm_keybindings_and_binding_modes() {
        let yaml = r"
binding_modes:
  - name: 'resize'
    keybindings:
      - commands: ['resize --width -2%']
        bindings: ['h', 'left']
      - commands: ['resize --width +2%']
        bindings: ['l', 'right']
      - commands: ['resize --height +2%']
        bindings: ['k', 'up']
      - commands: ['resize --height -2%']
        bindings: ['j', 'down']
      - commands: ['wm-disable-binding-mode --name resize']
        bindings: ['escape', 'enter']
  - name: 'passthrough'
    keybindings:
      - commands: ['wm-disable-binding-mode --name passthrough']
        bindings: ['ctrl+alt+shift+f12']

keybindings:
  - commands: ['focus --direction left']
    bindings: ['alt+h', 'alt+left']
  - commands: ['focus --direction right']
    bindings: ['alt+l', 'alt+right']
  - commands: ['focus --direction up']
    bindings: ['alt+k', 'alt+up']
  - commands: ['focus --direction down']
    bindings: ['alt+j', 'alt+down']
  - commands: ['move --direction left']
    bindings: ['alt+shift+h', 'alt+shift+left']
  - commands: ['move --direction right']
    bindings: ['alt+shift+l', 'alt+shift+right']
  - commands: ['move --direction up']
    bindings: ['alt+shift+k', 'alt+shift+up']
  - commands: ['move --direction down']
    bindings: ['alt+shift+j', 'alt+shift+down']
  - commands: ['move --workspace 1', 'focus --workspace 1']
    bindings: ['alt+shift+1']
  - commands: ['move --workspace 2', 'focus --workspace 2']
    bindings: ['alt+shift+2']
  - commands: ['move --workspace 3', 'focus --workspace 3']
    bindings: ['alt+shift+3']
  - commands: ['move --workspace 4', 'focus --workspace 4']
    bindings: ['alt+shift+4']
  - commands: ['resize --width -2%']
    bindings: ['alt+u']
  - commands: ['resize --width +2%']
    bindings: ['alt+p']
  - commands: ['resize --height +2%']
    bindings: ['alt+o']
  - commands: ['resize --height -2%']
    bindings: ['alt+i']
  - commands: ['wm-enable-binding-mode --name resize']
    bindings: ['alt+r']
  - commands: ['wm-toggle-pause']
    bindings: ['alt+shift+p']
  - commands: ['toggle-tiling-direction']
    bindings: ['alt+v']
  - commands: ['wm-cycle-focus']
    bindings: ['alt+space']
  - commands: ['toggle-floating --centered']
    bindings: ['alt+shift+space']
  - commands: ['toggle-tiling']
    bindings: ['alt+t']
  - commands: ['toggle-fullscreen']
    bindings: ['alt+f']
  - commands: ['toggle-minimized']
    bindings: ['alt+m']
  - commands: ['close']
    bindings: ['alt+shift+q']
  - commands: ['wm-exit']
    bindings: ['alt+shift+e']
  - commands: ['wm-reload-config']
    bindings: ['alt+shift+r']
  - commands: ['wm-redraw']
    bindings: ['alt+shift+w']
  - commands: ['shell-exec cmd']
    bindings: ['alt+enter']
";

        let cfg = import_glazewm_yaml(yaml).expect("valid keybindings YAML");
        assert_eq!(cfg.keybindings, default_glazewm_keybindings());
        assert_eq!(cfg.binding_modes, default_glazewm_binding_modes());
        assert_eq!(cfg.binding_modes[0].name, "resize");
        assert_eq!(cfg.binding_modes[0].keybindings.len(), 5);
        assert_eq!(cfg.binding_modes[1].name, "passthrough");
        assert_eq!(cfg.binding_modes[1].keybindings.len(), 1);
    }

    #[test]
    fn cross_monitor_focus_and_move_across_four_monitors() {
        let mut engine = LayoutEngine::new();
        engine.configure_workspaces(&[
            ("1".to_owned(), Some(0)),
            ("2".to_owned(), Some(1)),
            ("3".to_owned(), Some(2)),
            ("4".to_owned(), Some(3)),
        ]);
        engine.set_monitors(vec![
            MonitorRect {
                id: MonitorId(0),
                work_area: Rect::new(-1920, 0, 1920, 1080),
                dpi_scale: 1.0,
            },
            MonitorRect {
                id: MonitorId(1),
                work_area: Rect::new(0, 0, 2560, 1440),
                dpi_scale: 1.0,
            },
            MonitorRect {
                id: MonitorId(2),
                work_area: Rect::new(2560, 200, 1280, 720),
                dpi_scale: 1.0,
            },
            MonitorRect {
                id: MonitorId(3),
                work_area: Rect::new(3840, 0, 1920, 1080),
                dpi_scale: 1.0,
            },
        ]);
        engine.set_gaps(0, EdgeInsets::all(0), false);

        assert!(engine.insert_window_on_monitor(WindowId(10), MonitorId(0), WindowMode::Tiling));
        assert!(engine.insert_window_on_monitor(WindowId(20), MonitorId(1), WindowMode::Tiling));
        assert!(engine.insert_window_on_monitor(WindowId(21), MonitorId(1), WindowMode::Tiling));
        assert!(engine.insert_window_on_monitor(WindowId(30), MonitorId(2), WindowMode::Tiling));
        assert!(engine.insert_window_on_monitor(WindowId(40), MonitorId(3), WindowMode::Tiling));

        assert!(engine.set_focused_window(WindowId(10)));
        assert_eq!(engine.focused_monitor(), MonitorId(0));

        // Left -> Center (picks entry-edge window WindowId(20) on Monitor 1).
        assert_eq!(engine.focus_direction(Direction::Right), Some(WindowId(20)));
        assert_eq!(engine.focused_monitor(), MonitorId(1));

        // Center internal right -> WindowId(21).
        assert_eq!(engine.focus_direction(Direction::Right), Some(WindowId(21)));
        assert_eq!(engine.focused_monitor(), MonitorId(1));

        // Center -> Small (Monitor 2).
        assert_eq!(engine.focus_direction(Direction::Right), Some(WindowId(30)));
        assert_eq!(engine.focused_monitor(), MonitorId(2));

        // Small -> Right (Monitor 3).
        assert_eq!(engine.focus_direction(Direction::Right), Some(WindowId(40)));
        assert_eq!(engine.focused_monitor(), MonitorId(3));

        // Walk back left: Right -> Small -> Center (entry-edge WindowId(21)) -> Left.
        assert_eq!(engine.focus_direction(Direction::Left), Some(WindowId(30)));
        assert_eq!(engine.focused_monitor(), MonitorId(2));
        assert_eq!(engine.focus_direction(Direction::Left), Some(WindowId(21)));
        assert_eq!(engine.focused_monitor(), MonitorId(1));

        // Move WindowId(21) right onto Monitor 2, then right onto Monitor 3.
        assert!(engine.move_direction(Direction::Right));
        assert_eq!(engine.focused_monitor(), MonitorId(2));
        assert!(
            engine
                .active_workspace(MonitorId(2))
                .unwrap()
                .contains(WindowId(21))
        );
        assert!(
            !engine
                .active_workspace(MonitorId(1))
                .unwrap()
                .contains(WindowId(21))
        );

        assert!(engine.move_direction(Direction::Right));
        assert_eq!(engine.focused_monitor(), MonitorId(3));
        assert!(
            engine
                .active_workspace(MonitorId(3))
                .unwrap()
                .contains(WindowId(21))
        );
    }

    #[test]
    fn ancestor_walking_resize_nested_splits_and_floating() {
        let mut engine = LayoutEngine::new();
        engine.set_monitors(vec![MonitorRect {
            id: MonitorId(0),
            work_area: Rect::new(0, 0, 1000, 1000),
            dpi_scale: 1.0,
        }]);
        engine.set_gaps(0, EdgeInsets::all(0), false);

        // Build Vertical root -> [WindowId(1), Horizontal split -> [WindowId(2), WindowId(3)]].
        engine.insert_window(WindowId(1), WindowMode::Tiling);
        engine.insert_window(WindowId(2), WindowMode::Tiling);
        engine.toggle_split_axis(); // Root becomes Vertical
        engine.set_focused_window(WindowId(2));
        engine.insert_window(WindowId(3), WindowMode::Tiling); // Splits WindowId(2) horizontally
        engine.set_focused_window(WindowId(2));

        // Horizontal resize walks up to the Horizontal split [2, 3] without touching Vertical root.
        assert!(engine.resize_focused(Direction::Right, 0.1));
        let layout = engine.compute_layout(MonitorId(0));
        let r1 = layout.iter().find(|(w, _)| *w == WindowId(1)).unwrap().1;
        let r2 = layout.iter().find(|(w, _)| *w == WindowId(2)).unwrap().1;
        let r3 = layout.iter().find(|(w, _)| *w == WindowId(3)).unwrap().1;
        assert_eq!(r1.height, 500);
        assert_eq!(r2.width, 600);
        assert_eq!(r3.width, 400);

        // Vertical resize walks past the Horizontal split up to the Vertical root!
        assert!(engine.resize_focused(Direction::Down, 0.1));
        let layout2 = engine.compute_layout(MonitorId(0));
        let r1_after = layout2.iter().find(|(w, _)| *w == WindowId(1)).unwrap().1;
        let r2_after = layout2.iter().find(|(w, _)| *w == WindowId(2)).unwrap().1;
        assert_eq!(r1_after.height, 400);
        assert_eq!(r2_after.height, 600);

        // Floating window resize adjusts floating_sizes clamped to 240..=mon_size.
        engine.set_floating_size(WindowId(2), 400, 300);
        assert_eq!(
            engine.toggle_floating(WindowId(2)),
            Some(WindowMode::Floating)
        );
        assert!(engine.resize_focused(Direction::Right, 0.1));
        assert!(engine.resize_focused(Direction::Down, -0.05));
        let layout3 = engine.compute_layout(MonitorId(0));
        let r2_float = layout3.iter().find(|(w, _)| *w == WindowId(2)).unwrap().1;
        assert_eq!(r2_float.width, 500);
        assert_eq!(r2_float.height, 250);
    }
}
