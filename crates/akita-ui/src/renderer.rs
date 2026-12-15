//! Native Direct2D + DirectWrite + `DirectComposition` renderer for `akita-shell`.

use std::mem::ManuallyDrop;

use akita_core::events::{HudKind, HudToast};
use akita_core::state::{ActivePanel, LocalAiStatus, SearchResultItem, ShellState};
use akita_core::theme::{Color, ThemePalette};
use chrono::Local;
use thiserror::Error;
use windows::Win32::Foundation::{FALSE, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_POINT_2F, D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_ROUNDED_RECT, D2D1CreateFactory, ID2D1Bitmap1,
    ID2D1Device, ID2D1DeviceContext, ID2D1Factory1, ID2D1PathGeometry, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2,
    IDXGISurface, IDXGISwapChain1,
};
use windows_core::{Interface, PCWSTR, w};

use crate::layout::{BarLayout, HitTarget, PanelLayout, UiRect};

/// Errors produced by the Direct2D / `DirectComposition` renderer.
#[derive(Debug, Error)]
pub enum UiError {
    #[error("Win32/DirectX error: {0}")]
    Win32(#[from] windows_core::Error),
    #[error("invalid render target dimensions: {width}x{height}")]
    InvalidDimensions { width: u32, height: u32 },
}

/// Optional transient/auxiliary data supplied alongside [`ShellState`] for rendering.
#[derive(Debug, Clone, Default)]
pub struct UiExtraData {
    pub search_query: String,
    pub search_results: Vec<SearchResultItem>,
    pub quota_30d_buckets: Vec<(String, f32)>,
    pub expected_pace_markers: Vec<f32>,
    pub local_ai_sparkline: Vec<f32>,
    pub hud_toast: Option<HudToast>,
    pub available_models: Vec<String>,
    pub clock_text: Option<String>,
}

/// Hardware-accelerated Direct2D + DirectWrite + `DirectComposition` renderer.
pub struct D2DRenderer {
    width: u32,
    height: u32,
    _d3d_device: ID3D11Device,
    d2d_factory: ID2D1Factory1,
    _d2d_device: ID2D1Device,
    d2d_context: ID2D1DeviceContext,
    _dwrite_factory: IDWriteFactory,
    text_regular: IDWriteTextFormat,
    text_semibold: IDWriteTextFormat,
    text_small: IDWriteTextFormat,
    text_center_semibold: IDWriteTextFormat,
    text_right_regular: IDWriteTextFormat,
    text_clock: IDWriteTextFormat,
    text_icon: IDWriteTextFormat,
    swap_chain: IDXGISwapChain1,
    target_bitmap: Option<ID2D1Bitmap1>,
    dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    brush: ID2D1SolidColorBrush,
}

impl D2DRenderer {
    /// Creates a `Direct3D11` + Direct2D + DirectWrite + `DirectComposition` pipeline bound to `hwnd`.
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self, UiError> {
        if width == 0 || height == 0 {
            return Err(UiError::InvalidDimensions { width, height });
        }

        let d3d_device = create_d3d11_device()?;
        let dxgi_device: IDXGIDevice = d3d_device.cast()?;

        // SAFETY: `dxgi_device` is a valid COM interface obtained from `d3d_device`.
        let dxgi_adapter = unsafe { dxgi_device.GetAdapter()? };
        // SAFETY: `dxgi_adapter` is a valid DXGI adapter whose parent is `IDXGIFactory2`.
        let dxgi_factory: IDXGIFactory2 = unsafe { dxgi_adapter.GetParent()? };

        // SAFETY: Single-threaded D2D1 factory creation with default options.
        let d2d_factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        // SAFETY: `dxgi_device` is a valid BGRA-capable DXGI device.
        let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device)? };
        // SAFETY: `d2d_device` is valid and `D2D1_DEVICE_CONTEXT_OPTIONS_NONE` is valid.
        let d2d_context =
            unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? };

        // SAFETY: Shared DirectWrite factory creation.
        let dwrite_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };

        let text_regular = create_text_format(
            &dwrite_factory,
            w!("Segoe UI Variable Text"),
            12.0,
            DWRITE_FONT_WEIGHT_REGULAR,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let text_semibold = create_text_format(
            &dwrite_factory,
            w!("Segoe UI Variable Text"),
            12.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let text_small = create_text_format(
            &dwrite_factory,
            w!("Segoe UI Variable Text"),
            11.0,
            DWRITE_FONT_WEIGHT_REGULAR,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let text_center_semibold = create_text_format(
            &dwrite_factory,
            w!("Segoe UI Variable Text"),
            12.0,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?;
        let text_right_regular = create_text_format(
            &dwrite_factory,
            w!("Segoe UI Variable Text"),
            11.0,
            DWRITE_FONT_WEIGHT_REGULAR,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?;
        let text_clock = create_text_format(
            &dwrite_factory,
            w!("Segoe UI Variable Display"),
            13.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?;
        let icon_family = if has_font_family(&dwrite_factory, w!("Segoe Fluent Icons")) {
            w!("Segoe Fluent Icons")
        } else {
            w!("Segoe MDL2 Assets")
        };
        let text_icon = create_text_format(
            &dwrite_factory,
            icon_family,
            13.0,
            DWRITE_FONT_WEIGHT_REGULAR,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?;

        let swap_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: FALSE,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        // SAFETY: `dxgi_factory` and `dxgi_device` are valid; `swap_desc` uses valid composition flags.
        let swap_chain = unsafe {
            dxgi_factory.CreateSwapChainForComposition(&dxgi_device, &raw const swap_desc, None)?
        };

        let target_bitmap = create_target_bitmap(&d2d_context, &swap_chain)?;
        // SAFETY: `target_bitmap` is a valid D2D1 target bitmap matching the context.
        unsafe {
            d2d_context.SetTarget(&target_bitmap);
        }

        // SAFETY: `dxgi_device` is valid for DirectComposition device creation.
        let dcomp_device: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi_device)? };
        // SAFETY: `hwnd` is a valid window handle supplied by the caller.
        let dcomp_target = unsafe { dcomp_device.CreateTargetForHwnd(hwnd, true)? };
        // SAFETY: `dcomp_device` is valid.
        let dcomp_visual = unsafe { dcomp_device.CreateVisual()? };
        // SAFETY: `swap_chain` is a composition swap chain and `dcomp_visual`/`dcomp_target` are valid.
        unsafe {
            dcomp_visual.SetContent(&swap_chain)?;
            dcomp_target.SetRoot(&dcomp_visual)?;
            dcomp_device.Commit()?;
        }

        let initial_color = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        // SAFETY: `d2d_context` is valid.
        let brush = unsafe { d2d_context.CreateSolidColorBrush(&raw const initial_color, None)? };

        Ok(Self {
            width,
            height,
            _d3d_device: d3d_device,
            d2d_factory,
            _d2d_device: d2d_device,
            d2d_context,
            _dwrite_factory: dwrite_factory,
            text_regular,
            text_semibold,
            text_small,
            text_center_semibold,
            text_right_regular,
            text_clock,
            text_icon,
            swap_chain,
            target_bitmap: Some(target_bitmap),
            dcomp_device,
            _dcomp_target: dcomp_target,
            _dcomp_visual: dcomp_visual,
            brush,
        })
    }

    /// Resizes the DXGI composition swap chain and rebinds the Direct2D target bitmap.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), UiError> {
        if width == 0 || height == 0 {
            return Err(UiError::InvalidDimensions { width, height });
        }
        if width == self.width && height == self.height {
            return Ok(());
        }

        // SAFETY: Detaching the target bitmap before resizing the swap chain buffers.
        unsafe {
            self.d2d_context.SetTarget(None);
        }
        self.target_bitmap = None;

        // SAFETY: All references to swap chain back buffers have been released above.
        unsafe {
            self.swap_chain.ResizeBuffers(
                2,
                width,
                height,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_SWAP_CHAIN_FLAG(0),
            )?;
        }

        let bitmap = create_target_bitmap(&self.d2d_context, &self.swap_chain)?;
        // SAFETY: `bitmap` was created from the resized swap chain back buffer.
        unsafe {
            self.d2d_context.SetTarget(&bitmap);
        }
        self.target_bitmap = Some(bitmap);
        self.width = width;
        self.height = height;
        Ok(())
    }

    /// Renders the 3 floating islands, center Dynamic Island notch, and active panel, then presents.
    ///
    /// Returns the combined list of interactive [`HitTarget`]s for pointer hit-testing.
    pub fn render(
        &mut self,
        state: &ShellState,
        palette: &ThemePalette,
        extra: &UiExtraData,
        pill_expand: f32,
    ) -> Result<Vec<HitTarget>, UiError> {
        let w = self.width as f32;
        let h = self.height as f32;

        let bar = BarLayout::compute(w, h, state, pill_expand);
        let panel = PanelLayout::compute(
            w,
            h,
            state,
            &extra.search_results,
            &extra.expected_pace_markers,
            &extra.available_models,
        );

        let transparent = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };

        // SAFETY: `d2d_context` has a valid target bitmap and `BeginDraw`/`EndDraw` are paired.
        unsafe {
            self.d2d_context.BeginDraw();
            self.d2d_context.Clear(Some(&raw const transparent));
        }

        self.draw_islands(&bar, state, palette, extra);
        if let Some(ref p) = panel {
            self.draw_panel(p, state, palette, extra);
        }

        // SAFETY: Paired with `BeginDraw` above.
        unsafe {
            self.d2d_context.EndDraw(None, None)?;
        }

        // SAFETY: Swap chain is valid and we present with vsync interval 1.
        unsafe {
            self.swap_chain.Present(1, DXGI_PRESENT(0)).ok()?;
            self.dcomp_device.Commit()?;
        }

        let mut all_targets = bar.hit_targets;
        if let Some(p) = panel {
            all_targets.extend(p.hit_targets);
        }
        Ok(all_targets)
    }

    fn draw_islands(
        &self,
        bar: &BarLayout,
        state: &ShellState,
        palette: &ThemePalette,
        extra: &UiExtraData,
    ) {
        let (island_bg, island_border) = island_glass_colors(palette);
        let active_pill_bg = Color::new(255, 255, 255, 31);
        let muted_ink = Color::new(255, 255, 255, 148);

        // --- 1. Left Floating Island ("秋田" + divider + workspaces) ---
        self.fill_rounded_rect(bar.left_island_rect, 15.0, island_bg);
        self.stroke_rounded_rect(bar.left_island_rect, 15.0, island_border, 1.0);

        if state.active_panel == ActivePanel::Launcher {
            self.fill_rounded_rect(bar.akita_label_rect, 11.0, active_pill_bg);
        }
        self.draw_text(
            "秋田",
            bar.akita_label_rect,
            &self.text_center_semibold,
            palette.text_primary,
        );

        self.draw_line(
            bar.left_divider_x,
            bar.left_island_rect.y + 8.0,
            bar.left_divider_x,
            bar.left_island_rect.bottom() - 8.0,
            Color::new(255, 255, 255, 30),
            1.0,
        );

        for (rect, ws) in &bar.workspace_rects {
            if ws.is_focused {
                self.fill_rounded_rect(*rect, 11.0, palette.accent);
                self.draw_text(
                    &ws.name,
                    *rect,
                    &self.text_center_semibold,
                    Color::rgb(12, 14, 18),
                );
            } else {
                let fg = if ws.window_count > 0 {
                    palette.text_primary
                } else {
                    muted_ink
                };
                self.draw_text(&ws.name, *rect, &self.text_center_semibold, fg);
            }
        }

        // --- 2. Center Dynamic Island / Notch (y = 0, concave ears + rounded bottom r = 16) ---
        let (notch_bg, notch_border) = notch_glass_colors(palette);
        let notch_stroke = if let Some(ref toast) = extra.hud_toast {
            toast_accent_color(toast.kind, palette)
        } else {
            notch_border
        };
        if let Ok(geo) = self.create_notch_geometry(bar.pill_rect, 16.0, 8.0) {
            self.set_brush_color(notch_bg);
            // SAFETY: Inside `BeginDraw`/`EndDraw` with valid path geometry and brush.
            unsafe {
                self.d2d_context.FillGeometry(&geo, &self.brush, None);
            }
            self.set_brush_color(notch_stroke);
            // SAFETY: Inside `BeginDraw`/`EndDraw` with valid path geometry and brush.
            unsafe {
                self.d2d_context.DrawGeometry(&geo, &self.brush, 1.0, None);
            }
        } else {
            self.fill_rounded_rect(bar.pill_rect, 16.0, notch_bg);
            self.stroke_rounded_rect(bar.pill_rect, 16.0, notch_stroke, 1.0);
        }

        self.draw_notch_contents(bar.pill_rect, state, palette, extra);

        // --- 3. Right Floating Island (CPU, AI Quota, Local AI, Audio, Theme) ---
        self.fill_rounded_rect(bar.right_island_rect, 15.0, island_bg);
        self.stroke_rounded_rect(bar.right_island_rect, 15.0, island_border, 1.0);

        // CPU / System
        if state.active_panel == ActivePanel::ControlCenter {
            self.fill_rounded_rect(bar.cpu_rect, 11.0, active_pill_bg);
        }
        let cpu_icon_rect = UiRect::new(bar.cpu_rect.x + 2.0, bar.cpu_rect.y, 18.0, bar.cpu_rect.h);
        let cpu_val_rect = UiRect::new(
            bar.cpu_rect.x + 19.0,
            bar.cpu_rect.y,
            (bar.cpu_rect.w - 21.0).max(0.0),
            bar.cpu_rect.h,
        );
        self.draw_text("\u{E9D9}", cpu_icon_rect, &self.text_icon, muted_ink);
        self.draw_text(
            &format!("{:.0}%", state.system.cpu_percent),
            cpu_val_rect,
            &self.text_regular,
            palette.text_primary,
        );

        // AI Quota
        if state.active_panel == ActivePanel::AiQuotas {
            self.fill_rounded_rect(bar.ai_quota_rect, 11.0, active_pill_bg);
        }
        let avg_remaining = compute_ai_remaining_percent(state);
        let quota_icon_rect = UiRect::new(
            bar.ai_quota_rect.x + 2.0,
            bar.ai_quota_rect.y,
            18.0,
            bar.ai_quota_rect.h,
        );
        let quota_val_rect = UiRect::new(
            bar.ai_quota_rect.x + 19.0,
            bar.ai_quota_rect.y,
            (bar.ai_quota_rect.w - 21.0).max(0.0),
            bar.ai_quota_rect.h,
        );
        self.draw_text("\u{E734}", quota_icon_rect, &self.text_icon, palette.accent);
        self.draw_text(
            &format!("{avg_remaining:.0}%"),
            quota_val_rect,
            &self.text_regular,
            palette.text_primary,
        );

        // Local AI status dot (+ tok/s only when Running)
        if state.active_panel == ActivePanel::LocalAi {
            self.fill_rounded_rect(bar.local_ai_rect, 11.0, active_pill_bg);
        }
        let local_dot_color = match state.local_ai.status {
            LocalAiStatus::Running => palette.success,
            LocalAiStatus::Starting => palette.warning,
            LocalAiStatus::Error => palette.danger,
            LocalAiStatus::Stopped => Color::new(255, 255, 255, 72),
        };
        if state.local_ai.status == LocalAiStatus::Running {
            let dot_rect = UiRect::new(
                bar.local_ai_rect.x + 7.0,
                bar.local_ai_rect.center_y() - 3.5,
                7.0,
                7.0,
            );
            self.fill_rounded_rect(dot_rect, 3.5, local_dot_color);
            let tps_rect = UiRect::new(
                dot_rect.right() + 5.0,
                bar.local_ai_rect.y,
                (bar.local_ai_rect.w - 20.0).max(0.0),
                bar.local_ai_rect.h,
            );
            self.draw_text(
                &format!("{:.1}t/s", state.local_ai.telemetry.tokens_per_sec),
                tps_rect,
                &self.text_regular,
                palette.text_primary,
            );
        } else {
            let dot_rect = UiRect::new(
                bar.local_ai_rect.center_x() - 3.5,
                bar.local_ai_rect.center_y() - 3.5,
                7.0,
                7.0,
            );
            self.fill_rounded_rect(dot_rect, 3.5, local_dot_color);
        }

        // Audio
        if state.active_panel == ActivePanel::AudioMixer {
            self.fill_rounded_rect(bar.audio_rect, 11.0, active_pill_bg);
        }
        let (audio_glyph, audio_icon_color, audio_val) = if state.audio.master_muted {
            ("\u{E74F}", palette.warning, "Mute".to_owned())
        } else {
            (
                "\u{E767}",
                muted_ink,
                format!("{}%", state.audio.master_volume_percent),
            )
        };
        let audio_icon_rect = UiRect::new(
            bar.audio_rect.x + 2.0,
            bar.audio_rect.y,
            18.0,
            bar.audio_rect.h,
        );
        let audio_val_rect = UiRect::new(
            bar.audio_rect.x + 20.0,
            bar.audio_rect.y,
            (bar.audio_rect.w - 22.0).max(0.0),
            bar.audio_rect.h,
        );
        self.draw_text(
            audio_glyph,
            audio_icon_rect,
            &self.text_icon,
            audio_icon_color,
        );
        self.draw_text(
            &audio_val,
            audio_val_rect,
            &self.text_regular,
            if state.audio.master_muted {
                palette.warning
            } else {
                palette.text_primary
            },
        );

        // Theme icon
        self.draw_text("\u{E790}", bar.theme_rect, &self.text_icon, palette.accent);
    }

    fn draw_notch_contents(
        &self,
        pill: UiRect,
        state: &ShellState,
        palette: &ThemePalette,
        extra: &UiExtraData,
    ) {
        let inner = pill.inset(14.0, 0.0);
        if let Some(ref toast) = extra.hud_toast {
            let accent = toast_accent_color(toast.kind, palette);
            let icon_rect = UiRect::new(inner.x, inner.y, 18.0, inner.h - 3.0);
            let title_rect = UiRect::new(
                icon_rect.right() + 6.0,
                inner.y,
                (inner.w - 24.0).max(0.0),
                inner.h - 3.0,
            );
            let label = match &toast.subtitle {
                Some(sub) => format!("{} · {}", toast.title, sub),
                None => toast.title.clone(),
            };
            self.draw_text(hud_glyph(toast.kind), icon_rect, &self.text_icon, accent);
            self.draw_text(
                &label,
                title_rect,
                &self.text_semibold,
                palette.text_primary,
            );

            let progress_rect =
                UiRect::new(inner.x + 8.0, pill.bottom() - 4.0, inner.w - 16.0, 2.0);
            self.fill_rounded_rect(progress_rect, 1.0, accent);
            return;
        }

        if state.media.is_playing && !state.media.title.is_empty() {
            // Mini-visualizer bars on the left of the notch.
            let bar_heights = [6.0_f32, 12.0, 8.0, 11.0];
            let viz_y_bottom = pill.center_y() + 6.0;
            for (i, bh) in bar_heights.iter().enumerate() {
                let bx = inner.x + (i as f32) * 4.5;
                let by = viz_y_bottom - *bh;
                self.fill_rounded_rect(UiRect::new(bx, by, 2.5, *bh), 1.25, palette.accent);
            }
            let title_rect =
                UiRect::new(inner.x + 24.0, inner.y, (inner.w - 24.0).max(0.0), inner.h);
            let media_text = if state.media.artist.is_empty() {
                state.media.title.clone()
            } else {
                format!("{} — {}", state.media.title, state.media.artist)
            };
            self.draw_text(
                &media_text,
                title_rect,
                &self.text_semibold,
                palette.text_primary,
            );
            return;
        }

        // Default notch state: muted date + bold crisp clock.
        let now = Local::now();
        let date_str = now.format("%b %d").to_string().to_lowercase();
        let clock_str = extra
            .clock_text
            .clone()
            .unwrap_or_else(|| now.format("%H:%M").to_string());

        let half_w = inner.w * 0.5;
        let date_rect = UiRect::new(inner.x, inner.y, (half_w - 6.0).max(0.0), inner.h);
        let clock_rect = UiRect::new(inner.x + half_w - 2.0, inner.y, half_w, inner.h);
        self.draw_text(
            &date_str,
            date_rect,
            &self.text_right_regular,
            Color::new(255, 255, 255, 145),
        );
        self.draw_text(
            &clock_str,
            clock_rect,
            &self.text_clock,
            palette.text_primary,
        );
    }

    fn draw_panel(
        &self,
        panel: &PanelLayout,
        state: &ShellState,
        palette: &ThemePalette,
        extra: &UiExtraData,
    ) {
        let (card_bg, card_border, nested_bg) = panel_glass_colors(palette);
        self.fill_rounded_rect(panel.card_rect, 22.0, card_bg);
        self.stroke_rounded_rect(panel.card_rect, 22.0, card_border, 1.0);

        let title = match panel.active_panel {
            ActivePanel::AudioMixer => "Audio Mixer & SoundSwitch",
            ActivePanel::AiQuotas => "AI Provider Quotas",
            ActivePanel::LocalAi => "Local AI Runtime",
            ActivePanel::Launcher => "Akita Launcher",
            ActivePanel::ControlCenter => "Oriel Control Center",
            ActivePanel::None => "",
        };
        self.draw_text(
            title,
            panel.header_rect,
            &self.text_semibold,
            palette.text_primary,
        );

        // Close button ("×").
        self.fill_rounded_rect(panel.close_rect, 12.0, nested_bg);
        self.draw_text(
            "×",
            panel.close_rect,
            &self.text_center_semibold,
            palette.text_secondary,
        );

        if let Some(ref audio) = panel.audio_panel {
            let mute_label = if state.audio.master_muted {
                format!(
                    "Master Muted ({}%) — Click to Unmute",
                    state.audio.master_volume_percent
                )
            } else {
                format!(
                    "Master Volume: {}% — Click to Mute",
                    state.audio.master_volume_percent
                )
            };
            self.fill_rounded_rect(audio.master_mute_rect, 14.0, nested_bg);
            self.draw_text(
                &mute_label,
                audio.master_mute_rect.inset(12.0, 0.0),
                &self.text_semibold,
                palette.text_primary,
            );

            for (rect, dev) in &audio.device_rows {
                let bg = if dev.is_default {
                    palette.accent_muted
                } else {
                    nested_bg
                };
                self.fill_rounded_rect(*rect, 14.0, bg);
                if dev.is_default {
                    self.stroke_rounded_rect(*rect, 14.0, palette.accent, 1.0);
                }
                let label = if dev.is_default {
                    format!("● {}", dev.name)
                } else {
                    dev.name.clone()
                };
                self.draw_text(
                    &label,
                    rect.inset(12.0, 0.0),
                    &self.text_regular,
                    palette.text_primary,
                );
            }

            for row in &audio.session_rows {
                self.fill_rounded_rect(row.row_rect, 14.0, nested_bg);
                let label_rect = UiRect::new(
                    row.row_rect.x + 12.0,
                    row.row_rect.y,
                    (row.bar_rect.x - row.row_rect.x - 18.0).max(40.0),
                    row.row_rect.h,
                );
                self.draw_text(
                    &row.session.app_name,
                    label_rect,
                    &self.text_regular,
                    palette.text_primary,
                );
                self.fill_rounded_rect(row.bar_rect, 6.0, Color::new(255, 255, 255, 20));
                let fill_w = row.bar_rect.w * (f32::from(row.session.volume_percent) / 100.0);
                let fill_rect = UiRect::new(row.bar_rect.x, row.bar_rect.y, fill_w, row.bar_rect.h);
                self.fill_rounded_rect(fill_rect, 6.0, palette.accent);
            }
        }

        if let Some(ref quotas) = panel.ai_quotas_panel {
            for card in &quotas.provider_cards {
                self.fill_rounded_rect(card.card_rect, 14.0, nested_bg);
                let name_rect = UiRect::new(
                    card.card_rect.x + 12.0,
                    card.card_rect.y + 4.0,
                    card.card_rect.w - 24.0,
                    20.0,
                );
                self.draw_text(
                    &card.provider_name,
                    name_rect,
                    &self.text_semibold,
                    palette.text_primary,
                );

                for win in &card.windows {
                    let lbl_rect = UiRect::new(
                        win.bar_rect.x,
                        win.bar_rect.y - 13.0,
                        win.bar_rect.w * 0.6,
                        12.0,
                    );
                    let pct_rect =
                        UiRect::new(win.bar_rect.x, win.bar_rect.y - 13.0, win.bar_rect.w, 12.0);
                    self.draw_text(
                        &win.label,
                        lbl_rect,
                        &self.text_small,
                        palette.text_secondary,
                    );
                    self.draw_text(
                        &format!("{:.0}% used", win.used_percent),
                        pct_rect,
                        &self.text_right_regular,
                        palette.text_secondary,
                    );

                    self.fill_rounded_rect(win.bar_rect, 3.5, Color::new(255, 255, 255, 20));
                    let fill_w = win.bar_rect.w * (win.used_percent.clamp(0.0, 100.0) / 100.0);
                    let fill_rect =
                        UiRect::new(win.bar_rect.x, win.bar_rect.y, fill_w, win.bar_rect.h);
                    let fill_color = if win.used_percent > 85.0 {
                        palette.danger
                    } else {
                        palette.accent
                    };
                    self.fill_rounded_rect(fill_rect, 3.5, fill_color);

                    if let Some(mx) = win.pace_marker_x {
                        self.draw_line(
                            mx,
                            win.bar_rect.y - 2.0,
                            mx,
                            win.bar_rect.bottom() + 2.0,
                            palette.danger,
                            2.0,
                        );
                    }
                }
            }

            self.fill_rounded_rect(quotas.chart_rect, 14.0, nested_bg);
            if extra.quota_30d_buckets.is_empty() {
                self.draw_text(
                    "30-day usage history",
                    quotas.chart_rect,
                    &self.text_center_semibold,
                    palette.text_secondary,
                );
            } else {
                let n = extra.quota_30d_buckets.len().max(1) as f32;
                let inner = quotas.chart_rect.inset(10.0, 8.0);
                let slot_w = inner.w / n;
                let bar_w = (slot_w - 2.0).max(2.0);
                let max_val = extra
                    .quota_30d_buckets
                    .iter()
                    .map(|(_, v)| *v)
                    .fold(1.0_f32, f32::max);
                for (i, (_, val)) in extra.quota_30d_buckets.iter().enumerate() {
                    let frac = (*val / max_val).clamp(0.05, 1.0);
                    let bh = inner.h * frac;
                    let bx = inner.x + (i as f32) * slot_w;
                    let by = inner.bottom() - bh;
                    self.fill_rounded_rect(UiRect::new(bx, by, bar_w, bh), 2.0, palette.accent);
                }
            }
        }

        if let Some(ref local) = panel.local_ai_panel {
            for (rect, model, active) in &local.model_buttons {
                let bg = if *active {
                    palette.accent_muted
                } else {
                    nested_bg
                };
                self.fill_rounded_rect(*rect, 14.0, bg);
                if *active {
                    self.stroke_rounded_rect(*rect, 14.0, palette.accent, 1.0);
                }
                self.draw_text(
                    model,
                    rect.inset(12.0, 0.0),
                    &self.text_regular,
                    palette.text_primary,
                );
            }

            let is_running = matches!(
                state.local_ai.status,
                LocalAiStatus::Running | LocalAiStatus::Starting
            );
            let btn_bg = if is_running {
                palette.danger
            } else {
                palette.accent
            };
            let btn_label = if is_running {
                "Stop Local AI"
            } else {
                "Start Local AI"
            };
            self.fill_rounded_rect(local.toggle_button_rect, 14.0, btn_bg);
            self.draw_text(
                btn_label,
                local.toggle_button_rect,
                &self.text_center_semibold,
                Color::rgb(12, 14, 18),
            );

            let tel_text = format!(
                "{:.1} tok/s  ·  {} MB VRAM  ·  {} slots",
                state.local_ai.telemetry.tokens_per_sec,
                state.local_ai.telemetry.vram_used_mb,
                state.local_ai.telemetry.active_slots,
            );
            self.draw_text(
                &tel_text,
                local.telemetry_rect,
                &self.text_regular,
                palette.text_secondary,
            );

            self.fill_rounded_rect(local.sparkline_rect, 14.0, nested_bg);
            self.draw_sparkline(
                local.sparkline_rect.inset(10.0, 8.0),
                &extra.local_ai_sparkline,
                palette.accent,
            );
        }

        if let Some(ref launcher) = panel.launcher_panel {
            self.fill_rounded_rect(launcher.search_box_rect, 14.0, nested_bg);
            self.stroke_rounded_rect(launcher.search_box_rect, 14.0, palette.accent, 1.0);
            let query_display = if extra.search_query.is_empty() {
                "Type to search apps, files, commands…"
            } else {
                extra.search_query.as_str()
            };
            let query_fg = if extra.search_query.is_empty() {
                palette.text_secondary
            } else {
                palette.text_primary
            };
            self.draw_text(
                query_display,
                launcher.search_box_rect.inset(12.0, 0.0),
                &self.text_regular,
                query_fg,
            );

            for (rect, item) in &launcher.result_rows {
                self.fill_rounded_rect(*rect, 14.0, nested_bg);
                let title_rect = UiRect::new(rect.x + 12.0, rect.y + 3.0, rect.w - 94.0, 15.0);
                let sub_rect = UiRect::new(rect.x + 12.0, rect.y + 18.0, rect.w - 94.0, 13.0);
                let cat_rect = UiRect::new(rect.right() - 82.0, rect.y, 70.0, rect.h);
                self.draw_text(
                    &item.title,
                    title_rect,
                    &self.text_semibold,
                    palette.text_primary,
                );
                self.draw_text(
                    &item.subtitle,
                    sub_rect,
                    &self.text_small,
                    palette.text_secondary,
                );
                self.draw_text(
                    &item.category,
                    cat_rect,
                    &self.text_right_regular,
                    palette.accent,
                );
            }
        }

        if let Some(ref cc) = panel.control_center_panel {
            self.fill_rounded_rect(cc.stats_rect, 14.0, nested_bg);
            let media_line = if state.media.is_playing && !state.media.title.is_empty() {
                format!("♪ {} — {}", state.media.title, state.media.artist)
            } else {
                "No active media playback".to_owned()
            };
            let stats_text = format!(
                "{media_line}\nCPU {:.0}%  ·  RAM {:.1}/{:.1} GB",
                state.system.cpu_percent, state.system.ram_used_gb, state.system.ram_total_gb
            );
            self.draw_text(
                &stats_text,
                cc.stats_rect.inset(12.0, 4.0),
                &self.text_regular,
                palette.text_primary,
            );
            for (rect, label, _) in &cc.quick_toggles {
                self.fill_rounded_rect(*rect, 14.0, nested_bg);
                self.stroke_rounded_rect(*rect, 14.0, card_border, 1.0);
                self.draw_text(
                    label,
                    *rect,
                    &self.text_center_semibold,
                    palette.text_primary,
                );
            }
        }
    }

    fn create_notch_geometry(
        &self,
        rect: UiRect,
        bottom_radius: f32,
        ear_radius: f32,
    ) -> Result<ID2D1PathGeometry, windows_core::Error> {
        const KAPPA: f32 = 0.552_284_8;
        let er = ear_radius.min(rect.h * 0.35).max(2.0);
        let br = bottom_radius.min(rect.w * 0.4).min((rect.h - er).max(4.0));
        let x0 = rect.x;
        let y0 = rect.y;
        let x1 = rect.right();
        let y1 = rect.bottom();

        // SAFETY: `d2d_factory` is valid for creating path geometries.
        let geo = unsafe { self.d2d_factory.CreatePathGeometry()? };
        // SAFETY: `geo` is newly created and not yet opened.
        let sink = unsafe { geo.Open()? };

        // SAFETY: `sink` is open; figure/bezier/line calls are properly paired before `Close`.
        unsafe {
            sink.BeginFigure(D2D_POINT_2F { x: x0 - er, y: y0 }, D2D1_FIGURE_BEGIN_FILLED);
            // Left concave ear.
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x0 - er + er * KAPPA,
                    y: y0,
                },
                point2: D2D_POINT_2F {
                    x: x0,
                    y: y0 + er - er * KAPPA,
                },
                point3: D2D_POINT_2F { x: x0, y: y0 + er },
            });
            sink.AddLine(D2D_POINT_2F { x: x0, y: y1 - br });
            // Bottom-left rounded corner.
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x0,
                    y: y1 - br + br * KAPPA,
                },
                point2: D2D_POINT_2F {
                    x: x0 + br - br * KAPPA,
                    y: y1,
                },
                point3: D2D_POINT_2F { x: x0 + br, y: y1 },
            });
            sink.AddLine(D2D_POINT_2F { x: x1 - br, y: y1 });
            // Bottom-right rounded corner.
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x1 - br + br * KAPPA,
                    y: y1,
                },
                point2: D2D_POINT_2F {
                    x: x1,
                    y: y1 - br + br * KAPPA,
                },
                point3: D2D_POINT_2F { x: x1, y: y1 - br },
            });
            sink.AddLine(D2D_POINT_2F { x: x1, y: y0 + er });
            // Right concave ear.
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x1,
                    y: y0 + er - er * KAPPA,
                },
                point2: D2D_POINT_2F {
                    x: x1 + er - er * KAPPA,
                    y: y0,
                },
                point3: D2D_POINT_2F { x: x1 + er, y: y0 },
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }

        Ok(geo.into())
    }

    fn draw_sparkline(&self, rect: UiRect, samples: &[f32], color: Color) {
        if samples.len() < 2 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let max_v = samples.iter().copied().fold(1.0_f32, f32::max);
        let min_v = samples.iter().copied().fold(0.0_f32, f32::min);
        let span = (max_v - min_v).max(1.0);
        let step_x = rect.w / ((samples.len() - 1) as f32);

        for i in 0..(samples.len() - 1) {
            let x0 = rect.x + (i as f32) * step_x;
            let y0 = rect.bottom() - ((samples[i] - min_v) / span).clamp(0.0, 1.0) * rect.h;
            let x1 = rect.x + ((i + 1) as f32) * step_x;
            let y1 = rect.bottom() - ((samples[i + 1] - min_v) / span).clamp(0.0, 1.0) * rect.h;
            self.draw_line(x0, y0, x1, y1, color, 2.0);
        }
    }

    fn set_brush_color(&self, color: Color) {
        let [r, g, b, a] = color.to_d2d_rgba();
        let d2d_color = D2D1_COLOR_F { r, g, b, a };
        // SAFETY: `self.brush` is a valid `ID2D1SolidColorBrush`.
        unsafe {
            self.brush.SetColor(&raw const d2d_color);
        }
    }

    fn fill_rounded_rect(&self, rect: UiRect, radius: f32, color: Color) {
        self.set_brush_color(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(rect),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: Called inside `BeginDraw`/`EndDraw` with valid brush and rounded rect.
        unsafe {
            self.d2d_context
                .FillRoundedRectangle(&raw const rr, &self.brush);
        }
    }

    fn stroke_rounded_rect(&self, rect: UiRect, radius: f32, color: Color, stroke_width: f32) {
        self.set_brush_color(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(rect),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: Called inside `BeginDraw`/`EndDraw` with valid brush and rounded rect.
        unsafe {
            self.d2d_context
                .DrawRoundedRectangle(&raw const rr, &self.brush, stroke_width, None);
        }
    }

    fn draw_line(&self, x0: f32, y0: f32, x1: f32, y1: f32, color: Color, stroke_width: f32) {
        self.set_brush_color(color);
        let p0 = D2D_POINT_2F { x: x0, y: y0 };
        let p1 = D2D_POINT_2F { x: x1, y: y1 };
        // SAFETY: Called inside `BeginDraw`/`EndDraw` with valid brush.
        unsafe {
            self.d2d_context
                .DrawLine(p0, p1, &self.brush, stroke_width, None);
        }
    }

    fn draw_text(&self, text: &str, rect: UiRect, format: &IDWriteTextFormat, color: Color) {
        if text.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        self.set_brush_color(color);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let d2d_rect = to_d2d_rect(rect);
        // SAFETY: `wide` outlives the `DrawText` call; `format` and `self.brush` are valid.
        unsafe {
            self.d2d_context.DrawText(
                &wide,
                format,
                &raw const d2d_rect,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

fn island_glass_colors(palette: &ThemePalette) -> (Color, Color) {
    match palette.name.as_str() {
        "akita-oled" => (Color::new(5, 5, 7, 240), Color::new(255, 255, 255, 26)),
        "nothing" => (Color::new(17, 17, 17, 235), Color::new(255, 255, 255, 28)),
        _ => (Color::new(13, 14, 20, 214), Color::new(255, 255, 255, 26)),
    }
}

fn notch_glass_colors(palette: &ThemePalette) -> (Color, Color) {
    if palette.name == "akita-oled" {
        (Color::new(0, 0, 0, 255), Color::new(255, 255, 255, 23))
    } else {
        (Color::new(11, 12, 17, 230), Color::new(255, 255, 255, 23))
    }
}

fn panel_glass_colors(palette: &ThemePalette) -> (Color, Color, Color) {
    if palette.name == "akita-oled" {
        (
            Color::new(6, 6, 9, 245),
            Color::new(255, 255, 255, 28),
            Color::new(255, 255, 255, 13),
        )
    } else {
        (
            Color::new(14, 15, 21, 240),
            Color::new(255, 255, 255, 28),
            Color::new(255, 255, 255, 11),
        )
    }
}

fn hud_glyph(kind: HudKind) -> &'static str {
    match kind {
        HudKind::Audio => "\u{E767}",
        HudKind::Media => "\u{E8D6}",
        HudKind::Theme => "\u{E790}",
        HudKind::LocalAi => "\u{E99A}",
        HudKind::Warning => "\u{E7BA}",
        HudKind::Error => "\u{EA39}",
        HudKind::Info => "\u{E946}",
    }
}

fn to_d2d_rect(r: UiRect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn toast_accent_color(kind: HudKind, palette: &ThemePalette) -> Color {
    match kind {
        HudKind::Warning => palette.warning,
        HudKind::Error => palette.danger,
        HudKind::LocalAi => palette.success,
        HudKind::Info | HudKind::Audio | HudKind::Media | HudKind::Theme => palette.accent,
    }
}

fn compute_ai_remaining_percent(state: &ShellState) -> f32 {
    let mut sum = 0.0_f32;
    let mut count = 0usize;
    for provider in &state.ai_quotas.providers {
        for win in &provider.windows {
            sum += (100.0 - win.used_percent).clamp(0.0, 100.0);
            count += 1;
        }
    }
    if count == 0 {
        100.0
    } else {
        sum / (count as f32)
    }
}

fn create_d3d11_device() -> Result<ID3D11Device, UiError> {
    let mut device: Option<ID3D11Device> = None;
    // SAFETY: `D3D11CreateDevice` initializes `device` on success with valid flags.
    let hr = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&raw mut device),
            None,
            None,
        )
    };
    if hr.is_err() || device.is_none() {
        // Fallback to WARP software rasterizer if hardware adapter is unavailable.
        // SAFETY: `D3D11CreateDevice` with `D3D_DRIVER_TYPE_WARP` initializes `device`.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&raw mut device),
                None,
                None,
            )?;
        }
    }
    device
        .ok_or_else(|| UiError::Win32(windows_core::Error::from_hresult(windows_core::HRESULT(-1))))
}

fn create_target_bitmap(
    d2d_context: &ID2D1DeviceContext,
    swap_chain: &IDXGISwapChain1,
) -> Result<ID2D1Bitmap1, UiError> {
    // SAFETY: Back buffer 0 of a valid DXGI swap chain implements `IDXGISurface`.
    let surface: IDXGISurface = unsafe { swap_chain.GetBuffer(0)? };
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: ManuallyDrop::new(None),
    };
    // SAFETY: `surface` is a valid BGRA DXGI surface and `props` matches the swap chain pixel format.
    let bitmap =
        unsafe { d2d_context.CreateBitmapFromDxgiSurface(&surface, Some(&raw const props))? };
    Ok(bitmap)
}

fn has_font_family(dwrite_factory: &IDWriteFactory, family: PCWSTR) -> bool {
    let mut collection: Option<IDWriteFontCollection> = None;
    // SAFETY: `dwrite_factory` is valid and `collection` receives the system font collection.
    if unsafe { dwrite_factory.GetSystemFontCollection(&raw mut collection, false) }.is_err() {
        return false;
    }
    let Some(collection) = collection else {
        return false;
    };
    let mut index = 0u32;
    let mut exists = FALSE;
    // SAFETY: `family` is a valid null-terminated UTF-16 string and out-params are valid.
    unsafe { collection.FindFamilyName(family, &raw mut index, &raw mut exists) }.is_ok()
        && exists.as_bool()
}

fn create_text_format(
    dwrite_factory: &IDWriteFactory,
    family: PCWSTR,
    font_size: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    alignment: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
) -> Result<IDWriteTextFormat, UiError> {
    // SAFETY: `dwrite_factory` is valid and font family / locale strings are null-terminated UTF-16 literals.
    let fmt = unsafe {
        dwrite_factory.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            font_size,
            w!("en-US"),
        )?
    };
    // SAFETY: `fmt` is a valid `IDWriteTextFormat`.
    unsafe {
        fmt.SetTextAlignment(alignment)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
    }
    Ok(fmt)
}
