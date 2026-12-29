//! Authentic Gruvbox Material Smooth-grade native GPU floating glass UI.
//!
//! - True 144Hz GPU compositor spring animations (`GlassCard::animate_open` / `animate_to` / `animate_close`)
//!   with ZERO 16ms UI timers and ZERO per-frame `SetWindowRgn` calls!
//! - Rich Gruvbox Material layered palette: warm charcoal glass (`#282828` -> `#1d2021`) +
//!   raised inner sub-pills (`#32302f` with `#504945` rim) + distinct Gruvbox colors per module
//!   (red `#ea6962`, aqua `#7daea3`, yellow `#d8a657`, green `#a9b665`, purple `#d3869b`, cream `#ebdbb2`)
//! - Original Mado Shōji window logo (`窓`) top-left
//! - 2-line Center Media Pill (dead center of monitor) with real rounded album art + equalizer bars
//! - Crisp `Segoe UI Variable Text` (UI labels) + `Cascadia Mono` (tabular numbers/clock)
//! - AI quotas strictly show **% CONSUMIDO (used %)**

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::f32::consts::PI;
use std::hash::{Hash, Hasher};
use std::mem::ManuallyDrop;

use chrono::{Datelike, Local, NaiveDate};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE,
    D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1Bitmap1, ID2D1DeviceContext,
    ID2D1Factory, ID2D1Factory1, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, IDWriteTextLayout, IDWriteTypography,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_core::{HSTRING, w};

use crate::glass::{GlassCard, GlassEngine};
use crate::layout::UiRect;
use crate::renderer::UiError;

// Authentic Gruvbox Material Dark palette (layered depth + distinct colorful module accents!)
const COL_TEXT: D2D1_COLOR_F = rgba_c(0xeb, 0xdb, 0xb2, 0.98); // #ebdbb2 cream fg
const COL_TEXT2: D2D1_COLOR_F = rgba_c(0xdd, 0xc7, 0xa1, 0.92); // #ddc7a1 warm fg2
const COL_SUB: D2D1_COLOR_F = rgba_c(0xa8, 0x99, 0x84, 0.88); // #a89984 gray
const COL_FAINT: D2D1_COLOR_F = rgba_c(0x92, 0x83, 0x74, 0.65); // #928374 muted
const COL_DARK_INK: D2D1_COLOR_F = rgba_c(0x1d, 0x20, 0x21, 1.0); // #1d2021 dark ink
const COL_CHIP: D2D1_COLOR_F = rgba_c(0x36, 0x33, 0x31, 0.84); // #363331 raised Gruvbox chip
const COL_CHIP_HOV: D2D1_COLOR_F = rgba_c(0x46, 0x41, 0x3e, 0.90); // #46413e hovered chip
const COL_CHIP_RIM: D2D1_COLOR_F = rgba_c(0x66, 0x5c, 0x54, 0.45); // #665c54 subtle warm rim
const COL_CARD: D2D1_COLOR_F = rgba_c(0x32, 0x30, 0x2f, 0.72); // #32302f panel subcard
const COL_CARD_HOV: D2D1_COLOR_F = rgba_c(0x3c, 0x38, 0x36, 0.88); // #3c3836 panel hover
const COL_TRACK: D2D1_COLOR_F = rgba_c(0xeb, 0xdb, 0xb2, 0.13);

const COL_GOLD: D2D1_COLOR_F = rgba_c(0xd8, 0xa6, 0x57, 1.0); // #d8a657 yellow
const COL_GREEN: D2D1_COLOR_F = rgba_c(0xa9, 0xb6, 0x65, 1.0); // #a9b665 olive green
const COL_AQUA: D2D1_COLOR_F = rgba_c(0x7d, 0xae, 0xa3, 1.0); // #7daea3 aqua/blue
const COL_ORANGE: D2D1_COLOR_F = rgba_c(0xe7, 0x8a, 0x4e, 1.0); // #e78a4e orange
const COL_RED: D2D1_COLOR_F = rgba_c(0xea, 0x69, 0x62, 1.0); // #ea6962 coral red
const COL_PURPLE: D2D1_COLOR_F = rgba_c(0xd3, 0x86, 0x9b, 1.0); // #d3869b rose purple

const fn rgba_c(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (r as f32) / 255.0,
        g: (g as f32) / 255.0,
        b: (b as f32) / 255.0,
        a,
    }
}

#[derive(Debug, Clone)]
pub struct IconBgra {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Hash)]
pub struct SmoothAppGroup {
    pub id: String,
    pub label: String,
    pub hwnds: Vec<isize>,
    pub is_foreground: bool,
    pub all_minimized: bool,
}

#[derive(Debug, Clone, Hash)]
pub struct SmoothTrayItem {
    pub key: String,
    pub tip: String,
}

#[derive(Debug, Clone, Hash)]
pub struct SmoothAudioSession {
    pub pid: u32,
    pub name: String,
    pub icon_key: String,
    pub volume_percent: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Hash)]
pub struct SmoothTodoItem {
    pub id: String,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Hash)]
pub struct SmoothLocalAiItem {
    pub name: String,
    pub port: u16,
    pub running: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum SmoothPopover {
    #[default]
    None,
    Home,
    ControlCenter,
    Ai,
}

#[derive(Debug, Clone, Default)]
pub struct SmoothState {
    pub user_name: String,
    pub apps: Vec<SmoothAppGroup>,
    pub tray: Vec<SmoothTrayItem>,
    pub dragging_app: Option<usize>,
    pub dragging_tray: Option<usize>,
    pub media_title: String,
    pub media_artist: String,
    pub media_playing: bool,
    pub media_thumb_key: Option<String>,
    pub eq_phase: u8,
    pub cpu_percent: f32,
    pub cpu_history: VecDeque<f32>,
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub gpu_percent: Option<f32>,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
    pub agy_5h_used: Option<u8>,
    pub agy_7d_used: Option<u8>,
    pub oc_5h_used: Option<u8>,
    pub oc_7d_used: Option<u8>,
    pub oc_30d_used: Option<u8>,
    pub local_ai_items: Vec<SmoothLocalAiItem>,
    pub mouse_battery: Option<(u8, bool)>,
    pub keyboard_battery: Option<u8>,
    pub volume_percent: u8,
    pub muted: bool,
    pub audio_device: String,
    pub audio_sessions: Vec<SmoothAudioSession>,
    pub todos: Vec<SmoothTodoItem>,
    pub keyboard_lang: String,
    pub clock_text: String,
    pub date_text: String,
    pub full_date_text: String,
    pub autostart_enabled: bool,
    pub gaming_mode: bool,
    pub active_popover: SmoothPopover,
    pub toast: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Hash)]
pub enum SmoothHitTarget {
    #[default]
    None,
    StartBtn,
    AppGroup(usize),
    CenterPill,
    AiIsland,
    TrayIcon(usize),
    AudioChip,
    StatusArea,
    PowerBtn,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    TodoToggle(String),
    TileSoundSwitch,
    TileAutostart,
    TileWallpaper,
    TileGamingMode,
    MasterMuteBtn,
    MasterVolSlider,
    SessionVolSlider(u32),
    SessionMuteBtn(u32),
    ActionLock,
    ActionSleep,
    ActionSignout,
    ActionRestartMado,
    ActionOpenConfig,
    ActionReloadConfig,
    ActionRestoreTaskbar,
    ActionExitMado,
    LocalAiToggle(String),
}

#[derive(Debug, Clone)]
struct HitBox {
    rect: UiRect,
    target: SmoothHitTarget,
}

#[derive(Debug, Clone, Default)]
pub struct SmoothLayout {
    pub regions: Vec<(UiRect, f32)>,
    pub app_slot_rects: Vec<UiRect>,
    pub tray_slot_rects: Vec<UiRect>,
    pub master_vol_rect: Option<UiRect>,
    pub session_vol_rects: Vec<(u32, UiRect)>,
    hit_boxes: Vec<HitBox>,
}

impl SmoothLayout {
    pub fn hit_test(&self, x: f32, y: f32) -> SmoothHitTarget {
        for hb in self.hit_boxes.iter().rev() {
            if hb.rect.contains(x, y) {
                return hb.target.clone();
            }
        }
        SmoothHitTarget::None
    }
}

struct FontBank {
    dwrite: IDWriteFactory,
    tabular: IDWriteTypography,
    ui_family: HSTRING,
    mono_family: HSTRING,
    formats: RefCell<HashMap<(u32, i32, u8, bool), IDWriteTextFormat>>,
    widths: RefCell<HashMap<(String, u32, i32, bool), f32>>,
}

impl FontBank {
    fn new() -> Result<Self, UiError> {
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let tabular = unsafe { dwrite.CreateTypography()? };
        unsafe {
            tabular.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
        }
        // Clean Segoe UI Variable Text for UI copy + crisp Cascadia Mono for numeric telemetry/clock
        let ui_family = if has_font_family(&dwrite, "Segoe UI Variable Text") {
            HSTRING::from("Segoe UI Variable Text")
        } else {
            HSTRING::from("Segoe UI")
        };
        let mono_family = if has_font_family(&dwrite, "Cascadia Mono") {
            HSTRING::from("Cascadia Mono")
        } else {
            HSTRING::from("Consolas")
        };
        Ok(Self {
            dwrite,
            tabular,
            ui_family,
            mono_family,
            formats: RefCell::new(HashMap::new()),
            widths: RefCell::new(HashMap::new()),
        })
    }

    fn format(&self, size: f32, weight: i32, align: u8, mono: bool) -> Result<IDWriteTextFormat, UiError> {
        let key = ((size * 10.0).round() as u32, weight, align, mono);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        let family = if mono { &self.mono_family } else { &self.ui_family };
        let fmt = unsafe {
            self.dwrite.CreateTextFormat(
                family,
                None::<&IDWriteFontCollection>,
                DWRITE_FONT_WEIGHT(weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("es-ES"),
            )?
        };
        unsafe {
            fmt.SetTextAlignment(match align {
                1 => DWRITE_TEXT_ALIGNMENT_CENTER,
                2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            })?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let dots = self.dwrite.CreateEllipsisTrimmingSign(&fmt)?;
            fmt.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &dots,
            )?;
        }
        self.formats.borrow_mut().insert(key, fmt.clone());
        Ok(fmt)
    }

    fn measure(&self, text: &str, size: f32, weight: i32, mono: bool) -> f32 {
        let key = (text.to_owned(), (size * 10.0).round() as u32, weight, mono);
        if let Some(&w) = self.widths.borrow().get(&key) {
            return w;
        }
        let Ok(fmt) = self.format(size, weight, 0, mono) else {
            return (text.chars().count() as f32) * size * 0.56;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let Ok(layout) = (unsafe { self.dwrite.CreateTextLayout(&wide, &fmt, 4000.0, 200.0) }) else {
            return (text.chars().count() as f32) * size * 0.56;
        };
        unsafe {
            let _ = layout.SetTypography(&self.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX });
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        let w = if unsafe { layout.GetMetrics(&raw mut m) }.is_ok() {
            m.widthIncludingTrailingWhitespace.ceil()
        } else {
            (text.chars().count() as f32) * size * 0.56
        };
        let mut cache = self.widths.borrow_mut();
        if cache.len() > 2000 {
            cache.clear();
        }
        cache.insert(key, w);
        w
    }

    fn make_layout(
        &self,
        text: &str,
        size: f32,
        weight: i32,
        align: u8,
        mono: bool,
        max_w: f32,
        max_h: f32,
    ) -> Option<IDWriteTextLayout> {
        let fmt = self.format(size, weight, align, mono).ok()?;
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe { self.dwrite.CreateTextLayout(&wide, &fmt, max_w.max(1.0), max_h.max(1.0)) }.ok()?;
        unsafe {
            let _ = layout.SetTypography(&self.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX });
        }
        Some(layout)
    }
}

fn has_font_family(dwrite: &IDWriteFactory, name: &str) -> bool {
    unsafe {
        let mut col = None;
        if dwrite.GetSystemFontCollection(&raw mut col, false).is_err() {
            return false;
        }
        let Some(col) = col else { return false };
        let mut idx = 0u32;
        let mut exists = windows::Win32::Foundation::BOOL(0);
        col.FindFamilyName(&HSTRING::from(name), &raw mut idx, &raw mut exists).is_ok() && exists.as_bool()
    }
}

struct CachedCard {
    card: GlassCard,
    last_hash: u64,
    last_rect: (i32, i32, i32, i32),
}

impl CachedCard {
    fn new(card: GlassCard) -> Self {
        Self { card, last_hash: 0, last_rect: (0, 0, 0, 0) }
    }

    fn hide(&mut self) {
        self.card.set_visible(false);
    }

    fn sync_rect(&mut self, rect: UiRect, radius: f32) -> Result<bool, UiError> {
        let key = (rect.x.round() as i32, rect.y.round() as i32, rect.w.round() as i32, rect.h.round() as i32);
        let size_changed = key.2 != self.last_rect.2 || key.3 != self.last_rect.3;
        if key != self.last_rect {
            self.card.set_rect(rect, radius)?;
            self.last_rect = key;
        } else {
            self.card.set_visible(true);
        }
        Ok(size_changed)
    }
}

/// Gruvbox Material Smooth floating glass scene with **native 144Hz GPU spring animations**.
pub struct SmoothScene {
    width: u32,
    scale: f32,
    engine: GlassEngine,
    fonts: FontBank,
    round_stroke: ID2D1StrokeStyle,
    card_apps: CachedCard,
    card_telem: CachedCard,
    card_center: CachedCard,
    card_ai: CachedCard,
    card_system: CachedCard,
    card_popover: CachedCard,
    card_toast: CachedCard,
    icons: HashMap<String, IconBgra>,
    icon_gen: u64,
    shown_popover: SmoothPopover,
    last_popover_rect: Option<UiRect>,
    last_pop_hits: Vec<HitBox>,
    last_master_slider: Option<UiRect>,
    last_sess_sliders: Vec<(u32, UiRect)>,
}

impl SmoothScene {
    pub fn new(show_hwnd: HWND, width: u32, height: u32, dpi_scale: f32) -> Result<Self, UiError> {
        let engine = GlassEngine::new(show_hwnd, width, height, dpi_scale)?;
        let fonts = FontBank::new()?;
        let cap = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 1.0,
            ..Default::default()
        };
        let round_stroke = unsafe { ID2D1Factory::CreateStrokeStyle(&engine.d2d_factory, &raw const cap, None)? };

        Ok(Self {
            width,
            scale: dpi_scale.max(1.0),
            card_apps: CachedCard::new(engine.create_card()?),
            card_telem: CachedCard::new(engine.create_card()?),
            card_center: CachedCard::new(engine.create_card()?),
            card_ai: CachedCard::new(engine.create_card()?),
            card_system: CachedCard::new(engine.create_card()?),
            card_popover: CachedCard::new(engine.create_card()?),
            card_toast: CachedCard::new(engine.create_card()?),
            engine,
            fonts,
            round_stroke,
            icons: HashMap::new(),
            icon_gen: 1,
            shown_popover: SmoothPopover::None,
            last_popover_rect: None,
            last_pop_hits: Vec::new(),
            last_master_slider: None,
            last_sess_sliders: Vec::new(),
        })
    }

    pub fn upsert_icon(&mut self, key: &str, icon: IconBgra) {
        self.icons.insert(key.to_owned(), icon);
        self.icon_gen = self.icon_gen.wrapping_add(1);
    }

    pub fn has_icon(&self, key: &str) -> bool {
        self.icons.contains_key(key)
    }

    /// Hides the popover visual after its native GPU close fade-out finishes.
    pub fn finish_hide_popover(&mut self) {
        if self.shown_popover == SmoothPopover::None {
            self.card_popover.hide();
        }
    }

    /// Renders only dirty cards and drives panel open/close via **144Hz GPU compositor springs**!
    pub fn render(
        &mut self,
        state: &SmoothState,
        hover: &SmoothHitTarget,
    ) -> Result<SmoothLayout, UiError> {
        let s = self.scale;
        let w = self.width as f32;
        let top_y = (8.0 * s).round();
        let bar_h = (40.0 * s).round();
        let pill_h = (44.0 * s).round();
        let chip_h = (28.0 * s).round();
        let chip_y = ((bar_h - chip_h) * 0.5).round();
        let chip_r = (9.0 * s).round();
        let gap = (8.0 * s).round();
        let margin_x = (14.0 * s).round();

        let mut layout = SmoothLayout::default();

        let icons_ref = &self.icons;
        let engine_ref = &self.engine;
        let fonts_ref = &self.fonts;
        let stroke_ref = &self.round_stroke;

        // ================================================================
        // 1. LEFT ISLAND: Original Mado Shōji Logo + Small Crisp App Icons
        // ================================================================
        let slot = (32.0 * s).round();
        let slot_gap = (3.0 * s).round();
        let max_apps = 10usize;
        let shown_apps = state.apps.len().min(max_apps);
        let apps_w = (6.0 * s * 2.0
            + slot
            + if shown_apps > 0 {
                9.0 * s + (shown_apps as f32) * slot + ((shown_apps.saturating_sub(1)) as f32) * slot_gap
            } else {
                0.0
            })
            .ceil();
        let apps_rect = UiRect::new(margin_x, top_y, apps_w, bar_h);
        layout.regions.push((apps_rect, bar_h * 0.5));

        let start_local = UiRect::new(6.0 * s, (bar_h - slot) * 0.5, slot, slot);
        layout.hit_boxes.push(HitBox {
            rect: offset_rect(start_local, apps_rect.x, apps_rect.y),
            target: SmoothHitTarget::StartBtn,
        });

        let mut app_locals = Vec::with_capacity(shown_apps);
        let mut ax = start_local.right() + 9.0 * s;
        for (i, app) in state.apps.iter().take(max_apps).enumerate() {
            let r = UiRect::new(ax, (bar_h - slot) * 0.5, slot, slot);
            let abs = offset_rect(r, apps_rect.x, apps_rect.y);
            app_locals.push((i, r, app));
            layout.app_slot_rects.push(abs);
            layout.hit_boxes.push(HitBox { rect: abs, target: SmoothHitTarget::AppGroup(i) });
            ax += slot + slot_gap;
        }

        let apps_hover = match hover {
            SmoothHitTarget::StartBtn | SmoothHitTarget::AppGroup(_) => hover,
            _ => &SmoothHitTarget::None,
        };
        let apps_hash = hash_of(&(&state.apps, state.dragging_app, apps_hover, self.icon_gen));
        let apps_resized = self.card_apps.sync_rect(apps_rect, bar_h * 0.5)?;
        if apps_resized || self.card_apps.last_hash != apps_hash {
            self.card_apps.last_hash = apps_hash;
            self.card_apps.card.paint(engine_ref, apps_w as u32, bar_h as u32, |dc| {
                let p = Painter::new(dc, &engine_ref.d2d_factory, fonts_ref, stroke_ref, icons_ref, s);
                // Mado Shōji Logo inside raised Gruvbox chip
                p.chip(start_local, 11.0 * s, *apps_hover == SmoothHitTarget::StartBtn);
                p.vec_mado_shoji(
                    UiRect::new(start_local.x + 7.5 * s, start_local.y + 7.5 * s, 17.0 * s, 17.0 * s),
                    COL_GOLD,
                    COL_TEXT,
                );

                if !app_locals.is_empty() {
                    let div_x = start_local.right() + 4.5 * s;
                    p.fill_rr(UiRect::new(div_x, 11.0 * s, 1.0 * s, bar_h - 22.0 * s), 0.5 * s, COL_CHIP_RIM);
                }

                for (i, r, app) in &app_locals {
                    let is_drag = state.dragging_app == Some(*i);
                    let is_hov = *apps_hover == SmoothHitTarget::AppGroup(*i);
                    if is_drag {
                        p.fill_rr(*r, 10.0 * s, rgba_c(0xd8, 0xa6, 0x57, 0.30));
                        p.stroke_rr(*r, 10.0 * s, COL_GOLD, 1.2 * s);
                    } else if app.is_foreground {
                        p.chip(*r, 10.0 * s, true);
                        p.stroke_rr(*r, 10.0 * s, rgba_c(0xd8, 0xa6, 0x57, 0.52), 1.0 * s);
                    } else if is_hov {
                        p.chip(*r, 10.0 * s, false);
                    }

                    let ico_sz = 19.0 * s;
                    let ico_r = UiRect::new(
                        (r.x + (r.w - ico_sz) * 0.5).round(),
                        (r.y + (r.h - ico_sz) * 0.5 - 1.5 * s).round(),
                        ico_sz,
                        ico_sz,
                    );
                    if !p.draw_cached_icon(&app.id, ico_r, if app.all_minimized { 0.55 } else { 1.0 }) {
                        let ch = app.label.chars().next().unwrap_or('?').to_ascii_uppercase().to_string();
                        p.text_centered(&ch, *r, 12.0 * s, 600, false, COL_TEXT);
                    }

                    if app.is_foreground {
                        p.fill_rr(UiRect::new(r.x + r.w * 0.5 - 5.5 * s, r.bottom() - 2.6 * s, 11.0 * s, 2.2 * s), 1.1 * s, COL_GOLD);
                    } else if app.hwnds.len() > 1 {
                        p.fill_rr(UiRect::new(r.x + r.w * 0.5 - 3.8 * s, r.bottom() - 2.6 * s, 2.6 * s, 2.0 * s), 1.0 * s, COL_AQUA);
                        p.fill_rr(UiRect::new(r.x + r.w * 0.5 + 1.2 * s, r.bottom() - 2.6 * s, 2.6 * s, 2.0 * s), 1.0 * s, COL_AQUA);
                    } else {
                        p.fill_rr(UiRect::new(r.x + r.w * 0.5 - 1.5 * s, r.bottom() - 2.6 * s, 3.0 * s, 2.0 * s), 1.0 * s, COL_FAINT);
                    }
                }
            })?;
        }

        // ================================================================
        // 2. TELEMETRY ISLAND: 3 Raised Gruvbox Chips (Red CPU, Aqua RAM, Yellow GPU)
        // ================================================================
        let cpu_i = state.cpu_percent.clamp(0.0, 99.0).round() as u8;
        let ram_gb_str = format!("{:.1} GB", state.ram_used_gb);
        let gpu_i = state.gpu_percent.map(|g| g.clamp(0.0, 99.0).round() as u8);
        let fs_num = 11.5 * s;
        let cpu_w_txt = fonts_ref.measure("99%", fs_num, 600, true);
        let ram_w_txt = fonts_ref.measure("31.9 GB", fs_num, 600, true);
        let gpu_w_txt = fonts_ref.measure("99%", fs_num, 600, true);
        let spark_w = 34.0 * s;
        let ico_sz = 14.0 * s;
        let chip_pad = 9.0 * s;

        let cpu_chip_w = (chip_pad * 2.0 + ico_sz + 5.0 * s + cpu_w_txt + 6.0 * s + spark_w).ceil();
        let ram_chip_w = (chip_pad * 2.0 + ico_sz + 5.0 * s + ram_w_txt).ceil();
        let gpu_chip_w = (chip_pad * 2.0 + 16.0 * s + 5.0 * s + gpu_w_txt).ceil();

        let inner_gap = 6.0 * s;
        let mut tw = 6.0 * s * 2.0 + cpu_chip_w + inner_gap + ram_chip_w;
        if gpu_i.is_some() {
            tw += inner_gap + gpu_chip_w;
        }
        tw = tw.ceil();
        let telem_rect = UiRect::new(apps_rect.right() + gap, top_y, tw, bar_h);
        layout.regions.push((telem_rect, bar_h * 0.5));

        let hist_q: Vec<u8> = state.cpu_history.iter().map(|v| v.round() as u8).collect();
        let telem_hash = hash_of(&(cpu_i, (state.ram_used_gb * 10.0).round() as u16, gpu_i, hist_q));
        let telem_resized = self.card_telem.sync_rect(telem_rect, bar_h * 0.5)?;
        if telem_resized || self.card_telem.last_hash != telem_hash {
            self.card_telem.last_hash = telem_hash;
            self.card_telem.card.paint(engine_ref, tw as u32, bar_h as u32, |dc| {
                let p = Painter::new(dc, &engine_ref.d2d_factory, fonts_ref, stroke_ref, icons_ref, s);
                let mut cx = 6.0 * s;

                // Chip 1: CPU (Gruvbox Red icon + text + Aqua sparkline)
                let c1 = UiRect::new(cx, chip_y, cpu_chip_w, chip_h);
                p.chip(c1, chip_r, false);
                let mut x = c1.x + chip_pad;
                p.vec_cpu(UiRect::new(x, c1.y + (chip_h - ico_sz) * 0.5, ico_sz, ico_sz), COL_RED);
                x += ico_sz + 5.0 * s;
                p.text_left(&format!("{cpu_i}%"), UiRect::new(x, c1.y, cpu_w_txt + 2.0, chip_h), fs_num, 600, true, COL_TEXT);
                x += cpu_w_txt + 6.0 * s;
                p.draw_sparkline(UiRect::new(x, c1.y + 6.0 * s, spark_w, chip_h - 12.0 * s), &state.cpu_history, COL_AQUA);
                cx += cpu_chip_w + inner_gap;

                // Chip 2: RAM (Gruvbox Aqua RAM icon + GB used)
                let c2 = UiRect::new(cx, chip_y, ram_chip_w, chip_h);
                p.chip(c2, chip_r, false);
                let rx = c2.x + chip_pad;
                p.vec_ram(UiRect::new(rx, c2.y + (chip_h - ico_sz) * 0.5, ico_sz, ico_sz), COL_AQUA);
                p.text_left(&ram_gb_str, UiRect::new(rx + ico_sz + 5.0 * s, c2.y, ram_w_txt + 2.0, chip_h), fs_num, 600, true, COL_TEXT);
                cx += ram_chip_w + inner_gap;

                // Chip 3: GPU (Gruvbox Yellow ring + %)
                if let Some(g) = gpu_i {
                    let c3 = UiRect::new(cx, chip_y, gpu_chip_w, chip_h);
                    p.chip(c3, chip_r, false);
                    let gx = c3.x + chip_pad;
                    p.ring_gauge(gx + 8.0 * s, c3.y + chip_h * 0.5, 6.8 * s, f32::from(g) / 100.0, COL_GOLD, COL_TRACK);
                    p.text_left(&format!("{g}%"), UiRect::new(gx + 21.0 * s, c3.y, gpu_w_txt + 2.0, chip_h), fs_num, 600, true, COL_TEXT);
                }
            })?;
        }

        // ================================================================
        // 3. CENTER 2-LINE SMOOTH MEDIA PILL (DEAD CENTER: (w - pill_w) * 0.5)
        //    Modeled directly after Image #3: Rounded Album Art + 2 Lines + EQ Wave Bars!
        // ================================================================
        let has_media = !state.media_title.is_empty();
        let pill_l1 = if has_media { truncate(&state.media_title, 26) } else { state.date_text.clone() };
        let pill_l2 = if has_media { truncate(&state.media_artist, 26) } else { state.clock_text.clone() };
        let art_sz = if has_media { 30.0 * s } else { 0.0 };
        let eq_w = if has_media { 22.0 * s } else { 0.0 };
        let w1 = fonts_ref.measure(&pill_l1, 12.0 * s, 600, false);
        let w2 = fonts_ref.measure(&pill_l2, 10.5 * s, 400, !has_media);
        let txt_col_w = w1.max(w2).clamp(96.0 * s, 210.0 * s);
        let pill_w = (12.0 * s
            + if has_media { art_sz + 10.0 * s } else { 4.0 * s }
            + txt_col_w
            + if has_media { 10.0 * s + eq_w } else { 4.0 * s }
            + 12.0 * s)
            .ceil();
        let pill_x = ((w - pill_w) * 0.5).round();
        let pill_y = (top_y - (pill_h - bar_h) * 0.5).round().max(4.0 * s);
        let center_rect = UiRect::new(pill_x, pill_y, pill_w, pill_h);
        layout.regions.push((center_rect, pill_h * 0.5));
        layout.hit_boxes.push(HitBox { rect: center_rect, target: SmoothHitTarget::CenterPill });

        let center_hov = *hover == SmoothHitTarget::CenterPill || state.active_popover == SmoothPopover::Home;
        let center_hash = hash_of(&(
            &pill_l1,
            &pill_l2,
            state.media_playing,
            &state.media_thumb_key,
            state.eq_phase,
            center_hov,
            self.icon_gen,
        ));
        let center_resized = self.card_center.sync_rect(center_rect, pill_h * 0.5)?;
        if center_resized || self.card_center.last_hash != center_hash {
            self.card_center.last_hash = center_hash;
            self.card_center.card.paint(engine_ref, pill_w as u32, pill_h as u32, |dc| {
                let p = Painter::new(dc, &engine_ref.d2d_factory, fonts_ref, stroke_ref, icons_ref, s);
                if center_hov {
                    p.fill_rr(UiRect::new(2.0 * s, 2.0 * s, pill_w - 4.0 * s, pill_h - 4.0 * s), (pill_h - 4.0 * s) * 0.5, rgba_c(0xeb, 0xdb, 0xb2, 0.08));
                }
                if has_media {
                    let art_r = UiRect::new(9.0 * s, ((pill_h - art_sz) * 0.5).round(), art_sz, art_sz);
                    let drew_art = state
                        .media_thumb_key
                        .as_deref()
                        .is_some_and(|k| p.draw_cached_icon_rounded(k, art_r, 8.0 * s, 1.0));
                    if !drew_art {
                        p.fill_rr(art_r, 8.0 * s, rgba_c(0xa9, 0xb6, 0x65, 0.20));
                        p.stroke_rr(art_r, 8.0 * s, rgba_c(0xa9, 0xb6, 0x65, 0.45), 1.0 * s);
                        p.vec_music(art_r, COL_GREEN);
                    }
                    let tx = art_r.right() + 10.0 * s;
                    p.text_left(&pill_l1, UiRect::new(tx, 5.0 * s, txt_col_w + 4.0, 18.0 * s), 12.0 * s, 600, false, COL_TEXT);
                    p.text_left(&pill_l2, UiRect::new(tx, 22.0 * s, txt_col_w + 4.0, 16.0 * s), 10.5 * s, 400, false, COL_SUB);

                    // 4 crisp Gruvbox Green equalizer bars (Smooth signature!)
                    let eq_x = pill_w - 14.0 * s - eq_w;
                    p.draw_eq_bars(
                        UiRect::new(eq_x, (pill_h - 16.0 * s) * 0.5, eq_w, 16.0 * s),
                        state.media_playing,
                        state.eq_phase,
                        if state.media_playing { COL_GREEN } else { COL_FAINT },
                    );
                } else {
                    p.text_centered(&pill_l1, UiRect::new(10.0 * s, 5.0 * s, pill_w - 20.0 * s, 17.0 * s), 11.5 * s, 600, false, COL_TEXT);
                    p.text_centered(&pill_l2, UiRect::new(10.0 * s, 21.0 * s, pill_w - 20.0 * s, 16.0 * s), 11.5 * s, 600, true, COL_GOLD);
                }
            })?;
        }

        // ================================================================
        // 4. RIGHT SYSTEM ISLAND: Gruvbox Chips (Razer Batt + Tray + Audio + Lang + Clock + Power)
        // ================================================================
        let tray_shown = state.tray.len().min(7);
        let tray_slot = (24.0 * s).round();
        let batt_txt = state.mouse_battery.map(|(lvl, _)| format!("{lvl}%"));
        let batt_txt_w = batt_txt.as_ref().map_or(0.0, |_| fonts_ref.measure("100%", fs_num, 600, true));
        let vol_txt = if state.muted { "MUTE".to_owned() } else { format!("{}%", state.volume_percent) };
        let vol_txt_w = fonts_ref.measure("100%", fs_num, 600, true);
        let lang_txt_w = fonts_ref.measure("ES", 11.0 * s, 600, true);
        let clock_txt_w = fonts_ref.measure("00:00", 12.0 * s, 600, true);

        let batt_chip_w = if batt_txt.is_some() { (chip_pad * 2.0 + 14.0 * s + 4.0 * s + batt_txt_w).ceil() } else { 0.0 };
        let tray_chip_w = if tray_shown > 0 { (6.0 * s * 2.0 + (tray_shown as f32) * tray_slot).ceil() } else { 0.0 };
        let audio_chip_w = (chip_pad * 2.0 + 14.0 * s + 5.0 * s + vol_txt_w).ceil();
        let lang_chip_w = (8.0 * s * 2.0 + lang_txt_w).ceil();
        let clock_chip_w = (chip_pad * 2.0 + clock_txt_w).ceil();
        let pwr_chip_w = chip_h;

        let mut rw = 6.0 * s * 2.0 + audio_chip_w + inner_gap + lang_chip_w + inner_gap + clock_chip_w + inner_gap + pwr_chip_w;
        if batt_chip_w > 0.0 {
            rw += batt_chip_w + inner_gap;
        }
        if tray_chip_w > 0.0 {
            rw += tray_chip_w + inner_gap;
        }
        rw = rw.ceil();

        let sys_rect = UiRect::new(w - margin_x - rw, top_y, rw, bar_h);
        layout.regions.push((sys_rect, bar_h * 0.5));

        let mut sx = 6.0 * s;
        let batt_chip_local = if batt_chip_w > 0.0 {
            let r = UiRect::new(sx, chip_y, batt_chip_w, chip_h);
            sx += batt_chip_w + inner_gap;
            Some(r)
        } else {
            None
        };

        let mut tray_locals = Vec::with_capacity(tray_shown);
        let tray_chip_local = if tray_chip_w > 0.0 {
            let cr = UiRect::new(sx, chip_y, tray_chip_w, chip_h);
            let mut tx = cr.x + 6.0 * s;
            for (ti, item) in state.tray.iter().take(tray_shown).enumerate() {
                let r = UiRect::new(tx, cr.y + (chip_h - tray_slot) * 0.5, tray_slot, tray_slot);
                let abs = offset_rect(r, sys_rect.x, sys_rect.y);
                tray_locals.push((ti, r, item));
                layout.tray_slot_rects.push(abs);
                layout.hit_boxes.push(HitBox { rect: abs, target: SmoothHitTarget::TrayIcon(ti) });
                tx += tray_slot;
            }
            sx += tray_chip_w + inner_gap;
            Some(cr)
        } else {
            None
        };

        let audio_local = UiRect::new(sx, chip_y, audio_chip_w, chip_h);
        layout.hit_boxes.push(HitBox { rect: offset_rect(audio_local, sys_rect.x, sys_rect.y), target: SmoothHitTarget::AudioChip });
        sx += audio_chip_w + inner_gap;

        let lang_local = UiRect::new(sx, chip_y, lang_chip_w, chip_h);
        sx += lang_chip_w + inner_gap;

        let clock_local = UiRect::new(sx, chip_y, clock_chip_w, chip_h);
        layout.hit_boxes.push(HitBox {
            rect: offset_rect(UiRect::new(lang_local.x, chip_y, clock_local.right() - lang_local.x, chip_h), sys_rect.x, sys_rect.y),
            target: SmoothHitTarget::StatusArea,
        });
        sx += clock_chip_w + inner_gap;

        let pwr_local = UiRect::new(sx, chip_y, pwr_chip_w, chip_h);
        layout.hit_boxes.push(HitBox { rect: offset_rect(pwr_local, sys_rect.x, sys_rect.y), target: SmoothHitTarget::PowerBtn });

        let sys_hover = match hover {
            SmoothHitTarget::TrayIcon(_)
            | SmoothHitTarget::AudioChip
            | SmoothHitTarget::StatusArea
            | SmoothHitTarget::PowerBtn => hover,
            _ => &SmoothHitTarget::None,
        };
        let sys_hash = hash_of(&(
            state.mouse_battery,
            &state.tray,
            state.dragging_tray,
            state.volume_percent,
            state.muted,
            &state.keyboard_lang,
            &state.clock_text,
            state.active_popover == SmoothPopover::ControlCenter,
            sys_hover,
            self.icon_gen,
        ));
        let sys_resized = self.card_system.sync_rect(sys_rect, bar_h * 0.5)?;
        if sys_resized || self.card_system.last_hash != sys_hash {
            self.card_system.last_hash = sys_hash;
            self.card_system.card.paint(engine_ref, rw as u32, bar_h as u32, |dc| {
                let p = Painter::new(dc, &engine_ref.d2d_factory, fonts_ref, stroke_ref, icons_ref, s);
                if let (Some(br), Some((lvl, chg)), Some(bt)) = (batt_chip_local, state.mouse_battery, &batt_txt) {
                    p.chip(br, chip_r, false);
                    let b_col = if lvl <= 20 && !chg { COL_RED } else if chg { COL_GREEN } else { COL_GOLD };
                    p.vec_mouse_battery(UiRect::new(br.x + chip_pad, br.y + (chip_h - 14.0 * s) * 0.5, 14.0 * s, 14.0 * s), chg, b_col);
                    p.text_left(bt, UiRect::new(br.x + chip_pad + 18.0 * s, br.y, batt_txt_w + 2.0, chip_h), fs_num, 600, true, COL_TEXT);
                }

                if let Some(tcr) = tray_chip_local {
                    p.chip(tcr, chip_r, false);
                    for (ti, tr, item) in &tray_locals {
                        let is_drag = state.dragging_tray == Some(*ti);
                        let is_hov = *sys_hover == SmoothHitTarget::TrayIcon(*ti);
                        if is_drag {
                            p.fill_rr(*tr, 7.0 * s, rgba_c(0xd8, 0xa6, 0x57, 0.30));
                            p.stroke_rr(*tr, 7.0 * s, COL_GOLD, 1.1 * s);
                        } else if is_hov {
                            p.fill_rr(*tr, 7.0 * s, rgba_c(0xeb, 0xdb, 0xb2, 0.14));
                        }
                        let isz = 16.0 * s;
                        let dst = UiRect::new((tr.x + (tr.w - isz) * 0.5).round(), (tr.y + (tr.h - isz) * 0.5).round(), isz, isz);
                        p.draw_cached_icon(&item.key, dst, 1.0);
                    }
                }

                p.chip(audio_local, chip_r, *sys_hover == SmoothHitTarget::AudioChip || state.active_popover == SmoothPopover::ControlCenter);
                p.vec_speaker(
                    UiRect::new(audio_local.x + chip_pad, audio_local.y + (chip_h - 14.0 * s) * 0.5, 14.0 * s, 14.0 * s),
                    state.muted,
                    if state.muted { COL_RED } else { COL_AQUA },
                );
                p.text_left(&vol_txt, UiRect::new(audio_local.x + chip_pad + 19.0 * s, audio_local.y, vol_txt_w + 2.0, chip_h), fs_num, 600, true, if state.muted { COL_RED } else { COL_TEXT });

                p.chip(lang_local, chip_r, false);
                p.text_centered(&state.keyboard_lang, lang_local, 11.0 * s, 600, true, COL_PURPLE);

                p.chip(clock_local, chip_r, *sys_hover == SmoothHitTarget::StatusArea);
                p.text_centered(&state.clock_text, clock_local, 12.0 * s, 600, true, COL_TEXT);

                let pwr_hov = *sys_hover == SmoothHitTarget::PowerBtn;
                if pwr_hov {
                    p.fill_rr(pwr_local, chip_r, rgba_c(0xea, 0x69, 0x62, 0.28));
                    p.stroke_rr(pwr_local, chip_r, COL_RED, 1.0 * s);
                } else {
                    p.chip(pwr_local, chip_r, false);
                }
                p.vec_power(UiRect::new(pwr_local.x + 7.0 * s, pwr_local.y + 7.0 * s, 14.0 * s, 14.0 * s), COL_RED);
            })?;
        }

        // ================================================================
        // 5. AI QUOTAS ISLAND: 2 Raised Gruvbox Chips (% CONSUMIDO!)
        // ================================================================
        let agy_txt = state.agy_5h_used.map(|u5| format!("5h {u5}% · 7d {}%", state.agy_7d_used.unwrap_or(0)));
        let oc_txt = state.oc_5h_used.map(|u5| format!("5h {u5}% · 7d {}% · 30d {}%", state.oc_7d_used.unwrap_or(0), state.oc_30d_used.unwrap_or(0)));
        let agy_txt_w = agy_txt.as_ref().map_or(0.0, |t| fonts_ref.measure(t, fs_num, 600, true));
        let oc_txt_w = oc_txt.as_ref().map_or(0.0, |t| fonts_ref.measure(t, fs_num, 600, true));
        let agy_chip_w = if agy_txt.is_some() { (chip_pad * 2.0 + ico_sz + 6.0 * s + agy_txt_w).ceil() } else { 0.0 };
        let oc_chip_w = if oc_txt.is_some() { (chip_pad * 2.0 + ico_sz + 6.0 * s + oc_txt_w).ceil() } else { 0.0 };
        let mut aw = 6.0 * s * 2.0;
        if agy_chip_w > 0.0 {
            aw += agy_chip_w;
        }
        if agy_chip_w > 0.0 && oc_chip_w > 0.0 {
            aw += inner_gap;
        }
        if oc_chip_w > 0.0 {
            aw += oc_chip_w;
        }
        if agy_chip_w == 0.0 && oc_chip_w == 0.0 {
            aw += 54.0 * s;
        }
        aw = aw.ceil();
        let ai_rect = UiRect::new(sys_rect.x - gap - aw, top_y, aw, bar_h);
        if ai_rect.x > center_rect.right() + gap {
            layout.regions.push((ai_rect, bar_h * 0.5));
            layout.hit_boxes.push(HitBox { rect: ai_rect, target: SmoothHitTarget::AiIsland });
            let ai_hov = *hover == SmoothHitTarget::AiIsland || state.active_popover == SmoothPopover::Ai;
            let ai_hash = hash_of(&(state.agy_5h_used, state.agy_7d_used, state.oc_5h_used, state.oc_7d_used, state.oc_30d_used, ai_hov));
            let ai_resized = self.card_ai.sync_rect(ai_rect, bar_h * 0.5)?;
            if ai_resized || self.card_ai.last_hash != ai_hash {
                self.card_ai.last_hash = ai_hash;
                self.card_ai.card.paint(engine_ref, aw as u32, bar_h as u32, |dc| {
                    let p = Painter::new(dc, &engine_ref.d2d_factory, fonts_ref, stroke_ref, icons_ref, s);
                    let mut x = 6.0 * s;
                    if let (Some(u5), Some(at)) = (state.agy_5h_used, &agy_txt) {
                        let cr = UiRect::new(x, chip_y, agy_chip_w, chip_h);
                        p.chip(cr, chip_r, ai_hov);
                        let col = used_color(u5, COL_AQUA);
                        p.vec_antigravity_star(UiRect::new(cr.x + chip_pad, cr.y + (chip_h - ico_sz) * 0.5, ico_sz, ico_sz), col);
                        p.text_left(at, UiRect::new(cr.x + chip_pad + ico_sz + 6.0 * s, cr.y, agy_txt_w + 2.0, chip_h), fs_num, 600, true, COL_TEXT);
                        x += agy_chip_w + inner_gap;
                    }
                    if let (Some(u5), Some(ot)) = (state.oc_5h_used, &oc_txt) {
                        let cr = UiRect::new(x, chip_y, oc_chip_w, chip_h);
                        p.chip(cr, chip_r, ai_hov);
                        let max_u = u5.max(state.oc_7d_used.unwrap_or(0));
                        let col = used_color(max_u, COL_PURPLE);
                        p.vec_opencode_term(UiRect::new(cr.x + chip_pad, cr.y + (chip_h - ico_sz) * 0.5, ico_sz, ico_sz), col);
                        p.text_left(ot, UiRect::new(cr.x + chip_pad + ico_sz + 6.0 * s, cr.y, oc_txt_w + 2.0, chip_h), fs_num, 600, true, COL_TEXT);
                    }
                    if agy_txt.is_none() && oc_txt.is_none() {
                        let cr = UiRect::new(x, chip_y, 54.0 * s, chip_h);
                        p.chip(cr, chip_r, ai_hov);
                        p.vec_antigravity_star(UiRect::new(cr.x + 9.0 * s, cr.y + (chip_h - ico_sz) * 0.5, ico_sz, ico_sz), COL_AQUA);
                        p.text_left("IA", UiRect::new(cr.x + 28.0 * s, cr.y, 24.0 * s, chip_h), fs_num, 600, true, COL_TEXT);
                    }
                })?;
            }
        } else {
            self.card_ai.hide();
        }

        // ================================================================
        // 6. FLOATING POPOVER — 100% NATIVE 144Hz GPU COMPOSITOR SPRINGS!
        // ================================================================
        if state.active_popover != SmoothPopover::None {
            let (pw, ph, px) = match state.active_popover {
                SmoothPopover::Home => {
                    let pw = (400.0 * s).round();
                    (pw, (456.0 * s).round(), ((w - pw) * 0.5).round())
                }
                SmoothPopover::ControlCenter => {
                    let pw = (364.0 * s).round();
                    let extra_sess = (state.audio_sessions.len().min(4) as f32) * (38.0 * s);
                    (pw, (318.0 * s + extra_sess).round(), (w - margin_x - pw).round())
                }
                SmoothPopover::Ai => {
                    let pw = (364.0 * s).round();
                    let extra_ai = (state.local_ai_items.len().min(4) as f32) * (40.0 * s);
                    let px = (ai_rect.x + ai_rect.w * 0.5 - pw * 0.5).clamp(margin_x, w - margin_x - pw).round();
                    (pw, (244.0 * s + extra_ai).round(), px)
                }
                SmoothPopover::None => (0.0, 0.0, 0.0),
            };
            let py = (top_y + pill_h + 10.0 * s).round();
            let pop_rect = UiRect::new(px, py, pw, ph);
            let pop_rad = 18.0 * s;
            layout.regions.push((pop_rect, pop_rad));

            // Trigger native GPU compositor spring ONLY on open / panel switch / size change!
            if self.shown_popover == SmoothPopover::None {
                self.card_popover.card.animate_open(pop_rect, pop_rad)?;
            } else if self.shown_popover != state.active_popover
                || self.last_popover_rect.is_some_and(|prev| (prev.w - pw).abs() > 1.0 || (prev.h - ph).abs() > 1.0 || (prev.x - px).abs() > 1.0)
            {
                self.card_popover.card.animate_to(pop_rect, pop_rad)?;
            }
            self.shown_popover = state.active_popover;
            self.last_popover_rect = Some(pop_rect);

            let pop_hover = match hover {
                SmoothHitTarget::MediaPrev
                | SmoothHitTarget::MediaPlayPause
                | SmoothHitTarget::MediaNext
                | SmoothHitTarget::TodoToggle(_)
                | SmoothHitTarget::TileSoundSwitch
                | SmoothHitTarget::TileAutostart
                | SmoothHitTarget::TileWallpaper
                | SmoothHitTarget::TileGamingMode
                | SmoothHitTarget::MasterMuteBtn
                | SmoothHitTarget::MasterVolSlider
                | SmoothHitTarget::SessionVolSlider(_)
                | SmoothHitTarget::SessionMuteBtn(_)
                | SmoothHitTarget::ActionLock
                | SmoothHitTarget::ActionSleep
                | SmoothHitTarget::ActionSignout
                | SmoothHitTarget::ActionRestartMado
                | SmoothHitTarget::ActionOpenConfig
                | SmoothHitTarget::ActionReloadConfig
                | SmoothHitTarget::ActionRestoreTaskbar
                | SmoothHitTarget::ActionExitMado
                | SmoothHitTarget::LocalAiToggle(_) => hover,
                _ => &SmoothHitTarget::None,
            };

            let pop_hash = hash_of(&(
                (
                    state.active_popover,
                    pw as u32,
                    ph as u32,
                    &state.clock_text,
                    &state.full_date_text,
                    &state.media_title,
                    &state.media_artist,
                    state.media_playing,
                    &state.media_thumb_key,
                ),
                (
                    &state.todos,
                    state.volume_percent,
                    state.muted,
                    &state.audio_device,
                    &state.audio_sessions,
                    state.autostart_enabled,
                    state.gaming_mode,
                ),
                (
                    state.agy_5h_used,
                    state.agy_7d_used,
                    state.oc_5h_used,
                    state.oc_7d_used,
                    state.oc_30d_used,
                    &state.local_ai_items,
                    pop_hover,
                    self.icon_gen,
                ),
            ));

            if self.card_popover.last_hash != pop_hash {
                self.card_popover.last_hash = pop_hash;
                let mut local_hits: Vec<HitBox> = Vec::new();
                let mut master_slider_local: Option<UiRect> = None;
                let mut sess_sliders_local: Vec<(u32, UiRect)> = Vec::new();

                self.card_popover.card.paint(engine_ref, pw as u32, ph as u32, |dc| {
                    let p = Painter::new(dc, &engine_ref.d2d_factory, fonts_ref, stroke_ref, icons_ref, s);
                    match state.active_popover {
                        SmoothPopover::Home => paint_home_panel(&p, pw, ph, state, pop_hover, &mut local_hits),
                        SmoothPopover::ControlCenter => paint_control_center(
                            &p, pw, ph, state, pop_hover, &mut local_hits,
                            &mut master_slider_local, &mut sess_sliders_local,
                        ),
                        SmoothPopover::Ai => paint_ai_panel(&p, pw, ph, state, pop_hover, &mut local_hits),
                        SmoothPopover::None => {}
                    }
                })?;

                self.last_pop_hits = local_hits;
                self.last_master_slider = master_slider_local;
                self.last_sess_sliders = sess_sliders_local;
            }

            for hb in &self.last_pop_hits {
                layout.hit_boxes.push(HitBox { rect: offset_rect(hb.rect, px, py), target: hb.target.clone() });
            }
            if let Some(mr) = self.last_master_slider {
                layout.master_vol_rect = Some(offset_rect(mr, px, py));
            }
            for (pid, sr) in &self.last_sess_sliders {
                layout.session_vol_rects.push((*pid, offset_rect(*sr, px, py)));
            }
        } else if self.shown_popover != SmoothPopover::None {
            self.shown_popover = SmoothPopover::None;
            if let Some(prev) = self.last_popover_rect.take() {
                let _ = self.card_popover.card.animate_close(prev);
            } else {
                self.card_popover.hide();
            }
        }

        // ================================================================
        // 7. FLOATING GRUVBOX OSD TOAST
        // ================================================================
        if let Some((t_title, t_sub)) = &state.toast {
            let tw = 270.0 * s;
            let th = 48.0 * s;
            let tx = ((w - tw) * 0.5).round();
            let ty = (top_y + pill_h + 12.0 * s).round();
            let tr = UiRect::new(tx, ty, tw, th);
            layout.regions.push((tr, 16.0 * s));
            let thash = hash_of(&(t_title, t_sub));
            let tres = self.card_toast.sync_rect(tr, 16.0 * s)?;
            if tres || self.card_toast.last_hash != thash {
                self.card_toast.last_hash = thash;
                self.card_toast.card.paint(engine_ref, tw as u32, th as u32, |dc| {
                    let p = Painter::new(dc, &engine_ref.d2d_factory, fonts_ref, stroke_ref, icons_ref, s);
                    p.text_centered(&truncate(t_title, 32), UiRect::new(14.0 * s, 5.0 * s, tw - 28.0 * s, 16.0 * s), 10.5 * s, 600, true, COL_GOLD);
                    p.text_centered(&truncate(t_sub, 34), UiRect::new(14.0 * s, 22.0 * s, tw - 28.0 * s, 20.0 * s), 12.5 * s, 600, false, COL_TEXT);
                })?;
            }
        } else {
            self.card_toast.hide();
        }

        Ok(layout)
    }
}

// =========================================================================
// PANEL PAINTERS (Gruvbox Material)
// =========================================================================

fn paint_home_panel(p: &Painter<'_>, pw: f32, _ph: f32, state: &SmoothState, hover: &SmoothHitTarget, hits: &mut Vec<HitBox>) {
    let s = p.s;
    let pad = 18.0 * s;

    let hour = Local::now().format("%H").to_string().parse::<u32>().unwrap_or(12);
    let greet = if hour < 6 { "Buenas madrugadas" } else if hour < 13 { "Buenos días" } else if hour < 20 { "Buenas tardes" } else { "Buenas noches" };
    let name = if state.user_name.is_empty() { "akita" } else { &state.user_name };
    p.text_left(&format!("{greet}, {name}"), UiRect::new(pad, 16.0 * s, pw - 110.0 * s, 22.0 * s), 14.5 * s, 600, false, COL_TEXT);
    p.text_left(&state.full_date_text, UiRect::new(pad, 37.0 * s, pw - 110.0 * s, 16.0 * s), 11.0 * s, 400, false, COL_SUB);
    p.text_right(&state.clock_text, UiRect::new(pw - 112.0 * s, 15.0 * s, 94.0 * s, 32.0 * s), 22.0 * s, 600, true, COL_GOLD);

    let mc = UiRect::new(pad, 64.0 * s, pw - pad * 2.0, 92.0 * s);
    p.fill_rr(mc, 14.0 * s, COL_CARD);
    p.stroke_rr(mc, 14.0 * s, COL_CHIP_RIM, 1.0 * s);
    let art_r = UiRect::new(mc.x + 12.0 * s, mc.y + 12.0 * s, 68.0 * s, 68.0 * s);
    let drew_art = state.media_thumb_key.as_deref().is_some_and(|k| p.draw_cached_icon_rounded(k, art_r, 10.0 * s, 1.0));
    if !drew_art {
        p.fill_rr(art_r, 10.0 * s, rgba_c(0xa9, 0xb6, 0x65, 0.16));
        p.vec_music(art_r, COL_GREEN);
    }
    let tx = art_r.right() + 14.0 * s;
    let tw = mc.right() - tx - 14.0 * s;
    let m_title = if state.media_title.is_empty() { "Sin reproducción" } else { &state.media_title };
    let m_art = if state.media_artist.is_empty() { "Abre Spotify o un reproductor" } else { &state.media_artist };
    p.text_left(&truncate(m_title, 28), UiRect::new(tx, mc.y + 12.0 * s, tw, 20.0 * s), 13.0 * s, 600, false, COL_TEXT);
    p.text_left(&truncate(m_art, 32), UiRect::new(tx, mc.y + 32.0 * s, tw, 16.0 * s), 11.0 * s, 400, false, COL_SUB);

    let btn_y = mc.y + 52.0 * s;
    let btn_sz = 30.0 * s;
    for (i, tgt) in [SmoothHitTarget::MediaPrev, SmoothHitTarget::MediaPlayPause, SmoothHitTarget::MediaNext].into_iter().enumerate() {
        let br = UiRect::new(tx + (i as f32) * (btn_sz + 8.0 * s), btn_y, btn_sz, btn_sz);
        let is_mid = i == 1;
        let bg = if *hover == tgt { rgba_c(0xd8, 0xa6, 0x57, 0.34) } else if is_mid { rgba_c(0xd8, 0xa6, 0x57, 0.22) } else { COL_CHIP };
        p.fill_rr(br, btn_sz * 0.5, bg);
        let ic = if is_mid { COL_GOLD } else { COL_TEXT };
        match i {
            0 => p.vec_prev(br, ic),
            1 => if state.media_playing { p.vec_pause(br, ic); } else { p.vec_play(br, ic); },
            _ => p.vec_next(br, ic),
        }
        hits.push(HitBox { rect: br, target: tgt });
    }

    let ty0 = mc.bottom() + 14.0 * s;
    p.text_left(&format!("Tareas ({})", state.todos.len()), UiRect::new(pad, ty0, pw - pad * 2.0, 18.0 * s), 11.5 * s, 600, false, COL_SUB);
    let mut ty = ty0 + 22.0 * s;
    if state.todos.is_empty() {
        p.text_left("Sin tareas pendientes", UiRect::new(pad, ty, pw - pad * 2.0, 22.0 * s), 11.0 * s, 400, false, COL_FAINT);
        ty += 28.0 * s;
    } else {
        for todo in state.todos.iter().take(3) {
            let rr = UiRect::new(pad, ty, pw - pad * 2.0, 28.0 * s);
            let tgt = SmoothHitTarget::TodoToggle(todo.id.clone());
            p.fill_rr(rr, 9.0 * s, if *hover == tgt { COL_CARD_HOV } else { COL_CARD });
            let chk = UiRect::new(rr.x + 8.0 * s, rr.y + 6.0 * s, 16.0 * s, 16.0 * s);
            if todo.done {
                p.fill_rr(chk, 8.0 * s, COL_GREEN);
                p.vec_check(chk, COL_DARK_INK);
            } else {
                p.stroke_rr(chk, 8.0 * s, COL_SUB, 1.3 * s);
            }
            p.text_left(&truncate(&todo.text, 40), UiRect::new(chk.right() + 9.0 * s, rr.y, rr.w - 38.0 * s, rr.h), 11.5 * s, 400, false, if todo.done { COL_FAINT } else { COL_TEXT });
            hits.push(HitBox { rect: rr, target: tgt });
            ty += 32.0 * s;
        }
    }

    let cal_y = ty.max(266.0 * s) + 6.0 * s;
    let now = Local::now().date_naive();
    p.text_left(&format!("{} {}", month_es(now.month()), now.year()), UiRect::new(pad, cal_y, pw - pad * 2.0, 18.0 * s), 12.0 * s, 600, false, COL_TEXT2);
    let col_w = (pw - pad * 2.0) / 7.0;
    let hdr_y = cal_y + 22.0 * s;
    for (i, d) in ["Lu", "Ma", "Mi", "Ju", "Vi", "Sá", "Do"].iter().enumerate() {
        p.text_centered(d, UiRect::new(pad + (i as f32) * col_w, hdr_y, col_w, 16.0 * s), 10.5 * s, 500, true, COL_FAINT);
    }
    if let Some(first) = NaiveDate::from_ymd_opt(now.year(), now.month(), 1) {
        let start_col = first.weekday().num_days_from_monday() as usize;
        let next_month = if now.month() == 12 { NaiveDate::from_ymd_opt(now.year() + 1, 1, 1) } else { NaiveDate::from_ymd_opt(now.year(), now.month() + 1, 1) };
        let days = next_month.map_or(30, |nm| (nm - first).num_days() as u32);
        let row_h = 22.0 * s;
        for day in 1..=days {
            let slot_idx = start_col + (day as usize - 1);
            let col = slot_idx % 7;
            let row = slot_idx / 7;
            if row >= 6 { break; }
            let r = UiRect::new(pad + (col as f32) * col_w, hdr_y + 18.0 * s + (row as f32) * row_h, col_w, row_h);
            if day == now.day() {
                let pill = UiRect::new(r.x + (r.w - 24.0 * s) * 0.5, r.y + 1.0 * s, 24.0 * s, row_h - 2.0 * s);
                p.fill_rr(pill, 8.0 * s, COL_GOLD);
                p.text_centered(&day.to_string(), r, 11.0 * s, 700, true, COL_DARK_INK);
            } else {
                p.text_centered(&day.to_string(), r, 11.0 * s, 400, true, COL_TEXT);
            }
        }
    }
}

fn paint_control_center(
    p: &Painter<'_>,
    pw: f32,
    ph: f32,
    state: &SmoothState,
    hover: &SmoothHitTarget,
    hits: &mut Vec<HitBox>,
    master_slider_out: &mut Option<UiRect>,
    sess_sliders_out: &mut Vec<(u32, UiRect)>,
) {
    let s = p.s;
    let pad = 16.0 * s;
    let tile_gap = 8.0 * s;
    let tile_w = (pw - pad * 2.0 - tile_gap) * 0.5;
    let tile_h = 54.0 * s;

    let tiles = [
        (0, 0, "Audio", truncate(&state.audio_device, 16), true, COL_AQUA, SmoothHitTarget::TileSoundSwitch),
        (1, 0, "Inicio Windows", if state.autostart_enabled { "Activado".to_owned() } else { "Desactivado".to_owned() }, state.autostart_enabled, COL_GREEN, SmoothHitTarget::TileAutostart),
        (0, 1, "Fondo", "Siguiente".to_owned(), false, COL_GOLD, SmoothHitTarget::TileWallpaper),
        (1, 1, "Gaming Mode", if state.gaming_mode { "Activo".to_owned() } else { "Normal".to_owned() }, state.gaming_mode, COL_PURPLE, SmoothHitTarget::TileGamingMode),
    ];

    for (col, row, title, sub, active, accent, tgt) in tiles {
        let r = UiRect::new(pad + (col as f32) * (tile_w + tile_gap), pad + (row as f32) * (tile_h + tile_gap), tile_w, tile_h);
        p.fill_rr(r, 14.0 * s, if *hover == tgt { COL_CARD_HOV } else { COL_CARD });
        p.stroke_rr(r, 14.0 * s, if active { rgba_c((accent.r * 255.0) as u8, (accent.g * 255.0) as u8, (accent.b * 255.0) as u8, 0.45) } else { COL_CHIP_RIM }, 1.0 * s);
        let ico_r = UiRect::new(r.x + 10.0 * s, r.y + (r.h - 30.0 * s) * 0.5, 30.0 * s, 30.0 * s);
        p.fill_rr(ico_r, 15.0 * s, if active { accent } else { COL_CHIP });
        let ic = if active { COL_DARK_INK } else { accent };
        let inner = UiRect::new(ico_r.x + 7.5 * s, ico_r.y + 7.5 * s, 15.0 * s, 15.0 * s);
        match tgt {
            SmoothHitTarget::TileSoundSwitch => p.vec_speaker(inner, false, ic),
            SmoothHitTarget::TileAutostart => p.vec_power(inner, ic),
            SmoothHitTarget::TileWallpaper => p.vec_wallpaper(inner, ic),
            _ => p.vec_game(inner, ic),
        }
        let tx = ico_r.right() + 9.0 * s;
        let tw = r.right() - tx - 8.0 * s;
        p.text_left(title, UiRect::new(tx, r.y + 10.0 * s, tw, 17.0 * s), 11.5 * s, 600, false, COL_TEXT);
        p.text_left(&sub, UiRect::new(tx, r.y + 27.0 * s, tw, 15.0 * s), 10.5 * s, 400, false, COL_SUB);
        hits.push(HitBox { rect: r, target: tgt });
    }

    let vy = pad + tile_h * 2.0 + tile_gap + 14.0 * s;
    let vh = 34.0 * s;
    let mute_r = UiRect::new(pad, vy, vh, vh);
    p.chip(mute_r, 12.0 * s, *hover == SmoothHitTarget::MasterMuteBtn);
    p.vec_speaker(UiRect::new(mute_r.x + 9.5 * s, mute_r.y + 9.5 * s, 15.0 * s, 15.0 * s), state.muted, if state.muted { COL_RED } else { COL_AQUA });
    hits.push(HitBox { rect: mute_r, target: SmoothHitTarget::MasterMuteBtn });

    let sl_r = UiRect::new(mute_r.right() + 8.0 * s, vy, pw - pad - (mute_r.right() + 8.0 * s), vh);
    p.fill_rr(sl_r, 12.0 * s, COL_CARD);
    p.stroke_rr(sl_r, 12.0 * s, COL_CHIP_RIM, 1.0 * s);
    let frac = if state.muted { 0.0 } else { f32::from(state.volume_percent.min(100)) / 100.0 };
    let fill_w = (sl_r.w * frac).max(if frac > 0.0 { 22.0 * s } else { 0.0 });
    if fill_w > 0.0 {
        p.fill_rr(UiRect::new(sl_r.x, sl_r.y, fill_w, sl_r.h), 12.0 * s, COL_GOLD);
        let thumb_x = (sl_r.x + fill_w - 8.0 * s).max(sl_r.x + 4.0 * s);
        p.fill_rr(UiRect::new(thumb_x, sl_r.y + 9.0 * s, 3.0 * s, sl_r.h - 18.0 * s), 1.5 * s, COL_DARK_INK);
    }
    p.text_right(&format!("{}%", state.volume_percent), UiRect::new(sl_r.x, sl_r.y, sl_r.w - 10.0 * s, sl_r.h), 11.5 * s, 600, true, if frac > 0.82 { COL_DARK_INK } else { COL_TEXT });
    hits.push(HitBox { rect: sl_r, target: SmoothHitTarget::MasterVolSlider });
    *master_slider_out = Some(sl_r);

    let mut sy = vy + vh + 14.0 * s;
    if !state.audio_sessions.is_empty() {
        p.text_left("Mezclador por app", UiRect::new(pad, sy, pw - pad * 2.0, 16.0 * s), 10.5 * s, 600, false, COL_SUB);
        sy += 20.0 * s;
        for sess in state.audio_sessions.iter().take(4) {
            let row = UiRect::new(pad, sy, pw - pad * 2.0, 32.0 * s);
            let ico_r = UiRect::new(row.x + 2.0 * s, row.y + 6.0 * s, 20.0 * s, 20.0 * s);
            if !p.draw_cached_icon(&sess.icon_key, ico_r, 1.0) {
                p.vec_speaker(ico_r, sess.muted, COL_SUB);
            }
            hits.push(HitBox { rect: ico_r, target: SmoothHitTarget::SessionMuteBtn(sess.pid) });
            let name_r = UiRect::new(ico_r.right() + 8.0 * s, row.y, 94.0 * s, row.h);
            p.text_left(&truncate(&sess.name, 13), name_r, 11.0 * s, 500, false, if sess.muted { COL_RED } else { COL_TEXT });

            let bar_r = UiRect::new(name_r.right() + 8.0 * s, row.y + 6.0 * s, row.right() - (name_r.right() + 8.0 * s), 20.0 * s);
            p.fill_rr(bar_r, 8.0 * s, COL_CARD);
            p.stroke_rr(bar_r, 8.0 * s, COL_CHIP_RIM, 1.0 * s);
            let sf = if sess.muted { 0.0 } else { f32::from(sess.volume_percent.min(100)) / 100.0 };
            let fw = (bar_r.w * sf).max(if sf > 0.0 { 14.0 * s } else { 0.0 });
            if fw > 0.0 {
                p.fill_rr(UiRect::new(bar_r.x, bar_r.y, fw, bar_r.h), 8.0 * s, COL_AQUA);
            }
            p.text_right(&format!("{}%", sess.volume_percent), UiRect::new(bar_r.x, bar_r.y, bar_r.w - 6.0 * s, bar_r.h), 10.5 * s, 600, true, if sf > 0.78 { COL_DARK_INK } else { COL_TEXT });
            hits.push(HitBox { rect: bar_r, target: SmoothHitTarget::SessionVolSlider(sess.pid) });
            sess_sliders_out.push((sess.pid, bar_r));
            sy += 36.0 * s;
        }
    }

    let foot_y = ph - 50.0 * s;
    p.fill_rr(UiRect::new(pad, foot_y - 8.0 * s, pw - pad * 2.0, 1.0 * s), 0.5 * s, COL_CHIP_RIM);
    let actions = [
        (SmoothHitTarget::ActionLock, COL_GOLD),
        (SmoothHitTarget::ActionSleep, COL_PURPLE),
        (SmoothHitTarget::ActionSignout, COL_ORANGE),
        (SmoothHitTarget::ActionOpenConfig, COL_AQUA),
        (SmoothHitTarget::ActionReloadConfig, COL_GREEN),
        (SmoothHitTarget::ActionRestartMado, COL_GOLD),
        (SmoothHitTarget::ActionRestoreTaskbar, COL_TEXT2),
        (SmoothHitTarget::ActionExitMado, COL_RED),
    ];
    let btn_sz = 34.0 * s;
    let btn_gap = ((pw - pad * 2.0 - (actions.len() as f32) * btn_sz) / ((actions.len() - 1) as f32)).max(4.0 * s);
    for (i, (tgt, ic)) in actions.into_iter().enumerate() {
        let br = UiRect::new(pad + (i as f32) * (btn_sz + btn_gap), foot_y, btn_sz, btn_sz);
        p.chip(br, 10.0 * s, *hover == tgt);
        let inner = UiRect::new(br.x + 9.5 * s, br.y + 9.5 * s, 15.0 * s, 15.0 * s);
        match tgt {
            SmoothHitTarget::ActionLock => p.vec_lock(inner, ic),
            SmoothHitTarget::ActionSleep => p.vec_moon(inner, ic),
            SmoothHitTarget::ActionSignout => p.vec_signout(inner, ic),
            SmoothHitTarget::ActionOpenConfig => p.vec_gear(inner, ic),
            SmoothHitTarget::ActionReloadConfig => p.vec_refresh(inner, ic),
            SmoothHitTarget::ActionRestartMado => p.vec_restart(inner, ic),
            SmoothHitTarget::ActionRestoreTaskbar => p.vec_taskbar(inner, ic),
            _ => p.vec_close(inner, ic),
        }
        hits.push(HitBox { rect: br, target: tgt });
    }
}

fn paint_ai_panel(p: &Painter<'_>, pw: f32, _ph: f32, state: &SmoothState, hover: &SmoothHitTarget, hits: &mut Vec<HitBox>) {
    let s = p.s;
    let pad = 18.0 * s;
    p.text_left("Consumo de IA e IA Local", UiRect::new(pad, 15.0 * s, pw - pad * 2.0, 22.0 * s), 14.5 * s, 600, false, COL_TEXT);
    let mut y = 46.0 * s;

    let c1 = UiRect::new(pad, y, pw - pad * 2.0, 76.0 * s);
    p.fill_rr(c1, 13.0 * s, COL_CARD);
    p.stroke_rr(c1, 13.0 * s, COL_CHIP_RIM, 1.0 * s);
    p.vec_antigravity_star(UiRect::new(c1.x + 12.0 * s, c1.y + 9.0 * s, 14.0 * s, 14.0 * s), COL_AQUA);
    p.text_left("Antigravity (consumido)", UiRect::new(c1.x + 32.0 * s, c1.y + 8.0 * s, c1.w - 44.0 * s, 16.0 * s), 11.5 * s, 600, false, COL_TEXT2);
    let a5 = state.agy_5h_used.unwrap_or(0);
    let a7 = state.agy_7d_used.unwrap_or(0);
    p.quota_bar(c1.x + 12.0 * s, c1.y + 29.0 * s, c1.w - 24.0 * s, "Ventana 5h", a5, used_color(a5, COL_AQUA));
    p.quota_bar(c1.x + 12.0 * s, c1.y + 51.0 * s, c1.w - 24.0 * s, "Ventana 7d", a7, used_color(a7, COL_AQUA));
    y = c1.bottom() + 10.0 * s;

    let c2 = UiRect::new(pad, y, pw - pad * 2.0, 98.0 * s);
    p.fill_rr(c2, 13.0 * s, COL_CARD);
    p.stroke_rr(c2, 13.0 * s, COL_CHIP_RIM, 1.0 * s);
    p.vec_opencode_term(UiRect::new(c2.x + 12.0 * s, c2.y + 9.0 * s, 14.0 * s, 14.0 * s), COL_PURPLE);
    p.text_left("OpenCode Go (consumido)", UiRect::new(c2.x + 32.0 * s, c2.y + 8.0 * s, c2.w - 44.0 * s, 16.0 * s), 11.5 * s, 600, false, COL_TEXT2);
    let o5 = state.oc_5h_used.unwrap_or(0);
    let o7 = state.oc_7d_used.unwrap_or(0);
    let o30 = state.oc_30d_used.unwrap_or(0);
    p.quota_bar(c2.x + 12.0 * s, c2.y + 29.0 * s, c2.w - 24.0 * s, "Ventana 5h", o5, used_color(o5, COL_GREEN));
    p.quota_bar(c2.x + 12.0 * s, c2.y + 51.0 * s, c2.w - 24.0 * s, "Ventana 7d", o7, used_color(o7, COL_GREEN));
    p.quota_bar(c2.x + 12.0 * s, c2.y + 73.0 * s, c2.w - 24.0 * s, "Ventana 30d", o30, used_color(o30, COL_GREEN));
    y = c2.bottom() + 12.0 * s;

    for m in state.local_ai_items.iter().take(4) {
        let row = UiRect::new(pad, y, pw - pad * 2.0, 34.0 * s);
        let tgt = SmoothHitTarget::LocalAiToggle(m.name.clone());
        p.fill_rr(row, 10.0 * s, if *hover == tgt { COL_CARD_HOV } else { COL_CARD });
        p.fill_rr(UiRect::new(row.x + 12.0 * s, row.y + 13.0 * s, 8.0 * s, 8.0 * s), 4.0 * s, if m.running { COL_GREEN } else { COL_FAINT });
        p.text_left(&format!("{}  (:{})", m.name, m.port), UiRect::new(row.x + 28.0 * s, row.y, row.w - 98.0 * s, row.h), 11.5 * s, 500, true, COL_TEXT);
        let pill = UiRect::new(row.right() - 66.0 * s, row.y + 6.0 * s, 56.0 * s, 22.0 * s);
        p.fill_rr(pill, 11.0 * s, if m.running { rgba_c(0xea, 0x69, 0x62, 0.22) } else { rgba_c(0xa9, 0xb6, 0x65, 0.22) });
        p.text_centered(if m.running { "Parar" } else { "Abrir" }, pill, 10.5 * s, 600, false, if m.running { COL_RED } else { COL_GREEN });
        hits.push(HitBox { rect: row, target: tgt });
        y += 38.0 * s;
    }
}

// =========================================================================
// DIRECT2D PAINTER & CRISP CUSTOM VECTOR ICONS
// =========================================================================

struct Painter<'a> {
    dc: &'a ID2D1DeviceContext,
    factory: &'a ID2D1Factory1,
    fonts: &'a FontBank,
    round_stroke: &'a ID2D1StrokeStyle,
    icons: &'a HashMap<String, IconBgra>,
    brush: ID2D1SolidColorBrush,
    s: f32,
}

impl<'a> Painter<'a> {
    fn new(
        dc: &'a ID2D1DeviceContext,
        factory: &'a ID2D1Factory1,
        fonts: &'a FontBank,
        round_stroke: &'a ID2D1StrokeStyle,
        icons: &'a HashMap<String, IconBgra>,
        s: f32,
    ) -> Self {
        let brush = unsafe { dc.CreateSolidColorBrush(&COL_TEXT, None) }.expect("brush");
        Self { dc, factory, fonts, round_stroke, icons, brush, s }
    }

    fn set_col(&self, col: D2D1_COLOR_F) {
        unsafe { self.brush.SetColor(&raw const col); }
    }

    fn chip(&self, r: UiRect, rad: f32, hovered: bool) {
        self.fill_rr(r, rad, if hovered { COL_CHIP_HOV } else { COL_CHIP });
        self.stroke_rr(r, rad, COL_CHIP_RIM, 1.0 * self.s);
    }

    fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, w: f32, col: D2D1_COLOR_F) {
        self.set_col(col);
        unsafe {
            self.dc.DrawLine(D2D_POINT_2F { x: x1, y: y1 }, D2D_POINT_2F { x: x2, y: y2 }, &self.brush, w, self.round_stroke);
        }
    }

    fn fill_rr(&self, r: UiRect, rad: f32, col: D2D1_COLOR_F) {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() },
            radiusX: rad,
            radiusY: rad,
        };
        self.set_col(col);
        unsafe { self.dc.FillRoundedRectangle(&raw const rr, &self.brush); }
    }

    fn stroke_rr(&self, r: UiRect, rad: f32, col: D2D1_COLOR_F, w: f32) {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: r.x + 0.5, top: r.y + 0.5, right: r.right() - 0.5, bottom: r.bottom() - 0.5 },
            radiusX: rad,
            radiusY: rad,
        };
        self.set_col(col);
        unsafe { self.dc.DrawRoundedRectangle(&raw const rr, &self.brush, w, self.round_stroke); }
    }

    /// Original Mado Shōji Window (`窓`) logo vector: top/bottom wood rails + twin gridded shōji panes.
    fn vec_mado_shoji(&self, r: UiRect, rail_col: D2D1_COLOR_F, grid_col: D2D1_COLOR_F) {
        let sw = 1.45 * self.s;
        let sw_thin = 1.05 * self.s;
        // Top & bottom shōji wood rails
        self.line(r.x, r.y + 1.0 * self.s, r.right(), r.y + 1.0 * self.s, sw, rail_col);
        self.line(r.x, r.bottom() - 1.0 * self.s, r.right(), r.bottom() - 1.0 * self.s, sw, rail_col);
        // Twin sliding panels
        let gap = 1.8 * self.s;
        let pw = (r.w - gap - 2.0 * self.s) * 0.5;
        let py = r.y + 3.2 * self.s;
        let ph = r.h - 6.4 * self.s;
        for idx in 0..2 {
            let px = r.x + 1.0 * self.s + (idx as f32) * (pw + gap);
            let pane = UiRect::new(px, py, pw, ph);
            self.stroke_rr(pane, 1.1 * self.s, rail_col, sw_thin);
            // Cross muntin bars inside each shōji pane
            self.line(px + pw * 0.5, py + 0.8 * self.s, px + pw * 0.5, py + ph - 0.8 * self.s, sw_thin, grid_col);
            self.line(px + 0.8 * self.s, py + ph * 0.5, px + pw - 0.8 * self.s, py + ph * 0.5, sw_thin, grid_col);
        }
    }

    fn draw_eq_bars(&self, r: UiRect, playing: bool, phase: u8, col: D2D1_COLOR_F) {
        let bw = 2.6 * self.s;
        let gap = 2.6 * self.s;
        let heights: [[f32; 4]; 4] = [
            [0.45, 0.92, 0.62, 0.36],
            [0.78, 0.42, 0.95, 0.58],
            [0.36, 0.84, 0.48, 0.88],
            [0.64, 0.55, 0.82, 0.40],
        ];
        let pat = if playing { heights[(phase as usize) % 4] } else { [0.28, 0.38, 0.32, 0.24] };
        let tot = bw * 4.0 + gap * 3.0;
        let ox = r.x + (r.w - tot) * 0.5;
        for (i, h_frac) in pat.iter().enumerate() {
            let bh = (r.h * h_frac).max(3.0 * self.s);
            let bx = ox + (i as f32) * (bw + gap);
            let by = r.y + (r.h - bh) * 0.5;
            self.fill_rr(UiRect::new(bx, by, bw, bh), bw * 0.5, col);
        }
    }

    fn vec_antigravity_star(&self, r: UiRect, col: D2D1_COLOR_F) {
        let Ok(geo) = (unsafe { self.factory.CreatePathGeometry() }) else { return };
        let Ok(sink) = (unsafe { geo.Open() }) else { return };
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let rx = r.w * 0.46;
        let ry = r.h * 0.46;
        let k = 0.22;
        let q1 = windows::Win32::Graphics::Direct2D::D2D1_QUADRATIC_BEZIER_SEGMENT { point1: D2D_POINT_2F { x: cx + rx * k, y: cy - ry * k }, point2: D2D_POINT_2F { x: cx + rx, y: cy } };
        let q2 = windows::Win32::Graphics::Direct2D::D2D1_QUADRATIC_BEZIER_SEGMENT { point1: D2D_POINT_2F { x: cx + rx * k, y: cy + ry * k }, point2: D2D_POINT_2F { x: cx, y: cy + ry } };
        let q3 = windows::Win32::Graphics::Direct2D::D2D1_QUADRATIC_BEZIER_SEGMENT { point1: D2D_POINT_2F { x: cx - rx * k, y: cy + ry * k }, point2: D2D_POINT_2F { x: cx - rx, y: cy } };
        let q4 = windows::Win32::Graphics::Direct2D::D2D1_QUADRATIC_BEZIER_SEGMENT { point1: D2D_POINT_2F { x: cx - rx * k, y: cy - ry * k }, point2: D2D_POINT_2F { x: cx, y: cy - ry } };
        unsafe {
            sink.BeginFigure(D2D_POINT_2F { x: cx, y: cy - ry }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddQuadraticBezier(&raw const q1);
            sink.AddQuadraticBezier(&raw const q2);
            sink.AddQuadraticBezier(&raw const q3);
            sink.AddQuadraticBezier(&raw const q4);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
            self.set_col(col);
            self.dc.FillGeometry(&geo, &self.brush, None);
        }
    }

    fn vec_opencode_term(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.45 * self.s;
        self.stroke_rr(UiRect::new(r.x + 0.5 * self.s, r.y + 1.5 * self.s, r.w - 1.0 * self.s, r.h - 3.0 * self.s), 3.0 * self.s, col, sw);
        let cx = r.x + r.w * 0.34;
        let cy = r.y + r.h * 0.52;
        self.line(cx - 2.0 * self.s, cy - 2.0 * self.s, cx + 1.0 * self.s, cy, sw, col);
        self.line(cx + 1.0 * self.s, cy, cx - 2.0 * self.s, cy + 2.0 * self.s, sw, col);
        self.line(r.x + r.w * 0.55, cy + 1.8 * self.s, r.x + r.w * 0.76, cy + 1.8 * self.s, sw, col);
    }

    fn vec_cpu(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.35 * self.s;
        let inner = UiRect::new(r.x + 2.5 * self.s, r.y + 2.5 * self.s, r.w - 5.0 * self.s, r.h - 5.0 * self.s);
        self.stroke_rr(inner, 2.0 * self.s, col, sw);
        self.fill_rr(UiRect::new(inner.x + 2.8 * self.s, inner.y + 2.8 * self.s, inner.w - 5.6 * self.s, inner.h - 5.6 * self.s), 1.0 * self.s, col);
        for off in [0.33, 0.67] {
            let px = r.x + r.w * off;
            let py = r.y + r.h * off;
            self.line(px, r.y + 0.5 * self.s, px, inner.y, sw, col);
            self.line(px, inner.bottom(), px, r.bottom() - 0.5 * self.s, sw, col);
            self.line(r.x + 0.5 * self.s, py, inner.x, py, sw, col);
            self.line(inner.right(), py, r.right() - 0.5 * self.s, py, sw, col);
        }
    }

    fn vec_ram(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.35 * self.s;
        self.stroke_rr(UiRect::new(r.x + 1.0 * self.s, r.y + 2.5 * self.s, r.w - 2.0 * self.s, r.h - 5.5 * self.s), 1.8 * self.s, col, sw);
        for off in [0.28, 0.50, 0.72] {
            let px = r.x + r.w * off;
            self.line(px, r.bottom() - 3.0 * self.s, px, r.bottom() - 0.6 * self.s, sw, col);
        }
    }

    fn vec_speaker(&self, r: UiRect, muted: bool, col: D2D1_COLOR_F) {
        let sw = 1.4 * self.s;
        let cy = r.y + r.h * 0.5;
        self.fill_rr(UiRect::new(r.x + 1.2 * self.s, cy - 2.4 * self.s, 3.0 * self.s, 4.8 * self.s), 0.8 * self.s, col);
        let Ok(geo) = (unsafe { self.factory.CreatePathGeometry() }) else { return };
        if let Ok(sink) = unsafe { geo.Open() } {
            unsafe {
                sink.BeginFigure(D2D_POINT_2F { x: r.x + 3.8 * self.s, y: cy - 2.4 * self.s }, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(D2D_POINT_2F { x: r.x + 7.6 * self.s, y: cy - 5.0 * self.s });
                sink.AddLine(D2D_POINT_2F { x: r.x + 7.6 * self.s, y: cy + 5.0 * self.s });
                sink.AddLine(D2D_POINT_2F { x: r.x + 3.8 * self.s, y: cy + 2.4 * self.s });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                self.set_col(col);
                self.dc.FillGeometry(&geo, &self.brush, None);
            }
        }
        if muted {
            self.line(r.x + 9.6 * self.s, cy - 2.4 * self.s, r.x + 13.4 * self.s, cy + 2.4 * self.s, sw, col);
            self.line(r.x + 13.4 * self.s, cy - 2.4 * self.s, r.x + 9.6 * self.s, cy + 2.4 * self.s, sw, col);
        } else {
            self.arc_span(r.x + 7.8 * self.s, cy, 2.8 * self.s, -0.75, 0.75, col, sw);
            self.arc_span(r.x + 7.8 * self.s, cy, 5.2 * self.s, -0.75, 0.75, col, sw);
        }
    }

    fn vec_mouse_battery(&self, r: UiRect, charging: bool, col: D2D1_COLOR_F) {
        let sw = 1.35 * self.s;
        let m = UiRect::new(r.x + 2.5 * self.s, r.y + 0.8 * self.s, r.w - 5.0 * self.s, r.h - 1.6 * self.s);
        self.stroke_rr(m, m.w * 0.48, col, sw);
        let cx = m.x + m.w * 0.5;
        if charging {
            self.line(cx + 0.6 * self.s, m.y + 3.0 * self.s, cx - 1.2 * self.s, m.y + 6.4 * self.s, sw, col);
            self.line(cx - 1.2 * self.s, m.y + 6.4 * self.s, cx + 1.2 * self.s, m.y + 6.4 * self.s, sw, col);
            self.line(cx + 1.2 * self.s, m.y + 6.4 * self.s, cx - 0.6 * self.s, m.y + 9.8 * self.s, sw, col);
        } else {
            self.line(cx, m.y + 2.8 * self.s, cx, m.y + 5.6 * self.s, sw, col);
        }
    }

    fn vec_power(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.55 * self.s;
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.54;
        self.arc_span(cx, cy, r.w * 0.38, -0.85, 3.99, col, sw);
        self.line(cx, r.y + 1.2 * self.s, cx, cy - 0.5 * self.s, sw, col);
    }

    fn vec_music(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.5 * self.s;
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        self.line(cx - 2.0 * self.s, cy + 3.5 * self.s, cx - 2.0 * self.s, cy - 4.0 * self.s, sw, col);
        self.line(cx - 2.0 * self.s, cy - 4.0 * self.s, cx + 4.5 * self.s, cy - 5.2 * self.s, sw, col);
        self.line(cx + 4.5 * self.s, cy - 5.2 * self.s, cx + 4.5 * self.s, cy + 2.2 * self.s, sw, col);
        self.fill_rr(UiRect::new(cx - 5.0 * self.s, cy + 2.0 * self.s, 4.0 * self.s, 3.2 * self.s), 1.6 * self.s, col);
        self.fill_rr(UiRect::new(cx + 1.5 * self.s, cy + 0.8 * self.s, 4.0 * self.s, 3.2 * self.s), 1.6 * self.s, col);
    }

    fn vec_play(&self, r: UiRect, col: D2D1_COLOR_F) {
        let cx = r.x + r.w * 0.53;
        let cy = r.y + r.h * 0.5;
        let d = 5.0 * self.s;
        self.fill_tri((cx - d * 0.75, cy - d), (cx + d, cy), (cx - d * 0.75, cy + d), col);
    }

    fn vec_pause(&self, r: UiRect, col: D2D1_COLOR_F) {
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let bw = 3.0 * self.s;
        let bh = 10.0 * self.s;
        self.fill_rr(UiRect::new(cx - 4.2 * self.s, cy - bh * 0.5, bw, bh), 1.2 * self.s, col);
        self.fill_rr(UiRect::new(cx + 1.2 * self.s, cy - bh * 0.5, bw, bh), 1.2 * self.s, col);
    }

    fn vec_prev(&self, r: UiRect, col: D2D1_COLOR_F) {
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let d = 4.4 * self.s;
        self.fill_rr(UiRect::new(cx - d - 2.0 * self.s, cy - d, 2.0 * self.s, d * 2.0), 1.0 * self.s, col);
        self.fill_tri((cx + d, cy - d), (cx - d * 0.6, cy), (cx + d, cy + d), col);
    }

    fn vec_next(&self, r: UiRect, col: D2D1_COLOR_F) {
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let d = 4.4 * self.s;
        self.fill_tri((cx - d, cy - d), (cx + d * 0.6, cy), (cx - d, cy + d), col);
        self.fill_rr(UiRect::new(cx + d, cy - d, 2.0 * self.s, d * 2.0), 1.0 * self.s, col);
    }

    fn fill_tri(&self, a: (f32, f32), b: (f32, f32), c: (f32, f32), col: D2D1_COLOR_F) {
        let Ok(geo) = (unsafe { self.factory.CreatePathGeometry() }) else { return };
        if let Ok(sink) = unsafe { geo.Open() } {
            unsafe {
                sink.BeginFigure(D2D_POINT_2F { x: a.0, y: a.1 }, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(D2D_POINT_2F { x: b.0, y: b.1 });
                sink.AddLine(D2D_POINT_2F { x: c.0, y: c.1 });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                self.set_col(col);
                self.dc.FillGeometry(&geo, &self.brush, None);
            }
        }
    }

    fn vec_check(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.8 * self.s;
        self.line(r.x + 3.5 * self.s, r.y + 8.5 * self.s, r.x + 6.8 * self.s, r.y + 11.6 * self.s, sw, col);
        self.line(r.x + 6.8 * self.s, r.y + 11.6 * self.s, r.x + 12.6 * self.s, r.y + 5.0 * self.s, sw, col);
    }

    fn vec_wallpaper(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.45 * self.s;
        self.stroke_rr(UiRect::new(r.x + 1.0 * self.s, r.y + 2.0 * self.s, r.w - 2.0 * self.s, r.h - 4.0 * self.s), 2.5 * self.s, col, sw);
        self.line(r.x + 2.5 * self.s, r.bottom() - 3.5 * self.s, r.x + 6.5 * self.s, r.y + 7.5 * self.s, sw, col);
        self.line(r.x + 6.5 * self.s, r.y + 7.5 * self.s, r.x + 10.0 * self.s, r.bottom() - 4.5 * self.s, sw, col);
        self.line(r.x + 9.0 * self.s, r.bottom() - 5.5 * self.s, r.x + 12.5 * self.s, r.y + 9.0 * self.s, sw, col);
    }

    fn vec_game(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.45 * self.s;
        self.stroke_rr(UiRect::new(r.x + 0.8 * self.s, r.y + 3.2 * self.s, r.w - 1.6 * self.s, r.h - 6.4 * self.s), 4.2 * self.s, col, sw);
        let cy = r.y + r.h * 0.5;
        self.line(r.x + 3.8 * self.s, cy, r.x + 7.0 * self.s, cy, sw, col);
        self.line(r.x + 5.4 * self.s, cy - 1.6 * self.s, r.x + 5.4 * self.s, cy + 1.6 * self.s, sw, col);
        self.fill_rr(UiRect::new(r.x + 10.2 * self.s, cy - 1.6 * self.s, 1.8 * self.s, 1.8 * self.s), 0.9 * self.s, col);
        self.fill_rr(UiRect::new(r.x + 11.4 * self.s, cy + 0.4 * self.s, 1.8 * self.s, 1.8 * self.s), 0.9 * self.s, col);
    }

    fn vec_lock(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.45 * self.s;
        self.stroke_rr(UiRect::new(r.x + 2.2 * self.s, r.y + 6.8 * self.s, r.w - 4.4 * self.s, r.h - 7.8 * self.s), 2.2 * self.s, col, sw);
        self.arc_span(r.x + r.w * 0.5, r.y + 6.8 * self.s, 3.2 * self.s, PI, 2.0 * PI, col, sw);
    }

    fn vec_moon(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.5 * self.s;
        self.arc_span(r.x + r.w * 0.52, r.y + r.h * 0.52, r.w * 0.36, 0.3, 4.9, col, sw);
    }

    fn vec_signout(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.45 * self.s;
        let cy = r.y + r.h * 0.5;
        self.line(r.x + 2.0 * self.s, r.y + 2.0 * self.s, r.x + 2.0 * self.s, r.bottom() - 2.0 * self.s, sw, col);
        self.line(r.x + 5.5 * self.s, cy, r.right() - 2.0 * self.s, cy, sw, col);
        self.line(r.right() - 5.0 * self.s, cy - 3.0 * self.s, r.right() - 2.0 * self.s, cy, sw, col);
        self.line(r.right() - 5.0 * self.s, cy + 3.0 * self.s, r.right() - 2.0 * self.s, cy, sw, col);
    }

    fn vec_gear(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.45 * self.s;
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        self.set_col(col);
        let el1 = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 3.0 * self.s, radiusY: 3.0 * self.s };
        let el2 = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 5.8 * self.s, radiusY: 5.8 * self.s };
        unsafe {
            self.dc.DrawEllipse(&raw const el1, &self.brush, sw, self.round_stroke);
            self.dc.DrawEllipse(&raw const el2, &self.brush, sw, self.round_stroke);
        }
    }

    fn vec_refresh(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.5 * self.s;
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        self.arc_span(cx, cy, r.w * 0.36, -0.5, 4.4, col, sw);
        self.line(cx + 2.5 * self.s, r.y + 2.2 * self.s, cx + 5.4 * self.s, r.y + 4.2 * self.s, sw, col);
    }

    fn vec_restart(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.5 * self.s;
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        self.arc_span(cx, cy, r.w * 0.36, 0.5, 5.4, col, sw);
        self.line(cx - 5.2 * self.s, r.y + 4.4 * self.s, cx - 2.4 * self.s, r.y + 2.2 * self.s, sw, col);
    }

    fn vec_taskbar(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.45 * self.s;
        self.stroke_rr(UiRect::new(r.x + 1.2 * self.s, r.y + 2.2 * self.s, r.w - 2.4 * self.s, r.h - 4.4 * self.s), 2.2 * self.s, col, sw);
        self.line(r.x + 2.0 * self.s, r.bottom() - 5.2 * self.s, r.right() - 2.0 * self.s, r.bottom() - 5.2 * self.s, sw, col);
    }

    fn vec_close(&self, r: UiRect, col: D2D1_COLOR_F) {
        let sw = 1.6 * self.s;
        self.line(r.x + 3.0 * self.s, r.y + 3.0 * self.s, r.right() - 3.0 * self.s, r.bottom() - 3.0 * self.s, sw, col);
        self.line(r.right() - 3.0 * self.s, r.y + 3.0 * self.s, r.x + 3.0 * self.s, r.bottom() - 3.0 * self.s, sw, col);
    }

    fn text_left(&self, text: &str, r: UiRect, size: f32, weight: i32, mono: bool, col: D2D1_COLOR_F) {
        self.draw_layout_text(text, r, size, weight, 0, mono, col);
    }

    fn text_centered(&self, text: &str, r: UiRect, size: f32, weight: i32, mono: bool, col: D2D1_COLOR_F) {
        self.draw_layout_text(text, r, size, weight, 1, mono, col);
    }

    fn text_right(&self, text: &str, r: UiRect, size: f32, weight: i32, mono: bool, col: D2D1_COLOR_F) {
        self.draw_layout_text(text, r, size, weight, 2, mono, col);
    }

    fn draw_layout_text(&self, text: &str, r: UiRect, size: f32, weight: i32, align: u8, mono: bool, col: D2D1_COLOR_F) {
        let Some(layout) = self.fonts.make_layout(text, size, weight, align, mono, r.w, r.h) else { return };
        self.set_col(col);
        unsafe {
            self.dc.DrawTextLayout(D2D_POINT_2F { x: r.x.round(), y: r.y.round() }, &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }

    fn draw_cached_icon(&self, key: &str, dst: UiRect, opacity: f32) -> bool {
        let Some(ic) = self.icons.get(key) else { return false };
        if ic.width == 0 || ic.height == 0 { return false; }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: ManuallyDrop::new(None),
        };
        let Ok(bmp): Result<ID2D1Bitmap1, _> = (unsafe {
            self.dc.CreateBitmap(D2D_SIZE_U { width: ic.width, height: ic.height }, Some(ic.data.as_ptr().cast()), ic.width * 4, &raw const props)
        }) else {
            return false;
        };
        let r = D2D_RECT_F { left: dst.x, top: dst.y, right: dst.right(), bottom: dst.bottom() };
        unsafe {
            ID2D1RenderTarget::DrawBitmap(self.dc, &bmp, Some(&raw const r), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
        true
    }

    fn draw_cached_icon_rounded(&self, key: &str, dst: UiRect, rad: f32, opacity: f32) -> bool {
        let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: dst.x, top: dst.y, right: dst.right(), bottom: dst.bottom() }, radiusX: rad, radiusY: rad };
        let Ok(geo) = (unsafe { self.factory.CreateRoundedRectangleGeometry(&raw const rr) }) else {
            return self.draw_cached_icon(key, dst, opacity);
        };
        let params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: rr.rect,
            geometricMask: ManuallyDrop::new(Some(geo.into())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: windows::Foundation::Numerics::Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 },
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe { self.dc.PushLayer(&raw const params, None); }
        let ok = self.draw_cached_icon(key, dst, opacity);
        unsafe {
            self.dc.PopLayer();
            let mut p = params;
            ManuallyDrop::drop(&mut p.geometricMask);
            ManuallyDrop::drop(&mut p.opacityBrush);
        }
        ok
    }

    fn draw_sparkline(&self, r: UiRect, history: &VecDeque<f32>, col: D2D1_COLOR_F) {
        if history.len() < 2 { return; }
        let Ok(geo) = (unsafe { self.factory.CreatePathGeometry() }) else { return };
        let Ok(sink) = (unsafe { geo.Open() }) else { return };
        let n = history.len();
        for (i, &val) in history.iter().enumerate() {
            let t = i as f32 / (n - 1) as f32;
            let x = r.x + t * r.w;
            let norm = (val / 100.0).clamp(0.06, 1.0);
            let y = r.bottom() - norm * r.h;
            let pt = D2D_POINT_2F { x, y };
            unsafe {
                if i == 0 { sink.BeginFigure(pt, D2D1_FIGURE_BEGIN_HOLLOW); } else { sink.AddLine(pt); }
            }
        }
        unsafe {
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            self.set_col(col);
            self.dc.DrawGeometry(&geo, &self.brush, 1.6 * self.s, self.round_stroke);
        }
    }

    fn ring_gauge(&self, cx: f32, cy: f32, r: f32, frac: f32, col: D2D1_COLOR_F, track: D2D1_COLOR_F) {
        self.arc_span(cx, cy, r, -PI * 0.5, -PI * 0.5 + 0.999 * 2.0 * PI, track, 2.1 * self.s);
        let f = frac.clamp(0.04, 0.999);
        self.arc_span(cx, cy, r, -PI * 0.5, -PI * 0.5 + f * 2.0 * PI, col, 2.2 * self.s);
    }

    fn arc_span(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, col: D2D1_COLOR_F, stroke: f32) {
        let Ok(geo) = (unsafe { self.factory.CreatePathGeometry() }) else { return };
        let Ok(sink) = (unsafe { geo.Open() }) else { return };
        let sweep = (a1 - a0).abs();
        let start = D2D_POINT_2F { x: cx + r * a0.cos(), y: cy + r * a0.sin() };
        let end = D2D_POINT_2F { x: cx + r * a1.cos(), y: cy + r * a1.sin() };
        let seg = D2D1_ARC_SEGMENT {
            point: end,
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: if sweep > PI { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
        };
        unsafe {
            sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&raw const seg);
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            self.set_col(col);
            self.dc.DrawGeometry(&geo, &self.brush, stroke, self.round_stroke);
        }
    }

    fn quota_bar(&self, x: f32, y: f32, w: f32, label: &str, pct_used: u8, col: D2D1_COLOR_F) {
        self.text_left(label, UiRect::new(x, y, w * 0.65, 13.0 * self.s), 10.5 * self.s, 400, false, COL_SUB);
        self.text_right(&format!("{pct_used}%"), UiRect::new(x + w * 0.65, y, w * 0.35, 13.0 * self.s), 10.5 * s_of(self), 600, true, col);
        let tr = UiRect::new(x, y + 14.0 * self.s, w, 4.5 * self.s);
        self.fill_rr(tr, 2.25 * self.s, COL_TRACK);
        let fw = (w * (f32::from(pct_used.min(100)) / 100.0)).max(if pct_used > 0 { 4.0 * self.s } else { 0.0 });
        if fw > 0.0 {
            self.fill_rr(UiRect::new(x, y + 14.0 * self.s, fw, 4.5 * self.s), 2.25 * self.s, col);
        }
    }
}

fn s_of(p: &Painter<'_>) -> f32 {
    p.s
}

fn used_color(used_pct: u8, normal: D2D1_COLOR_F) -> D2D1_COLOR_F {
    if used_pct >= 85 {
        COL_RED
    } else if used_pct >= 65 {
        COL_ORANGE
    } else {
        normal
    }
}

fn hash_of<T: Hash>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

fn offset_rect(r: UiRect, dx: f32, dy: f32) -> UiRect {
    UiRect::new(r.x + dx, r.y + dy, r.w, r.h)
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn month_es(m: u32) -> &'static str {
    match m {
        1 => "Enero", 2 => "Febrero", 3 => "Marzo", 4 => "Abril", 5 => "Mayo", 6 => "Junio",
        7 => "Julio", 8 => "Agosto", 9 => "Septiembre", 10 => "Octubre", 11 => "Noviembre", 12 => "Diciembre",
        _ => "",
    }
}
