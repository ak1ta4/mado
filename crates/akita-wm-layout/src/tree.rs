//! BSP/split layout tree, multi-monitor workspace management, and layout computation.

use std::collections::HashMap;

use akita_core::state::WorkspaceInfo;
use serde::{Deserialize, Serialize};

use crate::geometry::{Direction, EdgeInsets, Rect, SplitAxis, scale_gap, scale_insets};

/// Opaque window handle identifier (Win32 `HWND` cast to `isize`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WindowId(pub isize);

/// Zero-based monitor index sorted left-to-right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MonitorId(pub usize);

/// Placement mode of a managed window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WindowMode {
    Tiling,
    Floating,
    Fullscreen,
    Minimized,
}

/// Physical monitor work area and DPI scaling factor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MonitorRect {
    pub id: MonitorId,
    pub work_area: Rect,
    pub dpi_scale: f32,
}

/// Recursive BSP/split layout tree node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LayoutNode {
    Split {
        axis: SplitAxis,
        children: Vec<(f32, LayoutNode)>,
    },
    Leaf(WindowId),
}

impl LayoutNode {
    /// Returns `true` if `window` appears anywhere in this subtree.
    pub fn contains(&self, window: WindowId) -> bool {
        match self {
            Self::Leaf(id) => *id == window,
            Self::Split { children, .. } => {
                children.iter().any(|(_, child)| child.contains(window))
            }
        }
    }

    /// Returns the first leaf window in depth-first order.
    pub fn first_leaf(&self) -> Option<WindowId> {
        match self {
            Self::Leaf(id) => Some(*id),
            Self::Split { children, .. } => children.iter().find_map(|(_, c)| c.first_leaf()),
        }
    }

    /// Collects all leaf window IDs in depth-first order.
    pub fn leaves(&self, out: &mut Vec<WindowId>) {
        match self {
            Self::Leaf(id) => out.push(*id),
            Self::Split { children, .. } => {
                for (_, child) in children {
                    child.leaves(out);
                }
            }
        }
    }

    /// Counts the number of leaf windows in this subtree.
    pub fn leaf_count(&self) -> usize {
        match self {
            Self::Leaf(_) => 1,
            Self::Split { children, .. } => children.iter().map(|(_, c)| c.leaf_count()).sum(),
        }
    }
}

/// Virtual workspace containing tiled and floating windows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    pub bound_monitor: Option<usize>,
    pub root: Option<LayoutNode>,
    pub floating: Vec<WindowId>,
    pub focused: Option<WindowId>,
}

impl Workspace {
    /// Creates an empty workspace with an optional pinned monitor index.
    pub fn new(name: impl Into<String>, bound_monitor: Option<usize>) -> Self {
        Self {
            name: name.into(),
            bound_monitor,
            root: None,
            floating: Vec::new(),
            focused: None,
        }
    }

    /// Returns `true` if `window` is managed by this workspace (tiled or floating).
    pub fn contains(&self, window: WindowId) -> bool {
        self.floating.contains(&window) || self.root.as_ref().is_some_and(|r| r.contains(window))
    }

    /// Total number of windows (tiled + floating) on this workspace.
    pub fn window_count(&self) -> usize {
        let tiled = self.root.as_ref().map_or(0, LayoutNode::leaf_count);
        tiled + self.floating.len()
    }

    /// Collects all windows (tiled and floating) on this workspace.
    pub fn all_windows(&self) -> Vec<WindowId> {
        let mut out = Vec::with_capacity(self.window_count());
        if let Some(root) = &self.root {
            root.leaves(&mut out);
        }
        out.extend_from_slice(&self.floating);
        out
    }
}

/// Multi-monitor BSP tiling layout engine.
#[derive(Debug, Clone)]
pub struct LayoutEngine {
    monitors: Vec<MonitorRect>,
    workspaces: Vec<Workspace>,
    active_workspaces: HashMap<MonitorId, String>,
    focused_monitor: MonitorId,
    inner_gap: i32,
    outer_gap: EdgeInsets,
    scale_with_dpi: bool,
    reserved_top_bar_height: i32,
    window_modes: HashMap<WindowId, WindowMode>,
    floating_sizes: HashMap<WindowId, (i32, i32)>,
}

impl Default for LayoutEngine {
    fn default() -> Self {
        let workspaces = (1..=9)
            .map(|i| Workspace::new(i.to_string(), None))
            .collect();
        let mut active_workspaces = HashMap::new();
        active_workspaces.insert(MonitorId(0), "1".to_owned());

        Self {
            monitors: vec![MonitorRect {
                id: MonitorId(0),
                work_area: Rect::new(0, 0, 1920, 1080),
                dpi_scale: 1.0,
            }],
            workspaces,
            active_workspaces,
            focused_monitor: MonitorId(0),
            inner_gap: 8,
            outer_gap: EdgeInsets::all(8),
            scale_with_dpi: true,
            reserved_top_bar_height: 0,
            window_modes: HashMap::new(),
            floating_sizes: HashMap::new(),
        }
    }
}

impl LayoutEngine {
    /// Creates a new [`LayoutEngine`] with default workspaces `1..=9`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the known monitors and assigns active workspaces respecting `bound_monitor`.
    pub fn set_monitors(&mut self, monitors: Vec<MonitorRect>) {
        if monitors.is_empty() {
            return;
        }
        self.monitors = monitors;
        if !self.monitors.iter().any(|m| m.id == self.focused_monitor) {
            self.focused_monitor = self.monitors[0].id;
        }

        let mut new_active = HashMap::new();
        let mut used_names: Vec<String> = Vec::new();

        for mon in &self.monitors {
            // Keep existing active workspace if still valid and not claimed.
            let existing = self
                .active_workspaces
                .get(&mon.id)
                .filter(|name| {
                    self.workspaces.iter().any(|w| w.name == **name) && !used_names.contains(*name)
                })
                .cloned();

            let chosen = existing
                .or_else(|| {
                    self.workspaces
                        .iter()
                        .find(|w| {
                            w.bound_monitor == Some(mon.id.0) && !used_names.contains(&w.name)
                        })
                        .map(|w| w.name.clone())
                })
                .or_else(|| {
                    self.workspaces
                        .iter()
                        .find(|w| !used_names.contains(&w.name))
                        .map(|w| w.name.clone())
                });

            if let Some(name) = chosen {
                used_names.push(name.clone());
                new_active.insert(mon.id, name);
            }
        }

        self.active_workspaces = new_active;
    }

    /// Returns the currently registered monitors.
    pub fn monitors(&self) -> &[MonitorRect] {
        &self.monitors
    }

    /// Returns the currently focused monitor ID.
    pub const fn focused_monitor(&self) -> MonitorId {
        self.focused_monitor
    }

    /// Sets the focused monitor if it exists.
    pub fn set_focused_monitor(&mut self, monitor: MonitorId) -> bool {
        if self.monitors.iter().any(|m| m.id == monitor) {
            self.focused_monitor = monitor;
            true
        } else {
            false
        }
    }

    /// Configures inner/outer gaps and DPI scaling behavior.
    pub fn set_gaps(&mut self, inner_gap: i32, outer_gap: EdgeInsets, scale_with_dpi: bool) {
        self.inner_gap = inner_gap.max(0);
        self.outer_gap = outer_gap;
        self.scale_with_dpi = scale_with_dpi;
    }

    /// Sets the reserved top bar height (e.g. for the top notch bar) subtracted from each
    /// monitor's work area before applying `outer_gap`.
    pub fn set_reserved_top_bar_height(&mut self, height: i32) {
        self.reserved_top_bar_height = height.max(0);
    }

    /// Returns the reserved top bar height in pixels.
    pub const fn reserved_top_bar_height(&self) -> i32 {
        self.reserved_top_bar_height
    }

    /// Configures workspace bindings (creating workspaces if they do not exist yet).
    pub fn configure_workspaces(&mut self, bindings: &[(String, Option<usize>)]) {
        for (name, bound_monitor) in bindings {
            if let Some(ws) = self.workspaces.iter_mut().find(|w| w.name == *name) {
                ws.bound_monitor = *bound_monitor;
            } else {
                self.workspaces
                    .push(Workspace::new(name.clone(), *bound_monitor));
            }
        }
        // Re-bind monitors if any are present.
        let mons = self.monitors.clone();
        self.set_monitors(mons);
    }

    /// Pins or unpins a workspace to a monitor index.
    pub fn bind_workspace_to_monitor(&mut self, name: &str, monitor_idx: Option<usize>) -> bool {
        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.name == name) {
            ws.bound_monitor = monitor_idx;
            true
        } else {
            false
        }
    }

    /// Returns the active workspace for `monitor`.
    pub fn active_workspace(&self, monitor: MonitorId) -> Option<&Workspace> {
        let name = self.active_workspaces.get(&monitor)?;
        self.workspaces.iter().find(|w| w.name == *name)
    }

    /// Returns a reference to all workspaces.
    pub fn workspaces(&self) -> &[Workspace] {
        &self.workspaces
    }

    /// Returns the placement mode of `window`, if tracked.
    pub fn window_mode(&self, window: WindowId) -> Option<WindowMode> {
        self.window_modes.get(&window).copied()
    }

    /// Sets an explicit preferred floating size `(width, height)` for `window`.
    pub fn set_floating_size(&mut self, window: WindowId, width: i32, height: i32) {
        self.floating_sizes
            .insert(window, (width.max(64), height.max(64)));
    }

    /// Inserts `window` into the active workspace of `monitor`. Returns `false` if already
    /// managed or if `monitor` has no active workspace.
    pub fn insert_window_on_monitor(
        &mut self,
        window: WindowId,
        monitor: MonitorId,
        mode: WindowMode,
    ) -> bool {
        let Some(ws_name) = self.active_workspaces.get(&monitor).cloned() else {
            return false;
        };
        self.insert_window_on_workspace(window, &ws_name, mode)
    }

    /// Returns the work-area rectangle of `monitor`, whose center is used for cursor jumping.
    pub fn monitor_center(&self, monitor: MonitorId) -> Option<Rect> {
        self.monitors
            .iter()
            .find(|m| m.id == monitor)
            .map(|m| m.work_area)
    }

    /// Returns the computed rectangle of `win` if it is currently visible on an active monitor.
    pub fn window_rect_on_active_monitor(&self, win: WindowId) -> Option<Rect> {
        for mon in &self.monitors {
            if let Some((_, rect)) = self
                .compute_layout(mon.id)
                .into_iter()
                .find(|(w, _)| *w == win)
            {
                return Some(rect);
            }
        }
        None
    }

    /// Inserts `window` into the currently focused workspace. Returns `false` if already managed.
    pub fn insert_window(&mut self, window: WindowId, mode: WindowMode) -> bool {
        self.insert_window_on_monitor(window, self.focused_monitor, mode)
    }

    /// Inserts `window` into a specific workspace by name. Returns `false` if already managed or
    /// the workspace does not exist.
    pub fn insert_window_on_workspace(
        &mut self,
        window: WindowId,
        workspace_name: &str,
        mode: WindowMode,
    ) -> bool {
        if self.workspaces.iter().any(|w| w.contains(window)) {
            return false;
        }
        if !self.workspaces.iter().any(|w| w.name == workspace_name) {
            return false;
        }

        // Determine smart split axis from the focused window's current geometry if available.
        let smart_axis = self.preferred_split_axis_for_workspace(workspace_name);

        let Some(ws) = self
            .workspaces
            .iter_mut()
            .find(|w| w.name == workspace_name)
        else {
            return false;
        };

        self.window_modes.insert(window, mode);
        match mode {
            WindowMode::Floating => {
                ws.floating.push(window);
                ws.focused = Some(window);
            }
            WindowMode::Tiling | WindowMode::Fullscreen | WindowMode::Minimized => {
                if let Some(root) = ws.root.take() {
                    let target = ws.focused.filter(|f| root.contains(*f));
                    ws.root = Some(insert_into_tree(root, target, window, smart_axis));
                } else {
                    ws.root = Some(LayoutNode::Leaf(window));
                }
                ws.focused = Some(window);
            }
        }
        true
    }

    /// Removes `window` from whichever workspace manages it.
    pub fn remove_window(&mut self, window: WindowId) -> bool {
        let mut removed = false;
        for ws in &mut self.workspaces {
            let mut in_ws = false;
            if let Some(root) = ws.root.take() {
                let (next_root, did_remove) = remove_from_tree(root, window);
                ws.root = next_root;
                if did_remove {
                    in_ws = true;
                }
            }
            if let Some(pos) = ws.floating.iter().position(|&w| w == window) {
                ws.floating.remove(pos);
                in_ws = true;
            }
            if in_ws {
                if ws.focused == Some(window) {
                    ws.focused = ws
                        .root
                        .as_ref()
                        .and_then(LayoutNode::first_leaf)
                        .or_else(|| ws.floating.first().copied());
                }
                removed = true;
                break;
            }
        }
        if removed {
            self.window_modes.remove(&window);
            self.floating_sizes.remove(&window);
        }
        removed
    }

    /// Marks `window` as focused in its workspace and focuses the monitor displaying that workspace
    /// (if currently active on a monitor).
    pub fn set_focused_window(&mut self, window: WindowId) -> bool {
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.contains(window)) else {
            return false;
        };
        ws.focused = Some(window);
        let ws_name = ws.name.clone();
        if let Some((&mon_id, _)) = self
            .active_workspaces
            .iter()
            .find(|(_, active_name)| **active_name == ws_name)
        {
            self.focused_monitor = mon_id;
        }
        true
    }

    /// Updates a window's mode (e.g. `Minimized` / `Fullscreen` / `Tiling`).
    pub fn set_window_mode(&mut self, window: WindowId, mode: WindowMode) -> bool {
        if !self.workspaces.iter().any(|w| w.contains(window)) {
            return false;
        }
        self.window_modes.insert(window, mode);
        true
    }

    /// Returns the currently focused window on the focused monitor, if any.
    pub fn focused_window(&self) -> Option<WindowId> {
        self.active_workspace(self.focused_monitor)
            .and_then(|ws| ws.focused)
    }

    /// Moves focus in `dir` among windows on the focused monitor's active workspace, crossing to
    /// the adjacent monitor in `dir` when no neighbor exists on the current monitor.
    pub fn focus_direction(&mut self, dir: Direction) -> Option<WindowId> {
        let focused = self.focused_window();
        let src_rect = focused.and_then(|w| self.window_rect_on_active_monitor(w));

        if let Some(focused_win) = focused {
            let rects = self.compute_layout(self.focused_monitor);
            if let Some(target) = find_directional_neighbor(&rects, focused_win, dir) {
                let ws_name = self.active_workspaces.get(&self.focused_monitor)?.clone();
                if let Some(ws) = self.workspaces.iter_mut().find(|w| w.name == ws_name) {
                    ws.focused = Some(target);
                }
                return Some(target);
            }
        }

        let next_mon = self.find_adjacent_monitor(self.focused_monitor, dir)?;
        let next_mon_id = next_mon.id;
        let next_mon_center = next_mon.work_area.center();
        self.focused_monitor = next_mon_id;

        let next_rects = self.compute_layout(next_mon_id);
        let target = if next_rects.is_empty() {
            self.active_workspace(next_mon_id).and_then(|ws| ws.focused)
        } else {
            let ref_pt = src_rect.map_or(next_mon_center, Rect::center);
            next_rects
                .iter()
                .min_by_key(|(_, r)| {
                    let edge_score = match dir {
                        Direction::Right => i64::from(r.x),
                        Direction::Left => i64::from(-r.right()),
                        Direction::Down => i64::from(r.y),
                        Direction::Up => i64::from(-r.bottom()),
                    };
                    let (rcx, rcy) = r.center();
                    let ortho_dist = match dir.axis() {
                        SplitAxis::Horizontal => i64::from((rcy - ref_pt.1).abs()),
                        SplitAxis::Vertical => i64::from((rcx - ref_pt.0).abs()),
                    };
                    (edge_score, ortho_dist)
                })
                .map(|(w, _)| *w)
        };

        if let Some(ws_name) = self.active_workspaces.get(&next_mon_id).cloned()
            && let Some(ws) = self.workspaces.iter_mut().find(|w| w.name == ws_name)
            && target.is_some()
        {
            ws.focused = target;
        }
        target
    }

    /// Moves the focused window in `dir`: swaps with a directional neighbor on the current monitor
    /// if one exists, or moves the window to the adjacent monitor's active workspace in `dir`.
    pub fn move_direction(&mut self, dir: Direction) -> bool {
        let Some(focused) = self.focused_window() else {
            return false;
        };

        if self.window_mode(focused) != Some(WindowMode::Floating) {
            let rects = self.compute_tiled_layout(self.focused_monitor);
            if let Some(target) = find_directional_neighbor(&rects, focused, dir)
                && let Some(ws_name) = self.active_workspaces.get(&self.focused_monitor).cloned()
                && let Some(ws) = self.workspaces.iter_mut().find(|w| w.name == ws_name)
                && let Some(root) = ws.root.as_mut()
            {
                return swap_leaves(root, focused, target);
            }
        }

        let Some(next_mon) = self.find_adjacent_monitor(self.focused_monitor, dir) else {
            return false;
        };
        let next_mon_id = next_mon.id;
        let Some(target_ws) = self.active_workspaces.get(&next_mon_id).cloned() else {
            return false;
        };

        let mode = self
            .window_modes
            .get(&focused)
            .copied()
            .unwrap_or(WindowMode::Tiling);
        let saved_size = self.floating_sizes.get(&focused).copied();

        if !self.remove_window(focused) {
            return false;
        }
        if let Some((w, h)) = saved_size {
            self.floating_sizes.insert(focused, (w, h));
        }
        if !self.insert_window_on_workspace(focused, &target_ws, mode) {
            return false;
        }
        self.focused_monitor = next_mon_id;
        true
    }

    /// Swaps or moves the focused window in `dir` (alias for [`Self::move_direction`]).
    pub fn swap_direction(&mut self, dir: Direction) -> bool {
        self.move_direction(dir)
    }

    /// Toggles `window` between `Tiling` and `Floating` on its workspace.
    pub fn toggle_floating(&mut self, window: WindowId) -> Option<WindowMode> {
        let ws = self.workspaces.iter_mut().find(|w| w.contains(window))?;
        if let Some(pos) = ws.floating.iter().position(|&w| w == window) {
            ws.floating.remove(pos);
            let target = ws
                .focused
                .filter(|&f| f != window && ws.root.as_ref().is_some_and(|r| r.contains(f)));
            ws.root = Some(match ws.root.take() {
                Some(root) => insert_into_tree(root, target, window, SplitAxis::Horizontal),
                None => LayoutNode::Leaf(window),
            });
            ws.focused = Some(window);
            self.window_modes.insert(window, WindowMode::Tiling);
            Some(WindowMode::Tiling)
        } else if let Some(root) = ws.root.take() {
            let (next_root, removed) = remove_from_tree(root, window);
            ws.root = next_root;
            if removed {
                ws.floating.push(window);
                ws.focused = Some(window);
                self.window_modes.insert(window, WindowMode::Floating);
                Some(WindowMode::Floating)
            } else {
                None
            }
        } else {
            None
        }
    }

    /// Toggles the split axis of the nearest parent split containing the focused tiled window.
    pub fn toggle_split_axis(&mut self) -> bool {
        let Some(focused) = self.focused_window() else {
            return false;
        };
        let Some(ws_name) = self.active_workspaces.get(&self.focused_monitor).cloned() else {
            return false;
        };
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.name == ws_name) else {
            return false;
        };
        let Some(root) = ws.root.as_mut() else {
            return false;
        };
        toggle_parent_split_axis(root, focused)
    }

    /// Resizes the focused window in `dir` by `delta_percent` as a fraction (e.g. `0.02` = 2%).
    /// Floating windows adjust their stored dimensions; tiled windows walk bottom-up to the nearest
    /// ancestor split matching `dir.axis()`.
    pub fn resize_focused(&mut self, dir: Direction, delta_percent: f32) -> bool {
        let Some(focused) = self.focused_window() else {
            return false;
        };

        if self.window_mode(focused) == Some(WindowMode::Floating) {
            let Some(mon) = self
                .monitors
                .iter()
                .find(|m| m.id == self.focused_monitor)
                .copied()
            else {
                return false;
            };
            let usable = self.usable_rect_for_monitor(&mon);
            let mon_w = usable.width.max(240);
            let mon_h = usable.height.max(240);
            let (fw, fh) = self
                .floating_sizes
                .get(&focused)
                .copied()
                .unwrap_or_else(|| {
                    (
                        (mon_w as f32 * 0.65).round() as i32,
                        (mon_h as f32 * 0.65).round() as i32,
                    )
                });

            let (new_w, new_h) = match dir.axis() {
                SplitAxis::Horizontal => (
                    (fw + (mon_w as f32 * delta_percent).round() as i32).clamp(240, mon_w),
                    fh,
                ),
                SplitAxis::Vertical => (
                    fw,
                    (fh + (mon_h as f32 * delta_percent).round() as i32).clamp(240, mon_h),
                ),
            };
            self.floating_sizes.insert(focused, (new_w, new_h));
            return true;
        }

        let Some(ws_name) = self.active_workspaces.get(&self.focused_monitor).cloned() else {
            return false;
        };
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.name == ws_name) else {
            return false;
        };
        let Some(root) = ws.root.as_mut() else {
            return false;
        };
        resize_in_tree(root, focused, dir, delta_percent)
    }

    /// Switches to workspace `name`. Respects `bound_monitor` if that monitor exists; otherwise
    /// activates `name` on `focused_monitor` (swapping if `name` was active on another monitor).
    pub fn switch_workspace(&mut self, name: &str) -> bool {
        let Some(ws_idx) = self.workspaces.iter().position(|w| w.name == name) else {
            return false;
        };
        let bound = self.workspaces[ws_idx].bound_monitor;

        if let Some(m_idx) = bound
            && self.monitors.iter().any(|m| m.id == MonitorId(m_idx))
        {
            let target_mon = MonitorId(m_idx);
            self.active_workspaces.insert(target_mon, name.to_owned());
            self.focused_monitor = target_mon;
            return true;
        }

        let target_mon = self.focused_monitor;
        let previous = self.active_workspaces.get(&target_mon).cloned();

        // If `name` is currently displayed on another monitor, swap it with `previous`.
        let other_mon = self
            .active_workspaces
            .iter()
            .find(|(m, active)| **m != target_mon && active.as_str() == name)
            .map(|(m, _)| *m);

        if let Some(other) = other_mon
            && let Some(prev_name) = previous
        {
            self.active_workspaces.insert(other, prev_name);
        }

        self.active_workspaces.insert(target_mon, name.to_owned());
        true
    }

    /// Moves the currently focused window to workspace `name`.
    pub fn move_focused_to_workspace(&mut self, name: &str) -> bool {
        if !self.workspaces.iter().any(|w| w.name == name) {
            return false;
        }
        let Some(focused) = self.focused_window() else {
            return false;
        };
        let current_ws = self
            .workspaces
            .iter()
            .find(|w| w.contains(focused))
            .map(|w| w.name.clone());
        if current_ws.as_deref() == Some(name) {
            return true;
        }

        let mode = self
            .window_modes
            .get(&focused)
            .copied()
            .unwrap_or(WindowMode::Tiling);
        let saved_size = self.floating_sizes.get(&focused).copied();

        if !self.remove_window(focused) {
            return false;
        }
        if let Some((w, h)) = saved_size {
            self.floating_sizes.insert(focused, (w, h));
        }
        self.insert_window_on_workspace(focused, name, mode)
    }

    /// Computes exact pixel rectangles for all visible windows (tiled + centered floating +
    /// fullscreen) on `monitor_id`'s active workspace.
    pub fn compute_layout(&self, monitor_id: MonitorId) -> Vec<(WindowId, Rect)> {
        let Some(mon) = self.monitors.iter().find(|m| m.id == monitor_id) else {
            return Vec::new();
        };
        let Some(ws) = self.active_workspace(monitor_id) else {
            return Vec::new();
        };

        let mut placements = self.compute_tiled_layout(monitor_id);
        let usable = self.usable_rect_for_monitor(mon);

        for &win in &ws.floating {
            let mode = self
                .window_modes
                .get(&win)
                .copied()
                .unwrap_or(WindowMode::Floating);
            if mode == WindowMode::Minimized {
                continue;
            }
            if mode == WindowMode::Fullscreen {
                placements.push((win, mon.work_area));
                continue;
            }
            let (fw, fh) = self.floating_sizes.get(&win).copied().unwrap_or_else(|| {
                (
                    (usable.width as f32 * 0.65).round() as i32,
                    (usable.height as f32 * 0.65).round() as i32,
                )
            });
            placements.push((win, usable.centered_subrect(fw, fh)));
        }

        placements
    }

    /// Returns all windows currently on active workspaces across all monitors (excluding minimized).
    pub fn visible_windows(&self) -> Vec<WindowId> {
        let mut out = Vec::new();
        for mon in &self.monitors {
            if let Some(ws) = self.active_workspace(mon.id) {
                for win in ws.all_windows() {
                    if self.window_modes.get(&win).copied() != Some(WindowMode::Minimized) {
                        out.push(win);
                    }
                }
            }
        }
        out
    }

    /// Returns all windows managed across all workspaces.
    pub fn all_windows(&self) -> Vec<WindowId> {
        let mut out = Vec::new();
        for ws in &self.workspaces {
            out.extend(ws.all_windows());
        }
        out
    }

    /// Produces [`WorkspaceInfo`] snapshots for the shell bar / UI.
    pub fn workspace_snapshots(&self) -> Vec<WorkspaceInfo> {
        let focused_ws_name = self.active_workspaces.get(&self.focused_monitor);
        self.workspaces
            .iter()
            .map(|ws| WorkspaceInfo {
                id: ws.name.clone(),
                name: ws.name.clone(),
                is_focused: focused_ws_name == Some(&ws.name),
                window_count: ws.window_count(),
            })
            .collect()
    }

    fn usable_rect_for_monitor(&self, mon: &MonitorRect) -> Rect {
        let top_bar = self
            .reserved_top_bar_height
            .min(mon.work_area.height.max(0));
        let after_bar = Rect::new(
            mon.work_area.x,
            mon.work_area.y + top_bar,
            mon.work_area.width,
            (mon.work_area.height - top_bar).max(0),
        );
        let outer = if self.scale_with_dpi {
            scale_insets(self.outer_gap, mon.dpi_scale)
        } else {
            self.outer_gap
        };
        after_bar.inset(outer)
    }

    fn compute_tiled_layout(&self, monitor_id: MonitorId) -> Vec<(WindowId, Rect)> {
        let Some(mon) = self.monitors.iter().find(|m| m.id == monitor_id) else {
            return Vec::new();
        };
        let Some(ws) = self.active_workspace(monitor_id) else {
            return Vec::new();
        };
        let Some(root) = &ws.root else {
            return Vec::new();
        };

        let usable = self.usable_rect_for_monitor(mon);
        let gap = scale_gap(self.inner_gap, mon.dpi_scale, self.scale_with_dpi);
        let mut out = Vec::new();
        layout_node(
            root,
            usable,
            gap,
            &self.window_modes,
            mon.work_area,
            &mut out,
        );
        out
    }

    fn find_adjacent_monitor(&self, from: MonitorId, dir: Direction) -> Option<&MonitorRect> {
        let src = self.monitors.iter().find(|m| m.id == from)?.work_area;
        let (scx, scy) = src.center();
        let mut best: Option<(i64, &MonitorRect)> = None;

        for cand in &self.monitors {
            if cand.id == from {
                continue;
            }
            let rect = cand.work_area;
            let (ccx, ccy) = rect.center();
            let in_dir = match dir {
                Direction::Left => ccx < scx,
                Direction::Right => ccx > scx,
                Direction::Up => ccy < scy,
                Direction::Down => ccy > scy,
            };
            if !in_dir {
                continue;
            }

            let ortho_overlap = match dir.axis() {
                SplitAxis::Horizontal => {
                    (src.bottom().min(rect.bottom()) - src.y.max(rect.y)).max(0)
                }
                SplitAxis::Vertical => (src.right().min(rect.right()) - src.x.max(rect.x)).max(0),
            };
            let primary_dist = match dir {
                Direction::Left | Direction::Right => i64::from((ccx - scx).abs()),
                Direction::Up | Direction::Down => i64::from((ccy - scy).abs()),
            };
            let secondary_dist = match dir.axis() {
                SplitAxis::Horizontal => i64::from((ccy - scy).abs()),
                SplitAxis::Vertical => i64::from((ccx - scx).abs()),
            };

            let penalty = if ortho_overlap > 0 { 0 } else { 1_000_000 };
            let score = penalty + primary_dist * 10 + secondary_dist;
            if best.is_none_or(|(best_score, _)| score < best_score) {
                best = Some((score, cand));
            }
        }

        best.map(|(_, mon)| mon)
    }

    fn preferred_split_axis_for_workspace(&self, workspace_name: &str) -> SplitAxis {
        let Some((&mon_id, _)) = self
            .active_workspaces
            .iter()
            .find(|(_, active)| active.as_str() == workspace_name)
        else {
            return SplitAxis::Horizontal;
        };
        let Some(ws) = self.workspaces.iter().find(|w| w.name == workspace_name) else {
            return SplitAxis::Horizontal;
        };
        if let Some(focused) = ws.focused {
            let rects = self.compute_tiled_layout(mon_id);
            if let Some((_, rect)) = rects.iter().find(|(w, _)| *w == focused) {
                return if rect.width >= rect.height {
                    SplitAxis::Horizontal
                } else {
                    SplitAxis::Vertical
                };
            }
        }
        SplitAxis::Horizontal
    }
}

fn layout_node(
    node: &LayoutNode,
    rect: Rect,
    gap: i32,
    modes: &HashMap<WindowId, WindowMode>,
    full_work_area: Rect,
    out: &mut Vec<(WindowId, Rect)>,
) {
    match node {
        LayoutNode::Leaf(win) => {
            let mode = modes.get(win).copied().unwrap_or(WindowMode::Tiling);
            match mode {
                WindowMode::Minimized => {}
                WindowMode::Fullscreen => out.push((*win, full_work_area)),
                WindowMode::Tiling | WindowMode::Floating => out.push((*win, rect)),
            }
        }
        LayoutNode::Split { axis, children } => {
            // Filter out branches whose leaves are all minimized so remaining panes expand.
            let active_children: Vec<&(f32, LayoutNode)> = children
                .iter()
                .filter(|(_, child)| has_visible_leaf(child, modes))
                .collect();
            if active_children.is_empty() {
                return;
            }
            let ratios: Vec<f32> = active_children.iter().map(|(r, _)| *r).collect();
            let subrects = rect.split(*axis, &ratios, gap);
            for ((_, child), subrect) in active_children.into_iter().zip(subrects) {
                layout_node(child, subrect, gap, modes, full_work_area, out);
            }
        }
    }
}

fn has_visible_leaf(node: &LayoutNode, modes: &HashMap<WindowId, WindowMode>) -> bool {
    match node {
        LayoutNode::Leaf(w) => modes.get(w).copied() != Some(WindowMode::Minimized),
        LayoutNode::Split { children, .. } => {
            children.iter().any(|(_, c)| has_visible_leaf(c, modes))
        }
    }
}

fn insert_into_tree(
    node: LayoutNode,
    target: Option<WindowId>,
    new_win: WindowId,
    axis: SplitAxis,
) -> LayoutNode {
    match node {
        LayoutNode::Leaf(existing) => {
            if target.is_none() || target == Some(existing) {
                LayoutNode::Split {
                    axis,
                    children: vec![
                        (0.5, LayoutNode::Leaf(existing)),
                        (0.5, LayoutNode::Leaf(new_win)),
                    ],
                }
            } else {
                LayoutNode::Leaf(existing)
            }
        }
        LayoutNode::Split {
            axis: node_axis,
            mut children,
        } => {
            if let Some(t) = target
                && let Some((_, child)) = children.iter_mut().find(|(_, c)| c.contains(t))
            {
                let owned = std::mem::replace(child, LayoutNode::Leaf(new_win));
                *child = insert_into_tree(owned, Some(t), new_win, axis);
                return LayoutNode::Split {
                    axis: node_axis,
                    children,
                };
            }
            LayoutNode::Split {
                axis,
                children: vec![
                    (
                        0.5,
                        LayoutNode::Split {
                            axis: node_axis,
                            children,
                        },
                    ),
                    (0.5, LayoutNode::Leaf(new_win)),
                ],
            }
        }
    }
}

fn remove_from_tree(node: LayoutNode, target: WindowId) -> (Option<LayoutNode>, bool) {
    match node {
        LayoutNode::Leaf(id) => {
            if id == target {
                (None, true)
            } else {
                (Some(LayoutNode::Leaf(id)), false)
            }
        }
        LayoutNode::Split { axis, children } => {
            let mut removed = false;
            let mut remaining = Vec::with_capacity(children.len());
            for (ratio, child) in children {
                let (next_child, did_remove) = remove_from_tree(child, target);
                if did_remove {
                    removed = true;
                }
                if let Some(c) = next_child {
                    remaining.push((ratio, c));
                }
            }
            if remaining.is_empty() {
                (None, removed)
            } else if remaining.len() == 1 {
                let (_, only) = remaining.remove(0);
                (Some(only), removed)
            } else {
                normalize_ratios(&mut remaining);
                (
                    Some(LayoutNode::Split {
                        axis,
                        children: remaining,
                    }),
                    removed,
                )
            }
        }
    }
}

fn normalize_ratios(children: &mut [(f32, LayoutNode)]) {
    let sum: f32 = children.iter().map(|(r, _)| (*r).max(0.0)).sum();
    if sum > f32::EPSILON {
        for (r, _) in children.iter_mut() {
            *r = (*r).max(0.0) / sum;
        }
    } else if !children.is_empty() {
        let even = 1.0 / children.len() as f32;
        for (r, _) in children.iter_mut() {
            *r = even;
        }
    }
}

fn swap_leaves(node: &mut LayoutNode, a: WindowId, b: WindowId) -> bool {
    if a == b {
        return false;
    }
    let mut swapped_a = false;
    let mut swapped_b = false;
    swap_leaves_inner(node, a, b, &mut swapped_a, &mut swapped_b);
    swapped_a && swapped_b
}

fn swap_leaves_inner(
    node: &mut LayoutNode,
    a: WindowId,
    b: WindowId,
    swapped_a: &mut bool,
    swapped_b: &mut bool,
) {
    match node {
        LayoutNode::Leaf(id) => {
            if *id == a {
                *id = b;
                *swapped_a = true;
            } else if *id == b {
                *id = a;
                *swapped_b = true;
            }
        }
        LayoutNode::Split { children, .. } => {
            for (_, child) in children {
                swap_leaves_inner(child, a, b, swapped_a, swapped_b);
            }
        }
    }
}

fn toggle_parent_split_axis(node: &mut LayoutNode, target: WindowId) -> bool {
    let LayoutNode::Split { axis, children } = node else {
        return false;
    };
    for (_, child) in children.iter_mut() {
        if child.contains(target) {
            if matches!(child, LayoutNode::Split { .. }) && toggle_parent_split_axis(child, target)
            {
                return true;
            }
            *axis = axis.toggled();
            return true;
        }
    }
    false
}

fn resize_in_tree(
    node: &mut LayoutNode,
    target: WindowId,
    dir: Direction,
    delta_percent: f32,
) -> bool {
    let LayoutNode::Split { axis, children } = node else {
        return false;
    };

    let Some(child_idx) = children.iter().position(|(_, c)| c.contains(target)) else {
        return false;
    };

    // Walk bottom-up: prefer the deepest descendant split matching `dir.axis()` first.
    if resize_in_tree(&mut children[child_idx].1, target, dir, delta_percent) {
        return true;
    }

    if *axis != dir.axis() || children.len() < 2 {
        return false;
    }

    normalize_ratios(children);

    let sibling_count = (children.len() - 1) as f32;
    let min_weight = 0.08f32.min(1.0 / (children.len() as f32 * 2.0));
    let max_weight = (1.0 - min_weight * sibling_count).max(min_weight);
    let old_weight = children[child_idx].0;
    let new_weight = (old_weight + delta_percent).clamp(min_weight, max_weight);
    let actual_delta = new_weight - old_weight;
    let sibling_delta = -actual_delta / sibling_count;

    children[child_idx].0 = new_weight;
    for (idx, (weight, _)) in children.iter_mut().enumerate() {
        if idx != child_idx {
            *weight = (*weight + sibling_delta).max(min_weight);
        }
    }
    normalize_ratios(children);
    true
}

fn find_directional_neighbor(
    rects: &[(WindowId, Rect)],
    focused: WindowId,
    dir: Direction,
) -> Option<WindowId> {
    let (_, src) = rects.iter().find(|(w, _)| *w == focused)?;
    let (scx, scy) = src.center();

    let mut best: Option<(i64, WindowId)> = None;

    for &(cand, rect) in rects {
        if cand == focused {
            continue;
        }
        let (ccx, ccy) = rect.center();
        let in_dir = match dir {
            Direction::Left => ccx < scx,
            Direction::Right => ccx > scx,
            Direction::Up => ccy < scy,
            Direction::Down => ccy > scy,
        };
        if !in_dir {
            continue;
        }

        let ortho_overlap = match dir.axis() {
            SplitAxis::Horizontal => (src.bottom().min(rect.bottom()) - src.y.max(rect.y)).max(0),
            SplitAxis::Vertical => (src.right().min(rect.right()) - src.x.max(rect.x)).max(0),
        };

        let primary_dist = match dir {
            Direction::Left => i64::from((scx - ccx).abs()),
            Direction::Right => i64::from((ccx - scx).abs()),
            Direction::Up => i64::from((scy - ccy).abs()),
            Direction::Down => i64::from((ccy - scy).abs()),
        };
        let secondary_dist = match dir.axis() {
            SplitAxis::Horizontal => i64::from((ccy - scy).abs()),
            SplitAxis::Vertical => i64::from((ccx - scx).abs()),
        };

        let penalty = if ortho_overlap > 0 { 0 } else { 1_000_000 };
        let score = penalty + primary_dist * 10 + secondary_dist;

        if best.is_none_or(|(best_score, _)| score < best_score) {
            best = Some((score, cand));
        }
    }

    best.map(|(_, id)| id)
}
