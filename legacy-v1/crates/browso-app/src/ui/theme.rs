//! Apple (Safari) × Madify Hybrid color-mode and accent theme palette shared across
//! native GDI+ chrome and internal `browso://` WebView2 pages.

use browso_core::model::Settings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccentPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub start_hex: &'static str,
    pub end_hex: &'static str,
    pub argb: u32,
}

pub const ACCENT_PRESETS: &[AccentPreset] = &[
    AccentPreset { id: "ocean", label: "Ocean", start_hex: "#2563eb", end_hex: "#06b6d4", argb: 0xFF2563EB },
    AccentPreset { id: "fire", label: "Ember", start_hex: "#e02a55", end_hex: "#ffa63a", argb: 0xFFE02A55 },
    AccentPreset { id: "aurora", label: "Violet", start_hex: "#7b3cff", end_hex: "#ff6ac8", argb: 0xFF7B3CFF },
    AccentPreset { id: "forest", label: "Forest", start_hex: "#12996a", end_hex: "#b6e34a", argb: 0xFF12996A },
    AccentPreset { id: "gold", label: "Gold", start_hex: "#d97706", end_hex: "#facc15", argb: 0xFFD97706 },
    AccentPreset { id: "rose", label: "Rose", start_hex: "#e11d48", end_hex: "#fb7185", argb: 0xFFE11D48 },
    AccentPreset { id: "ice", label: "Ice", start_hex: "#1c8fd6", end_hex: "#9be8ff", argb: 0xFF1C8FD6 },
    AccentPreset { id: "neon", label: "Neon", start_hex: "#ff2bd6", end_hex: "#22e0ff", argb: 0xFFFF2BD6 },
    AccentPreset { id: "sunset", label: "Sunset", start_hex: "#f0562a", end_hex: "#9a4dff", argb: 0xFFF0562A },
    AccentPreset { id: "matcha", label: "Matcha", start_hex: "#5a8f3c", end_hex: "#d9e8a0", argb: 0xFF5A8F3C },
    AccentPreset { id: "coffee", label: "Coffee", start_hex: "#7a4a2c", end_hex: "#e0b083", argb: 0xFF7A4A2C },
    AccentPreset { id: "graphite", label: "Graphite", start_hex: "#5a6472", end_hex: "#b9c2cf", argb: 0xFF5A6472 },
];

pub const COLOR_MODES: &[(&str, &str)] = &[
    ("light", "Light"),
    ("sepia", "Sepia"),
    ("nordic", "Nordic"),
    ("dark", "Dark"),
    ("oled", "Oled"),
];

pub fn normalize_color_mode(mode: &str) -> &'static str {
    match mode.trim().to_ascii_lowercase().as_str() {
        "light" => "light",
        "sepia" => "sepia",
        "nordic" => "nordic",
        "oled" | "amoled" => "oled",
        _ => "dark",
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub accent: AccentPreset,
    pub mode_id: &'static str,
    pub is_light: bool,
    pub bg_hex: &'static str,
    pub panel_hex: &'static str,
    pub menu_bg_hex: &'static str,
    pub surface_hex: &'static str,
    pub border_hex: &'static str,
    pub text_hex: &'static str,
    pub muted_hex: &'static str,
    pub active_item_bg_hex: &'static str,
    pub active_item_text_hex: &'static str,
    // GDI+ ARGB (0xAARRGGBB) colors
    pub strip_argb: u32,
    pub toolbar_argb: u32,
    pub tab_active_argb: u32,
    pub tab_hover_argb: u32,
    pub tab_rim_argb: u32,
    pub pill_bg_argb: u32,
    pub pill_border_argb: u32,
    pub hover_argb: u32,
    pub divider_argb: u32,
    pub icon_argb: u32,
    pub icon_muted_argb: u32,
    // Win32 COLORREF (0x00BBGGRR) colors
    pub pill_bg_colorref: u32,
    pub text_colorref: u32,
    pub muted_colorref: u32,
}

pub fn resolve_accent(id: &str) -> AccentPreset {
    ACCENT_PRESETS
        .iter()
        .copied()
        .find(|p| p.id.eq_ignore_ascii_case(id))
        .unwrap_or(ACCENT_PRESETS[0])
}

impl ThemePalette {
    pub fn from_settings(settings: &Settings) -> Self {
        Self::from_parts(&settings.color_mode, &settings.theme_accent)
    }

    pub fn from_parts(color_mode: &str, accent_id: &str) -> Self {
        let accent = resolve_accent(accent_id);
        match normalize_color_mode(color_mode) {
            "light" => Self {
                accent,
                mode_id: "light",
                is_light: true,
                bg_hex: "#f6f5f9",
                panel_hex: "rgba(255,255,255,0.88)",
                menu_bg_hex: "#ffffff",
                surface_hex: "#ebe9f0",
                border_hex: "rgba(29,29,31,0.10)",
                text_hex: "#1d1d1f",
                muted_hex: "#6e6e73",
                active_item_bg_hex: "#e7f1f6",
                active_item_text_hex: "#0e7490",
                strip_argb: 0xFFEAE8EE,
                toolbar_argb: 0xFFF5F4F8,
                tab_active_argb: 0xFFFFFFFF,
                tab_hover_argb: 0x80FFFFFF,
                tab_rim_argb: 0x1A000000,
                pill_bg_argb: 0xFFFFFFFF,
                pill_border_argb: 0x18000000,
                hover_argb: 0x12000000,
                divider_argb: 0x14000000,
                icon_argb: 0xFF1D1D1F,
                icon_muted_argb: 0xFF6E6E73,
                pill_bg_colorref: 0x00FFFFFF,
                text_colorref: 0x001F1D1D,
                muted_colorref: 0x00736E6E,
            },
            "sepia" => Self {
                accent,
                mode_id: "sepia",
                is_light: true,
                bg_hex: "#f4ecd8",
                panel_hex: "rgba(251,246,234,0.92)",
                menu_bg_hex: "#fbf6ea",
                surface_hex: "#e9dfc7",
                border_hex: "rgba(74,59,44,0.14)",
                text_hex: "#3f3224",
                muted_hex: "#786652",
                active_item_bg_hex: "#e5dcc5",
                active_item_text_hex: "#8b5a2b",
                strip_argb: 0xFFE8DEC5,
                toolbar_argb: 0xFFF1E8D2,
                tab_active_argb: 0xFFFBF6EA,
                tab_hover_argb: 0x99FBF6EA,
                tab_rim_argb: 0x1E4A3B2C,
                pill_bg_argb: 0xFFFBF6EA,
                pill_border_argb: 0x224A3B2C,
                hover_argb: 0x144A3B2C,
                divider_argb: 0x1A4A3B2C,
                icon_argb: 0xFF3F3224,
                icon_muted_argb: 0xFF786652,
                pill_bg_colorref: 0x00EAF6FB,
                text_colorref: 0x0024323F,
                muted_colorref: 0x00526678,
            },
            "nordic" => Self {
                accent,
                mode_id: "nordic",
                is_light: false,
                bg_hex: "#2e3440",
                panel_hex: "rgba(59,66,82,0.88)",
                menu_bg_hex: "#3b4252",
                surface_hex: "#434c5e",
                border_hex: "rgba(216,222,233,0.13)",
                text_hex: "#eceff4",
                muted_hex: "#aeb8c7",
                active_item_bg_hex: "rgba(136,192,208,0.20)",
                active_item_text_hex: "#88c0d0",
                strip_argb: 0xFF252A34,
                toolbar_argb: 0xFF2E3440,
                tab_active_argb: 0xFF3B4252,
                tab_hover_argb: 0xFF343B49,
                tab_rim_argb: 0x22D8DEE9,
                pill_bg_argb: 0xFF3B4252,
                pill_border_argb: 0x22D8DEE9,
                hover_argb: 0x1ED8DEE9,
                divider_argb: 0x1AD8DEE9,
                icon_argb: 0xFFECEFF4,
                icon_muted_argb: 0xFFAEB8C7,
                pill_bg_colorref: 0x0052423B,
                text_colorref: 0x00F4EFEC,
                muted_colorref: 0x00C7B8AE,
            },
            "oled" => Self {
                accent,
                mode_id: "oled",
                is_light: false,
                bg_hex: "#000000",
                panel_hex: "rgba(20,19,26,0.92)",
                menu_bg_hex: "#14131a",
                surface_hex: "#191820",
                border_hex: "rgba(255,255,255,0.11)",
                text_hex: "#f5f5f7",
                muted_hex: "#98989f",
                active_item_bg_hex: "rgba(56,189,248,0.16)",
                active_item_text_hex: "#7dd3fc",
                strip_argb: 0xFF000000,
                toolbar_argb: 0xFF0C0B10,
                tab_active_argb: 0xFF1C1B24,
                tab_hover_argb: 0xFF14131B,
                tab_rim_argb: 0x22FFFFFF,
                pill_bg_argb: 0xFF17161E,
                pill_border_argb: 0x20FFFFFF,
                hover_argb: 0x22FFFFFF,
                divider_argb: 0x1FFFFFFF,
                icon_argb: 0xFFF5F5F7,
                icon_muted_argb: 0xFF98989F,
                pill_bg_colorref: 0x001E1617,
                text_colorref: 0x00F7F5F5,
                muted_colorref: 0x009F9898,
            },
            _ => Self {
                accent,
                mode_id: "dark",
                is_light: false,
                bg_hex: "#15131d",
                panel_hex: "rgba(37,33,48,0.88)",
                menu_bg_hex: "#252130",
                surface_hex: "#2d293b",
                border_hex: "rgba(255,255,255,0.10)",
                text_hex: "#f5f5f7",
                muted_hex: "#a19eb0",
                active_item_bg_hex: "rgba(56,189,248,0.18)",
                active_item_text_hex: "#7dd3fc",
                strip_argb: 0xFF1B1824,
                toolbar_argb: 0xFF23202E,
                tab_active_argb: 0xFF332E42,
                tab_hover_argb: 0xFF282435,
                tab_rim_argb: 0x22FFFFFF,
                pill_bg_argb: 0xFF181520,
                pill_border_argb: 0x1DFFFFFF,
                hover_argb: 0x1EFFFFFF,
                divider_argb: 0x18FFFFFF,
                icon_argb: 0xFFF0EEF5,
                icon_muted_argb: 0xFFA19EB0,
                pill_bg_colorref: 0x00201518,
                text_colorref: 0x00F7F5F5,
                muted_colorref: 0x00B09EA1,
            },
        }
    }

    pub fn css_vars(&self) -> String {
        format!(
            "--bg:{};--panel:{};--menu-bg:{};--surface:{};--border:{};--text:{};--muted:{};--active-bg:{};--active-text:{};--accent:{};--accent-end:{};--accent-grad:linear-gradient(120deg,{},{});",
            self.bg_hex,
            self.panel_hex,
            self.menu_bg_hex,
            self.surface_hex,
            self.border_hex,
            self.text_hex,
            self.muted_hex,
            self.active_item_bg_hex,
            self.active_item_text_hex,
            self.accent.start_hex,
            self.accent.end_hex,
            self.accent.start_hex,
            self.accent.end_hex,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_known_and_fallback_themes() {
        let p = ThemePalette::from_parts("amoled", "aurora");
        assert_eq!(p.mode_id, "oled");
        assert_eq!(p.bg_hex, "#000000");
        assert_eq!(p.accent.id, "aurora");
        assert!(p.css_vars().contains("#7b3cff"));
        assert_eq!(ACCENT_PRESETS.len(), 12);
        assert_eq!(COLOR_MODES.len(), 5);

        let sp = ThemePalette::from_parts("sepia", "ocean");
        assert!(sp.is_light);
        assert_eq!(sp.bg_hex, "#f4ecd8");

        let nd = ThemePalette::from_parts("nordic", "ice");
        assert!(!nd.is_light);
        assert_eq!(nd.bg_hex, "#2e3440");

        let ol = ThemePalette::from_parts("oled", "ocean");
        assert_eq!(ol.bg_hex, "#000000");

        let d = ThemePalette::from_parts("dark", "ocean");
        assert_eq!(d.strip_argb, 0xFF1B1824);
        assert_eq!(d.toolbar_argb, 0xFF23202E);

        let l = ThemePalette::from_parts("light", "ocean");
        assert_eq!(l.strip_argb, 0xFFEAE8EE);
        assert_eq!(l.toolbar_argb, 0xFFF5F4F8);
    }
}
