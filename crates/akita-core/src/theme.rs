//! Theme system, color utilities, built-in palettes, and adaptive wallpaper palette extraction.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors that can occur when parsing colors or loading custom theme files.
#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("invalid hex color '{0}'")]
    InvalidHex(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),
}

/// 8-bit RGBA color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Parses `#RRGGBB`, `RRGGBB`, `#RRGGBBAA`, or `RRGGBBAA`.
    pub fn from_hex(hex: &str) -> Result<Self, ThemeError> {
        let stripped = hex.strip_prefix('#').unwrap_or(hex);
        match stripped.len() {
            6 => {
                let r = u8::from_str_radix(&stripped[0..2], 16)
                    .map_err(|_| ThemeError::InvalidHex(hex.to_owned()))?;
                let g = u8::from_str_radix(&stripped[2..4], 16)
                    .map_err(|_| ThemeError::InvalidHex(hex.to_owned()))?;
                let b = u8::from_str_radix(&stripped[4..6], 16)
                    .map_err(|_| ThemeError::InvalidHex(hex.to_owned()))?;
                Ok(Self::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&stripped[0..2], 16)
                    .map_err(|_| ThemeError::InvalidHex(hex.to_owned()))?;
                let g = u8::from_str_radix(&stripped[2..4], 16)
                    .map_err(|_| ThemeError::InvalidHex(hex.to_owned()))?;
                let b = u8::from_str_radix(&stripped[4..6], 16)
                    .map_err(|_| ThemeError::InvalidHex(hex.to_owned()))?;
                let a = u8::from_str_radix(&stripped[6..8], 16)
                    .map_err(|_| ThemeError::InvalidHex(hex.to_owned()))?;
                Ok(Self::new(r, g, b, a))
            }
            _ => Err(ThemeError::InvalidHex(hex.to_owned())),
        }
    }

    /// Formats as `#RRGGBB` when opaque, or `#RRGGBBAA` when translucent.
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    /// Converts to Win32 `COLORREF` (`0x00BBGGRR`).
    pub const fn to_colorref(self) -> u32 {
        ((self.b as u32) << 16) | ((self.g as u32) << 8) | (self.r as u32)
    }

    /// Converts to normalized `[r, g, b, a]` floats for Direct2D.
    pub fn to_d2d_rgba(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        ]
    }
}

/// Overall theme polarity / contrast mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    Light,
    Oled,
}

/// Window backdrop material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackdropKind {
    Acrylic,
    Mica,
    Solid,
}

/// Complete color and material palette for `akita-shell`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemePalette {
    pub name: String,
    pub mode: ThemeMode,
    pub backdrop: BackdropKind,
    pub surface: Color,
    pub surface_elevated: Color,
    pub border: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub accent: Color,
    pub accent_muted: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

impl ThemePalette {
    /// Built-in `oriel` dark translucent theme.
    pub fn oriel() -> Self {
        Self {
            name: "oriel".to_owned(),
            mode: ThemeMode::Dark,
            backdrop: BackdropKind::Acrylic,
            surface: Color::new(16, 18, 24, 212),
            surface_elevated: Color::new(26, 30, 40, 232),
            border: Color::new(255, 255, 255, 28),
            text_primary: Color::rgb(242, 244, 248),
            text_secondary: Color::rgb(156, 163, 175),
            accent: Color::rgb(110, 168, 254),
            accent_muted: Color::new(110, 168, 254, 64),
            success: Color::rgb(74, 222, 128),
            warning: Color::rgb(250, 204, 21),
            danger: Color::rgb(248, 113, 113),
        }
    }

    /// Built-in `akita-oled` pure-black OLED theme.
    pub fn akita_oled() -> Self {
        Self {
            name: "akita-oled".to_owned(),
            mode: ThemeMode::Oled,
            backdrop: BackdropKind::Solid,
            surface: Color::new(0, 0, 0, 245),
            surface_elevated: Color::new(14, 14, 18, 250),
            border: Color::new(255, 255, 255, 22),
            text_primary: Color::rgb(250, 250, 250),
            text_secondary: Color::rgb(140, 140, 150),
            accent: Color::rgb(255, 92, 92),
            accent_muted: Color::new(255, 92, 92, 56),
            success: Color::rgb(52, 211, 153),
            warning: Color::rgb(251, 191, 36),
            danger: Color::rgb(239, 68, 68),
        }
    }

    /// Built-in `nothing` monochrome minimalist theme.
    pub fn nothing() -> Self {
        Self {
            name: "nothing".to_owned(),
            mode: ThemeMode::Dark,
            backdrop: BackdropKind::Mica,
            surface: Color::new(18, 18, 18, 230),
            surface_elevated: Color::new(30, 30, 30, 240),
            border: Color::new(255, 255, 255, 36),
            text_primary: Color::rgb(245, 245, 245),
            text_secondary: Color::rgb(163, 163, 163),
            accent: Color::rgb(215, 25, 33),
            accent_muted: Color::new(215, 25, 33, 64),
            success: Color::rgb(163, 230, 53),
            warning: Color::rgb(250, 204, 21),
            danger: Color::rgb(215, 25, 33),
        }
    }

    /// Loads a custom [`ThemePalette`] from a TOML file.
    pub fn load_from_toml(path: &Path) -> Result<Self, ThemeError> {
        let content = fs::read_to_string(path)?;
        let palette = toml::from_str(&content)?;
        Ok(palette)
    }
}

/// Manages active and available themes, supporting cycling.
#[derive(Debug, Clone)]
pub struct ThemeManager {
    themes: Vec<ThemePalette>,
    active_index: usize,
}

impl Default for ThemeManager {
    fn default() -> Self {
        Self::new("oriel")
    }
}

impl ThemeManager {
    /// Creates a [`ThemeManager`] pre-populated with built-in themes, selecting `initial_name`
    /// if found (or falling back to `oriel` at index 0).
    pub fn new(initial_name: &str) -> Self {
        let themes = vec![
            ThemePalette::oriel(),
            ThemePalette::akita_oled(),
            ThemePalette::nothing(),
        ];
        let active_index = themes
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(initial_name))
            .unwrap_or(0);
        Self {
            themes,
            active_index,
        }
    }

    /// Registers a custom theme (or replaces an existing theme with the same name).
    pub fn register(&mut self, palette: ThemePalette) {
        if let Some(existing) = self
            .themes
            .iter_mut()
            .find(|t| t.name.eq_ignore_ascii_case(&palette.name))
        {
            *existing = palette;
        } else {
            self.themes.push(palette);
        }
    }

    /// Returns the currently active [`ThemePalette`].
    pub fn active(&self) -> &ThemePalette {
        &self.themes[self.active_index]
    }

    /// Cycles to the next theme and returns it.
    pub fn cycle_next(&mut self) -> &ThemePalette {
        self.active_index = (self.active_index + 1) % self.themes.len();
        self.active()
    }

    /// Selects a theme by name, returning `true` if found.
    pub fn select(&mut self, name: &str) -> bool {
        if let Some(idx) = self
            .themes
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(name))
        {
            self.active_index = idx;
            true
        } else {
            false
        }
    }
}

/// Extracts an adaptive dark translucent Oriel-style [`ThemePalette`] from RGB wallpaper samples
/// using lightweight k-means clustering and vibrant accent selection.
pub fn extract_adaptive_palette(rgb_samples: &[[u8; 3]]) -> ThemePalette {
    const K: usize = 4;

    if rgb_samples.is_empty() {
        return ThemePalette::oriel();
    }

    // Initialize up to 4 centroids evenly spaced across the input samples.
    let step = (rgb_samples.len() / K).max(1);
    let mut centroids: [[f32; 3]; K] = [[0.0; 3]; K];
    for (i, c) in centroids.iter_mut().enumerate() {
        let sample = rgb_samples[(i * step).min(rgb_samples.len() - 1)];
        *c = [
            f32::from(sample[0]),
            f32::from(sample[1]),
            f32::from(sample[2]),
        ];
    }

    let mut counts = [0usize; K];
    for _ in 0..6 {
        let mut sums = [[0.0f32; 3]; K];
        counts = [0usize; K];

        for &[r, g, b] in rgb_samples {
            let rf = f32::from(r);
            let gf = f32::from(g);
            let bf = f32::from(b);

            let mut best_idx = 0;
            let mut best_dist = f32::MAX;
            for (idx, c) in centroids.iter().enumerate() {
                let dr = rf - c[0];
                let dg = gf - c[1];
                let db = bf - c[2];
                let dist = dr * dr + dg * dg + db * db;
                if dist < best_dist {
                    best_dist = dist;
                    best_idx = idx;
                }
            }

            sums[best_idx][0] += rf;
            sums[best_idx][1] += gf;
            sums[best_idx][2] += bf;
            counts[best_idx] += 1;
        }

        for idx in 0..K {
            if counts[idx] > 0 {
                let n = counts[idx] as f32;
                centroids[idx] = [sums[idx][0] / n, sums[idx][1] / n, sums[idx][2] / n];
            }
        }
    }

    // Pick the most vibrant centroid (saturation * mild brightness weight) for accent,
    // and the most populated centroid for dark surface tinting.
    let mut accent_idx = 0;
    let mut best_vibrancy = -1.0f32;
    let mut dominant_idx = 0;
    let mut max_count = 0usize;

    for (idx, c) in centroids.iter().enumerate() {
        if counts[idx] > max_count {
            max_count = counts[idx];
            dominant_idx = idx;
        }
        let max_ch = c[0].max(c[1]).max(c[2]);
        let min_ch = c[0].min(c[1]).min(c[2]);
        let sat = if max_ch > 0.0 {
            (max_ch - min_ch) / max_ch
        } else {
            0.0
        };
        let luma = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255.0;
        let vibrancy = sat * (0.4 + 0.6 * luma);
        if vibrancy > best_vibrancy {
            best_vibrancy = vibrancy;
            accent_idx = idx;
        }
    }

    let dom = centroids[dominant_idx];
    let acc = centroids[accent_idx];

    // Dark translucent Oriel surface tinted subtly toward the dominant wallpaper color.
    let surface = Color::new(
        (14.0 + dom[0] * 0.08).clamp(8.0, 36.0) as u8,
        (16.0 + dom[1] * 0.08).clamp(8.0, 36.0) as u8,
        (22.0 + dom[2] * 0.08).clamp(10.0, 42.0) as u8,
        214,
    );
    let surface_elevated = Color::new(
        surface.r.saturating_add(10),
        surface.g.saturating_add(10),
        surface.b.saturating_add(14),
        232,
    );

    let accent = Color::rgb(
        acc[0].clamp(60.0, 255.0) as u8,
        acc[1].clamp(60.0, 255.0) as u8,
        acc[2].clamp(60.0, 255.0) as u8,
    );

    let mut palette = ThemePalette::oriel();
    "adaptive".clone_into(&mut palette.name);
    palette.surface = surface;
    palette.surface_elevated = surface_elevated;
    palette.accent = accent;
    palette.accent_muted = Color::new(accent.r, accent.g, accent.b, 64);
    palette
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_colorref_conversion() {
        let c = Color::from_hex("#1A2B3C").expect("valid hex");
        assert_eq!(c, Color::rgb(0x1A, 0x2B, 0x3C));
        assert_eq!(c.to_hex(), "#1A2B3C");
        assert_eq!(c.to_colorref(), 0x003C_2B1A);

        let d2d = c.to_d2d_rgba();
        assert!((d2d[3] - 1.0).abs() < f32::EPSILON);

        let ca = Color::from_hex("11223380").expect("valid rgba hex");
        assert_eq!(ca.a, 0x80);
        assert_eq!(ca.to_hex(), "#11223380");
    }

    #[test]
    fn theme_manager_cycles_through_builtin_themes() {
        let mut mgr = ThemeManager::new("oriel");
        assert_eq!(mgr.active().name, "oriel");
        assert_eq!(mgr.cycle_next().name, "akita-oled");
        assert_eq!(mgr.cycle_next().name, "nothing");
        assert_eq!(mgr.cycle_next().name, "oriel");
    }

    #[test]
    fn adaptive_palette_extracts_vibrant_accent_and_dark_surface() {
        let samples = vec![
            [12, 14, 20],
            [16, 18, 24],
            [20, 22, 28],
            [240, 60, 90],
            [235, 55, 85],
        ];
        let palette = extract_adaptive_palette(&samples);
        assert_eq!(palette.name, "adaptive");
        assert!(palette.surface.r <= 40);
        assert_eq!(palette.surface.a, 214);
        assert!(palette.accent.r > palette.accent.g);
    }
}
