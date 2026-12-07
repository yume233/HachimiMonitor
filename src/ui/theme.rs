use crate::config::ThemeMode;
use crate::platform::taskbar::is_system_taskbar_light;
use gpui::{Hsla, Rgba, rgba};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_light: bool,
    pub bar_bg: Hsla,
    pub label_text: Hsla,
    pub divider: Hsla,
    pub net_down: Hsla,
    pub gpu_accent: Hsla,
    pub cpu_accent: Hsla,
    pub ram_accent: Hsla,

    pub sidebar_bg: Hsla,
    pub panel_bg: Hsla,
    pub panel_card: Hsla,
    pub panel_card_hover: Hsla,
    pub panel_border: Hsla,
    pub panel_border_hover: Hsla,
    pub panel_text: Hsla,
    pub panel_muted: Hsla,
    pub accent_bg: Hsla,
    pub accent_text: Hsla,
}

fn hex_rgba(hex: u32, alpha: f32) -> Hsla {
    let mut c: Rgba = rgba((hex << 8) | 0xFF);
    c.a = alpha.clamp(0.0, 1.0);
    c.into()
}

fn rgb_tuple(hex: u32) -> (f32, f32, f32) {
    (
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    )
}

fn lerp_rgb_alpha(a: u32, b: u32, t: f32, alpha: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    let (r1, g1, b1) = rgb_tuple(a);
    let (r2, g2, b2) = rgb_tuple(b);
    Rgba {
        r: r1 + (r2 - r1) * t,
        g: g1 + (g2 - g1) * t,
        b: b1 + (b2 - b1) * t,
        a: alpha.clamp(0.0, 1.0),
    }
    .into()
}

fn lerp_rgb(a: u32, b: u32, t: f32) -> Hsla {
    lerp_rgb_alpha(a, b, t, 1.0)
}

/// Parses `#RRGGBB` or `RRGGBB` into a 24-bit RGB integer.
pub fn parse_hex_color(s: &str) -> Option<u32> {
    let trimmed = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if trimmed.len() != 6 {
        return None;
    }
    u32::from_str_radix(trimmed, 16).ok()
}

pub fn resolve_bar_base_hex(palette: &Palette, custom_hex: Option<&str>) -> u32 {
    if let Some(hex) = custom_hex.and_then(parse_hex_color) {
        return hex;
    }
    if palette.is_light { 0x18181B } else { 0xF4F4F5 }
}

pub fn resolve_bar_base_color(palette: &Palette, custom_hex: Option<&str>) -> Hsla {
    hex_rgba(resolve_bar_base_hex(palette, custom_hex), 1.0)
}

pub fn bar_text_effect_color(palette: &Palette) -> Hsla {
    if palette.is_light {
        hex_rgba(0xFFFFFF, 0.78)
    } else {
        hex_rgba(0x000000, 0.80)
    }
}

/// Semi-transparent Green -> Yellow -> Red background fill for percentage metrics.
pub fn progress_fill_color(palette: &Palette, ratio: f32) -> Hsla {
    let r = ratio.clamp(0.0, 1.0);
    if palette.is_light {
        const GREEN: u32 = 0x16A34A;
        const YELLOW: u32 = 0xD97706;
        const RED: u32 = 0xDC2626;
        const ALPHA: f32 = 0.36;
        if r <= 0.55 {
            lerp_rgb_alpha(GREEN, YELLOW, r / 0.55, ALPHA)
        } else {
            lerp_rgb_alpha(YELLOW, RED, (r - 0.55) / 0.45, ALPHA)
        }
    } else {
        const GREEN: u32 = 0x22C55E;
        const YELLOW: u32 = 0xEAB308;
        const RED: u32 = 0xEF4444;
        const ALPHA: f32 = 0.50;
        if r <= 0.55 {
            lerp_rgb_alpha(GREEN, YELLOW, r / 0.55, ALPHA)
        } else {
            lerp_rgb_alpha(YELLOW, RED, (r - 0.55) / 0.45, ALPHA)
        }
    }
}

/// Smooth thermal/load color ramp starting from a custom or theme base color:
/// Base (0.0) -> Warm Yellow (0.5) -> Vivid Red (1.0).
pub fn heat_ramp_color_from_base(palette: &Palette, base_hex: u32, heat: f32) -> Hsla {
    let h = heat.clamp(0.0, 1.0);
    if palette.is_light {
        const MID: u32 = 0xD97706;
        const HIGH: u32 = 0xDC2626;
        if h <= 0.5 {
            lerp_rgb(base_hex, MID, h * 2.0)
        } else {
            lerp_rgb(MID, HIGH, (h - 0.5) * 2.0)
        }
    } else {
        const MID: u32 = 0xFACC15;
        const HIGH: u32 = 0xF43F5E;
        if h <= 0.5 {
            lerp_rgb(base_hex, MID, h * 2.0)
        } else {
            lerp_rgb(MID, HIGH, (h - 0.5) * 2.0)
        }
    }
}

/// Smooth thermal/load color ramp: White (0.0) -> Warm Yellow (0.5) -> Vivid Red (1.0).
/// Adapts contrast automatically for dark vs. light Windows 11 taskbar.
pub fn heat_ramp_color(palette: &Palette, heat: f32) -> Hsla {
    let base = if palette.is_light { 0x18181B } else { 0xF4F4F5 };
    heat_ramp_color_from_base(palette, base, heat)
}

pub fn resolve_palette(mode: ThemeMode, bg_opacity: f32) -> Palette {
    let is_light = match mode {
        ThemeMode::System => is_system_taskbar_light(),
        ThemeMode::Light => true,
        ThemeMode::Dark => false,
    };

    if is_light {
        Palette {
            is_light: true,
            bar_bg: hex_rgba(0xFAFAFA, bg_opacity),
            label_text: hex_rgba(0x52525B, 0.85),
            divider: hex_rgba(0x18181B, 0.10),
            net_down: hex_rgba(0x059669, 1.0),
            gpu_accent: hex_rgba(0x7C3AED, 1.0),
            cpu_accent: hex_rgba(0x2563EB, 1.0),
            ram_accent: hex_rgba(0x0D9488, 1.0),

            sidebar_bg: hex_rgba(0xF4F4F5, 1.0),
            panel_bg: hex_rgba(0xFAFAFA, 0.98),
            panel_card: hex_rgba(0xFFFFFF, 1.0),
            panel_card_hover: hex_rgba(0xF4F4F5, 1.0),
            panel_border: hex_rgba(0x18181B, 0.09),
            panel_border_hover: hex_rgba(0x18181B, 0.18),
            panel_text: hex_rgba(0x09090B, 1.0),
            panel_muted: hex_rgba(0x71717A, 1.0),
            accent_bg: hex_rgba(0x18181B, 1.0),
            accent_text: hex_rgba(0xFAFAFA, 1.0),
        }
    } else {
        // Restrained neutral obsidian/zinc surfaces (Linear / Vercel aesthetic)
        Palette {
            is_light: false,
            bar_bg: hex_rgba(0x0D0E11, bg_opacity),
            label_text: hex_rgba(0xA1A1AA, 0.90),
            divider: hex_rgba(0xFFFFFF, 0.08),
            net_down: hex_rgba(0x34D399, 1.0),
            gpu_accent: hex_rgba(0xA78BFA, 1.0),
            cpu_accent: hex_rgba(0x60A5FA, 1.0),
            ram_accent: hex_rgba(0x2DD4BF, 1.0),

            sidebar_bg: hex_rgba(0x090A0D, 1.0),
            panel_bg: hex_rgba(0x0D0E11, 0.97),
            panel_card: hex_rgba(0x15171C, 1.0),
            panel_card_hover: hex_rgba(0x1D2028, 1.0),
            panel_border: hex_rgba(0xFFFFFF, 0.08),
            panel_border_hover: hex_rgba(0xFFFFFF, 0.16),
            panel_text: hex_rgba(0xF4F4F5, 1.0),
            panel_muted: hex_rgba(0x8B8D98, 1.0),
            accent_bg: hex_rgba(0xF4F4F5, 1.0),
            accent_text: hex_rgba(0x09090B, 1.0),
        }
    }
}
