//! Pure-Rust `Ctrl+K` Command Palette (`src/palette_ui.rs`).
//! Zero HTML, zero JavaScript, zero WebView2 overhead — provides fast case-insensitive fuzzy
//! search, smart prefixes (`dl:`, `dns:`, `>`), command ranking, keyboard navigation state,
//! and a Spotlight / Arc-style floating glass card painted directly onto Browso's `Canvas`.

use super::ui::{inset, lerp, op};
use super::*;

/// Maximum number of ranked results shown at once inside the floating card.
pub const MAX_VISIBLE_ROWS: usize = 8;

/// Subtle footer shortcut legend.
const FOOTER_HINT: &str = "↑↓ Navigate · Enter Open · Esc Close";

/// Built-in smart command prefixes.
const DL_PREFIX: &str = "dl:";
const DNS_PREFIX: &str = "dns:";
const CMD_PREFIX: char = '>';

/// Action dispatched when the user activates a command palette item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    SwitchTab(u64),
    OpenUrl(String),
    OpenPage(&'static str),
    SettingsSection(usize),
    DownloadUrl(String),
    SetDns(String),
    OpenEpub(usize),
    OpenNote(usize),
    NewTab,
    EphemeralTab,
    PrivateWindow,
    DouseTabs,
    ToggleSplit,
    TranslatePage,
    SaveNoteClip,
}

/// A single searchable and renderable entry in the command palette.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteItem {
    pub icon: &'static str,
    pub title: String,
    pub subtitle: String,
    pub badge: &'static str,
    pub action: PaletteAction,
    pub score: i32,
}

impl PaletteItem {
    pub fn new(
        icon: &'static str,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        badge: &'static str,
        action: PaletteAction,
        score: i32,
    ) -> Self {
        Self {
            icon,
            title: title.into(),
            subtitle: subtitle.into(),
            badge,
            action,
            score,
        }
    }
}

/// UI state for the open/closed command palette overlay.
#[derive(Clone, Debug, Default)]
pub struct PaletteView {
    pub open: bool,
    pub query: String,
    pub sel: usize,
    pub items: Vec<PaletteItem>,
}

impl PaletteView {
    pub fn new() -> Self {
        Self::default()
    }

    /// Toggles palette visibility, resetting selection and query whenever state flips.
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.query.clear();
            self.sel = 0;
        }
    }

    /// Closes the palette and clears transient search state.
    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.sel = 0;
        self.items.clear();
    }

    /// Replaces the ranked result list and keeps `sel` within bounds.
    pub fn set_items(&mut self, items: Vec<PaletteItem>) {
        self.items = items;
        if self.items.is_empty() {
            self.sel = 0;
        } else if self.sel >= self.items.len() {
            self.sel = self.items.len() - 1;
        }
    }

    /// Moves keyboard selection by `delta` with wrap-around across `self.items`.
    pub fn move_sel(&mut self, delta: i32) {
        let len = self.items.len();
        if len == 0 {
            self.sel = 0;
            return;
        }
        let len_i = len as isize;
        let cur = self.sel.min(len - 1) as isize;
        let next = (cur + delta as isize).rem_euclid(len_i);
        self.sel = next as usize;
    }

    /// Returns the currently highlighted item, if any.
    pub fn selected(&self) -> Option<&PaletteItem> {
        self.items.get(self.sel)
    }

    /// Appends a character to the search query and resets selection to the top match.
    pub fn push_char(&mut self, ch: char) {
        if !ch.is_control() {
            self.query.push(ch);
            self.sel = 0;
        }
    }

    /// Removes the last character from the search query and resets selection to the top match.
    pub fn pop_char(&mut self) {
        if self.query.pop().is_some() {
            self.sel = 0;
        }
    }
}

/// Returns `true` for browser command/navigation actions shown in `>` command mode.
pub fn is_command_action(action: &PaletteAction) -> bool {
    matches!(
        action,
        PaletteAction::NewTab
            | PaletteAction::EphemeralTab
            | PaletteAction::PrivateWindow
            | PaletteAction::DouseTabs
            | PaletteAction::ToggleSplit
            | PaletteAction::TranslatePage
            | PaletteAction::SaveNoteClip
            | PaletteAction::OpenPage(_)
            | PaletteAction::SettingsSection(_)
            | PaletteAction::DownloadUrl(_)
            | PaletteAction::SetDns(_)
    )
}

/// Returns `true` when `ch` acts as a word separator for boundary-bonus scoring.
fn is_boundary(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '-' | '_' | '/' | '.' | ':' | '·' | '|' | '\\' | '(' | '[')
}

/// Fast, case-insensitive fuzzy matcher.
///
/// Score tiers (strictly ordered so each tier always outranks the next):
/// - Empty / whitespace-only query: `Some(0)`
/// - Exact match: `1200`
/// - Exact prefix: `1000` minus a small length delta
/// - Word-boundary substring: `700` minus position & length deltas
/// - Contiguous substring: `450` minus position & length deltas
/// - Ordered subsequence: `200` plus consecutive/boundary bonuses minus gap & length deltas
/// - Non-match: `None`
pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let q = query.trim();
    if q.is_empty() {
        return Some(0);
    }
    let q_chars: Vec<char> = q.to_lowercase().chars().collect();
    let t_chars: Vec<char> = text.to_lowercase().chars().collect();
    if q_chars.len() > t_chars.len() {
        return None;
    }

    let extra_len = (t_chars.len() - q_chars.len()).min(80) as i32;

    // 1. Exact match & exact prefix.
    if t_chars.starts_with(&q_chars) {
        if t_chars.len() == q_chars.len() {
            return Some(1200);
        }
        return Some(1000 - extra_len);
    }

    // 2. Word-boundary contiguous match (search every occurrence for the best boundary hit).
    let last = t_chars.len() - q_chars.len();
    let mut first_sub: Option<usize> = None;
    for i in 1..=last {
        if t_chars[i..i + q_chars.len()] == q_chars[..] {
            if is_boundary(t_chars[i - 1]) {
                let pos_pen = (i.min(60)) as i32;
                return Some(700 - pos_pen - extra_len / 2);
            }
            if first_sub.is_none() {
                first_sub = Some(i);
            }
        }
    }

    // 3. Plain contiguous substring match.
    if let Some(pos) = first_sub {
        let pos_pen = (pos.min(60)) as i32;
        return Some(450 - pos_pen - extra_len / 2);
    }

    // 4. Ordered subsequence match.
    let mut qi = 0usize;
    let mut prev: Option<usize> = None;
    let mut bonus = 0i32;
    let mut gaps = 0i32;

    for (ti, &tc) in t_chars.iter().enumerate() {
        if tc == q_chars[qi] {
            if let Some(p) = prev {
                if ti == p + 1 {
                    bonus += 12;
                } else {
                    gaps += ((ti - p - 1).min(8)) as i32;
                }
            } else {
                gaps += (ti.min(12)) as i32;
            }
            if ti == 0 || is_boundary(t_chars[ti - 1]) {
                bonus += 10;
            }
            prev = Some(ti);
            qi += 1;
            if qi == q_chars.len() {
                let raw = 200 + bonus.min(140) - (gaps * 2).min(120) - (extra_len / 2).min(40);
                return Some(raw.max(1));
            }
        }
    }

    None
}

/// Checks for a case-insensitive ASCII prefix (`dl:` or `dns:`) and returns the trimmed payload.
fn strip_ci_prefix<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| s[prefix.len()..].trim())
}

/// Scores a single candidate against a query across title, subtitle, and badge.
fn match_candidate(query: &str, item: &PaletteItem) -> Option<i32> {
    let title = fuzzy_score(query, &item.title);
    let sub = fuzzy_score(query, &item.subtitle).map(|s| s - 80);
    let badge = fuzzy_score(query, item.badge).map(|s| s - 120);
    title.into_iter().chain(sub).chain(badge).max()
}

/// Ranks candidates for `query`, handling smart prefixes (`dl:`, `dns:`, `>`).
///
/// Sorting is descending by `score`, preserving original relative order on ties, and
/// truncating to `max`.
pub fn rank_items(query: &str, candidates: Vec<PaletteItem>, max: usize) -> Vec<PaletteItem> {
    if max == 0 {
        return Vec::new();
    }
    let trimmed = query.trim();

    // Smart prefix: `dl:<url>` → top action "Download with IDM".
    if let Some(target) = strip_ci_prefix(trimmed, DL_PREFIX) {
        let mut out = Vec::with_capacity(max);
        if !target.is_empty() {
            out.push(PaletteItem::new(
                "\u{E896}",
                "Download with IDM",
                target,
                "IDM",
                PaletteAction::DownloadUrl(target.to_string()),
                10_000,
            ));
        }
        let mut rest: Vec<PaletteItem> = candidates
            .into_iter()
            .filter_map(|mut item| {
                let s = if target.is_empty() {
                    matches!(item.action, PaletteAction::DownloadUrl(_) | PaletteAction::OpenPage("browso://downloads") | PaletteAction::SettingsSection(3)).then_some(item.score)
                } else {
                    match_candidate(target, &item).map(|m| m + item.score.clamp(-50, 100))
                }?;
                item.score = s;
                Some(item)
            })
            .collect();
        rest.sort_by_key(|b| std::cmp::Reverse(b.score));
        out.extend(rest);
        out.truncate(max);
        return out;
    }

    // Smart prefix: `dns:<url>` → top action "Use custom DoH server".
    if let Some(target) = strip_ci_prefix(trimmed, DNS_PREFIX) {
        let mut out = Vec::with_capacity(max);
        if !target.is_empty() {
            out.push(PaletteItem::new(
                "\u{E774}",
                "Use custom DoH server",
                target,
                "DNS",
                PaletteAction::SetDns(target.to_string()),
                10_000,
            ));
        }
        let mut rest: Vec<PaletteItem> = candidates
            .into_iter()
            .filter_map(|mut item| {
                let s = if target.is_empty() {
                    matches!(item.action, PaletteAction::SetDns(_) | PaletteAction::SettingsSection(9)).then_some(item.score)
                } else {
                    match_candidate(target, &item).map(|m| m + item.score.clamp(-50, 100))
                }?;
                item.score = s;
                Some(item)
            })
            .collect();
        rest.sort_by_key(|b| std::cmp::Reverse(b.score));
        out.extend(rest);
        out.truncate(max);
        return out;
    }

    // Command mode: `>` filters strictly to browser commands/actions.
    if let Some(rest_q) = trimmed.strip_prefix(CMD_PREFIX) {
        let q = rest_q.trim();
        let mut out: Vec<PaletteItem> = candidates
            .into_iter()
            .filter(|item| is_command_action(&item.action))
            .filter_map(|mut item| {
                if q.is_empty() {
                    item.score = 0;
                    Some(item)
                } else {
                    let s = match_candidate(q, &item)?;
                    item.score = s + item.score.clamp(-50, 100);
                    Some(item)
                }
            })
            .collect();
        out.sort_by_key(|b| std::cmp::Reverse(b.score));
        out.truncate(max);
        return out;
    }

    // Default ranking mode.
    if trimmed.is_empty() {
        let mut out = candidates;
        out.sort_by_key(|b| std::cmp::Reverse(b.score));
        out.truncate(max);
        return out;
    }

    let mut out: Vec<PaletteItem> = candidates
        .into_iter()
        .filter_map(|mut item| {
            let s = match_candidate(trimmed, &item)?;
            item.score = s + item.score.clamp(-50, 100);
            Some(item)
        })
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.score));
    out.truncate(max);
    out
}

/// Active input mode detected from the current query text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputMode {
    Normal,
    Command,
    Download,
    Dns,
}

fn detect_mode(query: &str) -> InputMode {
    let t = query.trim();
    if strip_ci_prefix(t, DL_PREFIX).is_some() {
        InputMode::Download
    } else if strip_ci_prefix(t, DNS_PREFIX).is_some() {
        InputMode::Dns
    } else if t.starts_with(CMD_PREFIX) {
        InputMode::Command
    } else {
        InputMode::Normal
    }
}

/// Builds the full candidate list from real Browso runtime state.
pub(super) fn build_candidates(
    tabs: &[Tab],
    marks: &[Bookmark],
    history: &[Visit],
    epubs: &[epub_ui::EpubItem],
    notes: &[notes_ui::NoteBook],
) -> Vec<PaletteItem> {
    let mut out = Vec::with_capacity(32 + tabs.len() + marks.len().min(40) + history.len().min(40));

    // 1. Open tabs (highest default priority).
    for tab in tabs {
        let sub = match tab.page {
            Page::Web => tab.address().to_string(),
            _ => tab.page.info().map_or("", |p| p.1).to_string(),
        };
        out.push(PaletteItem::new(
            "\u{E737}",
            tab.label().to_string(),
            sub,
            "Tab",
            PaletteAction::SwitchTab(tab.id),
            90,
        ));
    }

    // 2. Quick browser actions.
    let actions = [
        ("\u{E710}", "New Tab", "Open a fresh browser tab", "Action", PaletteAction::NewTab, 60),
        ("\u{E945}", "New Ephemeral Tab", "Auto-closing ephemeral tab", "Action", PaletteAction::EphemeralTab, 55),
        ("\u{E727}", "New Private Window", "Open an incognito window", "Action", PaletteAction::PrivateWindow, 55),
        ("\u{ECAD}", "Douse Inactive Tabs", "Put background tabs to sleep now", "Action", PaletteAction::DouseTabs, 50),
        ("\u{E738}", "Toggle Split View", "View two tabs side by side", "Action", PaletteAction::ToggleSplit, 48),
        ("\u{F2B7}", "Translate Page", "Translate the active page", "Action", PaletteAction::TranslatePage, 48),
        ("\u{E70B}", "Save Selection to Notes", "Clip current page into Browso Notes", "Action", PaletteAction::SaveNoteClip, 46),
    ];
    for (icon, title, sub, badge, action, score) in actions {
        out.push(PaletteItem::new(icon, title, sub, badge, action, score));
    }

    // 3. Built-in pages.
    let pages = [
        ("\u{E80F}", "Start Page", "browso://home"),
        ("\u{E81C}", "History", "browso://history"),
        ("\u{E8A4}", "Bookmarks", "browso://bookmarks"),
        ("\u{E896}", "Downloads", "browso://downloads"),
        ("\u{E72E}", "Passwords", "browso://passwords"),
        ("\u{E7C8}", "Screen Recorder", "browso://recorder"),
        ("\u{E768}", "Media Player", "browso://player"),
        ("\u{E736}", "EPUB Reader", "browso://epub"),
        ("\u{E70B}", "Notes", "browso://notes"),
        ("\u{EA86}", "Extensions", "browso://extensions"),
        ("\u{ECAD}", "Memory Usage", "browso://memory"),
        ("\u{E713}", "Settings", "browso://settings"),
    ];
    for (icon, title, url) in pages {
        out.push(PaletteItem::new(icon, title, url, "Page", PaletteAction::OpenPage(url), 40));
    }

    // 4. Settings sections (indices match `ui::SECTIONS`).
    let sections = [
        (0usize, "\u{E713}", "Settings · General", "Language, search engine, default browser"),
        (1, "\u{E790}", "Settings · Appearance", "Theme, wallpaper, UI style"),
        (2, "\u{E737}", "Settings · Tabs", "Vertical tabs, sleeping, Ephemeral tabs"),
        (3, "\u{E896}", "Settings · Downloads", "IDM accelerator, folder, media grabber"),
        (4, "\u{F2B7}", "Settings · Translation", "Target language and auto-translation"),
        (5, "\u{E768}", "Settings · Media Player", "Playback defaults and volume boost"),
        (6, "\u{E736}", "Settings · EPUB Reader", "Typography, spacing, two-page spread"),
        (7, "\u{E70B}", "Settings · Notes", "Local-first notebooks and templates"),
        (8, "\u{EA18}", "Settings · Privacy", "Ad blocker, trackers, site data"),
        (9, "\u{E774}", "Settings · DNS", "Encrypted DNS over HTTPS (DoH)"),
        (10, "\u{EC4A}", "Settings · Performance", "Memory limit, RAM cache, GPU"),
        (11, "\u{E765}", "Settings · Shortcuts", "Customize keyboard shortcuts"),
        (12, "\u{E77B}", "Settings · Account & Data", "Profiles, import, and export"),
        (13, "\u{E946}", "Settings · About", "Version and browser engine"),
    ];
    for (idx, icon, title, sub) in sections {
        out.push(PaletteItem::new(
            icon,
            title,
            sub,
            "Settings",
            PaletteAction::SettingsSection(idx),
            30,
        ));
    }

    // 5. EPUB library books.
    for (i, book) in epubs.iter().take(40).enumerate() {
        out.push(PaletteItem::new(
            "\u{E736}",
            book.title.clone(),
            book.author.clone(),
            "EPUB",
            PaletteAction::OpenEpub(i),
            24,
        ));
    }

    // 6. Browso Notes notebooks.
    for (i, nb) in notes.iter().take(40).enumerate() {
        let sub = format!("{} {}", nb.pages, if nb.pages == 1 { "page" } else { "pages" });
        out.push(PaletteItem::new(
            "\u{E70B}",
            nb.title.clone(),
            sub,
            "Note",
            PaletteAction::OpenNote(i),
            22,
        ));
    }

    // 7. Bookmarks.
    for b in marks.iter().take(60) {
        out.push(PaletteItem::new(
            "\u{E734}",
            if b.title.is_empty() { b.url.clone() } else { b.title.clone() },
            b.url.clone(),
            "Bookmark",
            PaletteAction::OpenUrl(b.url.clone()),
            20,
        ));
    }

    // 8. Recent history (most recent first if caller passes chronological, deduplicated by URL).
    let mut seen: std::collections::HashSet<&str> = marks.iter().map(|b| b.url.as_str()).collect();
    for v in history.iter().rev() {
        if seen.len() > 140 {
            break;
        }
        if !seen.insert(v.url.as_str()) {
            continue;
        }
        out.push(PaletteItem::new(
            "\u{E81C}",
            if v.title.is_empty() { v.url.clone() } else { v.title.clone() },
            v.url.clone(),
            "History",
            PaletteAction::OpenUrl(v.url.clone()),
            10,
        ));
    }

    out
}

/// Geometry returned by `paint_palette` so pointer hover/click handlers stay in sync with layout.
#[derive(Clone, Debug, Default)]
pub struct PaletteLayout {
    pub card: RECT,
    pub rows: Vec<(RECT, usize)>,
}

/// Paints the floating macOS Spotlight / Arc-style `Ctrl+K` Command Palette centered near the top
/// of `content`, respecting `Colors`, `Fonts`, `dpi`, `accent`, and `ui_style`
/// (`0` = Classic, `1` = Minimal, `2` = Safari).
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_palette(
    c: &Canvas,
    content: RECT,
    view: &PaletteView,
    k: Colors,
    fonts: &Fonts,
    dpi: i32,
    accent: u32,
    dark: bool,
    ui_style: u8,
) -> PaletteLayout {
    let mut layout = PaletteLayout::default();
    if !view.open {
        return layout;
    }

    let s = |v: i32| (v * dpi / 96).max(1);
    let area_w = (content.right - content.left).max(0);
    let area_h = (content.bottom - content.top).max(0);
    if area_w < s(120) || area_h < s(120) {
        return layout;
    }

    let safari = ui_style == 2;
    let minimal = ui_style == 1;
    let ac = accent & 0x00ff_ffff;

    // Translucent backdrop scrim over page content.
    let scrim = if dark { 0x5c00_0000 } else { 0x2a00_0000 };
    c.shade(&content, scrim);

    let card_w = (area_w - s(32)).clamp(s(280), s(640));
    let card_x = content.left + (area_w - card_w) / 2;
    let head_h = s(56);
    let row_h = s(48);
    let foot_h = s(34);
    let list_pad = s(6);
    let max_top_offset = ((area_h / 7).clamp(s(24), s(88))).min((area_h - head_h - foot_h - s(24)).max(0));
    let card_y = content.top + max_top_offset;

    let avail_list_h = (content.bottom - card_y - head_h - foot_h - s(20) - list_pad * 2).max(row_h);
    let fit_rows = (avail_list_h / row_h).max(1) as usize;
    let shown_count = view.items.len().min(MAX_VISIBLE_ROWS).min(fit_rows);
    let list_h = if shown_count == 0 { s(74) } else { shown_count as i32 * row_h + list_pad * 2 };
    let card_h = head_h + 1 + list_h + 1 + foot_h;
    let card = rect(card_x, card_y, card_w, card_h);
    layout.card = card;

    let card_rad = s(if safari { 18 } else if minimal { 8 } else { 14 });
    let row_rad = s(if safari { 11 } else if minimal { 6 } else { 10 });
    let badge_rad = s(if safari { 9 } else if minimal { 5 } else { 8 });

    // Layered ambient drop shadow.
    if minimal {
        let sh = rect(card.left, card.top + s(4), card_w, card_h);
        c.round(&sh, card_rad, if dark { 0x4400_0000 } else { 0x1a00_0000 });
    } else {
        for (dy, grow, alpha) in [
            (s(14), s(6), if dark { 0x2a } else { 0x10 }),
            (s(7), s(3), if dark { 0x36 } else { 0x14 }),
            (s(2), s(1), if dark { 0x2e } else { 0x10 }),
        ] {
            let sh = rect(card.left - grow, card.top + dy, card_w + grow * 2, card_h);
            c.round(&sh, card_rad + grow, alpha << 24);
        }
    }

    // Floating glass surface colors tuned per theme + UI style.
    let card_bg = if safari {
        let base = lerp(k.bar, k.field, 0.78);
        (0xfc << 24) | (base & 0x00ff_ffff)
    } else if minimal {
        op(k.field)
    } else {
        let base = lerp(k.field, ac, if dark { 0.06 } else { 0.03 });
        (0xf7 << 24) | (base & 0x00ff_ffff)
    };
    let border = if minimal {
        op(lerp(k.hover, k.dim, 0.28))
    } else if safari {
        if dark { 0x33ff_ffff } else { 0x3800_0000 }
    } else {
        0x5500_0000 | ac
    };
    let divider = if dark { 0x1cff_ffff } else { 0x1800_0000 };

    c.round(&card, card_rad, border);
    c.round(&inset(&card, 1), (card_rad - 1).max(0), card_bg);

    // Classic style gets a crisp top accent ribbon; Safari gets a subtle inner specular highlight.
    if !safari && !minimal {
        let ribbon = rect(card.left + card_rad, card.top + 1, (card_w - card_rad * 2).max(1), s(2));
        c.round2(&ribbon, 1, 0xaa00_0000 | ac, 0xdd00_0000 | lerp(ac, 0xffffff, 0.28));
    } else if safari && dark {
        let hi = rect(card.left + card_rad, card.top + 1, (card_w - card_rad * 2).max(1), 1);
        c.shade(&hi, 0x2cff_ffff);
    }

    // ---- Search header ----
    let mode = detect_mode(&view.query);
    let (mode_icon, mode_chip) = match mode {
        InputMode::Command => ("\u{E756}", "Commands"),
        InputMode::Download => ("\u{E896}", "IDM"),
        InputMode::Dns => ("\u{E774}", "DoH"),
        InputMode::Normal => ("\u{E721}", "Ctrl+K"),
    };
    let icon_col = if mode == InputMode::Normal { k.dim } else { ac };
    let icon_r = rect(card.left + s(16), card.top, s(26), head_h);
    c.text(mode_icon, &icon_r, &fonts.icon, icon_col, CENTER);

    let chip_w = (c.text_width(mode_chip, &fonts.small) + s(18)).max(s(48));
    let chip_h = s(22);
    let chip_r = rect(
        card.right - s(16) - chip_w,
        card.top + (head_h - chip_h) / 2,
        chip_w,
        chip_h,
    );
    let chip_bg = if mode == InputMode::Normal {
        if dark { 0x18ff_ffff } else { 0x1000_0000 }
    } else {
        (if dark { 0x38 } else { 0x24 } << 24) | ac
    };
    c.round(&chip_r, badge_rad, chip_bg);
    c.text(mode_chip, &chip_r, &fonts.small, if mode == InputMode::Normal { k.dim } else { ac }, CENTER);

    let input_l = card.left + s(48);
    let input_r = chip_r.left - s(12);
    let input_rect = RECT { left: input_l, top: card.top, right: input_r.max(input_l + s(20)), bottom: card.top + head_h };
    let caret_h = s(22);
    let caret_y = card.top + (head_h - caret_h) / 2;

    if view.query.is_empty() {
        c.round(&rect(input_l, caret_y, s(2), caret_h), 1, op(ac));
        let ph_r = RECT { left: input_l + s(5), ..input_rect };
        c.text("Type a command, tab, URL, dl: or dns:…", &ph_r, &fonts.title, k.dim, LEFT);
    } else {
        c.text(&view.query, &input_rect, &fonts.title, k.text, LEFT);
        let tw = c.text_width(&view.query, &fonts.title);
        let cx = (input_l + tw + s(2)).min(input_rect.right - s(2));
        c.round(&rect(cx, caret_y, s(2), caret_h), 1, op(ac));
    }

    let div_y = card.top + head_h;
    c.shade(&rect(card.left + 1, div_y, card_w - 2, 1), divider);

    // ---- Results list ----
    let list_top = div_y + 1;
    if shown_count == 0 {
        let empty_r = rect(card.left + s(20), list_top, card_w - s(40), list_h);
        c.text("No matching tabs, bookmarks, pages, or commands", &empty_r, &fonts.ui, k.dim, CENTER);
    } else {
        for (idx, item) in view.items.iter().take(shown_count).enumerate() {
            let selected = idx == view.sel;
            let ry = list_top + list_pad + idx as i32 * row_h;
            let rr = rect(card.left + s(8), ry + s(2), card_w - s(16), row_h - s(4));
            layout.rows.push((rr, idx));

            if selected {
                let sel_bg = (if dark { 0x30 } else { 0x20 } << 24) | ac;
                c.round(&rr, row_rad, sel_bg);
                if minimal {
                    c.ring(&rr, row_rad, 1, 0x5500_0000 | ac, 0x5500_0000 | ac);
                } else {
                    let bar = rect(rr.left + s(4), rr.top + s(9), s(3), (rr.bottom - rr.top) - s(18));
                    c.round(&bar, s(2), op(ac));
                }
            }

            // Icon chip.
            let chip_sz = s(30);
            let ic_r = rect(rr.left + s(12), rr.top + ((rr.bottom - rr.top) - chip_sz) / 2, chip_sz, chip_sz);
            let ic_bg = if selected {
                (if dark { 0x42 } else { 0x28 } << 24) | ac
            } else if dark {
                0x14ff_ffff
            } else {
                0x0d00_0000
            };
            c.round(&ic_r, s(if safari { 9 } else { 7 }), ic_bg);
            c.text(item.icon, &ic_r, &fonts.icon, if selected { ac } else { k.dim }, CENTER);

            // Category badge pill on the right.
            let b_w = (c.text_width(item.badge, &fonts.small) + s(16)).max(s(42));
            let b_h = s(20);
            let b_r = rect(
                rr.right - s(12) - b_w,
                rr.top + ((rr.bottom - rr.top) - b_h) / 2,
                b_w,
                b_h,
            );
            let b_bg = if selected {
                (if dark { 0x44 } else { 0x2c } << 24) | ac
            } else if dark {
                0x16ff_ffff
            } else {
                0x0e00_0000
            };
            c.round(&b_r, badge_rad, b_bg);
            c.text(item.badge, &b_r, &fonts.small, if selected { ac } else { k.dim }, CENTER);

            // Title + subtitle stack.
            let tx_l = ic_r.right + s(12);
            let tx_r = (b_r.left - s(12)).max(tx_l + s(24));
            if item.subtitle.is_empty() {
                c.text(&item.title, &RECT { left: tx_l, top: rr.top, right: tx_r, bottom: rr.bottom }, &fonts.semi, k.text, LEFT);
            } else {
                let mid = rr.top + (rr.bottom - rr.top) / 2;
                c.text(&item.title, &RECT { left: tx_l, top: rr.top + s(3), right: tx_r, bottom: mid + s(2) }, &fonts.semi, k.text, LEFT);
                c.text(&item.subtitle, &RECT { left: tx_l, top: mid - s(1), right: tx_r, bottom: rr.bottom - s(3) }, &fonts.small, k.dim, LEFT);
            }
        }
    }

    // ---- Footer hint bar ----
    let foot_div_y = list_top + list_h;
    c.shade(&rect(card.left + 1, foot_div_y, card_w - 2, 1), divider);
    let foot_r = rect(card.left + 1, foot_div_y + 1, card_w - 2, foot_h - 1);
    let foot_tint = if dark { 0x1600_0000 } else { 0x0900_0000 };
    c.shade(&rect(foot_r.left + s(6), foot_r.top, foot_r.right - foot_r.left - s(12), foot_r.bottom - foot_r.top - 1), foot_tint);

    let count_lbl = match view.items.len() {
        0 => String::new(),
        1 => "1 result".to_string(),
        n => format!("{n} results"),
    };
    let count_w = if count_lbl.is_empty() { 0 } else { c.text_width(&count_lbl, &fonts.small) + s(16) };
    let hint_r = RECT {
        left: foot_r.left + s(16),
        top: foot_r.top,
        right: (foot_r.right - s(16) - count_w).max(foot_r.left + s(24)),
        bottom: foot_r.bottom,
    };
    c.text(FOOTER_HINT, &hint_r, &fonts.small, k.dim, LEFT);
    if !count_lbl.is_empty() {
        let cr = RECT {
            left: foot_r.right - s(16) - count_w,
            top: foot_r.top,
            right: foot_r.right - s(16),
            bottom: foot_r.bottom,
        };
        c.text(&count_lbl, &cr, &fonts.small, k.dim, RIGHT);
    }

    layout
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_items() -> Vec<PaletteItem> {
        vec![
            PaletteItem::new("T", "GitHub Pull Requests", "https://github.com/org/repo", "Tab", PaletteAction::SwitchTab(1), 90),
            PaletteItem::new("A", "New Tab", "Open a fresh browser tab", "Action", PaletteAction::NewTab, 60),
            PaletteItem::new("A", "Douse Inactive Tabs", "Put background tabs to sleep", "Action", PaletteAction::DouseTabs, 50),
            PaletteItem::new("P", "Downloads", "browso://downloads", "Page", PaletteAction::OpenPage("browso://downloads"), 40),
            PaletteItem::new("S", "Settings · DNS", "Encrypted DNS over HTTPS (DoH)", "Settings", PaletteAction::SettingsSection(9), 30),
            PaletteItem::new("B", "Rust Documentation", "https://doc.rust-lang.org", "Bookmark", PaletteAction::OpenUrl("https://doc.rust-lang.org".into()), 20),
            PaletteItem::new("E", "Dune Messiah", "Frank Herbert", "EPUB", PaletteAction::OpenEpub(0), 24),
            PaletteItem::new("N", "Weekly Meeting Notes", "3 pages", "Note", PaletteAction::OpenNote(0), 22),
            PaletteItem::new("A", "Toggle Split View", "View two tabs side by side", "Action", PaletteAction::ToggleSplit, 48),
            PaletteItem::new("A", "Private Window", "Open an incognito window", "Action", PaletteAction::PrivateWindow, 55),
        ]
    }

    #[test]
    fn fuzzy_score_ordering_and_non_matches() {
        assert_eq!(fuzzy_score("", "Anything"), Some(0));
        assert_eq!(fuzzy_score("   ", "Anything"), Some(0));

        let exact = fuzzy_score("tab", "tab").unwrap();
        let prefix = fuzzy_score("tab", "Tab Manager").unwrap();
        let word = fuzzy_score("tab", "New Tab").unwrap();
        let substr = fuzzy_score("tab", "Database").unwrap();
        let subseq = fuzzy_score("tab", "t_x_a_y_b").unwrap();

        assert!(exact > prefix, "exact ({exact}) should beat prefix ({prefix})");
        assert!(prefix > word, "prefix ({prefix}) should beat word boundary ({word})");
        assert!(word > substr, "word boundary ({word}) should beat substring ({substr})");
        assert!(substr > subseq, "substring ({substr}) should beat subsequence ({subseq})");

        assert_eq!(fuzzy_score("zzz", "Settings"), None);
        assert_eq!(fuzzy_score("ba", "abc"), None);
        assert_eq!(fuzzy_score("longquery", "short"), None);
    }

    #[test]
    fn rank_items_smart_prefixes_command_mode_and_truncation() {
        let items = sample_items();

        // `dl:` injects DownloadUrl as top item.
        let dl = rank_items("dl:https://example.com/archive.zip", items.clone(), 5);
        assert!(!dl.is_empty());
        assert_eq!(dl[0].title, "Download with IDM");
        assert_eq!(
            dl[0].action,
            PaletteAction::DownloadUrl("https://example.com/archive.zip".into())
        );
        assert!(dl.len() <= 5);

        // Case-insensitive `DNS:` injects SetDns as top item.
        let dns = rank_items("DNS:https://cloudflare-dns.com/dns-query", items.clone(), 5);
        assert!(!dns.is_empty());
        assert_eq!(dns[0].title, "Use custom DoH server");
        assert_eq!(
            dns[0].action,
            PaletteAction::SetDns("https://cloudflare-dns.com/dns-query".into())
        );

        // `>` filters strictly to browser commands/actions.
        let cmds = rank_items(">", items.clone(), 20);
        assert!(!cmds.is_empty());
        assert!(cmds.iter().all(|i| is_command_action(&i.action)));
        assert!(!cmds.iter().any(|i| matches!(i.action, PaletteAction::SwitchTab(_) | PaletteAction::OpenUrl(_) | PaletteAction::OpenEpub(_) | PaletteAction::OpenNote(_))));

        // `>new` narrows to matching commands.
        let new_cmd = rank_items(">new", items.clone(), 5);
        assert_eq!(new_cmd[0].action, PaletteAction::NewTab);

        // Truncation and tie order preservation.
        let tied = vec![
            PaletteItem::new("A", "Alpha", "", "Action", PaletteAction::NewTab, 10),
            PaletteItem::new("A", "Alpha", "", "Action", PaletteAction::DouseTabs, 10),
            PaletteItem::new("A", "Alpha", "", "Action", PaletteAction::ToggleSplit, 10),
        ];
        let ranked = rank_items("alpha", tied, 2);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].action, PaletteAction::NewTab);
        assert_eq!(ranked[1].action, PaletteAction::DouseTabs);
        assert!(rank_items("alpha", sample_items(), 0).is_empty());

        // Multi-byte UTF-8 leading character must not panic on prefix checks.
        let _ = rank_items("😀", sample_items(), 5);
        let _ = rank_items("ééé", sample_items(), 5);
    }

    #[test]
    fn palette_view_toggle_close_and_wrap_around() {
        let mut view = PaletteView::new();
        assert!(!view.open);
        assert_eq!(view.selected(), None);

        // Moving selection while empty must not panic.
        view.move_sel(1);
        view.move_sel(-1);
        assert_eq!(view.sel, 0);

        view.toggle();
        assert!(view.open);
        view.push_char('t');
        view.push_char('a');
        assert_eq!(view.query, "ta");
        view.pop_char();
        assert_eq!(view.query, "t");

        view.set_items(sample_items().into_iter().take(3).collect());
        assert_eq!(view.sel, 0);
        assert_eq!(view.selected().map(|i| i.title.as_str()), Some("GitHub Pull Requests"));

        view.move_sel(-1);
        assert_eq!(view.sel, 2);
        view.move_sel(1);
        assert_eq!(view.sel, 0);
        view.move_sel(2);
        assert_eq!(view.sel, 2);
        view.move_sel(1);
        assert_eq!(view.sel, 0);

        view.close();
        assert!(!view.open);
        assert!(view.query.is_empty());
        assert_eq!(view.sel, 0);
        assert!(view.items.is_empty());
    }
}
