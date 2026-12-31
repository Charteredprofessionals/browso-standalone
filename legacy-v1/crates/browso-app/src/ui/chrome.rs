//! Apple (Safari) × Madify Hybrid native Win32/GDI+ double-buffered browser chrome:
//! - Floating frosted pill tabs inside a true frameless caption bar (soft `–`/`□`/`×` controls)
//! - Clean airy toolbar with circular hover-only vector icons (`←`, `→`, `↻`, `⌂`)
//! - Centered calm pill-shaped Smart Search / Address field with leading icon + inline star (`☆`/`★`)
//! - Zero-overlap right cluster: Downloads (with live ring), Media, RAM pill (`16 MB`), `⋮` Menu
//! - Borderless bookmarks bar with color-tinted initial badges & generous non-truncating labels
//! - Dismissible update infobar card

use browso_core::model::Settings;

use crate::state::tabs::Tab;
use crate::ui::theme::ThemePalette;

/// Calm, airy proportions inspired by Safari & Madify.
pub const TAB_BAR_HEIGHT: i32 = 42;
pub const TOOLBAR_HEIGHT: i32 = 48;
pub const BOOKMARKS_BAR_HEIGHT: i32 = 34;
pub const UPDATE_BANNER_HEIGHT: i32 = 36;
pub const CHROME_HEIGHT: i32 = TAB_BAR_HEIGHT + TOOLBAR_HEIGHT;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateBanner {
    pub version: String,
    pub download_url: String,
    pub sha256: String,
}

pub const fn chrome_height(show_bookmarks_bar: bool) -> i32 {
    if show_bookmarks_bar {
        TAB_BAR_HEIGHT + TOOLBAR_HEIGHT + BOOKMARKS_BAR_HEIGHT
    } else {
        CHROME_HEIGHT
    }
}

pub struct BookmarkBarItem {
    pub label: &'static str,
    pub glyph: &'static str,
    pub color: u32,
    pub url: &'static str,
}

pub const DEFAULT_BOOKMARKS_BAR: &[BookmarkBarItem] = &[
    BookmarkBarItem { label: "Google", glyph: "G", color: 0xFF3B82F6, url: "https://www.google.com" },
    BookmarkBarItem { label: "YouTube", glyph: "Y", color: 0xFFEF4444, url: "https://www.youtube.com" },
    BookmarkBarItem { label: "GitHub", glyph: "H", color: 0xFF6366F1, url: "https://github.com" },
    BookmarkBarItem { label: "Wikipedia", glyph: "W", color: 0xFF10B981, url: "https://www.wikipedia.org" },
    BookmarkBarItem { label: "Downloads", glyph: "D", color: 0xFFF59E0B, url: "browso://downloads" },
    BookmarkBarItem { label: "Settings", glyph: "S", color: 0xFF8B5CF6, url: "browso://settings" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChromeHit {
    #[default]
    None,
    Tab(usize),
    CloseTab(usize),
    NewTabButton,
    BackButton,
    ForwardButton,
    ReloadButton,
    HomeButton,
    AddressBar,
    BookmarkStarButton,
    DownloadsButton,
    OpenMediaButton,
    MemoryButton,
    MenuButton,
    Bookmark(usize),
    UpdateNow,
    DismissUpdate,
    WinMinimize,
    WinMaximize,
    WinClose,
}

impl ChromeHit {
    pub fn is_interactive(self) -> bool {
        !matches!(self, Self::None)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ToolbarLayout {
    pub back: RectI,
    pub forward: RectI,
    pub reload: RectI,
    pub home: RectI,
    pub omnibox: RectI,
    pub star: RectI,
    pub downloads: RectI,
    pub media: RectI,
    pub memory: RectI,
    pub menu: RectI,
}

#[derive(Debug, Default)]
pub struct ChromeState {
    pub address_text: String,
    pub editing_address: bool,
    pub focused: bool,
    pub hovered_tab: Option<usize>,
    pub hovered_hit: ChromeHit,
    pub width: i32,
    pub show_bookmarks_bar: bool,
    pub active_dl_pct: Option<u8>,
    pub active_bookmarked: bool,
    pub ram_mb: u32,
    pub is_loading: bool,
    pub is_maximized: bool,
    pub update_banner: Option<UpdateBanner>,
    pub fullscreen: bool,
}

impl ChromeState {
    pub fn total_height(&self) -> i32 {
        if self.fullscreen {
            return 0;
        }
        let base = chrome_height(self.show_bookmarks_bar);
        if self.update_banner.is_some() {
            base + UPDATE_BANNER_HEIGHT
        } else {
            base
        }
    }

    pub fn menu_anchor_xy(&self) -> (i32, i32) {
        let lay = self.toolbar_layout();
        (lay.menu.right, lay.menu.bottom + 4)
    }

    fn update_banner_top(&self) -> i32 {
        chrome_height(self.show_bookmarks_bar)
    }

    /// Single source of truth for EVERY toolbar button & omnibox rectangle (zero overlap guaranteed).
    pub fn toolbar_layout(&self) -> ToolbarLayout {
        let w = self.width.max(480);
        let btn_top = TAB_BAR_HEIGHT + 8;
        let btn_bot = CHROME_HEIGHT - 8;
        let btn_sz = btn_bot - btn_top; // 32px
        let gap = 4;

        let back = RectI { left: 10, top: btn_top, right: 10 + btn_sz, bottom: btn_bot };
        let forward = RectI { left: back.right + gap, top: btn_top, right: back.right + gap + btn_sz, bottom: btn_bot };
        let reload = RectI { left: forward.right + gap, top: btn_top, right: forward.right + gap + btn_sz, bottom: btn_bot };
        let home = RectI { left: reload.right + gap, top: btn_top, right: reload.right + gap + btn_sz, bottom: btn_bot };

        // Lay out right-side cluster right-to-left so nothing can EVER clip or overlap!
        let menu = RectI { left: w - 10 - btn_sz, top: btn_top, right: w - 10, bottom: btn_bot };
        let mem_w = if self.ram_mb > 0 { 76 } else { btn_sz };
        let memory = RectI { left: menu.left - gap - mem_w, top: btn_top, right: menu.left - gap, bottom: btn_bot };
        let media = RectI { left: memory.left - gap - btn_sz, top: btn_top, right: memory.left - gap, bottom: btn_bot };
        let dl_w = if self.active_dl_pct.is_some() { 70 } else { btn_sz };
        let downloads = RectI { left: media.left - gap - dl_w, top: btn_top, right: media.left - gap, bottom: btn_bot };

        // Safari-inspired generous omnibox centered neatly between left and right clusters
        let avail_left = home.right + 16;
        let avail_right = downloads.left - 16;
        let avail_w = (avail_right - avail_left).max(120);
        let desired_w = avail_w.min(720);
        let omni_left = avail_left + (avail_w - desired_w) / 2;
        let omnibox = RectI {
            left: omni_left,
            top: TAB_BAR_HEIGHT + 7,
            right: omni_left + desired_w,
            bottom: CHROME_HEIGHT - 7,
        };
        let star = RectI {
            left: (omnibox.right - 34).max(omnibox.left),
            top: omnibox.top + 3,
            right: omnibox.right - 6,
            bottom: omnibox.bottom - 3,
        };

        ToolbarLayout { back, forward, reload, home, omnibox, star, downloads, media, memory, menu }
    }

    pub fn begin_address_edit(&mut self) {
        self.editing_address = true;
    }

    pub fn push_address_char(&mut self, ch: char) {
        if !self.editing_address {
            self.editing_address = true;
        }
        if !ch.is_control() && self.address_text.len() < 2048 {
            self.address_text.push(ch);
        }
    }

    pub fn backspace_address(&mut self) {
        if self.editing_address {
            self.address_text.pop();
        }
    }

    pub fn cancel_address_edit(&mut self, current_url: &str) {
        self.editing_address = false;
        self.address_text = current_url.to_string();
    }

    /// Computes deterministic hit-test regions matching the rendered Apple × Madify layout pixel-for-pixel.
    pub fn hit_test(&self, tabs: &[Tab], x: i32, y: i32) -> ChromeHit {
        let total_h = self.total_height();
        if self.fullscreen || y < 0 || y >= total_h {
            return ChromeHit::None;
        }

        // Row 1: Frameless floating-pill tab strip + window controls (– □ ×)
        if y < TAB_BAR_HEIGHT {
            let cap_w = 46;
            if x >= self.width - cap_w {
                return ChromeHit::WinClose;
            }
            if x >= self.width - cap_w * 2 {
                return ChromeHit::WinMaximize;
            }
            if x >= self.width - cap_w * 3 {
                return ChromeHit::WinMinimize;
            }
            let max_tabs_right = (self.width - cap_w * 3 - 48).max(160);
            let tab_w = compute_tab_width_capped(max_tabs_right, tabs.len());
            let mut cursor_x = 10;
            for (idx, _tab) in tabs.iter().enumerate() {
                let tab_rect = RectI {
                    left: cursor_x,
                    top: 6,
                    right: cursor_x + tab_w,
                    bottom: TAB_BAR_HEIGHT - 5,
                };
                let close_rect = RectI {
                    left: tab_rect.right - 26,
                    top: 12,
                    right: tab_rect.right - 6,
                    bottom: 30,
                };
                if close_rect.contains(x, y) {
                    return ChromeHit::CloseTab(idx);
                }
                if tab_rect.contains(x, y) {
                    return ChromeHit::Tab(idx);
                }
                cursor_x += tab_w + 6;
            }
            let plus_rect = RectI {
                left: cursor_x,
                top: 8,
                right: cursor_x + 28,
                bottom: 36,
            };
            if plus_rect.contains(x, y) {
                return ChromeHit::NewTabButton;
            }
            return ChromeHit::None;
        }

        // Row 2: Unified toolbar using shared ToolbarLayout
        if y < CHROME_HEIGHT {
            let lay = self.toolbar_layout();
            if lay.back.contains(x, y) { return ChromeHit::BackButton; }
            if lay.forward.contains(x, y) { return ChromeHit::ForwardButton; }
            if lay.reload.contains(x, y) { return ChromeHit::ReloadButton; }
            if lay.home.contains(x, y) { return ChromeHit::HomeButton; }
            if lay.downloads.contains(x, y) { return ChromeHit::DownloadsButton; }
            if lay.media.contains(x, y) { return ChromeHit::OpenMediaButton; }
            if lay.memory.contains(x, y) { return ChromeHit::MemoryButton; }
            if lay.menu.contains(x, y) { return ChromeHit::MenuButton; }
            if lay.star.contains(x, y) && lay.omnibox.width() > 90 {
                return ChromeHit::BookmarkStarButton;
            }
            if lay.omnibox.contains(x, y) {
                return ChromeHit::AddressBar;
            }
            return ChromeHit::None;
        }

        // Row 3: Clean airy bookmarks bar with full non-truncating labels
        let bm_bottom = chrome_height(self.show_bookmarks_bar);
        if self.show_bookmarks_bar && y < bm_bottom {
            let mut bx = 10;
            for (idx, item) in DEFAULT_BOOKMARKS_BAR.iter().enumerate() {
                let item_w = bookmark_pill_width(item.label);
                let r = RectI {
                    left: bx,
                    top: CHROME_HEIGHT + 4,
                    right: bx + item_w,
                    bottom: bm_bottom - 4,
                };
                if r.contains(x, y) {
                    return ChromeHit::Bookmark(idx);
                }
                bx += item_w + 6;
            }
            return ChromeHit::None;
        }

        // Row 4: Dismissible update infobar
        if self.update_banner.is_some() {
            let top = self.update_banner_top();
            if y >= top && y < top + UPDATE_BANNER_HEIGHT {
                let dismiss_left = (self.width - 38).max(200);
                let dismiss_rect = RectI {
                    left: dismiss_left,
                    top: top + 6,
                    right: dismiss_left + 26,
                    bottom: top + UPDATE_BANNER_HEIGHT - 6,
                };
                if dismiss_rect.contains(x, y) {
                    return ChromeHit::DismissUpdate;
                }
                let update_left = (dismiss_left - 94).max(110);
                let update_rect = RectI {
                    left: update_left,
                    top: top + 6,
                    right: update_left + 84,
                    bottom: top + UPDATE_BANNER_HEIGHT - 6,
                };
                if update_rect.contains(x, y) {
                    return ChromeHit::UpdateNow;
                }
            }
        }
        ChromeHit::None
    }
}

/// Generous width so `"Google"`, `"YouTube"`, `"Wikipedia"`, `"Downloads"` never truncate.
pub fn bookmark_pill_width(label: &str) -> i32 {
    (label.len() as i32 * 8 + 40).clamp(80, 148)
}

pub fn compute_tab_width_capped(available_width: i32, tab_count: usize) -> i32 {
    let available = (available_width - 20).max(120);
    let count = tab_count.max(1) as i32;
    let spacing = (count - 1) * 6;
    ((available - spacing) / count).clamp(88, 224)
}

#[cfg(target_os = "windows")]
pub mod gdiplus_paint {
    use super::*;
    use crate::state::tabs::TabKind;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateSolidBrush,
        DeleteDC, DeleteObject, DrawTextW, FillRect, SelectObject, SetBkMode, SetTextColor,
        DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FONT_CHARSET,
        FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, HDC, SRCCOPY, TRANSPARENT,
    };
    use windows::Win32::Graphics::GdiPlus::{
        FillModeAlternate, GdipAddPathArcI, GdipClosePathFigure, GdipCreateFromHDC,
        GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics,
        GdipDeletePath, GdipDeletePen, GdipDrawArcI, GdipDrawEllipseI, GdipDrawLineI,
        GdipDrawLinesI, GdipDrawPath, GdipFillEllipseI, GdipFillPath, GdipFillPolygonI,
        GdipFillRectangleI, GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap,
        GdipSetSmoothingMode, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, GpBrush,
        GpGraphics, GpPath, GpPen, GpSolidFill, LineCapRound, LineJoinRound, Point,
        SmoothingModeAntiAlias, UnitPixel,
    };

    /// RAII guard for process-wide GDI+ initialization.
    pub struct GdiPlusToken {
        token: usize,
    }

    impl GdiPlusToken {
        pub fn startup() -> Option<Self> {
            let mut token = 0usize;
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            let status = unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()) };
            if status.0 == 0 {
                Some(Self { token })
            } else {
                None
            }
        }
    }

    impl Drop for GdiPlusToken {
        fn drop(&mut self) {
            unsafe { GdiplusShutdown(self.token) };
        }
    }

    /// Double-buffered GDI+ Apple (Safari) × Madify Hybrid chrome.
    pub fn paint_chrome(
        hdc: HDC,
        width: i32,
        tabs: &[Tab],
        active_idx: usize,
        chrome: &ChromeState,
        settings: &Settings,
    ) {
        let total_h = chrome.total_height();
        if width <= 0 || total_h <= 0 {
            return;
        }
        let palette = ThemePalette::from_settings(settings);
        let lay = chrome.toolbar_layout();

        unsafe {
            let mem_dc = CreateCompatibleDC(Some(hdc));
            let bmp = CreateCompatibleBitmap(hdc, width, total_h);
            let old_bmp = SelectObject(mem_dc, bmp.into());

            // 1. GDI+ soft layered surfaces & crisp vector icons
            let mut g: *mut GpGraphics = std::ptr::null_mut();
            if GdipCreateFromHDC(mem_dc, &mut g).0 == 0 && !g.is_null() {
                let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);

                fill_rect(g, palette.strip_argb, 0, 0, width, TAB_BAR_HEIGHT);
                fill_rect(g, palette.toolbar_argb, 0, TAB_BAR_HEIGHT, width, TOOLBAR_HEIGHT);

                let bm_bottom = chrome_height(chrome.show_bookmarks_bar);
                if chrome.show_bookmarks_bar {
                    fill_rect(g, palette.toolbar_argb, 0, CHROME_HEIGHT, width, BOOKMARKS_BAR_HEIGHT);
                }

                // Subtle hairline divider between chrome and web page
                fill_rect(g, palette.divider_argb, 0, bm_bottom - 1, width, 1);

                // Floating Safari-style rounded pill tabs inside the frameless caption bar
                let cap_w = 46;
                let max_tabs_right = (width - cap_w * 3 - 48).max(160);
                let tab_w = compute_tab_width_capped(max_tabs_right, tabs.len());
                let mut x = 10;
                for (i, tab) in tabs.iter().enumerate() {
                    let is_active = i == active_idx;
                    let is_hovered = chrome.hovered_tab == Some(i)
                        || matches!(chrome.hovered_hit, ChromeHit::Tab(h) | ChromeHit::CloseTab(h) if h == i);
                    let th = TAB_BAR_HEIGHT - 11;

                    if is_active {
                        fill_round_rect(g, palette.tab_active_argb, x, 6, tab_w, th, 10);
                        stroke_round_rect(g, palette.tab_rim_argb, x, 6, tab_w, th, 10, 1.0);
                        if tab.kind != TabKind::Normal {
                            let stripe = if tab.kind == TabKind::Ember { 0xFFF97316 } else { 0xFF8B5CF6 };
                            fill_round_rect(g, stripe, x + 14, 6 + th - 3, (tab_w - 28).max(8), 2, 1);
                        }
                    } else if is_hovered {
                        fill_round_rect(g, palette.tab_hover_argb, x, 6, tab_w, th, 10);
                    }

                    // Tab favicon dot / globe indicator
                    let fav_cx = x + 18;
                    let fav_cy = 6 + th / 2;
                    match tab.kind {
                        TabKind::Ember => fill_circle(g, 0xFFF97316, fav_cx - 5, fav_cy - 5, 10),
                        TabKind::Private => fill_circle(g, 0xFF8B5CF6, fav_cx - 5, fav_cy - 5, 10),
                        TabKind::Normal => {
                            let col = if tab.url.starts_with("browso://") {
                                palette.accent.argb
                            } else {
                                palette.icon_muted_argb
                            };
                            draw_globe_icon(g, col, fav_cx, fav_cy, 6);
                        }
                    }

                    // Close `×` button
                    let close_cx = x + tab_w - 16;
                    let close_cy = fav_cy;
                    let close_hov = chrome.hovered_hit == ChromeHit::CloseTab(i);
                    if close_hov {
                        fill_circle(g, palette.hover_argb, close_cx - 9, close_cy - 9, 18);
                    }
                    if is_active || is_hovered {
                        draw_x_icon(g, if close_hov { palette.icon_argb } else { palette.icon_muted_argb }, close_cx, close_cy, 4);
                    }
                    x += tab_w + 6;
                }

                // Soft circular `+` new-tab button
                let plus_cx = x + 14;
                let plus_cy = TAB_BAR_HEIGHT / 2;
                if chrome.hovered_hit == ChromeHit::NewTabButton {
                    fill_circle(g, palette.hover_argb, plus_cx - 14, plus_cy - 14, 28);
                }
                draw_plus_icon(g, palette.icon_argb, plus_cx, plus_cy, 5);

                // Minimalist top-right window controls (–, □/❐, soft coral-red hover ×)
                let min_left = width - cap_w * 3;
                let max_left = width - cap_w * 2;
                let cls_left = width - cap_w;
                if chrome.hovered_hit == ChromeHit::WinMinimize {
                    fill_rect(g, palette.hover_argb, min_left, 0, cap_w, TAB_BAR_HEIGHT - 2);
                }
                if chrome.hovered_hit == ChromeHit::WinMaximize {
                    fill_rect(g, palette.hover_argb, max_left, 0, cap_w, TAB_BAR_HEIGHT - 2);
                }
                let close_win_hov = chrome.hovered_hit == ChromeHit::WinClose;
                if close_win_hov {
                    fill_rect(g, 0xFFFF5F57, cls_left, 0, cap_w, TAB_BAR_HEIGHT - 2);
                }
                let cap_cy = TAB_BAR_HEIGHT / 2;
                draw_minus_icon(g, palette.icon_muted_argb, min_left + cap_w / 2, cap_cy, 5);
                draw_max_icon(g, palette.icon_muted_argb, max_left + cap_w / 2, cap_cy, chrome.is_maximized);
                draw_x_icon(g, if close_win_hov { 0xFFFFFFFF } else { palette.icon_muted_argb }, cls_left + cap_w / 2, cap_cy, 4);

                // Sleek 2px loading bar along bottom of toolbar
                if chrome.is_loading {
                    fill_rect(g, palette.accent.argb, 0, CHROME_HEIGHT - 2, (width / 2).max(140), 2);
                }

                // Nav circular hover-only buttons
                let nav_cy = (lay.back.top + lay.back.bottom) / 2;
                for (rect, hit) in [
                    (lay.back, ChromeHit::BackButton),
                    (lay.forward, ChromeHit::ForwardButton),
                    (lay.reload, ChromeHit::ReloadButton),
                    (lay.home, ChromeHit::HomeButton),
                ] {
                    if chrome.hovered_hit == hit {
                        fill_round_rect(g, palette.hover_argb, rect.left, rect.top, rect.width(), rect.bottom - rect.top, 10);
                    }
                }
                draw_arrow_left(g, palette.icon_argb, (lay.back.left + lay.back.right) / 2, nav_cy);
                draw_arrow_right(g, palette.icon_argb, (lay.forward.left + lay.forward.right) / 2, nav_cy);
                draw_reload_icon(g, palette.icon_argb, (lay.reload.left + lay.reload.right) / 2, nav_cy);
                draw_home_icon(g, palette.icon_argb, (lay.home.left + lay.home.right) / 2, nav_cy);

                // Centered Safari × Madify frosted pill omnibox
                let omni = lay.omnibox;
                let omni_h = omni.bottom - omni.top;
                let omni_r = omni_h / 2;
                fill_round_rect(g, palette.pill_bg_argb, omni.left, omni.top, omni.width(), omni_h, omni_r);
                let rim_col = if chrome.editing_address { palette.accent.argb } else { palette.pill_border_argb };
                let rim_w = if chrome.editing_address { 1.8 } else { 1.0 };
                stroke_round_rect(g, rim_col, omni.left, omni.top, omni.width(), omni_h, omni_r, rim_w);

                // Leading security/search icon inside omnibox
                let lead_cx = omni.left + 19;
                if chrome.address_text.starts_with("https://") {
                    draw_lock_icon(g, palette.icon_muted_argb, lead_cx, nav_cy);
                } else if chrome.address_text.starts_with("http://") {
                    draw_globe_icon(g, palette.icon_muted_argb, lead_cx, nav_cy, 6);
                } else {
                    draw_search_icon(g, palette.icon_muted_argb, lead_cx, nav_cy);
                }

                // Inline bookmark star button
                if omni.width() > 90 {
                    let scx = (lay.star.left + lay.star.right) / 2;
                    if chrome.hovered_hit == ChromeHit::BookmarkStarButton {
                        fill_circle(g, palette.hover_argb, scx - 12, nav_cy - 12, 24);
                    }
                    let scol = if chrome.active_bookmarked { palette.accent.argb } else { palette.icon_muted_argb };
                    draw_star_icon(g, scol, scx, nav_cy, chrome.active_bookmarked);
                }

                // Right cluster (derived from ToolbarLayout — zero overlap!)
                if chrome.hovered_hit == ChromeHit::DownloadsButton {
                    fill_round_rect(g, palette.hover_argb, lay.downloads.left, lay.downloads.top, lay.downloads.width(), 32, 10);
                }
                let dl_cx = lay.downloads.left + 16;
                if let Some(pct) = chrome.active_dl_pct {
                    draw_ring_progress(g, palette.divider_argb, palette.accent.argb, dl_cx, nav_cy, 10, pct);
                }
                draw_download_icon(
                    g,
                    if chrome.active_dl_pct.is_some() { palette.accent.argb } else { palette.icon_argb },
                    dl_cx,
                    nav_cy,
                );

                if chrome.hovered_hit == ChromeHit::OpenMediaButton {
                    fill_round_rect(g, palette.hover_argb, lay.media.left, lay.media.top, lay.media.width(), 32, 10);
                }
                draw_play_icon(g, palette.icon_argb, (lay.media.left + lay.media.right) / 2, nav_cy);

                if chrome.ram_mb > 0 {
                    let mem_bg = if chrome.hovered_hit == ChromeHit::MemoryButton {
                        palette.hover_argb
                    } else {
                        palette.pill_bg_argb
                    };
                    fill_round_rect(g, mem_bg, lay.memory.left, lay.memory.top + 2, lay.memory.width(), 28, 14);
                    stroke_round_rect(g, palette.pill_border_argb, lay.memory.left, lay.memory.top + 2, lay.memory.width(), 28, 14, 1.0);
                    draw_gauge_icon(g, palette.accent.argb, lay.memory.left + 15, nav_cy);
                } else {
                    if chrome.hovered_hit == ChromeHit::MemoryButton {
                        fill_round_rect(g, palette.hover_argb, lay.memory.left, lay.memory.top, lay.memory.width(), 32, 10);
                    }
                    draw_gauge_icon(g, palette.icon_argb, (lay.memory.left + lay.memory.right) / 2, nav_cy);
                }

                if chrome.hovered_hit == ChromeHit::MenuButton {
                    fill_round_rect(g, palette.hover_argb, lay.menu.left, lay.menu.top, lay.menu.width(), 32, 10);
                }
                draw_dots_menu_icon(g, palette.icon_argb, (lay.menu.left + lay.menu.right) / 2, nav_cy);

                // Borderless bookmarks bar with color-tinted rounded badges (like Madify!)
                if chrome.show_bookmarks_bar {
                    let mut bx = 10;
                    for (idx, item) in DEFAULT_BOOKMARKS_BAR.iter().enumerate() {
                        let w = bookmark_pill_width(item.label);
                        if chrome.hovered_hit == ChromeHit::Bookmark(idx) {
                            fill_round_rect(g, palette.hover_argb, bx, CHROME_HEIGHT + 4, w, BOOKMARKS_BAR_HEIGHT - 8, 8);
                        }
                        fill_round_rect(g, item.color, bx + 8, CHROME_HEIGHT + 8, 18, 18, 5);
                        bx += w + 6;
                    }
                }

                // Optional Update infobar card
                if chrome.update_banner.is_some() {
                    let top = chrome.update_banner_top();
                    fill_rect(g, palette.pill_bg_argb, 0, top, width, UPDATE_BANNER_HEIGHT);
                    fill_rect(g, palette.divider_argb, 0, top + UPDATE_BANNER_HEIGHT - 1, width, 1);
                    let dismiss_left = (width - 38).max(200);
                    let update_left = (dismiss_left - 94).max(110);
                    fill_round_rect(g, palette.accent.argb, update_left, top + 6, 84, UPDATE_BANNER_HEIGHT - 12, 11);
                    if chrome.hovered_hit == ChromeHit::DismissUpdate {
                        fill_circle(g, palette.hover_argb, dismiss_left, top + 6, 24);
                    }
                    draw_x_icon(g, palette.icon_muted_argb, dismiss_left + 13, top + UPDATE_BANNER_HEIGHT / 2, 4);
                    fill_circle(g, palette.accent.argb, 14, top + 13, 10);
                }

                let _ = GdipDeleteGraphics(g);
            } else {
                let bg = CreateSolidBrush(COLORREF(0x0024181B));
                let rc = RECT { left: 0, top: 0, right: width, bottom: total_h };
                let _ = FillRect(mem_dc, &rc, bg);
                let _ = DeleteObject(bg.into());
            }

            // 2. Crisp Segoe UI typography
            let font_name: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
            let font = CreateFontW(
                -13, 0, 0, 0, 400, 0, 0, 0,
                FONT_CHARSET(0), FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0), FONT_QUALITY(5), 0,
                PCWSTR(font_name.as_ptr()),
            );
            let old_font = SelectObject(mem_dc, font.into());
            let _ = SetBkMode(mem_dc, TRANSPARENT);

            // Tab titles
            let max_tabs_right = (width - 46 * 3 - 48).max(160);
            let tab_w = compute_tab_width_capped(max_tabs_right, tabs.len());
            let mut x = 10;
            for (i, tab) in tabs.iter().enumerate() {
                let tc = if i == active_idx { palette.text_colorref } else { palette.muted_colorref };
                let _ = SetTextColor(mem_dc, COLORREF(tc));
                draw_label(mem_dc, &tab.title, x + 30, 6, x + tab_w - 28, TAB_BAR_HEIGHT - 5);
                x += tab_w + 6;
            }

            // Real native Win32 child EDIT control renders live editable text/URLs;
            // draw crisp theme-matched placeholder when unfocused on New Tab (since classic EDIT ignores EM_SETCUEBANNER without ComCtl v6).
            let is_new_tab = !chrome.editing_address
                && (chrome.address_text.is_empty() || chrome.address_text == "browso://home" || chrome.address_text == "about:blank");
            if is_new_tab {
                let omni = lay.omnibox;
                let _ = SetTextColor(mem_dc, COLORREF(palette.muted_colorref));
                draw_label(
                    mem_dc,
                    "Search or enter website name",
                    omni.left + 34,
                    omni.top,
                    (omni.right - 36).max(omni.left + 40),
                    omni.bottom,
                );
            }

            // Active download percentage text
            if let Some(pct) = chrome.active_dl_pct {
                let _ = SetTextColor(mem_dc, COLORREF(palette.text_colorref));
                draw_label(mem_dc, &format!("{pct}%"), lay.downloads.left + 30, lay.downloads.top, lay.downloads.right - 4, lay.downloads.bottom);
            }

            // RAM pill text (guaranteed zero overlap using lay.memory!)
            if chrome.ram_mb > 0 {
                let _ = SetTextColor(mem_dc, COLORREF(palette.muted_colorref));
                draw_label(mem_dc, &format!("{} MB", chrome.ram_mb), lay.memory.left + 26, lay.memory.top, lay.memory.right - 6, lay.memory.bottom);
            }

            // Bookmarks bar badges + labels
            if chrome.show_bookmarks_bar {
                let mut bx = 10;
                for item in DEFAULT_BOOKMARKS_BAR {
                    let w = bookmark_pill_width(item.label);
                    let _ = SetTextColor(mem_dc, COLORREF(0x00FFFFFF));
                    draw_center(mem_dc, item.glyph, bx + 8, CHROME_HEIGHT + 8, bx + 26, CHROME_HEIGHT + 26);
                    let _ = SetTextColor(mem_dc, COLORREF(palette.text_colorref));
                    draw_label(mem_dc, item.label, bx + 32, CHROME_HEIGHT + 4, bx + w - 6, chrome_height(true) - 4);
                    bx += w + 6;
                }
            }

            // Update infobar text
            if let Some(banner) = &chrome.update_banner {
                let top = chrome.update_banner_top();
                let dismiss_left = (width - 38).max(200);
                let update_left = (dismiss_left - 94).max(110);
                let _ = SetTextColor(mem_dc, COLORREF(palette.text_colorref));
                let label = format!("Browso v{} is available — download and verify update", banner.version);
                draw_label(mem_dc, &label, 32, top + 4, update_left - 12, top + UPDATE_BANNER_HEIGHT - 4);
                let _ = SetTextColor(mem_dc, COLORREF(0x00FFFFFF));
                draw_center(mem_dc, "Update", update_left, top + 6, update_left + 84, top + UPDATE_BANNER_HEIGHT - 6);
            }

            let _ = SelectObject(mem_dc, old_font);
            let _ = DeleteObject(font.into());

            // 3. Single flicker-free blit
            let _ = BitBlt(hdc, 0, 0, width, total_h, Some(mem_dc), 0, 0, SRCCOPY);
            let _ = SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem_dc);
        }
    }

    unsafe fn make_pen(argb: u32, width: f32) -> *mut GpPen {
        let mut pen: *mut GpPen = std::ptr::null_mut();
        if GdipCreatePen1(argb, width, UnitPixel, &mut pen).0 == 0 && !pen.is_null() {
            let _ = GdipSetPenStartCap(pen, LineCapRound);
            let _ = GdipSetPenEndCap(pen, LineCapRound);
            let _ = GdipSetPenLineJoin(pen, LineJoinRound);
            pen
        } else {
            std::ptr::null_mut()
        }
    }

    unsafe fn fill_rect(g: *mut GpGraphics, argb: u32, x: i32, y: i32, w: i32, h: i32) {
        let mut brush: *mut GpSolidFill = std::ptr::null_mut();
        if GdipCreateSolidFill(argb, &mut brush).0 == 0 && !brush.is_null() {
            let _ = GdipFillRectangleI(g, brush as *mut GpBrush, x, y, w, h);
            let _ = GdipDeleteBrush(brush as *mut GpBrush);
        }
    }

    unsafe fn fill_circle(g: *mut GpGraphics, argb: u32, x: i32, y: i32, d: i32) {
        let mut brush: *mut GpSolidFill = std::ptr::null_mut();
        if GdipCreateSolidFill(argb, &mut brush).0 == 0 && !brush.is_null() {
            let _ = GdipFillEllipseI(g, brush as *mut GpBrush, x, y, d, d);
            let _ = GdipDeleteBrush(brush as *mut GpBrush);
        }
    }

    unsafe fn round_path(x: i32, y: i32, w: i32, h: i32, radius: i32) -> *mut GpPath {
        if w <= 0 || h <= 0 { return std::ptr::null_mut(); }
        let r = radius.min(w / 2).min(h / 2).max(1);
        let d = r * 2;
        let mut path: *mut GpPath = std::ptr::null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path).0 != 0 || path.is_null() {
            return std::ptr::null_mut();
        }
        let _ = GdipAddPathArcI(path, x, y, d, d, 180.0, 90.0);
        let _ = GdipAddPathArcI(path, x + w - d, y, d, d, 270.0, 90.0);
        let _ = GdipAddPathArcI(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        let _ = GdipAddPathArcI(path, x, y + h - d, d, d, 90.0, 90.0);
        let _ = GdipClosePathFigure(path);
        path
    }

    unsafe fn fill_round_rect(g: *mut GpGraphics, argb: u32, x: i32, y: i32, w: i32, h: i32, radius: i32) {
        let path = round_path(x, y, w, h, radius);
        if path.is_null() {
            fill_rect(g, argb, x, y, w, h);
            return;
        }
        let mut brush: *mut GpSolidFill = std::ptr::null_mut();
        if GdipCreateSolidFill(argb, &mut brush).0 == 0 && !brush.is_null() {
            let _ = GdipFillPath(g, brush as *mut GpBrush, path);
            let _ = GdipDeleteBrush(brush as *mut GpBrush);
        }
        let _ = GdipDeletePath(path);
    }

    unsafe fn stroke_round_rect(g: *mut GpGraphics, argb: u32, x: i32, y: i32, w: i32, h: i32, radius: i32, stroke_w: f32) {
        let path = round_path(x, y, w, h, radius);
        if path.is_null() { return; }
        let p = make_pen(argb, stroke_w);
        if !p.is_null() {
            let _ = GdipDrawPath(g, p, path);
            let _ = GdipDeletePen(p);
        }
        let _ = GdipDeletePath(path);
    }

    unsafe fn draw_x_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32, r: i32) {
        let p = make_pen(argb, 1.4);
        if !p.is_null() {
            let _ = GdipDrawLineI(g, p, cx - r, cy - r, cx + r, cy + r);
            let _ = GdipDrawLineI(g, p, cx + r, cy - r, cx - r, cy + r);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_minus_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32, r: i32) {
        let p = make_pen(argb, 1.3);
        if !p.is_null() {
            let _ = GdipDrawLineI(g, p, cx - r, cy, cx + r, cy);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_max_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32, restored: bool) {
        let p = make_pen(argb, 1.2);
        if !p.is_null() {
            if restored {
                let front = [
                    Point { X: cx - 5, Y: cy - 3 }, Point { X: cx + 3, Y: cy - 3 },
                    Point { X: cx + 3, Y: cy + 5 }, Point { X: cx - 5, Y: cy + 5 },
                    Point { X: cx - 5, Y: cy - 3 },
                ];
                let back = [
                    Point { X: cx - 3, Y: cy - 5 }, Point { X: cx + 5, Y: cy - 5 },
                    Point { X: cx + 5, Y: cy + 3 },
                ];
                let _ = GdipDrawLinesI(g, p, front.as_ptr(), 5);
                let _ = GdipDrawLinesI(g, p, back.as_ptr(), 3);
            } else {
                let b = [
                    Point { X: cx - 5, Y: cy - 5 }, Point { X: cx + 5, Y: cy - 5 },
                    Point { X: cx + 5, Y: cy + 5 }, Point { X: cx - 5, Y: cy + 5 },
                    Point { X: cx - 5, Y: cy - 5 },
                ];
                let _ = GdipDrawLinesI(g, p, b.as_ptr(), 5);
            }
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_plus_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32, r: i32) {
        let p = make_pen(argb, 1.6);
        if !p.is_null() {
            let _ = GdipDrawLineI(g, p, cx - r, cy, cx + r, cy);
            let _ = GdipDrawLineI(g, p, cx, cy - r, cx, cy + r);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_arrow_left(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        let p = make_pen(argb, 1.6);
        if !p.is_null() {
            let _ = GdipDrawLineI(g, p, cx - 6, cy, cx + 6, cy);
            let _ = GdipDrawLineI(g, p, cx - 6, cy, cx - 1, cy - 5);
            let _ = GdipDrawLineI(g, p, cx - 6, cy, cx - 1, cy + 5);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_arrow_right(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        let p = make_pen(argb, 1.6);
        if !p.is_null() {
            let _ = GdipDrawLineI(g, p, cx - 6, cy, cx + 6, cy);
            let _ = GdipDrawLineI(g, p, cx + 6, cy, cx + 1, cy - 5);
            let _ = GdipDrawLineI(g, p, cx + 6, cy, cx + 1, cy + 5);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_reload_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        let p = make_pen(argb, 1.6);
        if !p.is_null() {
            let _ = GdipDrawArcI(g, p, cx - 6, cy - 6, 12, 12, 35.0, 290.0);
            let _ = GdipDrawLineI(g, p, cx + 5, cy - 6, cx + 5, cy - 1);
            let _ = GdipDrawLineI(g, p, cx + 5, cy - 1, cx, cy - 2);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_home_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        let p = make_pen(argb, 1.5);
        if !p.is_null() {
            let pts = [Point { X: cx - 6, Y: cy - 1 }, Point { X: cx, Y: cy - 6 }, Point { X: cx + 6, Y: cy - 1 }];
            let _ = GdipDrawLinesI(g, p, pts.as_ptr(), 3);
            let walls = [Point { X: cx - 4, Y: cy - 1 }, Point { X: cx - 4, Y: cy + 5 }, Point { X: cx + 4, Y: cy + 5 }, Point { X: cx + 4, Y: cy - 1 }];
            let _ = GdipDrawLinesI(g, p, walls.as_ptr(), 4);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_lock_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        let p = make_pen(argb, 1.3);
        if !p.is_null() {
            let _ = GdipDrawArcI(g, p, cx - 3, cy - 6, 6, 6, 180.0, 180.0);
            let _ = GdipDeletePen(p);
        }
        fill_round_rect(g, argb, cx - 5, cy - 2, 10, 8, 2);
    }

    unsafe fn draw_globe_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32, r: i32) {
        let p = make_pen(argb, 1.2);
        if !p.is_null() {
            let _ = GdipDrawEllipseI(g, p, cx - r, cy - r, r * 2, r * 2);
            let _ = GdipDrawLineI(g, p, cx - r, cy, cx + r, cy);
            let _ = GdipDrawEllipseI(g, p, cx - r / 2, cy - r, r, r * 2);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_search_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        let p = make_pen(argb, 1.4);
        if !p.is_null() {
            let _ = GdipDrawEllipseI(g, p, cx - 5, cy - 5, 8, 8);
            let _ = GdipDrawLineI(g, p, cx + 2, cy + 2, cx + 6, cy + 6);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_star_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32, filled: bool) {
        let pts = [
            Point { X: cx, Y: cy - 6 }, Point { X: cx + 2, Y: cy - 2 }, Point { X: cx + 6, Y: cy - 2 },
            Point { X: cx + 3, Y: cy + 1 }, Point { X: cx + 4, Y: cy + 6 }, Point { X: cx, Y: cy + 3 },
            Point { X: cx - 4, Y: cy + 6 }, Point { X: cx - 3, Y: cy + 1 }, Point { X: cx - 6, Y: cy - 2 },
            Point { X: cx - 2, Y: cy - 2 }, Point { X: cx, Y: cy - 6 },
        ];
        if filled {
            let mut brush: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(argb, &mut brush).0 == 0 && !brush.is_null() {
                let _ = GdipFillPolygonI(g, brush as *mut GpBrush, pts.as_ptr(), 10, FillModeAlternate);
                let _ = GdipDeleteBrush(brush as *mut GpBrush);
            }
        } else {
            let p = make_pen(argb, 1.3);
            if !p.is_null() {
                let _ = GdipDrawLinesI(g, p, pts.as_ptr(), 11);
                let _ = GdipDeletePen(p);
            }
        }
    }

    unsafe fn draw_download_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        let p = make_pen(argb, 1.5);
        if !p.is_null() {
            let _ = GdipDrawLineI(g, p, cx, cy - 6, cx, cy + 3);
            let _ = GdipDrawLineI(g, p, cx - 4, cy - 1, cx, cy + 3);
            let _ = GdipDrawLineI(g, p, cx + 4, cy - 1, cx, cy + 3);
            let _ = GdipDrawLineI(g, p, cx - 5, cy + 6, cx + 5, cy + 6);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_ring_progress(g: *mut GpGraphics, track_argb: u32, fill_argb: u32, cx: i32, cy: i32, r: i32, pct: u8) {
        let tp = make_pen(track_argb, 2.0);
        if !tp.is_null() {
            let _ = GdipDrawEllipseI(g, tp, cx - r, cy - r, r * 2, r * 2);
            let _ = GdipDeletePen(tp);
        }
        let sweep = (f32::from(pct.min(100)) / 100.0) * 360.0;
        let fp = make_pen(fill_argb, 2.0);
        if !fp.is_null() {
            let _ = GdipDrawArcI(g, fp, cx - r, cy - r, r * 2, r * 2, -90.0, sweep);
            let _ = GdipDeletePen(fp);
        }
    }

    unsafe fn draw_play_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        let pts = [Point { X: cx - 4, Y: cy - 5 }, Point { X: cx + 6, Y: cy }, Point { X: cx - 4, Y: cy + 5 }];
        let mut brush: *mut GpSolidFill = std::ptr::null_mut();
        if GdipCreateSolidFill(argb, &mut brush).0 == 0 && !brush.is_null() {
            let _ = GdipFillPolygonI(g, brush as *mut GpBrush, pts.as_ptr(), 3, FillModeAlternate);
            let _ = GdipDeleteBrush(brush as *mut GpBrush);
        }
    }

    unsafe fn draw_gauge_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        let p = make_pen(argb, 1.5);
        if !p.is_null() {
            let _ = GdipDrawArcI(g, p, cx - 6, cy - 5, 12, 12, 160.0, 220.0);
            let _ = GdipDrawLineI(g, p, cx, cy + 2, cx + 4, cy - 3);
            let _ = GdipDeletePen(p);
        }
    }

    unsafe fn draw_dots_menu_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
        for dy in [-5, 0, 5] {
            fill_circle(g, argb, cx - 2, cy + dy - 2, 3);
        }
    }

    unsafe fn draw_label(hdc: HDC, text: &str, left: i32, top: i32, right: i32, bottom: i32) {
        if right <= left { return; }
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT { left, top, right, bottom };
        let _ = DrawTextW(hdc, &mut wide, &mut rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
    }

    unsafe fn draw_center(hdc: HDC, text: &str, left: i32, top: i32, right: i32, bottom: i32) {
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT { left, top, right, bottom };
        let _ = DrawTextW(hdc, &mut wide, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tabs::TabKind;

    #[test]
    fn toolbar_rects_never_overlap_even_with_ram_and_dl_badges() {
        let tabs = vec![
            Tab { id: 1, url: "browso://home".into(), title: "New Tab".into(), kind: TabKind::Normal, pinned: false, group_id: None, created_at_ms: 0 },
        ];
        let mut chrome = ChromeState {
            address_text: "https://example.com".into(),
            width: 1280,
            show_bookmarks_bar: true,
            active_dl_pct: Some(42),
            ram_mb: 16,
            update_banner: Some(UpdateBanner { version: "2.0.0".into(), download_url: "https://example.com/a.exe".into(), sha256: String::new() }),
            ..ChromeState::default()
        };
        let lay = chrome.toolbar_layout();
        assert!(lay.back.right <= lay.forward.left);
        assert!(lay.forward.right <= lay.reload.left);
        assert!(lay.reload.right <= lay.home.left);
        assert!(lay.home.right < lay.omnibox.left);
        assert!(lay.omnibox.right < lay.downloads.left);
        assert!(lay.downloads.right <= lay.media.left);
        assert!(lay.media.right <= lay.memory.left);
        assert!(lay.memory.right <= lay.menu.left);
        assert!(lay.menu.right <= 1280);

        let nav_y = (lay.back.top + lay.back.bottom) / 2;
        assert_eq!(chrome.hit_test(&tabs, (lay.downloads.left + lay.downloads.right) / 2, nav_y), ChromeHit::DownloadsButton);
        assert_eq!(chrome.hit_test(&tabs, (lay.media.left + lay.media.right) / 2, nav_y), ChromeHit::OpenMediaButton);
        assert_eq!(chrome.hit_test(&tabs, (lay.memory.left + lay.memory.right) / 2, nav_y), ChromeHit::MemoryButton);
        assert_eq!(chrome.hit_test(&tabs, (lay.menu.left + lay.menu.right) / 2, nav_y), ChromeHit::MenuButton);
        assert_eq!(chrome.hit_test(&tabs, (lay.star.left + lay.star.right) / 2, nav_y), ChromeHit::BookmarkStarButton);

        // Bookmark pill widths comfortably fit full labels
        for b in DEFAULT_BOOKMARKS_BAR {
            assert!(bookmark_pill_width(b.label) >= (b.label.len() as i32 * 8 + 38));
        }

        chrome.fullscreen = true;
        assert_eq!(chrome.total_height(), 0);
    }
}
