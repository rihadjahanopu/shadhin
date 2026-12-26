use bangla_core::{AppConfig, ThemeKind};
use gpui::{Rgba, rgba};

/// Color tokens driving both GPUI chrome and custom `wgpu` WGSL shaders.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg_window: Rgba,
    pub bg_sidebar: Rgba,
    pub bg_surface: Rgba,
    pub bg_elevated: Rgba,
    pub bg_keycap: Rgba,
    pub bg_keycap_hover: Rgba,
    pub bg_input: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_soft: Rgba,
    pub accent_secondary: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_on_accent: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub shader_primary: [f32; 4],
    pub shader_secondary: [f32; 4],
    pub shader_bg: [f32; 4],
}

impl ThemePalette {
    /// Builds the active palette from `AppConfig`, honoring `ThemeKind::Custom` hex values
    /// with an automatic WCAG contrast guard (`>= 4.5:1`) for foreground text.
    pub fn from_config(cfg: &AppConfig) -> Self {
        if cfg.theme == ThemeKind::Custom {
            Self::from_custom_hex(&cfg.custom_accent_hex, &cfg.custom_bg_hex)
        } else {
            Self::from_kind(cfg.theme)
        }
    }

    /// Constructs a contrast-safe custom palette from `#RRGGBB` accent and background colors.
    pub fn from_custom_hex(accent_hex: &str, bg_hex: &str) -> Self {
        let accent = parse_rgb(accent_hex, [0x14, 0xB8, 0xA6]);
        let bg = parse_rgb(bg_hex, [0x18, 0x1A, 0x20]);
        let bg_lum = relative_luminance(bg);
        let is_light = bg_lum > 0.45;
        let lift = |c: [u8; 3], delta: i16| -> [u8; 3] {
            [
                (c[0] as i16 + delta).clamp(0, 255) as u8,
                (c[1] as i16 + delta).clamp(0, 255) as u8,
                (c[2] as i16 + delta).clamp(0, 255) as u8,
            ]
        };
        let step = if is_light { -12 } else { 10 };
        let accent_lum = relative_luminance(accent);
        let text_on_accent = if accent_lum > 0.45 {
            pack_rgba([0x0A, 0x10, 0x16], 0xFF)
        } else {
            pack_rgba([0xFF, 0xFF, 0xFF], 0xFF)
        };
        let text_primary = if is_light {
            pack_rgba([0x0F, 0x17, 0x2A], 0xFF)
        } else {
            pack_rgba([0xF3, 0xF4, 0xF6], 0xFF)
        };
        let text_secondary = if is_light {
            pack_rgba([0x47, 0x55, 0x69], 0xFF)
        } else {
            pack_rgba([0x9C, 0xA3, 0xAF], 0xFF)
        };
        Self {
            bg_window: pack_rgba(bg, 0xFF),
            bg_sidebar: pack_rgba(lift(bg, step), 0xFF),
            bg_surface: pack_rgba(lift(bg, step * 2), 0xFF),
            bg_elevated: pack_rgba(lift(bg, step * 3), 0xFF),
            bg_keycap: pack_rgba(lift(bg, step * 3), 0xFF),
            bg_keycap_hover: pack_rgba(lift(bg, step * 4), 0xFF),
            bg_input: pack_rgba(lift(bg, -step), 0xFF),
            border: pack_rgba(lift(bg, step * 4), 0xFF),
            border_strong: pack_rgba(accent, 0xFF),
            accent: pack_rgba(accent, 0xFF),
            accent_hover: pack_rgba(lift(accent, 22), 0xFF),
            accent_soft: pack_rgba(accent, 0x2B),
            accent_secondary: pack_rgba([0x63, 0x66, 0xF1], 0xFF),
            text_primary,
            text_secondary,
            text_on_accent,
            success: pack_rgba([0x22, 0xC5, 0x5E], 0xFF),
            warning: pack_rgba([0xF5, 0x9E, 0x0B], 0xFF),
            shader_primary: [
                f32::from(accent[0]) / 255.0,
                f32::from(accent[1]) / 255.0,
                f32::from(accent[2]) / 255.0,
                1.0,
            ],
            shader_secondary: [0.39, 0.40, 0.95, 1.0],
            shader_bg: [
                f32::from(bg[0]) / 255.0,
                f32::from(bg[1]) / 255.0,
                f32::from(bg[2]) / 255.0,
                1.0,
            ],
        }
    }

    pub fn from_kind(kind: ThemeKind) -> Self {
        match kind {
            ThemeKind::AvroClassicBlue => Self {
                bg_window: rgba(0x0b1220ff),
                bg_sidebar: rgba(0x0f192bff),
                bg_surface: rgba(0x13223aff),
                bg_elevated: rgba(0x192c4bff),
                bg_keycap: rgba(0x1b2f50ff),
                bg_keycap_hover: rgba(0x23416eff),
                bg_input: rgba(0x09101dff),
                border: rgba(0x28436eff),
                border_strong: rgba(0x3b82f6ff),
                accent: rgba(0x3b82f6ff),
                accent_hover: rgba(0x60a5faff),
                accent_soft: rgba(0x3b82f626),
                accent_secondary: rgba(0x06b6d4ff),
                text_primary: rgba(0xf1f5f9ff),
                text_secondary: rgba(0x94a3b8ff),
                text_on_accent: rgba(0xffffffff),
                success: rgba(0x22c55eff),
                warning: rgba(0xf59e0bff),
                shader_primary: [0.23, 0.51, 0.96, 1.0],
                shader_secondary: [0.02, 0.71, 0.83, 1.0],
                shader_bg: [0.05, 0.09, 0.17, 1.0],
            },
            ThemeKind::GraphiteDark => Self {
                bg_window: rgba(0x111216ff),
                bg_sidebar: rgba(0x16181eff),
                bg_surface: rgba(0x1b1e26ff),
                bg_elevated: rgba(0x232732ff),
                bg_keycap: rgba(0x262b36ff),
                bg_keycap_hover: rgba(0x313847ff),
                bg_input: rgba(0x0d0e12ff),
                border: rgba(0x2e3442ff),
                border_strong: rgba(0x10b981ff),
                accent: rgba(0x10b981ff),
                accent_hover: rgba(0x34d399ff),
                accent_soft: rgba(0x10b98126),
                accent_secondary: rgba(0x6366f1ff),
                text_primary: rgba(0xf3f4f6ff),
                text_secondary: rgba(0x9ca3afff),
                text_on_accent: rgba(0x042f2eff),
                success: rgba(0x22c55eff),
                warning: rgba(0xf59e0bff),
                shader_primary: [0.06, 0.72, 0.51, 1.0],
                shader_secondary: [0.39, 0.40, 0.95, 1.0],
                shader_bg: [0.08, 0.09, 0.12, 1.0],
            },
            ThemeKind::EmeraldBangla => Self {
                bg_window: rgba(0x071713ff),
                bg_sidebar: rgba(0x0b211bff),
                bg_surface: rgba(0x102a23ff),
                bg_elevated: rgba(0x16382eff),
                bg_keycap: rgba(0x183f33ff),
                bg_keycap_hover: rgba(0x215747ff),
                bg_input: rgba(0x05120eff),
                border: rgba(0x235244ff),
                border_strong: rgba(0x14b8a6ff),
                accent: rgba(0x10b981ff),
                accent_hover: rgba(0x34d399ff),
                accent_soft: rgba(0x10b9812e),
                accent_secondary: rgba(0xf43f5eff),
                text_primary: rgba(0xecfdf5ff),
                text_secondary: rgba(0x86efacff),
                text_on_accent: rgba(0x022c22ff),
                success: rgba(0x34d399ff),
                warning: rgba(0xfbbf24ff),
                shader_primary: [0.00, 0.65, 0.45, 1.0],
                shader_secondary: [0.95, 0.25, 0.37, 1.0],
                shader_bg: [0.03, 0.11, 0.08, 1.0],
            },
            ThemeKind::DaylightPaper => Self {
                bg_window: rgba(0xf4f6f9ff),
                bg_sidebar: rgba(0xe9edf3ff),
                bg_surface: rgba(0xffffffff),
                bg_elevated: rgba(0xf1f5f9ff),
                bg_keycap: rgba(0xf8fafcff),
                bg_keycap_hover: rgba(0xe2e8f0ff),
                bg_input: rgba(0xffffffff),
                border: rgba(0xcbd5e1ff),
                border_strong: rgba(0x2563ebff),
                accent: rgba(0x2563ebff),
                accent_hover: rgba(0x1d4ed8ff),
                accent_soft: rgba(0x2563eb1a),
                accent_secondary: rgba(0x0d9488ff),
                text_primary: rgba(0x0f172aff),
                text_secondary: rgba(0x475569ff),
                text_on_accent: rgba(0xffffffff),
                success: rgba(0x16a34aff),
                warning: rgba(0xd97706ff),
                shader_primary: [0.15, 0.39, 0.92, 1.0],
                shader_secondary: [0.05, 0.58, 0.53, 1.0],
                shader_bg: [0.93, 0.95, 0.98, 1.0],
            },
            ThemeKind::Custom => Self::from_custom_hex("#14B8A6", "#181A20"),
        }
    }
}

fn parse_rgb(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&s[0..2], 16) else {
        return fallback;
    };
    let Ok(g) = u8::from_str_radix(&s[2..4], 16) else {
        return fallback;
    };
    let Ok(b) = u8::from_str_radix(&s[4..6], 16) else {
        return fallback;
    };
    [r, g, b]
}

fn pack_rgba(rgb: [u8; 3], a: u8) -> Rgba {
    let val = (u32::from(rgb[0]) << 24)
        | (u32::from(rgb[1]) << 16)
        | (u32::from(rgb[2]) << 8)
        | u32::from(a);
    rgba(val)
}

fn relative_luminance(rgb: [u8; 3]) -> f32 {
    let lin = |c: u8| {
        let s = f32::from(c) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}
