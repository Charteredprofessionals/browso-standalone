//! Everything visible: toolbar, start page, settings, lists, menus, and dialogs. There are no native Windows
//! widgets here except the address box.
use super::*;

/// `group` marker on the Rename popup that means "create a new profile" instead of renaming a group.
const PROFILE_NEW: u8 = 255;
pub(super) const FOLDER_NEW: u8 = 254;
const AWAKE_NEW: u8 = 252;
/// Add one of the user's own search engines, or edit it when `search_for` is set.
pub(super) const SEARCH_NEW: u8 = 250;
pub(super) const IDM_NEW: u8 = 249;
pub(super) const PLAYER_URL: u8 = 248;
pub(super) const EPUB_SEARCH: u8 = 247;
pub(super) const NOTE_NEW: u8 = 246;
const TR_SITE_NEW: u8 = 245;
const TR_NEVER_NEW: u8 = 244;
const SEARCH_MAX: usize = 20;
/// The most sites allowed on the list that is never put to sleep.
pub(super) const AWAKE_MAX: usize = 100;
pub(super) const FOLDER_NAME: u8 = 253;
pub(super) const MARK_NAME: u8 = 251;
/// This much of a folder shows in its menu; the rest is on the Bookmarks page.
const FOLDER_SHOW: usize = 14;

/// Themes: name, both ends of the gradient, and the color that tints bars, cards, and background.
pub const THEMES: [(&str, u32, u32, u32); 12] = [
    ("Api", 0xe02a55, 0xffa63a, 0x7a55b0),
    ("Ungu", 0x7b3cff, 0xff6ac8, 0x7b3cff),
    ("Laut", 0x2468ff, 0x2ee6d0, 0x2468d0),
    ("Hutan", 0x12996a, 0xb6e34a, 0x1a9a62),
    ("Emas", 0xb4631a, 0xffdc80, 0xb88020),
    ("Mawar", 0xff2f74, 0xffa9a0, 0xe03a78),
    ("Es", 0x1c8fd6, 0x9be8ff, 0x4aa8d8),
    ("Neon", 0xff2bd6, 0x22e0ff, 0x9a2be8),
    ("Senja", 0xf0562a, 0x9a4dff, 0xc84a60),
    ("Matcha", 0x5a8f3c, 0xd9e8a0, 0x7a9a4a),
    ("Kopi", 0x7a4a2c, 0xe0b083, 0x9a5f38),
    ("Grafit", 0x5a6472, 0xb9c2cf, 0x78828f),
];

/// Encrypted DNS servers (DoH): name, description, address. The first is the system default, the last a custom
/// address.
pub const DNS: [(&str, &str, &str); 8] = [
    ("Sistem", "Ikut pengaturan Windows", ""),
    ("Google", "8.8.8.8", "https://dns.google/dns-query"),
    ("Cloudflare", "1.1.1.1", "https://cloudflare-dns.com/dns-query"),
    ("Quad9", "Blokir situs berbahaya", "https://dns.quad9.net/dns-query"),
    ("AdGuard", "Blokir iklan", "https://dns.adguard-dns.com/dns-query"),
    ("OpenDNS", "208.67.222.222", "https://doh.opendns.com/dns-query"),
    ("CleanBrowsing", "Aman untuk keluarga", "https://doh.cleanbrowsing.org/doh/family-filter/"),
    ("Alamat sendiri", "", ""),
];

/// Sections of the settings: name, description, icon, and the title of the group that starts there.
const SECTIONS: [(&str, &str, &str, &str); 14] = [
    ("Umum", "Bahasa, pencarian, dan browser default", "\u{E713}", "Sehari-hari"),
    ("Tampilan", "Tema, wallpaper, dan bentuk jendela", "\u{E790}", ""),
    ("Tab", "Susunan tab, tab yang tidur, dan Tab Bara", "\u{E737}", ""),
    ("Unduhan", "IDM accelerator, folder, and media grabber", "\u{E896}", ""),
    ("Translation", "Default language and automatic website translation", "\u{F2B7}", ""),
    ("Media Player", "Playback defaults, volume boost, and grabbed streams", "\u{E768}", "Built-in Apps"),
    ("EPUB Reader", "Default typography, spacing, and two-page spread", "\u{E736}", ""),
    ("Notes", "Local-first notebooks, storage, and templates", "\u{E70B}", ""),
    ("Privasi", "Iklan, pelacak, dan jejak", "\u{EA18}", "Perlindungan"),
    ("DNS", "Server alamat yang dipakai Browso", "\u{E774}", ""),
    ("Performa", "Memori, cache, dan akselerasi", "\u{EC4A}", "Lainnya"),
    ("Pintasan", "Semua tombol cepat", "\u{E765}", ""),
    ("Akun dan data", "Profil, impor, dan ekspor", "\u{E77B}", ""),
    ("Tentang", "Versi dan mesin", "\u{E946}", ""),
];
const GENERAL: usize = 0;
pub(super) const LOOK: usize = 1;
const TABS: usize = 2;
const LOADS_SEC: usize = 3;
const TR_SEC: usize = 4;
const PLAYER_SEC: usize = 5;
const EPUB_SEC: usize = 6;
const NOTES_SEC: usize = 7;
pub(super) const PRIVACY: usize = 8;
pub(super) const DNS_SEC: usize = 9;
const SPEED: usize = 10;
const KEYS: usize = 11;
const ACCOUNT: usize = 12;

/// Where the next setting is drawn, and what is searched for.
#[derive(Default)]
struct Flow {
    x: i32,
    y: i32,
    w: i32,
    /// Nothing has been drawn yet.
    first: bool,
    /// Lowercase words that a setting must contain; empty when nothing is searched for.
    words: Vec<String>,
    /// Section and group being drawn. Both count as part of every setting in them.
    place: String,
    sub: String,
    /// Title waiting for its first setting.
    head: Option<String>,
    /// More words that find the next setting.
    also: &'static str,
    found: usize,
}

// Setting keys carried by Hit::Set.
const WALL: u8 = 0;
const PLAIN: &str = "polos";
/// Curated built-in wallpapers shipped inside Browso so new users get a striking start page immediately.
const BUILTIN_WALLS: [(&str, &str, &[u8]); 3] = [
    ("aurora-glass", "Aurora Glass", include_bytes!("../assets/wallpapers/aurora-glass.jpg")),
    ("alpine-dawn", "Alpine Dawn", include_bytes!("../assets/wallpapers/alpine-dawn.jpg")),
    ("obsidian-ember", "Obsidian Ember", include_bytes!("../assets/wallpapers/obsidian-ember.jpg")),
];
const BUILTIN_N: usize = BUILTIN_WALLS.len();
/// Places in the wallpaper gallery after the built-in wallpapers and procedural scenes.
const OWN_TILE: usize = BUILTIN_N + scene::NAMES.len();
const PLAIN_TILE: usize = OWN_TILE + 1;
const ACCENT: u8 = 1;
const MODE: u8 = 2;
const MODE_LABELS: [&str; 6] = ["Auto", "Light", "Sepia", "Nordic", "Dark", "Oled"];
const MODE_ORDER: [u8; 6] = [0, 2, 4, 5, 1, 3];
fn mode_to_seg(mode: u8) -> usize {
    MODE_ORDER.iter().position(|&m| m == mode).unwrap_or(0)
}
const SLEEP: u8 = 3;
const DISCARD: u8 = 4;
pub(super) const ENGINE: u8 = 5;
const TOGGLE: u8 = 6;
const BUTTON: u8 = 7;
/// Toolbar buttons that can be hidden: icon and name. `Settings::tools` depends on this order, so do not change it.
pub(super) const TOOLS: [(&str, &str); 12] = [
    ("\u{E72A}", "Maju"), ("\u{E72C}", "Muat ulang"), ("\u{E80F}", "Home page"), ("\u{F2B7}", "Terjemahkan halaman"), ("\u{E734}", "Simpan bookmark"),
    ("\u{ECAD}", "Pemakaian memori"), ("\u{EA86}", "Ekstensi"), ("\u{E81C}", "Riwayat"), ("\u{E8A4}", "Halaman bookmark"), ("\u{E896}", "Unduhan"),
    ("\u{E71B}", "Salin alamat"), ("\u{E714}", "Unduh media"),
];
/// Parts of the start page that can be hidden. `Settings::home` depends on this order, so do not change it.
const HOMES: [(&str, &str); 5] = [("\u{E823}", "Jam"), ("\u{E916}", "Format 12 jam"), ("\u{E77B}", "Sapaan dan tanggal"), ("\u{E734}", "Bookmark"), ("\u{E700}", "Tombol di bawah")];
const CLOCK: usize = 0;
const HALF: usize = 1;
const HELLO: usize = 2;
const TILES: usize = 3;
const CHIPS: usize = 4;
const FORWARD: usize = 0;
const RELOAD: usize = 1;
const HOME: usize = 2;
const TRANSLATE: usize = 3;
const STAR: usize = 4;
const METER: usize = 5;
pub(super) const EXTS: usize = 6;
pub(super) const HISTORY: usize = 7;
pub(super) const MARKS: usize = 8;
const LOADS: usize = 9;
/// Shown unless its bit is set, so that it also appears for people who chose their buttons earlier.
const MEDIA: usize = 11;
/// Special number for restoring the default choices.
pub(super) const LINK: usize = 10;
pub(super) const TOOL_RESET: u8 = 99;
const LIMIT: u8 = 8;
const BURN: u8 = 9;
pub(super) const LANG: u8 = 10;
const DNSKEY: u8 = 11;
/// Remove one site from the list that is never put to sleep.
const UNWAKE: u8 = 12;
/// Use, edit, or remove one of the user's own search engines.
const OWN_USE: u8 = 14;
const OWN_EDIT: u8 = 15;
const OWN_DROP: u8 = 16;
/// Change one keyboard shortcut; the number is its place in `keys::ACTS`.
const KEY: u8 = 17;

/// Size of the interface.
const SCALE: u8 = 13;
/// How the vertical tabs open.
const SIDE: u8 = 18;
const UI_STYLE: u8 = 19;
const UI_STYLE_LABELS: [&str; 3] = ["Classic", "Minimal", "Safari"];
const DL_SEG: u8 = 20;
const DL_LIMIT: u8 = 31;
const PL_VOL: u8 = 21;
const PL_SPD: u8 = 22;
const PL_FIT: u8 = 23;
const PL_LOOP: u8 = 24;
const EPUB_FONT: u8 = 25;
const EPUB_SIZE: u8 = 26;
const EPUB_SPACE: u8 = 27;
const UNTR_SITE: u8 = 29;
const UNTR_NEVER: u8 = 30;

const SCALES: [u32; 5] = [90, 100, 110, 125, 150];
const SLEEPS: [u64; 4] = [15, 30, 60, 300];
const DISCARDS: [u64; 4] = [0, 5, 15, 30];
const LIMITS: [u64; 4] = [0, 500, 800, 1500];
const BURNS: [u64; 4] = [5, 10, 30, 60];

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Row,
    /// The gradient ribbon at the top of the main menu.
    Banner,
    /// A row of the main menu, lower than the rows of other menus.
    Slim,
    /// Two of these share a row. The shortcut appears at the bottom of the menu while one is selected.
    Half,
    /// An entry that cannot be used right now.
    Off,
    /// Zoom buttons; consecutive ones share a row and do not close the menu.
    Zoom,
    /// The bottom line of the main menu: memory use first, then icons whose name takes its place when selected.
    Foot,
}

/// Icon, shortcut, and Madify's own wording (or none) for an entry of the page's right-click menu.
fn page_look(name: &str) -> (&'static str, &'static str, &'static str) {
    match name {
        "back" => ("\u{E72B}", "", ""),
        "forward" => ("\u{E72A}", "", ""),
        "reload" => ("\u{E72C}", "", ""),
        "saveAs" => ("\u{E74E}", "", ""),
        "print" => ("\u{E749}", "Ctrl+P", ""),
        "copy" => ("\u{E8C8}", "Ctrl+C", ""),
        "cut" => ("\u{E8C6}", "Ctrl+X", ""),
        "paste" => ("\u{E77F}", "Ctrl+V", ""),
        "pasteAndMatchStyle" => ("\u{E77F}", "Ctrl+Shift+V", ""),
        "undo" => ("\u{E7A7}", "Ctrl+Z", ""),
        "redo" => ("\u{E7A6}", "Ctrl+Y", ""),
        "selectAll" => ("\u{E8B3}", "Ctrl+A", ""),
        "copyLinkLocation" => ("\u{E71B}", "", "Salin alamat"),
        "saveLinkAs" => ("\u{E896}", "", ""),
        "saveImageAs" | "saveMediaAs" => ("\u{E74E}", "", ""),
        "copyImage" | "copyVideoFrame" => ("\u{E8C8}", "", ""),
        "copyImageLocation" => ("\u{E71B}", "", ""),
        "inspectElement" => ("\u{E943}", "Ctrl+Shift+I", ""),
        "emoji" => ("\u{E76E}", "Win+.", ""),
        _ => ("", "", ""),
    }
}

pub struct Item {
    look: Look,
    glyph: &'static str,
    text: String,
    key: String,
    on: bool,
    ev: Option<Ev>,
}

#[allow(clippy::large_enum_variant)]
enum Kind {
    Menu(Vec<Item>),
    /// Text, label of the main button, action, and whether there is a Cancel button.
    Ask(String, &'static str, Option<Ev>, bool),
    /// Dialog for adding a bookmark by hand, with two input boxes.
    AddMark { title: HWND, url: HWND },
    /// Dialog for adding a login to the DPAPI Password Vault (`origin`, `user`, masked `pass`).
    AddVault { origin: HWND, user: HWND, pass: HWND },
    /// Dialog that waits for a new shortcut: the place in `keys::ACTS`, the chord so far, and why the last one
    /// was refused.
    Keys { act: usize, chord: u32, note: String },
    /// Dialog for renaming a tab group, with one input box.
    Rename { edit: HWND, group: u8 },
}

pub struct Pop {
    kind: Kind,
    sel: i32,
    tag: u8,
    w: i32,
    h: i32,
    /// DPI and fonts for a menu that would otherwise be taller than the screen.
    small: Option<(i32, Fonts)>,
}

pub fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let f = |s: u32| {
        let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((x + (y - x) * t.clamp(0.0, 1.0)) as u32) << s
    };
    f(16) | f(8) | f(0)
}

pub(super) const fn op(c: u32) -> u32 {
    0xff00_0000 | c
}

pub(super) fn inset(r: &RECT, d: i32) -> RECT {
    RECT { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d }
}

pub(super) const TOGGLES: usize = 26;

/// Every switch in the settings, in the order of the numbers used by `toggle_row`.
pub(super) fn toggles(s: &Settings) -> [bool; TOGGLES] {
    [
        s.adblock, s.bookmark_bar, s.restore, s.live_wall, s.updates, s.side_tabs, s.ram_cache, s.drive_sync, s.bar_home, s.side_slim, s.compact, s.mark_icons,
        s.no_autoplay, s.ask_dl, !s.no_gpu, s.web_dark, s.plain_icons, !s.no_notes, !s.no_complete,
        s.media_grab, s.dl_show_page, s.dl_auto_play, s.player_autoplay, s.epub_spread,
        s.tr_auto, s.tr_quick,
    ]
}

impl App {
    pub(super) fn grad(&self) -> (u32, u32) {
        let a = THEMES[self.set.accent.min(THEMES.len() - 1)];
        (op(a.1), op(a.2))
    }
    /// Plain accent color for text and icons.
    pub(super) fn ac(&self) -> u32 {
        let (a, b) = self.grad();
        lerp(a & 0xffffff, b & 0xffffff, if self.dark { 0.7 } else { 0.15 })
    }
    /// The first theme color, dark enough for white on top of it.
    pub(super) fn deep(&self) -> u32 {
        lerp(self.grad().0 & 0xffffff, 0, 0.18)
    }
    pub(super) fn glow(&self, h: Hit) -> f32 {
        self.anim.get(&h).copied().unwrap_or(0.0)
    }

    // ---- animation ----

    fn toggles(&self) -> [bool; TOGGLES] {
        toggles(&self.set)
    }

    pub(super) fn moving(&self) -> bool {
        !self.minimized && (self.easing() || self.intro.is_some() || self.tabs.iter().any(|t| t.loading))
    }
    /// A button or switch is changing.
    pub(super) fn easing(&self) -> bool {
        self.intro_moving()
            || self.hover.is_some_and(|h| self.glow(h) < 1.0)
            || self.anim.keys().any(|h| Some(*h) != self.hover)
            || self.toggles().iter().zip(self.tog).any(|(t, v)| v != *t as u8 as f32)
    }

    /// One animation step. The timer only runs while something moves.
    pub(super) fn step(&mut self) {
        if let Some(h) = self.hover {
            self.anim.entry(h).or_insert(0.0);
        }
        let hover = self.hover;
        self.anim.retain(|h, v| {
            let to = if Some(*h) == hover { 1.0 } else { 0.0 };
            *v += (to - *v) * 0.34;
            if (to - *v).abs() < 0.03 {
                *v = to;
            }
            *v > 0.0
        });
        let on = self.toggles();
        for (v, t) in self.tog.iter_mut().zip(on) {
            let to = t as u8 as f32;
            *v += (to - *v) * 0.30;
            if (to - *v).abs() < 0.03 {
                *v = to;
            }
        }
        self.spin = (self.spin + if self.anim_ms > 20 { 14.0 } else { 7.0 }) % 360.0;
    }

    // ---- components ----

    /// Width of the toolbar. With vertical tabs, the window buttons and a gap for dragging are on this row too.
    fn bar_w(&self, w: i32) -> i32 {
        if self.set.side_tabs { w - self.s(138 + 32) } else { w }
    }

    /// Whether this toolbar button was chosen to be visible.
    pub(super) fn tool(&self, i: usize) -> bool {
        (self.set.tools & 1 << i != 0) != (i == MEDIA)
    }
    /// Whether this part of the start page was chosen to be visible.
    fn part(&self, i: usize) -> bool {
        self.set.home & 1 << i != 0
    }
    /// Additional buttons on the right. Narrow windows keep as many as fit beside a usable address box.
    fn extra_tools(&self, w: i32) -> Vec<usize> {
        let mut v: Vec<usize> = [LINK, HISTORY, MARKS, LOADS].into_iter().filter(|i| self.tool(*i)).collect();
        if w < self.s(760) {
            let meter = if self.tool(METER) { self.s(108) } else { 0 };
            let free = w - self.omni_x() - self.s(44 + 10 + 200) - meter - self.dl_pill_w(w) - self.ext_w();
            let n = (free.max(0) / self.s(37)) as usize;
            v.drain(..v.len().saturating_sub(n)); // the last ones are used the most
        }
        v
    }
    /// Left edge of the address box.
    fn omni_x(&self) -> i32 {
        let left = [FORWARD, RELOAD, HOME].into_iter().filter(|i| self.tool(*i)).count() as i32;
        self.s(55 + 37 * (left + self.set.side_tabs as i32))
    }
    /// Width of the toolbar's right end: menu, additional buttons, and memory meter.
    fn tail_w(&self, w: i32) -> i32 {
        self.s(44) + self.extra_tools(w).len() as i32 * self.s(37) + if self.tool(METER) { self.s(108) } else { 0 }
    }
    /// Whether the address bar shows the media button.
    fn has_media(&self) -> bool {
        let t = &self.tabs[self.active];
        self.set.media_grab && t.page == Page::Web && self.tool(MEDIA) && !t.media.is_empty()
    }
    /// Width of the space for icons at the right end of the address box.
    pub(super) fn omni_icons(&self) -> i32 {
        let web = self.tabs[self.active].page == Page::Web;
        let n = (web && self.tool(TRANSLATE)) as i32 + (web && !self.private && self.tool(STAR)) as i32 + (web && self.tabs[self.active].readable) as i32 + self.has_media() as i32;
        self.s(8 + 30 * n)
    }

    pub(super) fn omni_rect(&self, w: i32) -> RECT {
        let x = self.omni_x();
        let w = self.bar_w(w);
        let right = w - self.tail_w(w) - self.s(10) - self.dl_pill_w(w) - self.ext_w();
        let avail = (right - x).max(self.s(60));
        if self.safari_ui() && avail > self.s(260) {
            let cw = avail.min(self.s(620));
            let cx = ((w - cw) / 2).max(x).min(right - cw);
            return rect(cx, self.tool_y(), cw, self.s(34));
        }
        rect(x, self.tool_y(), avail, self.s(34))
    }

    /// Fire Meter: the color of its flame follows the memory use.
    /// Color of the memory flame: green while there is room, red near the limit.
    fn flame(&self) -> u32 {
        let heat = self.heat();
        let hot = if heat > 0.5 { lerp(0xffa63a, 0xff3b4e, heat * 2.0 - 1.0) } else { lerp(0x3cc98a, 0xffa63a, heat * 2.0) };
        // Bright flames disappear on a light bar.
        if self.dark { hot } else { lerp(hot, 0, 0.45) }
    }

    fn paint_meter(&mut self, c: &Canvas, m: RECT) {
        let (k, dpi) = (self.col(), self.dpi);
        let s = move |v: i32| v * dpi / 96;
        let g = self.glow(Hit::Meter);
        if g > 0.0 {
            c.round(&m, s(16), ((g * 255.0) as u32) << 24 | k.hover);
        }
        let d = rect(m.left + s(7), m.top + s(6), s(20), s(20));
        c.text("\u{ECAD}", &d, &self.fonts.icon, self.flame(), CENTER);
        let label = match &self.doused {
            Some((_, Some(mb), _)) if *mb > 0 => format!("−{mb} MB"),
            Some((_, Some(_), _)) => tr("Sudah hemat").into(),
            Some(_) => tr("Padam…").into(),
            None => format!("{} MB", self.mem_total()),
        };
        c.text(&label, &rect(m.left + s(32), m.top, s(64), s(32)), &self.fonts.small, k.text, LEFT);
        self.hits.push((m, Hit::Meter));
    }

    pub(super) fn button(&mut self, c: &Canvas, r: RECT, glyph: &str, h: Hit, enabled: bool, color: Option<u32>) {
        let k = self.col();
        if enabled {
            let g = self.glow(h);
            if g > 0.0 {
                let press = if self.pressed == Some(h) { self.s(2) } else { 0 };
                c.round(&inset(&r, press), self.s(11), ((g * 255.0) as u32) << 24 | k.hover);
            }
            self.hits.push((r, h));
        }
        let fg = if enabled { lerp(color.unwrap_or(k.text), self.ac(), self.glow(h) * 0.55) } else { lerp(k.bar, k.dim, 0.45) };
        c.text(glyph, &r, &self.fonts.icon, fg, CENTER);
    }

    /// Icon of one pinned extension on the toolbar: a background when hovered, then its real icon.
    pub(super) fn paint_ext_pin(&mut self, c: &Canvas, r: RECT, i: usize, on: bool) {
        let k = self.col();
        let hit = Hit::Ext(i, super::ext::OPEN);
        let g = self.glow(hit);
        if g > 0.0 {
            let press = if self.pressed == Some(hit) { self.s(2) } else { 0 };
            c.round(&inset(&r, press), self.s(11), ((g * 255.0) as u32) << 24 | k.hover);
        }
        self.hits.push((r, hit));
        let cy = (r.top + r.bottom) / 2;
        let d = self.s(20);
        let ir = rect(r.left + (r.right - r.left - d) / 2, cy - d / 2, d, d);
        match self.ext_icon(i) {
            Some(m) => c.image_round(m, &ir, self.s(5)),
            None => c.text("\u{EA86}", &r, &self.fonts.icon, if on { k.text } else { k.dim }, CENTER),
        }
        // Disabled extensions look dimmed.
        if !on {
            c.round(&ir, self.s(5), 0x9e << 24 | (k.bar & 0xffffff));
        }
    }

    /// Whether internal pages and Settings use the calm, editorial Minimal style (matching Browso Notes).
    pub(super) fn minimal_ui(&self) -> bool {
        self.set.ui_style == 1
    }

    /// Whether Browso uses the Apple Safari / macOS Sequoia frosted-glass aesthetic.
    pub(super) fn safari_ui(&self) -> bool {
        self.set.ui_style == 2
    }

    /// Pill button. Classic uses accent gradient; Minimal uses flat 6px editorial buttons;
    /// Safari uses macOS Sequoia rounded capsules.
    pub(super) fn pill(&mut self, c: &Canvas, r: RECT, glyph: &str, text: &str, h: Hit, main: bool) {
        let text = tr(text);
        let k = self.col();
        let g = self.glow(h);
        let (a, b) = self.grad();
        let minimal = self.minimal_ui();
        let safari = self.safari_ui();
        let rad = if safari { (r.bottom - r.top) / 2 } else { self.s(if minimal { 6 } else { 10 }) };
        let r = if self.pressed == Some(h) { inset(&r, self.s(1)) } else { r };
        if safari {
            if main {
                c.round(&r, rad, op(lerp(self.deep(), self.ac(), g * 0.35)));
            } else {
                c.round(&r, rad, op(lerp(k.hover, k.dim, g * 0.2)));
                c.round(&inset(&r, 1), (rad - 1).max(2), op(lerp(k.field, k.hover, g * 0.55)));
            }
        } else if minimal {
            if main {
                c.round(&r, rad, op(lerp(self.deep(), self.ac(), g * 0.45)));
            } else {
                c.round(&r, rad, op(lerp(k.hover, k.dim, g * 0.18)));
                c.round(&inset(&r, 1), (rad - 1).max(2), op(lerp(k.field, k.hover, g * 0.6)));
            }
        } else if main {
            if g > 0.0 {
                let e = self.s(3);
                c.round2(&inset(&r, -e), rad + e, ((g * 70.0) as u32) << 24 | a & 0xffffff, ((g * 70.0) as u32) << 24 | b & 0xffffff);
            }
            c.round2(&r, rad, a, b);
        } else {
            c.round(&r, rad, op(lerp(k.hover, self.ac(), g * 0.35)));
            c.round(&inset(&r, 1), rad, op(lerp(lerp(k.field, k.hover, 0.5), k.hover, g)));
        }
        let fg = if main { 0xffffff } else { k.text };
        let tw = c.text_width(text, &self.fonts.semi);
        let gw = if glyph.is_empty() { 0 } else { self.s(24) };
        let x = (r.left + r.right - tw - gw) / 2;
        if gw > 0 {
            c.text(glyph, &rect(x, r.top, self.s(16), r.bottom - r.top), &self.fonts.icon, fg, CENTER);
        }
        c.text(text, &rect(x + gw, r.top, tw + self.s(4), r.bottom - r.top), &self.fonts.semi, fg, LEFT);
        self.hits.push((r, h));
    }

    pub(super) fn toggle(&self, c: &Canvas, right: i32, cy: i32, i: usize) {
        let k = self.col();
        let (s, v) = (|n: i32| self.s(n), self.tog[i]);
        let r = rect(right - s(46), cy - s(13), s(46), s(26));
        c.round(&r, s(13), op(lerp(k.hover, k.dim, 0.35)));
        c.round(&r, s(13), ((v * 255.0) as u32) << 24 | self.deep());
        let x = r.left + s(3) + (s(20) as f32 * v) as i32;
        c.round(&rect(x, r.top + s(4), s(20), s(20)), s(10), 0x33000000);
        c.round(&rect(x, r.top + s(3), s(20), s(20)), s(10), 0xffff_ffff);
    }

    /// Segmented choice. Returns its left edge.
    pub(super) fn segments(&mut self, c: &Canvas, right: i32, cy: i32, labels: &[&str], sel: usize, key: u8) -> i32 {
        self.segments_from(c, right, cy, labels, sel, key, 0)
    }

    /// One line of a longer choice, `from` = the number of its first option.
    #[allow(clippy::too_many_arguments)]
    fn segments_from(&mut self, c: &Canvas, right: i32, cy: i32, labels: &[&str], sel: usize, key: u8, from: usize) -> i32 {
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let ws: Vec<i32> = labels.iter().map(|l| c.text_width(tr(l), &self.fonts.semi) + s(26)).collect();
        let total: i32 = ws.iter().sum::<i32>() + s(8);
        let r = rect(right - total, cy - s(18), total, s(36));
        c.round(&r, s(11), op(if self.flat.get() { lerp(k.page, k.field, 0.6) } else { k.page }));
        let mut x = r.left + s(4);
        for (i, l) in labels.iter().enumerate() {
            let h = Hit::Set(key, (from + i) as u8);
            let p = rect(x, r.top + s(4), ws[i], s(28));
            let g = self.glow(h);
            let on = from + i == sel;
            if on {
                c.round(&p, s(8), op(k.hover));
            } else if g > 0.0 {
                c.round(&p, s(8), ((g * 110.0) as u32) << 24 | k.hover);
            }
            c.text(tr(l), &p, &self.fonts.semi, if on { k.text } else { lerp(k.dim, k.text, g) }, CENTER);
            self.hits.push((p, h));
            x += ws[i];
        }
        r.left
    }

    pub(super) fn card(&self, c: &Canvas, r: &RECT, g: f32) {
        let k = self.col();
        if self.safari_ui() {
            c.round(r, self.s(12), op(lerp(k.hover, k.dim, g * 0.22)));
            c.round(&inset(r, 1), self.s(11), op(lerp(k.bar, k.field, 0.6 + g * 0.35)));
        } else if self.minimal_ui() {
            c.round(r, self.s(8), op(lerp(k.hover, k.dim, g * 0.2)));
            c.round(&inset(r, 1), self.s(7), op(lerp(k.bar, k.field, g * 0.45)));
        } else {
            c.round(r, self.s(16), op(lerp(k.hover, self.ac(), g * 0.4)));
            c.round(&inset(r, 1), self.s(15), op(lerp(k.field, k.hover, g * 0.35)));
        }
    }

    /// An icon in a rounded box with a translucent accent color (or calm flat neutral box in Minimal/Safari style).
    pub(super) fn chip(&self, c: &Canvas, x: i32, cy: i32, d: i32, glyph: &str) {
        let k = self.col();
        let r = rect(x, cy - d / 2, d, d);
        if self.safari_ui() {
            c.round(&r, d / 4, op(k.hover));
            c.round(&inset(&r, 1), (d / 4 - 1).max(2), op(k.field));
            c.text(glyph, &r, &self.fonts.icon, k.text, CENTER);
        } else if self.minimal_ui() {
            c.round(&r, self.s(8), op(k.hover));
            c.round(&inset(&r, 1), self.s(7), op(k.field));
            c.text(glyph, &r, &self.fonts.icon, k.text, CENTER);
        } else {
            let (a, b) = self.grad();
            c.round2(&r, d / 3, 0x38 << 24 | a & 0xffffff, 0x38 << 24 | b & 0xffffff);
            c.text(glyph, &r, &self.fonts.icon, self.ac(), CENTER);
        }
    }

    /// A settings row: title and description. `end` = right limit of the text. Rows that touch share one card, with
    /// a thin line between them. Safari mode uses macOS System Settings grouped inset cards.
    pub(super) fn row_card(&self, c: &Canvas, r: RECT, title: &str, sub: &str, end: i32, g: f32) {
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let (rad, w) = (s(if self.safari_ui() { 12 } else { 16 }), r.right - r.left);
        if self.flat.get() && !self.safari_ui() {
            // In Minimal/Classic settings: straight on the page, with a thin line between rows that touch.
            if self.last_row.replace((r.bottom, 0)).0 == r.top {
                c.fill(&rect(r.left + s(18), r.top, w - s(36), 1), k.hover);
            }
            if g > 0.0 {
                c.round(&inset(&r, s(2)), s(12), ((g * 150.0) as u32) << 24 | k.field);
            }
            let (cy, l) = ((r.top + r.bottom) / 2, r.left + s(18));
            c.text(tr(title), &RECT { left: l, top: cy - s(21), right: end - s(12), bottom: cy + s(1) }, &self.fonts.bold, k.text, LEFT);
            c.text(tr(sub), &RECT { left: l, top: cy, right: end - s(12), bottom: cy + s(20) }, &self.fonts.small, k.dim, LEFT);
            return;
        }
        let color = if self.safari_ui() { lerp(k.bar, k.field, 0.55 + g * 0.35) } else { lerp(k.field, k.hover, g * 0.35) };
        c.round(&r, rad, op(k.hover));
        c.round(&inset(&r, 1), rad - 1, op(color));
        let (bottom, above) = self.last_row.replace((r.bottom, color));
        if bottom == r.top {
            // Square off the corners where the two rows meet.
            for (y, h, col) in [(r.top - rad, rad, above), (r.top, rad, color)] {
                c.fill(&rect(r.left, y, 1, h), k.hover);
                c.fill(&rect(r.right - 1, y, 1, h), k.hover);
                c.fill(&rect(r.left + 1, y, rad, h), col);
                c.fill(&rect(r.right - 1 - rad, y, rad, h), col);
            }
            c.fill(&rect(r.left + 1, r.top - 1, w - 2, 1), above);
            c.fill(&rect(r.left + 1, r.top, w - 2, 1), color);
            c.fill(&rect(r.left + s(18), r.top, w - s(36), 1), k.hover);
        }
        let cy = (r.top + r.bottom) / 2;
        let l = r.left + s(20);
        c.text(tr(title), &RECT { left: l, top: cy - s(21), right: end - s(12), bottom: cy + s(1) }, &self.fonts.bold, k.text, LEFT);
        c.text(tr(sub), &RECT { left: l, top: cy, right: end - s(12), bottom: cy + s(20) }, &self.fonts.small, k.dim, LEFT);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn badge(&self, c: &Canvas, url: &str, title: &str, x: i32, y: i32, d: i32, icon: Option<&Rc<Image>>) {
        let r = rect(x, y, d, d);
        if let Some(i) = icon {
            if i.is_black() {
                c.round(&inset(&r, -(d / 12).max(1)), d / 4, op(0xf2f0f6));
            }
            c.image(i, &r);
            return;
        }
        let sum: usize = host_of(url).bytes().map(usize::from).sum();
        let (_, a, b, _) = THEMES[sum % THEMES.len()];
        c.round2(&r, d / 3, op(a), op(lerp(a, b, 0.6)));
        let ch: String = title.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
        c.text(&ch, &r, if d > self.s(24) { &self.fonts.bold } else { &self.fonts.small }, 0xffffff, CENTER);
    }

    /// Width of one item on the bookmarks bar, including the gap to the next one.
    fn mark_w(&self, c: &Canvas, e: &Entry) -> i32 {
        let name = match *e {
            Entry::Folder(i, _) => &self.marks[i].folder,
            Entry::Mark(_) if self.set.mark_icons => return self.s(32 + 4),
            Entry::Mark(i) => &self.marks[i].title,
            Entry::Up => return 0,
        };
        (c.text_width(name, &self.fonts.small) + self.s(40)).min(self.s(180)) + self.s(4)
    }

    /// Site logo, or a folder symbol.
    fn mark_badge(&self, c: &Canvas, e: Entry, x: i32, y: i32, d: i32) {
        match e {
            Entry::Mark(i) => {
                let m = &self.marks[i];
                self.badge(c, &m.url, &m.title, x, y, d, self.logo(host_of(&m.url)).as_ref());
            }
            _ => {
                let (ga, gb) = self.grad();
                let r = rect(x, y, d, d);
                c.round2(&r, d / 3, ga, gb);
                // The symbol is drawn here so that it stays sharp at every size.
                let u = |n: i32| (d * n + 15) / 30;
                if e == Entry::Up {
                    c.text("\u{E72B}", &r, &self.fonts.icon, 0xffffff, CENTER);
                } else {
                    c.round(&rect(x + u(7), y + u(8), u(8), u(6)), u(2), op(0xffffff));
                    c.round(&rect(x + u(7), y + u(10), u(16), u(12)), u(2), op(0xffffff));
                }
            }
        }
    }

    // ---- main painting ----

    fn paint_pane(&mut self, buf: &Surface, tab_idx: usize) {
        let prev_active = self.active;
        self.active = tab_idx;
        let page = self.tabs[tab_idx].page;
        let err = self.tabs[tab_idx].err;
        match page {
            Page::Home => self.paint_home(buf),
            Page::Settings => self.paint_settings(buf),
            Page::Downloads => self.paint_downloads(buf),
            Page::Player => self.paint_player(buf),
            Page::Epub => self.paint_epub(buf),
            Page::Notes => self.paint_notes(buf),
            Page::Passwords => self.paint_vault(buf),
            Page::Recorder => self.paint_recorder(buf),
            Page::Extensions => self.paint_exts(buf),
            Page::Web if err.is_some() => {
                let (t, u) = err.unwrap_or_default();
                self.paint_error(&Canvas::new(buf), t, u);
            }
            Page::Web => {
                let c = Canvas::new(buf);
                let a = self.content;
                c.fill(&a, self.col().page);
                let (cx, cy, d) = (a.right / 2, (a.top + a.bottom) / 2, self.s(76));
                c.logo(cx - self.s(19), cy - self.s(20), self.s(38));
                c.arc(&rect(cx - d / 2, cy - d / 2, d, d), self.s(3), op(self.ac()), self.spin, 100.0);
            }
            _ => self.paint_list(buf),
        }
        self.paint_bar(buf);
        self.active = prev_active;
    }

    fn paint_split_header(&mut self, c: &Canvas, r: RECT, tab_idx: usize, is_left: bool) {
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let active = tab_idx == self.active;
        let bg = if active { lerp(k.bar, k.field, 0.72) } else { k.bar };
        c.fill(&r, bg);
        c.fill(&RECT { top: r.bottom - 1, ..r }, lerp(k.hover, k.dim, 0.18));
        if active {
            c.fill(&RECT { bottom: r.top + s(2), ..r }, self.ac());
        }
        let id = self.tabs[tab_idx].id;
        let title = {
            let t = &self.tabs[tab_idx];
            let lbl = t.label().to_string();
            let addr = t.address().to_string();
            if addr.is_empty() || addr == lbl { lbl } else { format!("{lbl}  ·  {addr}") }
        };
        let mut right_edge = r.right - s(6);
        if is_left {
            let sw = rect(right_edge - s(24), r.top + s(3), s(24), s(24));
            let g = self.glow(Hit::SplitSwap);
            if g > 0.0 { c.round(&sw, s(6), ((g * 220.0) as u32) << 24 | k.hover); }
            c.text("\u{E8AB}", &sw, &self.fonts.tiny, if active { k.text } else { k.dim }, CENTER);
            self.hits.push((sw, Hit::SplitSwap));
            right_edge -= s(28);
        } else {
            let cl = rect(right_edge - s(24), r.top + s(3), s(24), s(24));
            let g = self.glow(Hit::SplitClose);
            if g > 0.0 { c.round(&cl, s(6), ((g * 220.0) as u32) << 24 | 0xe0263c); }
            c.text("\u{E711}", &cl, &self.fonts.tiny, lerp(k.dim, 0xffffff, g), CENTER);
            self.hits.push((cl, Hit::SplitClose));
            right_edge -= s(28);
        }
        let dot_r = rect(r.left + s(10), r.top + s(11), s(8), s(8));
        c.round(&dot_r, s(4), op(if active { self.ac() } else { lerp(k.hover, k.dim, 0.35) }));
        c.text(&title, &RECT { left: r.left + s(24), top: r.top, right: right_edge, bottom: r.bottom }, &self.fonts.small, if active { k.text } else { k.dim }, LEFT);
        self.hits.push((RECT { right: right_edge, ..r }, Hit::SplitFocus(id)));
    }

    pub fn paint(&mut self, dc: HDC) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        if r.right <= 0 || r.bottom <= 0 {
            return;
        }
        if self.intro.is_some() {
            let buf = Surface::new(dc, r.right, r.bottom);
            self.hits.clear();
            self.paint_intro(&buf);
            buf.copy_to(dc, 0, 0);
            return;
        }
        let top = self.chrome_h();
        let side = self.content.left;
        let pal_open = self.palette.open;
        let split_pair = self.split_rects_in(self.content);
        let split_sides = split_pair.and_then(|_| self.split_sides());
        let (left_idx, right_idx) = split_sides.unwrap_or((self.active, self.active));
        let left_web = self.tabs[left_idx].shown && !pal_open;
        let right_web = split_sides.is_some() && self.tabs[right_idx].shown && !pal_open;
        let full_native = pal_open || !left_web || (split_sides.is_some() && !right_web);
        let hdr_h = if split_pair.is_some() { self.split_head_h() } else { 0 };
        let h = if full_native { r.bottom } else { top + hdr_h };
        if h == 0 {
            return;
        }

        // Fast path when split view has WebView2 on both sides: paint chrome + split headers + divider.
        if let (Some((left_r, div_r, right_r)), Some((li, ri)), true, true, false) = (split_pair, split_sides, left_web, right_web, pal_open) {
            self.hits.clear();
            let buf = Surface::new(dc, r.right, top + hdr_h);
            if top > 0 {
                self.paint_chrome(&buf, r.right);
            }
            {
                let c = Canvas::new(&buf);
                self.paint_split_header(&c, RECT { left: left_r.left, top, right: left_r.right, bottom: top + hdr_h }, li, true);
                self.paint_split_header(&c, RECT { left: right_r.left, top, right: right_r.right, bottom: top + hdr_h }, ri, false);
            }
            buf.copy_to(dc, 0, 0);
            if side > 0 {
                let bar = Surface::new(dc, side, (r.bottom - top).max(1));
                self.paint_side(&bar, top);
                bar.copy_to(dc, side_x(0, side, r.right), top);
            }
            let div_w = (div_r.right - div_r.left).max(1);
            let div_h = (div_r.bottom - div_r.top).max(1);
            let dbuf = Surface::new(dc, div_w, div_h);
            {
                let c = Canvas::new(&dbuf);
                let k = self.col();
                c.fill(&rect(0, 0, div_w, div_h), k.bar);
                let g = self.glow(Hit::SplitDivider);
                let grip = rect(1, (div_h - self.s(40)) / 2, (div_w - 2).max(2), self.s(40));
                c.round(&grip, 2, op(lerp(k.hover, self.ac(), 0.35 + g * 0.65)));
            }
            dbuf.copy_to(dc, side_x(left_r.right, div_w, r.right), div_r.top);
            self.hits.push((div_r, Hit::SplitDivider));
            return;
        }

        let buf = Surface::new(dc, r.right, h);
        self.hits.clear();
        let real = self.content;

        if let (Some((left_r, div_r, right_r)), Some((li, ri))) = (split_pair, split_sides) {
            let saved_scroll = self.scroll;
            let saved_max = self.scroll_max;
            if !left_web {
                let lw = (left_r.right - left_r.left).max(1);
                let part = Surface::new(dc, lw, h);
                let from_h = self.hits.len();
                self.content = RECT { left: 0, right: lw, top: left_r.top, bottom: real.bottom };
                self.paint_pane(&part, li);
                for (hr, _) in &mut self.hits[from_h..] {
                    hr.left += left_r.left;
                    hr.right += left_r.left;
                }
                self.content = real;
                part.place(&buf, left_r.left, 0);
            }
            if !right_web {
                let rw = (right_r.right - right_r.left).max(1);
                let part = Surface::new(dc, rw, h);
                let from_h = self.hits.len();
                self.scroll = 0;
                self.scroll_max = 0;
                self.content = RECT { left: 0, right: rw, top: right_r.top, bottom: real.bottom };
                self.paint_pane(&part, ri);
                for (hr, _) in &mut self.hits[from_h..] {
                    hr.left += right_r.left;
                    hr.right += right_r.left;
                }
                self.content = real;
                self.scroll = saved_scroll;
                self.scroll_max = saved_max;
                part.place(&buf, right_r.left, 0);
            }
            let c = Canvas::new(&buf);
            let k = self.col();
            self.paint_split_header(&c, RECT { left: left_r.left, top, right: left_r.right, bottom: top + hdr_h }, li, true);
            self.paint_split_header(&c, RECT { left: right_r.left, top, right: right_r.right, bottom: top + hdr_h }, ri, false);
            c.fill(&div_r, k.bar);
            let g = self.glow(Hit::SplitDivider);
            let grip = rect(div_r.left + 1, (div_r.top + div_r.bottom - self.s(40)) / 2, (div_r.right - div_r.left - 2).max(2), self.s(40));
            c.round(&grip, 2, op(lerp(k.hover, self.ac(), 0.35 + g * 0.65)));
            self.hits.push((div_r, Hit::SplitDivider));
        } else if !left_web {
            self.scroll_max = 0;
            // A page is always drawn from zero on the left, then moved to the right of the side tab bar.
            let part = (side > 0).then(|| Surface::new(dc, (real.right - side).max(1), h));
            let whole = &buf;
            let target = part.as_ref().unwrap_or(whole);
            self.content = RECT { left: 0, right: real.right - side, ..real };
            self.paint_pane(target, self.active);
            self.content = real;
            if let Some(p) = &part {
                self.hits.iter_mut().for_each(|(r, _)| (r.left, r.right) = (r.left + side, r.right + side));
                p.place(whole, side, 0);
            }
        }
        if top > 0 {
            // Parts of the page scrolled under the toolbar must not catch clicks.
            self.hits.iter_mut().for_each(|(r, _)| r.top = r.top.max(top));
            self.paint_chrome(&buf, r.right);
        }
        if side > 0 {
            let bar = Surface::new(dc, side, (r.bottom - top).max(1));
            self.paint_side(&bar, top);
            let on_main = left_web || right_web;
            bar.copy_to(if on_main { dc } else { buf.dc }, side_x(0, side, r.right), top);
        }
        if pal_open {
            let c = Canvas::new(&buf);
            self.palette_layout = palette_ui::paint_palette(
                &c,
                RECT { left: 0, top, right: r.right, bottom: r.bottom },
                &self.palette,
                self.col(),
                &self.fonts,
                self.dpi,
                self.ac(),
                self.dark,
                self.set.ui_style,
            );
        }
        if split_pair.is_some() && !pal_open && (left_web || right_web) {
            // Copy top chrome + split header strip, divider, and any native pane without touching WebView2.
            let strip_h = top + hdr_h;
            if strip_h > 0 {
                let top_buf = Surface::new(dc, r.right, strip_h);
                unsafe {
                    let _ = BitBlt(top_buf.dc, 0, 0, r.right, strip_h, Some(buf.dc), 0, 0, SRCCOPY);
                }
                top_buf.copy_to(dc, 0, 0);
            }
            if let Some((left_r, div_r, right_r)) = split_pair {
                let div_w = (div_r.right - div_r.left).max(1);
                let div_h = (div_r.bottom - div_r.top).max(1);
                let db = Surface::new(dc, div_w, div_h);
                unsafe {
                    let _ = BitBlt(db.dc, 0, 0, div_w, div_h, Some(buf.dc), div_r.left, div_r.top, SRCCOPY);
                }
                db.copy_to(dc, side_x(div_r.left, div_w, r.right), div_r.top);
                if !left_web {
                    let lw = (left_r.right - left_r.left).max(1);
                    let lh = (left_r.bottom - left_r.top).max(1);
                    let lb = Surface::new(dc, lw, lh);
                    unsafe {
                        let _ = BitBlt(lb.dc, 0, 0, lw, lh, Some(buf.dc), left_r.left, left_r.top, SRCCOPY);
                    }
                    lb.copy_to(dc, side_x(left_r.left, lw, r.right), left_r.top);
                }
                if !right_web {
                    let rw = (right_r.right - right_r.left).max(1);
                    let rh = (right_r.bottom - right_r.top).max(1);
                    let rb = Surface::new(dc, rw, rh);
                    unsafe {
                        let _ = BitBlt(rb.dc, 0, 0, rw, rh, Some(buf.dc), right_r.left, right_r.top, SRCCOPY);
                    }
                    rb.copy_to(dc, side_x(right_r.left, rw, r.right), right_r.top);
                }
            }
        } else {
            buf.copy_to(dc, 0, 0);
        }
        if self.scroll > self.scroll_max {
            // The page became shorter (a row was deleted, the window grew): paint again at a valid position.
            self.scroll = self.scroll_max;
            post(Ev::Anim);
        }
    }

    /// Scroll bar of Madify's own pages, only when there is more than fits.
    fn paint_bar(&mut self, buf: &Surface) {
        let Some((_, top, size)) = self.bar() else { return };
        let a = self.content;
        let g = if self.pressed == Some(Hit::Bar) { 1.0 } else { self.glow(Hit::Bar) };
        let w = self.s(6) + (self.s(4) as f32 * g) as i32;
        let k = self.col();
        let r = rect(a.right - self.s(4) - w, a.top + top, w, size);
        Canvas::new(buf).round(&r, w / 2, op(lerp(lerp(k.page, k.dim, 0.45), k.dim, g)));
        self.hits.push((RECT { left: a.right - self.s(16), ..a }, Hit::Bar));
    }

    /// Search box above the bookmarks. It stays in place while the list scrolls under it.
    fn paint_seek(&mut self, c: &Canvas, from: usize) {
        let k = self.col();
        let b = self.seek_rect();
        let a = self.content;
        let end = b.bottom + self.s(8);
        for (r, _) in &mut self.hits[from..] {
            r.top = r.top.max(end);
        }
        c.fill(&RECT { bottom: end, ..a }, k.page);
        self.paint_seek_box(c, b, "Cari bookmark");
    }

    pub(super) fn paint_seek_box(&mut self, c: &Canvas, b: RECT, hint: &str) {
        let k = self.col();
        let (ga, gb) = self.grad();
        let typing = unsafe { GetFocus() } == self.seek_box;
        if typing {
            c.round2(&inset(&b, -self.s(2)), self.s(14), ga, gb);
        } else {
            c.round(&inset(&b, -1), self.s(13), op(lerp(k.hover, self.ac(), self.glow(Hit::Seek) * 0.6)));
        }
        c.round(&b, self.s(12), op(k.field));
        c.text("\u{E721}", &rect(b.left + self.s(10), b.top, self.s(24), b.bottom - b.top), &self.fonts.icon, k.dim, CENTER);
        if !typing && self.seek.is_empty() {
            c.text(tr(hint), &rect(b.left + self.s(40), b.top, b.right - b.left - self.s(80), b.bottom - b.top), &self.fonts.bold, k.dim, LEFT);
        }
        self.hits.push((b, Hit::Seek));
        if !self.seek.is_empty() {
            self.button(c, rect(b.right - self.s(35), b.top + self.s(5), self.s(28), self.s(28)), "\u{E8BB}", Hit::SeekClear, true, Some(k.dim));
        }
    }

    fn paint_chrome(&mut self, buf: &Surface, w: i32) {
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let h = self.chrome_h();
        let (ga, gb) = self.grad();
        let ac = self.ac();
        let base = if self.private { lerp(k.bar, 0x4a2a86, 0.45) } else { k.bar };
        c.fill(&rect(0, 0, w, h), base);

        // card announcing a new version
        if let Some(v) = self.news.as_ref().map(|n| n.version.clone()) {
            let r = rect(s(10), h - s(NOTICE) + s(4), w - s(20), s(NOTICE - 12));
            c.round2(&r, s(16), ga, gb);
            c.round(&inset(&r, s(1)), s(15), op(lerp(k.field, ga & 0xffffff, 0.10)));
            c.logo(r.left + s(16), r.top + s(11), s(32));
            let close = rect(r.right - s(42), r.top + s(11), s(32), s(32));
            self.button(&c, close, "\u{E8BB}", Hit::NoNews, true, Some(k.dim));
            let label = if self.fetching { "Mengunduh…" } else { "Perbarui" };
            let bw = c.text_width(tr(label), &self.fonts.semi) + s(62);
            let b = rect(close.left - s(8) - bw, r.top + s(9), bw, s(36));
            self.pill(&c, b, "\u{E896}", label, Hit::Upgrade, !self.fetching);
            let l = r.left + s(62);
            c.text(&trf("Browso {} sudah tersedia", &[&v]), &RECT { left: l, top: r.top + s(8), right: b.left - s(10), bottom: r.top + s(29) }, &self.fonts.bold, k.text, LEFT);
            let sub = tr("Browso dibuka ulang setelah diperbarui, tab kamu tetap ada");
            c.text(sub, &RECT { left: l, top: r.top + s(28), right: b.left - s(10), bottom: r.top + s(47) }, &self.fonts.small, k.dim, LEFT);
        }

        // window buttons
        let zoomed = unsafe { IsZoomed(self.hwnd) }.as_bool();
        for (i, (g, hit)) in [("\u{E8BB}", Hit::Close), (if zoomed || self.full() { "\u{E923}" } else { "\u{E922}" }, Hit::Max), ("\u{E921}", Hit::Min)].into_iter().enumerate() {
            let r = rect(w - s(46) * (i as i32 + 1), 0, s(46), s(if self.set.compact { 33 } else { 36 }));
            let v = self.glow(hit);
            if v > 0.0 {
                c.fill(&r, lerp(base, if hit == Hit::Close { 0xe0263c } else { k.hover }, v));
            }
            c.text(g, &r, &self.fonts.tiny, k.text, CENTER);
            self.hits.push((r, hit));
        }

        // Compact mode: tabs are shorter and closer to the top.
        let (ty, th) = if self.set.compact { (s(3), s(30)) } else { (s(6), s(33)) };
        if !self.set.side_tabs {
            let avail = w - s(10 + 44 + 138 + 24);
            let pin_w = s(44);
            enum Slot { Head(u8), Tab(usize) }
            let mut slots: Vec<Slot> = Vec::new();
            let (mut headw, mut vis, mut prev) = (0, 0, 0u8);
            for i in 0..self.tabs.len() {
                let g = self.tabs[i].group;
                if g != 0 && g != prev {
                    headw += self.head_w(&c, g);
                    slots.push(Slot::Head(g));
                }
                prev = g;
                if g != 0 && self.groups.get(g as usize - 1).is_some_and(|gr| gr.collapsed) {
                    continue;
                }
                if !self.tabs[i].pinned {
                    vis += 1;
                }
                slots.push(Slot::Tab(i));
            }
            let pins = slots.iter().filter(|sl| matches!(sl, Slot::Tab(i) if self.tabs[*i].pinned)).count() as i32;
            self.tab_w = ((avail - pins * pin_w - headw) / vis.max(1)).clamp(1, s(224));
            let mut x = s(10);
            for sl in &slots {
                match *sl {
                    Slot::Head(g) => {
                        let hw = self.head_w(&c, g);
                        self.paint_group_head(&c, g, rect(x, ty, hw - s(4), th), 0);
                        x += hw;
                    }
                    Slot::Tab(i) => {
                        let tw = if self.tabs[i].pinned { pin_w } else { self.tab_w };
                        self.paint_tab(&c, i, rect(x, ty, (tw - s(4)).max(1), th), tw, 0);
                        x += tw;
                    }
                }
            }
            self.button(&c, rect(x + s(2), ty + s(1), s(32), th - s(2)), "\u{E710}", Hit::NewTab, true, None);
        }

        let t = &self.tabs[self.active];
        let (page, loading, burn) = (t.page, t.loading, t.burn.is_some());
        let back = page != Page::Home;
        let fwd = if page == Page::Web { t.fwd } else { !t.url.is_empty() };
        let url = t.url.clone();
        // With vertical tabs the toolbar takes the topmost row, to the left of the window buttons.
        let (full_w, w, y) = (w, self.bar_w(w), self.tool_y());
        let mut x = s(10);
        if self.set.side_tabs {
            // Opens and closes the vertical tabs; colored while they are open.
            let glyph = if lang::rtl() { "\u{E90D}" } else { "\u{E90C}" };
            self.button(&c, rect(x, y, s(34), s(34)), glyph, Hit::Side, true, (!self.set.side_shut).then_some(ac));
            x += s(37);
        }
        self.button(&c, rect(x, y, s(34), s(34)), "\u{E72B}", Hit::Back, back, None);
        let g = if loading && page == Page::Web { "\u{E711}" } else { "\u{E72C}" };
        x += s(37);
        for (i, g, hit, on) in [(FORWARD, "\u{E72A}", Hit::Forward, fwd), (RELOAD, g, Hit::Reload, true), (HOME, "\u{E80F}", Hit::Home, true)] {
            if self.tool(i) {
                self.button(&c, rect(x, y, s(34), s(34)), g, hit, on, None);
                x += s(37);
            }
        }

        let o = self.omni_rect(full_w);
        let focused = unsafe { GetFocus() } == self.edit;
        let safari = self.safari_ui();
        if focused {
            if safari {
                c.round(&inset(&o, -s(3)), s(20), 0x45 << 24 | self.deep() & 0xffffff);
                c.round(&inset(&o, -s(1)), s(18), op(self.ac()));
            } else {
                c.round2(&inset(&o, -s(5)), s(22), 0x30 << 24 | ga & 0xffffff, 0x30 << 24 | gb & 0xffffff);
                c.round2(&inset(&o, -s(2)), s(19), ga, gb);
            }
        } else {
            let g = self.glow(Hit::Omni);
            c.round(&inset(&o, -1), s(18), op(lerp(k.hover, if safari { k.dim } else { ac }, g * 0.55)));
        }
        c.round(&o, s(17), op(k.field));
        self.hits.push((o, Hit::Omni));
        let (g, fg) = match page {
            Page::Web if burn => ("\u{ECAD}", 0xffa63a),
            Page::Web if url.starts_with("https://player.browso.local") => ("\u{E768}", if safari { k.text } else { ac }),
            Page::Web if url.starts_with("https://notes.browso.local") => ("\u{E70B}", if safari { k.text } else { ac }),
            Page::Web if url.starts_with("https://") => ("\u{E72E}", if safari { k.dim } else { ac }),
            Page::Web if url.starts_with("chrome-extension://") => ("\u{E721}", k.dim),
            Page::Web => ("\u{E7BA}", 0xffb03a),
            _ => ("\u{E721}", k.dim),
        };
        c.text(g, &rect(o.left + s(9), o.top, s(22), s(34)), &self.fonts.icon, fg, CENTER);
        let starred = !self.private && self.tool(STAR);
        if page == Page::Web && self.tool(TRANSLATE) {
            let x = o.right - s(if starred { 64 } else { 34 });
            let on = self.tabs[self.active].translated || self.tabs[self.active].translating;
            self.button(&c, rect(x, o.top + s(3), s(28), s(28)), "\u{F2B7}", Hit::Translate, true, Some(if on { ac } else { k.dim }));
        }
        if self.has_media() {
            let x = o.right - self.omni_icons() + s(4);
            let busy = self.tabs[self.active].media_wait > 0;
            self.button(&c, rect(x, o.top + s(3), s(28), s(28)), if busy { "\u{E916}" } else { "\u{E714}" }, Hit::Media, true, Some(ac));
        }
        if page == Page::Web && self.tabs[self.active].readable {
            let x = o.right - self.omni_icons() + s(if self.has_media() { 34 } else { 4 });
            self.button(&c, rect(x, o.top + s(3), s(28), s(28)), "\u{E736}", Hit::Reader, true, Some(k.dim));
        }
        if page == Page::Web && starred {
            let marked = self.marks.iter().any(|m| m.url == url);
            let (g, col) = if marked { ("\u{E735}", ac) } else { ("\u{E734}", k.dim) };
            self.button(&c, rect(o.right - s(34), o.top + s(3), s(28), s(28)), g, Hit::Star, true, Some(col));
        }

        let offer = std::mem::take(&mut self.offer_w);
        if let Some(label) = self.ext_offer() {
            let bw = c.text_width(tr(label), &self.fonts.semi) + s(28);
            // In narrow windows the address matters more than the button.
            if o.right - o.left > bw + s(170) {
                let r = rect(o.right - self.omni_icons() - bw, o.top + s(4), bw, s(26));
                let hit = Hit::Ext(0, super::ext::INSTALL);
                let main = label != "Terpasang";
                if main {
                    c.round2(&inset(&r, -(s(2) as f32 * self.glow(hit)) as i32), s(14), ga, gb);
                } else {
                    c.round(&r, s(13), op(k.hover));
                }
                c.text(tr(label), &r, &self.fonts.semi, if main { 0xffffff } else { k.text }, CENTER);
                self.hits.push((r, hit));
                self.offer_w = bw + s(8);
            }
        }
        if offer != self.offer_w {
            post(Ev::Anim); // the address box adjusts its width as well
        }

        let pw = self.dl_pill_w(w);
        let tail = self.tail_w(w);
        if self.ext_w() > 0 {
            let px = w - tail - pw - s(40);
            let bar = self.ext_bar();
            let n = bar.len() as i32;
            for (idx, (i, on)) in bar.into_iter().enumerate() {
                let bx = px - (n - idx as i32) * s(34);
                self.paint_ext_pin(&c, rect(bx, y, s(34), s(34)), i, on);
            }
            self.button(&c, rect(px, y, s(34), s(34)), "\u{EA86}", Hit::Ext(0, super::ext::PUZZLE), true, None);
        }
        if pw > 0 {
            self.paint_dl_pill(&c, rect(w - tail - pw, y + s(1), pw - s(8), s(32)));
        }
        if self.tool(METER) {
            self.paint_meter(&c, rect(w - tail, y + s(1), s(98), s(32)));
        }
        for (n, i) in self.extra_tools(w).into_iter().rev().enumerate() {
            self.button(&c, rect(w - s(44) - s(37) * (n as i32 + 1), y, s(34), s(34)), if i == LINK && self.copied { "\u{E73E}" } else { TOOLS[i].0 }, Hit::Tool(i as u8), true, None);
        }
        self.button(&c, rect(w - s(44), y, s(34), s(34)), "\u{E712}", Hit::Menu, true, None);

        let w = full_w;
        if self.bar_on() {
            let mut x = s(10);
            let all = entries(&self.marks, "");
            // Do they all fit? Measuring stops at the first one that does not: there may be thousands.
            let mut end = x;
            let more = all.iter().any(|e| {
                end += self.mark_w(&c, e);
                end - s(4) > w - s(8)
            });
            for (n, e) in all.into_iter().enumerate() {
                let (name, hit) = match e {
                    Entry::Folder(i, _) => (&self.marks[i].folder, Hit::Folder(i)),
                    Entry::Mark(i) => (&self.marks[i].title, Hit::Mark(i)),
                    Entry::Up => continue,
                };
                let bw = self.mark_w(&c, &e) - s(4);
                // Leave room for the arrow when the rest does not fit.
                if x + bw > w - s(8) || more && x + bw > w - s(46) {
                    let r = rect(w - s(40), self.base_h(), s(32), s(27));
                    self.button(&c, r, "\u{E76C}", Hit::MoreMarks(n), true, None);
                    break;
                }
                let r = rect(x, self.base_h(), bw, s(27));
                let g = self.glow(hit);
                if g > 0.0 {
                    c.round(&r, s(9), ((g * 255.0) as u32) << 24 | k.hover);
                }
                self.mark_badge(&c, e, x + s(8), r.top + s(5), s(16));
                if !(self.set.mark_icons && matches!(e, Entry::Mark(_))) {
                    c.text(name, &rect(x + s(30), r.top, bw - s(36), s(27)), &self.fonts.small, lerp(k.dim, k.text, 0.5 + g * 0.5), LEFT);
                }
                self.hits.push((r, hit));
                x += bw + s(4);
            }
        }
        if loading && page == Page::Web {
            // the running loading line
            let seg = w / 3;
            let x = ((self.spin / 360.0) * (w + seg) as f32) as i32 - seg;
            c.fill(&rect(0, h - s(2), w, s(2)), k.hover);
            c.round2(&rect(x, h - s(2), seg, s(3)), s(1), ga, gb);
        } else if page != Page::Home {
            c.fill(&rect(0, h - 1, w, 1), k.field);
        }
    }

    fn group_label(&self, g: u8) -> String {
        match self.groups.get(g as usize - 1) {
            Some(info) if info.collapsed => {
                let n = self.tabs.iter().filter(|t| t.group == g).count();
                format!("{} {}", info.name, n)
            }
            Some(info) => info.name.clone(),
            None => String::new(),
        }
    }

    fn head_w(&self, c: &Canvas, g: u8) -> i32 {
        self.s(34) + c.text_width(&self.group_label(g), &self.fonts.ui)
    }

    /// Group header on the tab bar: a colored dot plus the name; click to collapse or expand.
    fn paint_group_head(&mut self, c: &Canvas, g: u8, r: RECT, dy: i32) {
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let k = self.col();
        let Some(col) = self.groups.get(g as usize - 1).map(|g| Self::GROUP_COLS[(g.color as usize - 1) % 6]) else { return };
        let label = self.group_label(g);
        c.round(&r, s(9), 0x3300_0000 | (col & 0xff_ffff));
        c.round(&rect(r.left + s(9), r.top + s(12), s(9), s(9)), s(4), 0xff00_0000 | col);
        c.text(&label, &RECT { left: r.left + s(24), top: r.top, right: r.right - s(6), bottom: r.bottom }, &self.fonts.ui, k.text, LEFT);
        self.hits.push((RECT { top: if dy == 0 { 0 } else { r.top + dy }, bottom: r.bottom + dy, ..r }, Hit::Group(g)));
    }

    /// Strip color for tab groups 1..=6.
    const GROUP_COLS: [u32; 6] = [0x00e0_263c, 0x00ff_8a2a, 0x00f2_c230, 0x003e_c46d, 0x003a_88ff, 0x009b_6bff];

    /// One tab in `r`. `tw` = its share of the width; `dy` = distance of the canvas from the top of the window
    /// (zero for the top tab bar).
    fn paint_tab(&mut self, c: &Canvas, i: usize, r: RECT, tw: i32, dy: i32) {
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let (ga, gb) = self.grad();
        let ac = self.ac();
        let down = |r: RECT| RECT { top: r.top + dy, bottom: r.bottom + dy, ..r };
        let t = &self.tabs[i];
        let (id, on) = (t.id, i == self.active);
        let v = self.glow(Hit::Tab(id)).max(self.glow(Hit::TabClose(id))).max(self.glow(Hit::TabAudio(id)));
        let safari = self.safari_ui();
        if safari {
            // macOS Sequoia floating pill tabs
            let pr = inset(&r, s(1));
            if on {
                c.round(&pr, s(12), op(k.hover));
                c.round(&inset(&pr, 1), s(11), op(if self.dark { k.field } else { k.page }));
            } else if v > 0.0 {
                c.round(&pr, s(12), ((v * 200.0) as u32) << 24 | k.field & 0xffffff);
            }
        } else if on {
            c.round(&r, s(11), op(lerp(k.hover, ac, 0.22)));
            c.round(&inset(&r, 1), s(10), op(k.hover));
        } else if v > 0.0 {
            c.round(&r, s(11), ((v * 255.0) as u32) << 24 | k.field);
        } else if dy == 0 && i + 1 < self.tabs.len() && i + 1 != self.active {
            c.fill(&rect(r.right + s(1), r.top + s(10), 1, s(13)), k.hover);
        }
        if let Some(end) = t.burn {
            // the fuse of an Ember tab: shortens until the tab burns out
            let total = (self.set.burn_min * 60).max(1) as f32;
            let left = (end.saturating_duration_since(Instant::now()).as_secs_f32() / total).clamp(0.0, 1.0);
            let full = r.right - r.left - s(20);
            let len = ((full as f32 * left) as i32).max(s(4));
            c.round(&rect(r.left + s(10), r.bottom - s(3), full, s(2)), s(1), op(k.field));
            c.round2(&rect(r.left + s(10), r.bottom - s(3), len, s(2)), s(1), 0xffe0_2a55, 0xffff_a63a);
            c.round(&rect(r.left + s(8) + len, r.bottom - s(5), s(6), s(6)), s(3), 0xffff_d070);
        } else if on && !safari {
            let (m, half) = ((r.left + r.right) / 2, s(32).min(tw / 4));
            c.round2(&rect(m - half, r.bottom - s(3), half * 2, s(3)), s(2), ga, gb);
        }
        if t.group != 0 {
            if let Some(col) = self.groups.get(t.group as usize - 1).map(|g| g.color) {
                let gc = 0xff00_0000 | Self::GROUP_COLS[(col as usize - 1) % 6];
                c.round(&rect(r.left + s(7), r.top + s(2), (r.right - r.left - s(14)).max(s(4)), s(3)), s(2), gc);
            }
        }
        // On the top tab bar, the screen's top edge belongs to the tab: a cursor pushed all the way up still hits
        // it.
        self.hits.push((if dy == 0 { RECT { top: 0, ..r } } else { down(r) }, Hit::Tab(id)));
        let mut x = r.left + s(11);
        let mut right = r.right - s(6);
        if tw >= s(40) {
            let iy = r.top + s(8);
            let ir = rect(x, iy, s(16), s(16));
            if t.loading {
                c.arc(&ir, s(2), op(ac), self.spin, 260.0);
            } else if t.burn.is_some() && t.page != Page::Web {
                c.text("\u{ECAD}", &ir, &self.fonts.icon, 0xffa63a, CENTER);
            } else if t.page == Page::Web && t.url.starts_with("https://player.browso.local") {
                c.text("\u{E768}", &ir, &self.fonts.icon, ac, CENTER);
            } else if t.page == Page::Web && t.url.starts_with("https://notes.browso.local") {
                c.text("\u{E70B}", &ir, &self.fonts.icon, ac, CENTER);
            } else if t.page == Page::Web && t.url.starts_with("https://recorder.browso.local") {
                c.text("\u{E7C8}", &ir, &self.fonts.icon, ac, CENTER);
            } else if t.page == Page::Web {
                self.badge(c, &t.url, t.label(), x, iy, s(16), t.icon.as_ref());
            } else {
                let g = match t.page {
                    Page::History => "\u{E81C}",
                    Page::Bookmarks => "\u{E734}",
                    Page::Settings => "\u{E713}",
                    Page::Memory => "\u{E950}",
                    Page::Downloads => "\u{E896}",
                    Page::Player => "\u{E768}",
                    Page::Epub => "\u{E736}",
                    Page::Notes => "\u{E70B}",
                    Page::Passwords => "\u{E72E}",
                    Page::Recorder => "\u{E7C8}",
                    Page::Extensions => "\u{EA86}",
                    _ => "",
                };
                if g.is_empty() {
                    c.logo(x - s(1), iy - s(1), s(18));
                } else {
                    c.text(g, &ir, &self.fonts.icon, ac, CENTER);
                }
            }
            x += s(25);
        }
        let close = tw >= s(90) || (on && tw >= s(64));
        let sleeping = t.page == Page::Web && t.view.as_ref().is_none_or(|v| v.suspended) && !t.creating;
        let audio = (t.audio || t.muted).then_some(t.muted);
        if close {
            let cr = rect(right - s(21), r.top + s(6), s(21), s(21));
            if on || v > 0.0 {
                let g = self.glow(Hit::TabClose(id));
                if g > 0.0 {
                    c.round(&cr, s(7), ((g * 255.0) as u32) << 24 | 0xe0263c);
                }
                c.text("\u{E8BB}", &cr, &self.fonts.tiny, lerp(k.dim, 0xffffff, g), CENTER);
            }
            self.hits.push((down(cr), Hit::TabClose(id)));
            right -= s(25);
        }
        if let (Some(m), true) = (audio, tw >= s(110)) {
            let ar = rect(right - s(20), r.top + s(6), s(20), s(21));
            c.text(if m { "\u{E74F}" } else { "\u{E767}" }, &ar, &self.fonts.icon, ac, CENTER);
            self.hits.push((down(ar), Hit::TabAudio(id)));
            right -= s(24);
        }
        if right > x + s(12) {
            let fg = if on { k.text } else if sleeping { lerp(k.bar, k.dim, 0.6) } else { lerp(k.dim, k.text, v) };
            c.text(t.label(), &RECT { left: x, top: r.top, right, bottom: r.bottom - s(1) }, &self.fonts.ui, fg, LEFT);
        }
    }

    /// The side tab bar, drawn on its own canvas that starts at `dy`.
    fn paint_side(&mut self, buf: &Surface, dy: i32) {
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let base = if self.private { lerp(k.bar, 0x4a2a86, 0.45) } else { k.bar };
        c.fill(&rect(0, 0, buf.w, buf.h), base);
        if buf.w < s(40) {
            // Closed until the cursor touches it: only a strip with a small grip.
            c.round(&rect((buf.w - s(3)) / 2, buf.h / 2 - s(22), s(3), s(44)), s(1), op(lerp(k.hover, k.dim, 0.5)));
            return;
        }
        let (w, step, top) = (buf.w - s(16), s(37), s(46));
        enum Slot { Head(u8), Tab(usize) }
        let mut slots: Vec<Slot> = Vec::new();
        let mut prev = 0u8;
        for i in 0..self.tabs.len() {
            let g = self.tabs[i].group;
            if g != 0 && g != prev {
                slots.push(Slot::Head(g));
            }
            prev = g;
            if g != 0 && self.groups.get(g as usize - 1).is_some_and(|gr| gr.collapsed) {
                continue;
            }
            slots.push(Slot::Tab(i));
        }
        let n = slots.len() as i32;
        let act = slots.iter().position(|sl| matches!(sl, Slot::Tab(i) if *i == self.active)).unwrap_or(0) as i32;
        let view = (buf.h - top - s(6)).max(step);
        let id = self.tabs[self.active].id;
        if id != self.side_seen {
            self.side_seen = id;
            let y = act * step;
            self.side_scroll = self.side_scroll.min(y).max(y + step - view);
        }
        self.side_scroll = self.side_scroll.clamp(0, (n * step - view).max(0));
        for (si, sl) in slots.iter().enumerate() {
            let y = top + si as i32 * step - self.side_scroll;
            if y + step > top && y < buf.h {
                match *sl {
                    Slot::Head(g) => self.paint_group_head(&c, g, rect(s(8), y, w, s(33)), dy),
                    Slot::Tab(i) => self.paint_tab(&c, i, rect(s(8), y, w, s(33)), w + s(4), dy),
                }
            }
        }
        // The header is drawn last so that scrolled tabs do not show through it.
        c.fill(&rect(0, 0, buf.w, top), base);
        let r = rect(s(8), s(6), w, s(33));
        let real = RECT { top: r.top + dy, bottom: r.bottom + dy, ..r };
        self.hits.iter_mut().filter(|(_, h)| matches!(h, Hit::Tab(_) | Hit::TabClose(_) | Hit::TabAudio(_) | Hit::Group(_))).for_each(|(r, _)| r.top = r.top.max(dy + top));
        let g = self.glow(Hit::NewTab);
        c.round(&r, s(11), op(lerp(lerp(k.field, base, 0.35), k.hover, g)));
        let wide = w > s(100);
        c.text("\u{E710}", &rect(r.left + if wide { s(9) } else { (w - s(20)) / 2 }, r.top, s(20), s(33)), &self.fonts.icon, self.ac(), CENTER);
        if wide {
            c.text(tr("Tab baru"), &RECT { left: r.left + s(36), right: r.right - s(8), ..r }, &self.fonts.semi, k.text, LEFT);
        }
        self.hits.push((real, Hit::NewTab));
        c.fill(&rect(buf.w - 1, 0, 1, buf.h), k.field);
    }

    // ---- start page ----

    /// The start page without a wallpaper: one flat color that follows the theme.
    fn plain_wall(&self) -> bool {
        self.set.wallpaper == PLAIN
    }

    /// Wallpaper key; the Living Crater changes with the memory use and the time of day.
    fn wall_key(&self) -> String {
        if self.set.wallpaper == "tema:0" && self.set.live_wall {
            let hour = unsafe { GetLocalTime() }.wHour;
            return format!("tema:0|{}|{}", self.lava, scene::phase(hour));
        }
        self.set.wallpaper.clone()
    }

    /// Prepare the wallpaper bitmap. Built-in themes are painted on another thread so that the interface does not
    /// stutter.
    pub(super) fn prepare_wall(&mut self, dc: HDC, w: i32, h: i32) {
        let key = self.wall_key();
        if self.wall.as_ref().is_some_and(|(k, s)| *k == key && s.w == w && s.h == h) {
            return;
        }
        if let Some(i) = key.strip_prefix("wall:").and_then(|id| {
            BUILTIN_WALLS.iter().find(|(k, ..)| *k == id).and_then(|(_, _, b)| Image::from_bytes(b))
        }) {
            let sf = Surface::new(dc, w, h);
            let c = Canvas::hq(sf.dc);
            c.cover(&i, w, h);
            // Soft readability veil so clock, search bar, and Favorites stay crisp on bright skies like Alpine Dawn.
            let veil = if key == "wall:alpine-dawn" { 0x46000000 } else { 0x26000000 };
            c.round(&rect(-9, -9, w + 18, h + 18), 1, veil);
            drop(c);
            self.wall = Some((key, sf));
        } else if let Some(i) = key.strip_prefix("file:").and_then(|n| Image::from_file(&self.dir.join(n))) {
            let sf = Surface::new(dc, w, h);
            let c = Canvas::hq(sf.dc);
            c.cover(&i, w, h);
            c.round(&rect(-9, -9, w + 18, h + 18), 1, 0x4d000000); // darken it so that text stays readable
            drop(c);
            self.wall = Some((key, sf));
        } else if self.painting.is_none() {
            let mut p = key.strip_prefix("tema:").unwrap_or("0").split('|').map(|n| n.parse::<usize>().unwrap_or(0));
            let (n, heat, phase) = (p.next().unwrap_or(0), p.next().unwrap_or(2), p.next().unwrap_or(3));
            if self.wall.is_none() {
                // A version at one eighth of the size, ready in an instant, so that the screen is never empty.
                let (sw, sh) = ((w / 8).max(1), (h / 8).max(1));
                let px = scene::render(n, heat as f32 / 4.0, phase, sw as usize, sh as usize);
                self.wall = Some(("kecil".into(), Surface::from_pixels(dc, &px, sw, sh)));
            }
            let (tx, rx) = std::sync::mpsc::channel();
            self.painting = Some(rx);
            let hwnd = self.hwnd.0 as isize;
            std::thread::spawn(move || {
                let px = scene::render(n, heat as f32 / 4.0, phase, w as usize, h as usize);
                let _ = tx.send((key, w, h, px));
                let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_SCENE, WPARAM(0), LPARAM(0)) };
            });
        }
    }

    fn paint_home(&mut self, buf: &Surface) {
        let (w, h) = (self.content.right.max(1), (self.content.bottom - self.content.top).max(1));
        let top = self.content.top;
        let (plain, k) = (self.plain_wall(), self.col());
        if plain {
            self.wall = None;
        } else {
            self.prepare_wall(buf.dc, w, h);
        }
        let c = Canvas::new(buf);
        match &self.wall {
            _ if plain => c.fill(&self.content, k.page),
            Some((_, sf)) if sf.w == w && sf.h == h => sf.copy_to(buf.dc, 0, top),
            Some((_, sf)) => sf.stretch_to(buf.dc, 0, top, w, h),
            None => c.fill(&self.content, 0x120a1c),
        }
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let (ga, gb) = self.grad();
        let ink = if plain { k.text } else { 0xffffff };
        // Text with a shadow, readable on any wallpaper. A flat background needs no shadow.
        let shadow = |t: &str, r: RECT, f: &Font| {
            let d = s(1);
            if !plain {
                c.text(t, &RECT { top: r.top + d, bottom: r.bottom + d, ..r }, f, 0x140a18, CENTER);
            }
            c.text(t, &r, f, ink, CENTER);
        };
        let t = unsafe { GetLocalTime() };
        let y = top + (h / 2 - s(232)).max(s(4));
        let burn = self.tabs[self.active].burn;
        let line = match burn {
            Some(end) => {
                let left = end.saturating_duration_since(Instant::now()).as_secs();
                trf("Tab Bara  ·  hangus dalam {} menit  ·  tanpa riwayat", &[&left.div_ceil(60)])
            }
            None => {
                let hello = match t.wHour {
                    4..=10 => tr("Selamat pagi"),
                    11..=14 => tr("Selamat siang"),
                    15..=17 => tr("Selamat sore"),
                    _ => tr("Selamat malam"),
                };
                match self.first_name() {
                    Some(n) => format!("{hello}, {n}  ·  {}", date(&t, false)),
                    None => format!("{hello}  ·  {}", date(&t, false)),
                }
            }
        };
        if self.part(CLOCK) {
            let time = if self.part(HALF) { format!("{}:{:02}", (t.wHour + 11) % 12 + 1, t.wMinute) } else { format!("{:02}:{:02}", t.wHour, t.wMinute) };
            shadow(&time, rect(0, y, w, s(112)), &self.fonts.clock);
            if self.part(HALF) {
                let half = c.text_width(&time, &self.fonts.clock) / 2;
                let r = rect(w / 2 + half + s(8), y + s(62), s(60), s(32));
                let (am, f) = (if t.wHour < 12 { "AM" } else { "PM" }, &self.fonts.title);
                if !plain {
                    c.text(am, &RECT { top: r.top + s(1), bottom: r.bottom + s(1), ..r }, f, 0x140a18, LEFT);
                }
                c.text(am, &r, f, ink, LEFT);
            }
        }
        // The time left in an Ember tab is always visible.
        if self.part(HELLO) || burn.is_some() {
            shadow(&line, rect(0, y + s(112), w, s(26)), &self.fonts.bold);
        }

        let bw = s(600).min(w - s(40));
        let b = rect((w - bw) / 2, y + s(164), bw, s(56));
        let v = self.glow(Hit::Omni);
        let al = |lo: f32, hi: f32| ((lo + (hi - lo) * v) as u32) << 24;
        c.round2(&inset(&b, -s(6)), s(34), al(0.0, 70.0) | ga & 0xffffff, al(0.0, 70.0) | gb & 0xffffff);
        let line = (dpi * 3 / 192).max(1);
        c.round2(&inset(&b, -line), s(28) + line, op(ga), op(gb));
        c.round(&b, s(28), if plain { op(k.field) } else { 0xff241c2a });
        c.logo(b.left + s(17), b.top + s(14), s(27));
        c.text(tr("Cari di web atau ketik alamat"), &rect(b.left + s(58), b.top, bw - s(120), s(56)), &self.fonts.bold, lerp(if plain { k.dim } else { 0xb9b1c8 }, ink, v), LEFT);
        let go = rect(b.right - s(48), b.top + s(8), s(40), s(40));
        c.text("\u{E721}", &go, &self.fonts.icon, ink, CENTER);
        self.hits.push((b, Hit::Omni));

        let tiles = entries(&self.marks, "");
        let n = if self.part(TILES) { tiles.len().min(12) } else { 0 };
        let per = ((w - s(20)) / s(108)).clamp(1, 6) as usize;
        for (i, entry) in tiles.iter().copied().enumerate().take(n) {
            let row = i / per;
            let cols = per.min(n - row * per) as i32;
            let x = (w - cols * s(108)) / 2 + (i % per) as i32 * s(108);
            let r = rect(x + s(4), b.bottom + s(28) + row as i32 * s(108), s(100), s(100));
            if r.bottom > top + h {
                break;
            }
            let (name, hit) = match entry {
                Entry::Folder(i, _) => (&self.marks[i].folder, Hit::Folder(i)),
                Entry::Mark(i) => (&self.marks[i].title, Hit::Mark(i)),
                Entry::Up => continue,
            };
            let v = self.glow(hit);
            let lift = (s(4) as f32 * v) as i32;
            let tile = rect(x + s(22), r.top + s(6) - lift, s(64), s(64));
            let squircle = if self.safari_ui() { s(19) } else { s(16) };
            if self.safari_ui() {
                c.round(&inset(&tile, -1), squircle + 1, op(lerp(k.hover, k.dim, v * 0.25)));
                c.round(&tile, squircle, if plain { op(k.field) } else { 0xd82a2130 });
            } else {
                if v > 0.0 {
                    let a = ((v * 255.0) as u32) << 24;
                    c.round2(&inset(&tile, -s(2)), s(18), a | ga & 0xffffff, a | gb & 0xffffff);
                }
                c.round(&tile, squircle, if plain { op(k.field) } else { 0xff2a2130 });
            }
            self.mark_badge(&c, entry, tile.left + s(17), tile.top + s(17), s(30));
            shadow(name, rect(x + s(4), r.top + s(74), s(100), s(22)), &self.fonts.small);
            self.hits.push((r, hit));
        }

        // macOS Sequoia Privacy Report glass card on the New Tab page in Safari style
        if self.safari_ui() && self.part(CHIPS) {
            let rows = n.div_ceil(per);
            let pr_w = (w - s(40)).min(s(560));
            let pr_x = (w - pr_w) / 2;
            let pr_y = (b.bottom + s(32) + rows as i32 * s(108)).min(top + h - s(142));
            if pr_y + s(74) <= top + h - s(58) {
                let pr = rect(pr_x, pr_y, pr_w, s(74));
                let blocked = engine::BLOCK_COUNT.get();
                let pv = self.glow(Hit::Shield);
                let glass_bg = if plain { op(lerp(k.bar, k.field, 0.7)) } else { 0xc81a1c24 };
                let glass_bd = if plain { op(lerp(k.hover, k.dim, pv * 0.25)) } else { 0x44ffffff };
                c.round(&pr, s(16), glass_bd);
                c.round(&inset(&pr, 1), s(15), glass_bg);
                let ic_r = rect(pr.left + s(18), pr.top + s(17), s(40), s(40));
                c.round(&ic_r, s(12), if plain { op(k.hover) } else { 0x33ffffff });
                c.text("\u{EA18}", &ic_r, &self.fonts.icon, if plain { k.text } else { 0xffffff }, CENTER);
                let num_txt = format!("{blocked}");
                c.text(&num_txt, &rect(pr.left + s(72), pr.top + s(14), s(90), s(26)), &self.fonts.title, ink, LEFT);
                let desc = if blocked == 1 {
                    "tracker blocked from profiling you"
                } else {
                    "trackers blocked from profiling you"
                };
                c.text("Privacy Report", &rect(pr.left + s(72), pr.top + s(40), pr_w - s(110), s(20)), &self.fonts.small, if plain { k.dim } else { 0xd0d4dc }, LEFT);
                let nw = c.text_width(&num_txt, &self.fonts.title);
                c.text(desc, &rect(pr.left + s(78) + nw, pr.top + s(17), pr_w - s(110) - nw, s(22)), &self.fonts.ui, ink, LEFT);
                self.hits.push((pr, Hit::Shield));
            }
        }

        if !self.part(CHIPS) {
            return;
        }
        // the row of buttons at the bottom
        let by = top + h - s(52);
        let mut x = s(16);
        let count = engine::BLOCK_COUNT.get();
        let mut chips: Vec<(&str, String, Hit)> = vec![("\u{ECAD}", tr("Tab Bara").into(), Hit::Burn)];
        if count > 0 {
            chips.push(("\u{EA18}", trf("{} iklan dan pelacak diblokir", &[&count]), Hit::Shield));
        }
        chips.push(("\u{E790}", tr("Wallpaper").into(), Hit::Wall));
        for (g, text, hit) in chips {
            let tw = c.text_width(&text, &self.fonts.semi);
            let cw = tw + s(54);
            if hit == Hit::Wall {
                x = w - cw - s(16);
            }
            let r = rect(x, by, cw, s(38));
            let v = self.glow(hit);
            if v > 0.0 {
                let a = ((v * 255.0) as u32) << 24;
                c.round2(&inset(&r, -s(2)), s(14), a | ga & 0xffffff, a | gb & 0xffffff);
            }
            c.round(&r, s(12), if plain { op(k.field) } else { 0xe61a141e });
            c.text(g, &rect(r.left + s(14), r.top, s(20), s(38)), &self.fonts.icon, if plain { self.ac() } else { gb & 0xffffff }, CENTER);
            c.text(&text, &rect(r.left + s(40), r.top, tw + s(6), s(38)), &self.fonts.semi, ink, LEFT);
            self.hits.push((r, hit));
            x += cw + s(10);
        }
    }

    // ---- settings ----

    // ---- settings ----

    /// True when the texts of a setting contain every word searched for, or when nothing is searched for.
    fn want(&self, f: &mut Flow, texts: &[&str]) -> bool {
        let also = std::mem::take(&mut f.also);
        if f.words.is_empty() {
            return true;
        }
        let mut all = format!("{} {} {also}", f.place, f.sub);
        for t in texts {
            all.push(' ');
            all.push_str(tr(t));
        }
        let all = all.to_lowercase();
        let ok = f.words.iter().all(|w| all.contains(w.as_str()));
        f.found += ok as usize;
        ok
    }

    /// Starts a group of settings. The title is drawn together with the first setting in the group.
    fn group(&self, f: &mut Flow, title: &str) {
        f.sub = tr(title).into();
        if f.words.is_empty() {
            f.head = Some(f.sub.clone());
        }
    }

    /// Room for the next setting, as wide as the column plus a margin on both sides for the hover color.
    fn next(&self, c: &Canvas, f: &mut Flow, h: i32) -> RECT {
        let s = |v: i32| self.s(v);
        if let Some(t) = f.head.take() {
            f.y += if f.first { 0 } else { s(24) };
            c.text(&t, &rect(f.x, f.y, f.w, s(30)), &self.fonts.title, self.col().text, LEFT);
            f.y += s(36);
            self.last_row.set((i32::MIN, 0));
        }
        f.first = false;
        let r = rect(f.x - s(18), f.y, f.w + s(36), h);
        f.y += h;
        r
    }

    fn set_toggle(&mut self, c: &Canvas, f: &mut Flow, title: &str, sub: &str, i: usize) {
        if self.want(f, &[title, sub]) {
            let r = self.next(c, f, self.s(60));
            self.toggle_row(c, r, title, sub, i);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn set_button(&mut self, c: &Canvas, f: &mut Flow, title: &str, sub: &str, label: &str, id: u8, main: bool) {
        if self.want(f, &[title, sub, label]) {
            let r = self.next(c, f, self.s(60));
            self.button_row(c, r, title, sub, label, id, main);
        }
    }

    fn set_note(&mut self, c: &Canvas, f: &mut Flow, title: &str, sub: &str) {
        if self.want(f, &[title, sub]) {
            let r = self.next(c, f, self.s(60));
            self.row_card(c, r, title, sub, r.right - self.s(18), 0.0);
        }
    }

    /// A choice next to its title, or below it when there is no room for both.
    #[allow(clippy::too_many_arguments)]
    fn set_pick(&mut self, c: &Canvas, f: &mut Flow, title: &str, sub: &str, labels: &[&str], sel: usize, key: u8) {
        let mut texts = vec![title, sub];
        texts.extend(labels);
        if !self.want(f, &texts) {
            return;
        }
        let s = |v: i32| self.s(v);
        let (row, line, need) = (s(60), s(40), s(240).max(c.text_width(tr(title), &self.fonts.bold).max(c.text_width(tr(sub), &self.fonts.small)) + s(16)));
        if self.probe(c, f.x + f.w, labels) - f.x >= need {
            let r = self.next(c, f, row);
            return self.pick_row(c, r, title, sub, labels, sel, key);
        }
        // As many choices per line as fit.
        let mut lines: Vec<(usize, usize)> = vec![(0, 0)];
        for i in 0..labels.len() {
            let (from, to) = *lines.last().unwrap();
            if to > from && f.x + f.w - self.probe(c, f.x + f.w, &labels[from..=i]) > f.w {
                lines.push((i, i + 1));
            } else {
                lines.last_mut().unwrap().1 = i + 1;
            }
        }
        let r = self.next(c, f, row + lines.len() as i32 * line + self.s(12));
        let k = self.col();
        self.last_row.set((i32::MIN, 0));
        self.row_card(c, r, "", "", f.x + f.w, 0.0);
        let cy_top = r.top + row / 2;
        let l = r.left + s(20);
        c.text(tr(title), &RECT { left: l, top: cy_top - s(21), right: f.x + f.w - s(16), bottom: cy_top + s(1) }, &self.fonts.bold, k.text, LEFT);
        c.text(tr(sub), &RECT { left: l, top: cy_top, right: f.x + f.w - s(16), bottom: cy_top + s(20) }, &self.fonts.small, k.dim, LEFT);
        for (n, (from, to)) in lines.into_iter().enumerate() {
            let part = &labels[from..to];
            let seg_w = (f.x + f.w) - self.probe(c, f.x + f.w, part);
            let right = f.x + self.s(14) + seg_w;
            let cy = r.top + row + n as i32 * line + line / 2 - self.s(4);
            self.segments_from(c, right, cy, part, sel, key, from);
        }
    }

    /// Theme choices: sleek circular accent dots inside an inset card (Safari), or gradient strips (Classic/Minimal).
    fn set_themes(&mut self, c: &Canvas, f: &mut Flow) {
        if !self.want(f, &THEMES.map(|t| t.0)) {
            return;
        }
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let n = THEMES.len() as i32;
        if self.safari_ui() {
            let cols = if f.w >= s(580) { 12 } else if f.w >= s(420) { 6 } else { 4 };
            let rows = (n + cols - 1) / cols;
            let row_h = s(64);
            let card_h = rows * row_h + s(24);
            let card = self.next(c, f, card_h);
            let card = RECT { left: f.x, right: f.x + f.w, top: card.top, bottom: card.top + card_h };
            let card_bg = lerp(k.page, k.field, 0.55);
            let border = lerp(k.hover, k.dim, 0.16);
            c.round(&card, s(12), op(border));
            c.round(&inset(&card, 1), s(11), op(card_bg));
            self.last_row.set((i32::MIN, 0));
            let cell_w = (f.w - s(24)) / cols;
            let dot = s(28);
            for (i, t) in THEMES.iter().enumerate() {
                let cx = f.x + s(12) + (i as i32 % cols) * cell_w + cell_w / 2;
                let cy = card.top + s(14) + (i as i32 / cols) * row_h + s(18);
                let dr = rect(cx - dot / 2, cy - dot / 2, dot, dot);
                let hit = Hit::Set(ACCENT, i as u8);
                let (on, g, a, b) = (self.set.accent == i, self.glow(hit), op(t.1), op(t.2));
                if on {
                    c.round(&inset(&dr, -s(4)), (dot + s(8)) / 2, op(lerp(t.1, t.2, 0.5)));
                    c.round(&inset(&dr, -s(2)), (dot + s(4)) / 2, op(card_bg));
                } else if g > 0.0 {
                    c.round(&inset(&dr, -s(3)), (dot + s(6)) / 2, ((g * 140.0) as u32) << 24 | lerp(t.1, t.2, 0.5));
                    c.round(&inset(&dr, -s(1)), (dot + s(2)) / 2, op(card_bg));
                }
                c.round2(&dr, dot / 2, a, b);
                if on {
                    c.text("\u{E73E}", &dr, &self.fonts.icon, 0xffffff, CENTER);
                }
                let lr = rect(cx - cell_w / 2, dr.bottom + s(6), cell_w, s(18));
                c.text(tr(t.0), &lr, if on { &self.fonts.semi } else { &self.fonts.small }, if on { k.text } else { lerp(k.dim, k.text, g) }, CENTER);
                self.hits.push((rect(cx - cell_w / 2, card.top + s(10) + (i as i32 / cols) * row_h, cell_w, row_h - s(4)), hit));
            }
            return;
        }
        let cols = if f.w >= s(560) { 6 } else if f.w >= s(380) { 4 } else { 3 };
        let tw = (f.w - (cols - 1) * s(14)) / cols;
        let step = s(72);
        let top = self.next(c, f, (n + cols - 1) / cols * step).top + s(4);
        for (i, t) in THEMES.iter().enumerate() {
            let r = rect(f.x + i as i32 % cols * (tw + s(14)), top + i as i32 / cols * step, tw, s(34));
            let hit = Hit::Set(ACCENT, i as u8);
            let (on, g, a, b) = (self.set.accent == i, self.glow(hit), op(t.1), op(t.2));
            if on {
                c.ring(&inset(&r, -s(4)), s(12), s(2), a, b);
            } else if g > 0.0 {
                c.ring(&inset(&r, -s(3)), s(11), s(2), ((g * 160.0) as u32) << 24 | t.1, ((g * 160.0) as u32) << 24 | t.2);
            }
            c.round2(&r, s(8), a, b);
            c.text(tr(t.0), &rect(r.left, r.bottom + s(6), tw, s(20)), &self.fonts.semi, if on { k.text } else { lerp(k.dim, k.text, g) }, CENTER);
            self.hits.push((RECT { bottom: r.bottom + s(28), ..r }, hit));
        }
    }

    /// Wallpapers: three of them, or all when asked for. The one in use is always among them.
    fn set_walls(&mut self, c: &Canvas, buf: &Surface, f: &mut Flow) {
        let mut texts: Vec<&str> = BUILTIN_WALLS.iter().map(|w| w.1).collect();
        texts.extend(scene::NAMES);
        texts.extend(["Wallpaper home page", "Gambar sendiri", "Polos"]);
        if !self.want(f, &texts) {
            return;
        }
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let (more, pick) = (if self.walls_all { "Tampilkan sedikit" } else { "Lihat semua" }, "Pilih gambar");
        let bw = [more, pick].map(|t| c.text_width(tr(t), &self.fonts.semi) + s(40));
        let safari = self.safari_ui();
        let pad = if safari { s(18) } else { 0 };
        let inner_w = f.w - 2 * pad;
        let beside = inner_w >= s(500) + bw[0].max(bw[1]);
        let room = if beside { inner_w - bw[0].max(bw[1]) - s(24) } else { inner_w };
        // All of them fill the whole width.
        let cols = if self.walls_all { ((inner_w + s(14)) / s(194)).max(2) } else { 3 };
        let tw = if self.walls_all { (inner_w - (cols - 1) * s(14)) / cols } else { ((room - s(28)) / 3).min(s(200)) };
        let (th, step) = (tw * 9 / 16, tw * 9 / 16 + s(34));
        let used = if self.set.wallpaper.starts_with("file:") {
            OWN_TILE
        } else if self.plain_wall() {
            PLAIN_TILE
        } else if let Some(id) = self.set.wallpaper.strip_prefix("wall:") {
            BUILTIN_WALLS.iter().position(|w| w.0 == id).unwrap_or(0)
        } else {
            (0..scene::NAMES.len())
                .find(|i| self.set.wallpaper == format!("tema:{i}"))
                .map_or(0, |i| BUILTIN_N + i)
        };
        let tiles: Vec<usize> = if self.walls_all { (0..=PLAIN_TILE).collect() } else { vec![0, 1, used.max(2)] };
        let side = beside && !self.walls_all;
        let h = (tiles.len() as i32 + cols - 1) / cols * step;
        let card_h = h + if side { 0 } else { s(48) } + if safari { s(28) } else { 0 };
        let top_raw = self.next(c, f, card_h).top;
        let (x0, top) = if safari {
            let card = rect(f.x, top_raw, f.w, card_h);
            let card_bg = lerp(k.page, k.field, 0.55);
            let border = lerp(k.hover, k.dim, 0.16);
            c.round(&card, s(12), op(border));
            c.round(&inset(&card, 1), s(11), op(card_bg));
            self.last_row.set((i32::MIN, 0));
            (f.x + pad, top_raw + s(16))
        } else {
            (f.x, top_raw + s(4))
        };
        self.make_thumbs(buf.dc, tw, th);
        let own = self.set.wallpaper.strip_prefix("file:").map(str::to_string);
        if own.is_some() && self.own_thumb.as_ref().is_none_or(|(n, t)| Some(n) != own.as_ref() || t.w != tw) {
            let sf = Surface::new(buf.dc, tw, th);
            let name = own.unwrap_or_default();
            if let Some(i) = Image::from_file(&self.dir.join(&name)) {
                Canvas::hq(sf.dc).cover(&i, tw, th);
            }
            self.own_thumb = Some((name, sf));
        }
        for (n, i) in tiles.into_iter().enumerate() {
            let n = n as i32;
            self.wall_tile(c, buf, rect(x0 + n % cols * (tw + s(14)), top + n / cols * step, tw, th), i, k.page);
        }
        let (a, b) = if side {
            let x = x0 + 3 * (tw + s(14)) + s(4);
            (rect(x, top + th / 2 - s(41), bw[0], s(36)), rect(x, top + th / 2 + s(5), bw[1], s(36)))
        } else {
            (rect(x0, top + h, bw[0], s(36)), rect(x0 + bw[0] + s(10), top + h, bw[1], s(36)))
        };
        self.pill(c, a, "", more, Hit::Set(BUTTON, 18), false);
        self.pill(c, b, "", pick, Hit::Set(BUTTON, 19), false);
    }

    /// Every setting of one section.
    fn paint_section(&mut self, c: &Canvas, buf: &Surface, f: &mut Flow, sec: usize) {
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let area = self.content;
        let (ga, ac) = (self.grad().0, self.ac());
        let right = f.x + f.w;
        match sec {
            GENERAL => {
                self.set_pick(c, f, "Bahasa", "Bahasa halaman web ikut berubah setelah Browso dibuka ulang", &lang::LANGS.map(|l| l.0), self.set.lang, LANG);
                if crate::store::package().is_none() {
                    if self.is_default {
                        self.set_note(c, f, "Browser default", "Tautan dari aplikasi lain dibuka di Browso");
                    } else {
                        self.set_button(c, f, "Browser default", "Buka pengaturan Windows, lalu pilih Browso", "Jadikan default", 8, false);
                    }
                }
                self.group(f, "Pencarian");
                self.set_pick(c, f, "Mesin pencari", "Dipakai saat ketikan bukan alamat", &ENGINES.map(|e| e.0), self.engine_shown(), ENGINE);
                self.set_button(c, f, "Mesin pencari sendiri", "Misalnya SearXNG atau Kagi, lewat alamat pencariannya", "Tambah", 16, false);
                for (i, u) in self.set.searches.clone().iter().enumerate() {
                    if !self.want(f, &[u, "Mesin pencari sendiri"]) {
                        continue;
                    }
                    let r = self.next(c, f, s(64));
                    let r = RECT { left: f.x, right, top: r.top, bottom: r.bottom - s(8) };
                    if r.bottom > area.top && r.top < area.bottom {
                        let (h, on) = (Hit::Set(OWN_USE, i as u8), self.set.own_search() == Some(i));
                        let end = right - s(94);
                        self.card(c, &r, self.glow(h));
                        self.hits.push((r, h));
                        if on {
                            c.text("\u{E73E}", &rect(r.left + s(12), r.top, s(28), s(56)), &self.fonts.icon, ac, CENTER);
                        }
                        c.text(host_of(u).trim_start_matches("www."), &rect(r.left + s(46), r.top + s(7), end - r.left - s(46), s(22)), &self.fonts.bold, k.text, LEFT);
                        c.text(u, &rect(r.left + s(46), r.top + s(28), end - r.left - s(46), s(20)), &self.fonts.small, k.dim, LEFT);
                        self.button(c, rect(right - s(84), r.top + s(11), s(34), s(34)), "\u{E70F}", Hit::Set(OWN_EDIT, i as u8), true, Some(k.dim));
                        self.button(c, rect(right - s(46), r.top + s(11), s(34), s(34)), "\u{E74D}", Hit::Set(OWN_DROP, i as u8), true, Some(k.dim));
                    }
                }
                self.set_toggle(c, f, "Lengkapi alamat saat mengetik", "Dari bookmark dan situs yang pernah kamu buka, lalu tekan Enter", 18);
            }
            LOOK => {
                // macOS System Settings order: Appearance (Mode + Style) -> Accent color -> Wallpaper -> Window
                self.set_pick(c, f, "Mode warna", "Auto follows Windows. Choose Light, Sepia, Nordic, Dark, or Oled", &MODE_LABELS, mode_to_seg(self.set.mode), MODE);
                self.set_pick(c, f, "UI style", "Classic gradient, Minimal editorial (Notes), or Safari macOS Sequoia glass", &UI_STYLE_LABELS, self.set.ui_style.min(2) as usize, UI_STYLE);
                self.group(f, "Tema");
                self.set_themes(c, f);
                self.group(f, "Wallpaper");
                self.set_walls(c, buf, f);
                self.set_toggle(c, f, "Kawah Hidup", "Lava di wallpaper Kawah membesar saat memori naik, langitnya ikut jam", 3);
                self.group(f, "Jendela");
                let sel = SCALES.iter().position(|v| *v == self.set.scale).unwrap_or(1);
                self.set_pick(c, f, "Ukuran tampilan", "Tab, toolbar, dan menu. Halaman web tidak ikut", &["90%", "100%", "110%", "125%", "150%"], sel, SCALE);
                self.set_toggle(c, f, "Tampilan ringkas", "Bar tab dan toolbar lebih pendek, halaman lebih luas", 10);
                self.set_toggle(c, f, "Gelapkan situs", "Situs tanpa mode gelap ikut gelap selama Browso memakai warna gelap", 15);
                self.set_button(c, f, "Tombol toolbar", "Pilih tombol yang tampil, atau klik kanan di toolbar", "Atur", 11, false);
                self.set_button(c, f, "Halaman awal", "Pilih yang tampil: jam, sapaan, bookmark, dan tombol", "Atur", 12, false);
                self.set_toggle(c, f, "Bar bookmark", "Deretan bookmark di bawah kotak alamat", 1);
                if self.set.bookmark_bar {
                    self.set_toggle(c, f, "Bar bookmark hanya di tab baru", "Disembunyikan saat membuka situs", 8);
                    self.set_toggle(c, f, "Bar bookmark hanya ikon", "Logo situs tanpa nama, jadi muat lebih banyak", 11);
                }
            }
            TABS => {
                self.set_toggle(c, f, "Tab vertikal", &trf("Tab berjajar ke bawah di sisi kiri. {}", &[&keys::text(Cmd::SideTabs)]), 5);
                if self.set.side_tabs {
                    let sel = if self.set.side_shut { 0 } else if self.set.side_slim { 2 } else { 1 };
                    self.set_pick(c, f, "Panel tab vertikal", "Arahkan kursor ke tepi kiri jendela untuk membukanya", &["Buka saat disentuh", "Selalu terbuka", "Hanya ikon"], sel, SIDE);
                }
                self.set_toggle(c, f, "Pulihkan tab saat Browso dibuka", "Halaman baru dimuat ketika tabnya diklik", 2);
                self.group(f, "Tab yang tidur");
                let sel = SLEEPS.iter().position(|v| *v == self.set.sleep_secs).unwrap_or(1);
                self.set_pick(c, f, "Tidurkan tab", "Kecuali yang bersuara atau mengunduh", &["15 dtk", "30 dtk", "1 mnt", "5 mnt"], sel, SLEEP);
                let sel = DISCARDS.iter().position(|v| *v == self.set.discard_min).unwrap_or(0);
                self.set_pick(c, f, "Lepas dari memori", "Paling hemat, tapi isian formulir hilang", &["Tidak", "5 mnt", "15 mnt", "30 mnt"], sel, DISCARD);
                self.set_button(c, f, "Situs yang tidak ditidurkan", "Tetap jalan di belakang, misalnya musik atau obrolan", "Tambah", 13, false);
                for (i, d) in self.set.awake.clone().iter().enumerate() {
                    if !self.want(f, &[d, "Situs yang tidak ditidurkan"]) {
                        continue;
                    }
                    let r = self.next(c, f, s(52));
                    let r = RECT { left: f.x, right, top: r.top, bottom: r.bottom - s(8) };
                    if r.bottom > area.top && r.top < area.bottom {
                        self.card(c, &r, 0.0);
                        c.text(d, &RECT { left: r.left + s(18), right: right - s(56), ..r }, &self.fonts.ui, k.text, LEFT);
                        self.button(c, rect(right - s(46), r.top + s(5), s(34), s(34)), "\u{E74D}", Hit::Set(UNWAKE, i as u8), true, Some(k.dim));
                    }
                }
                self.set_button(c, f, "Padamkan", "Tidurkan semua tab lain sekarang, tanpa menutupnya", "Padamkan", 5, false);
                self.group(f, "Tab Bara");
                let sel = BURNS.iter().position(|v| *v == self.set.burn_min).unwrap_or(1);
                self.set_pick(c, f, "Tab Bara: waktu hangus", "Tab privat yang menutup dirinya sendiri", &["5 menit", "10 menit", "30 menit", "1 jam"], sel, BURN);
                self.set_button(c, f, "Buka Tab Bara", &trf("Riwayat dan cookie-nya ikut hangus. {}", &[&keys::text(Cmd::Burn)]), "Nyalakan", 4, false);
            }
            LOADS_SEC => {
                let to = if self.set.downloads.is_empty() { crate::media::default_dir().display().to_string() } else { self.set.downloads.clone() };
                self.set_button(c, f, "Folder unduhan", &to, "Ganti", 14, false);
                self.set_toggle(c, f, "Tanya lokasi setiap mengunduh", "Pilih folder dan nama berkas sebelum unduhan dimulai", 13);
                self.group(f, "IDM Accelerator");
                let seg_sel = DL_SEGMENTS.iter().position(|v| *v == self.set.dl_segments).unwrap_or(3);
                self.set_pick(c, f, "Parallel connections", "Byte-range workers for dl: links (more connections speed up large files)", &["1", "2", "4", "8", "16"], seg_sel, DL_SEG);
                let lim_sel = DL_SPEED_LIMITS_KBPS.iter().position(|v| *v == self.set.dl_speed_limit_kbps).unwrap_or(0);
                self.set_pick(c, f, "Global speed limit", "Cap combined IDM download throughput across all active downloads", &["Unlimited", "512 KB/s", "1 MB/s", "5 MB/s", "10 MB/s"], lim_sel, DL_LIMIT);
                self.set_toggle(c, f, "Open Downloads on dl: start", "Switch straight to browso://downloads when starting an accelerated download", 20);
                self.set_toggle(c, f, "Auto-play completed media", "Open finished video and audio downloads in Browso Media Player automatically", 21);
                self.group(f, "Media Grabber");
                self.set_toggle(c, f, "Enable Media Grabber", "Detect MP4, WebM, HLS (.m3u8 incl. AES-128), and non-DRM DASH (.mpd) streams on web pages", 19);
                self.set_note(c, f, "Quick tip", "Type dl:<url> in the address bar to start a multi-segment download immediately");
                self.set_button(c, f, "Downloads manager", "View active segments, speed meter, pause/resume, and completed files", "Open", 20, false);
            }
            TR_SEC => {
                f.also = "translate language auto-translate website subpage hindi spanish french german japanese";
                let cur_code = crate::translate::valid_target(&self.set.tr_lang);
                let cur_name = crate::translate::TARGETS.iter().find(|(code, _)| *code == cur_code).map_or(cur_code, |(_, n)| *n);
                self.set_button(c, f, "Default language", "Saved as default for every translated main page and subpage", &format!("{cur_name} ({cur_code})"), 27, false);
                self.set_toggle(c, f, "Auto-translate all websites", "Translate every website (main page & subpages) into your default language automatically; skips pages already in that language", 24);
                self.set_toggle(c, f, "Quick translate on selection", "Show a floating translate button when you highlight text on any page", 25);
                self.group(f, "Always translate these sites");
                self.set_button(c, f, "Add site", "Always translate this site and all its subpages into your default language (matches subdomains)", "Add", 28, false);
                for (i, d) in self.set.tr_sites.clone().iter().enumerate() {
                    if !self.want(f, &[d, "Always translate"]) {
                        continue;
                    }
                    let r = self.next(c, f, s(52));
                    let r = RECT { left: f.x, right, top: r.top, bottom: r.bottom - s(8) };
                    if r.bottom > area.top && r.top < area.bottom {
                        self.card(c, &r, 0.0);
                        c.text(d, &RECT { left: r.left + s(18), right: right - s(56), ..r }, &self.fonts.ui, k.text, LEFT);
                        self.button(c, rect(right - s(46), r.top + s(5), s(34), s(34)), "\u{E74D}", Hit::Set(UNTR_SITE, i as u8), true, Some(k.dim));
                    }
                }
                self.group(f, "Never translate these sites");
                self.set_button(c, f, "Exclude site", "Skip auto-translation on this site and its subdomains", "Add", 29, false);
                for (i, d) in self.set.tr_never.clone().iter().enumerate() {
                    if !self.want(f, &[d, "Never translate"]) {
                        continue;
                    }
                    let r = self.next(c, f, s(52));
                    let r = RECT { left: f.x, right, top: r.top, bottom: r.bottom - s(8) };
                    if r.bottom > area.top && r.top < area.bottom {
                        self.card(c, &r, 0.0);
                        c.text(d, &RECT { left: r.left + s(18), right: right - s(56), ..r }, &self.fonts.ui, k.text, LEFT);
                        self.button(c, rect(right - s(46), r.top + s(5), s(34), s(34)), "\u{E74D}", Hit::Set(UNTR_NEVER, i as u8), true, Some(k.dim));
                    }
                }
            }
            PLAYER_SEC => {
                f.also = "video audio hls dash m3u8 mpd stream";
                let vol_sel = PLAYER_VOLUMES.iter().position(|v| *v == self.set.player_volume).unwrap_or(3);
                self.set_pick(c, f, "Default volume", "Above 100% uses WebAudio gain boost for quiet recordings", &["25%", "50%", "75%", "100%", "150%"], vol_sel, PL_VOL);
                self.set_pick(c, f, "Default playback speed", "Can be adjusted anytime with [ and ] inside the player", &["0.75×", "1×", "1.25×", "1.5×", "2×"], (self.set.player_speed as usize).min(4), PL_SPD);
                self.set_pick(c, f, "Video fit mode", "Default aspect ratio framing when opening a video", &["Fit", "Fill", "16:9", "4:3"], (self.set.player_fit as usize).min(3), PL_FIT);
                self.set_pick(c, f, "Loop mode", "Repeat a single item or cycle through the entire queue", &["Off", "All", "One"], (self.set.player_loop as usize).min(2), PL_LOOP);
                self.set_toggle(c, f, "Autoplay on open", "Start playback automatically when launching a local file or stream URL", 22);
                self.group(f, "Grabbing & Library");
                self.set_toggle(c, f, "Enable Media Grabber", "Show the grabber icon in the address bar when playable media is detected", 19);
                let recent = self.media_lib.len();
                self.set_button(c, f, "Open Media Player", "Stream URLs, local video/audio, subtitles, EQ, and playlists (browso://player)", "Open", 21, false);
                self.set_button(c, f, "Recent media history", &format!("{recent} item(s) saved in browso://player"), "Clear", 22, false);
                self.set_button(c, f, "Reset app defaults", "Restore default IDM connections, Player playback, and EPUB typography settings", "Reset", 26, false);
            }
            EPUB_SEC => {
                f.also = "book reader serif sans mono apple books spread typography";
                self.set_pick(c, f, "Default font family", "Applied immediately to open books and newly opened EPUB files", &["Serif", "Sans", "Mono"], (self.set.epub_font as usize).min(2), EPUB_FONT);
                self.set_pick(c, f, "Default font size", "Body text size in logical pixels", &["15px", "17px", "19px", "22px", "26px"], (self.set.epub_size as usize).min(4), EPUB_SIZE);
                self.set_pick(c, f, "Paragraph spacing", "Vertical breathing room between paragraphs and headings", &["Compact", "Normal", "Relaxed"], (self.set.epub_spacing as usize).min(2), EPUB_SPACE);
                self.set_toggle(c, f, "Two-page spread", "Show side-by-side Apple Books pages on wide windows", 23);
                self.group(f, "Library");
                let books = self.epub_lib.len();
                self.set_note(c, f, "Pure-Rust Engine", &format!("{books} book(s) in library · Zero-HTML EPUB 2.0 & 3.0 with Unicode/Devanagari shaping"));
                self.set_button(c, f, "Open EPUB Reader", "Browse covers, resume reading, TOC, bookmarks, and full-text search (browso://epub)", "Open", 23, false);
            }
            NOTES_SEC => {
                f.also = "workspace database templates mermaid latex markdown";
                let nb_count = self.notes_lib.len();
                let nb_bytes: u64 = self.notes_lib.iter().map(|n| n.size_bytes).sum();
                self.set_note(c, f, "Workspace storage", &format!("{nb_count} notebook(s) · {} stored locally on this PC (zero cloud required)", dl::size(nb_bytes as f64)));
                self.set_note(c, f, "Live theme sync", "Browso Notes follows your active Color mode (Light, Sepia, Nordic, Dark, Oled) automatically");
                self.set_note(c, f, "Page templates", "Built-in templates (Meeting notes, To-do list, Journal, Project plan, Reading list, Weekly plan) + /templates and My templates");
                self.set_note(c, f, "Auto-save", "Every change flushes silently to local Browso storage; press Ctrl+S inside Notes to save immediately");
                self.group(f, "Actions");
                self.set_button(c, f, "Open Browso Notes", "Launch your native notebook shelf (browso://notes)", "Open", 24, false);
                let notes_dir = self.dir.join("notes").display().to_string();
                self.set_button(c, f, "Notebooks folder", &notes_dir, "Open folder", 25, false);
            }
            PRIVACY => {
                let n = engine::BLOCK_COUNT.get();
                self.set_toggle(c, f, "Blokir iklan dan pelacak", &trf("{} permintaan diblokir sejak Browso dibuka", &[&n]), 0);
                self.set_toggle(c, f, "Tahan video otomatis", "Video dan suara menunggu sampai kamu mengeklik halamannya", 12);
                self.set_toggle(c, f, "Notifikasi Windows", "Pesan dari situs yang kamu izinkan, unduhan selesai, dan versi baru", 17);
                self.set_button(c, f, "Riwayat", &trf("{} halaman tersimpan di komputer ini", &[&self.history.len()]), "Hapus riwayat", 0, false);
                self.set_button(c, f, "Cookie, cache, dan data situs", "Kamu akan keluar dari semua akun di Browso", "Hapus data", 1, false);
            }
            DNS_SEC => {
                if self.want(f, &DNS.map(|d| d.0)) {
                    let top = self.next(c, f, 0).top;
                    f.y = self.paint_dns(c, f.x, top, f.w);
                }
            }
            SPEED => {
                if self.want(f, &["Pemakaian memori", "Rincian"]) {
                    let y = self.next(c, f, s(124)).top;
                    let total = self.mem_total();
                    let ring = rect(f.x, y + s(4), s(92), s(92));
                    c.arc(&ring, s(9), op(k.hover), 0.0, 360.0);
                    c.arc(&ring, s(9), ga, -90.0, (360.0 * self.heat()).max(4.0));
                    c.text(&format!("{:.0}%", self.heat() * 100.0), &ring, &self.fonts.bold, k.text, CENTER);
                    let bw = c.text_width(tr("Rincian"), &self.fonts.semi) + s(64);
                    let (tx, tw) = (f.x + s(116), f.w - s(128) - bw);
                    c.text(&format!("{total} MB"), &rect(tx, y + s(6), tw, s(40)), &self.fonts.head, k.text, LEFT);
                    let asleep = self.tabs.iter().filter(|t| t.view.as_ref().is_some_and(|v| v.suspended)).count();
                    let unloaded = self.tabs.iter().filter(|t| t.page == Page::Web && t.view.is_none()).count();
                    let own = self.mem.first().map_or(0.0, |m| m.1 as f64 / 1048576.0);
                    c.text(&trf("Aplikasi Browso {} MB, sisanya mesin web", &[&format!("{own:.1}")]), &rect(tx, y + s(48), tw, s(22)), &self.fonts.ui, k.dim, LEFT);
                    c.text(&trf("{} tab tidur  ·  {} tab belum dimuat", &[&asleep, &unloaded]), &rect(tx, y + s(70), tw, s(22)), &self.fonts.ui, k.dim, LEFT);
                    self.pill(c, rect(right - bw, y + s(31), bw, s(38)), "\u{E950}", "Rincian", Hit::Set(BUTTON, 2), false);
                }
                let sel = LIMITS.iter().position(|v| *v == self.set.mem_limit).unwrap_or(2);
                self.set_pick(c, f, "Batas memori", "Lewat batas, tab lain langsung ditidurkan", &["Mati", "500 MB", "800 MB", "1.5 GB"], sel, LIMIT);
                self.set_toggle(c, f, "Kurangi penulisan ke SSD", "Cache web hanya di memori. Halaman yang pernah dibuka bisa dimuat lebih lama", 6);
                self.set_toggle(c, f, "Akselerasi hardware", "Matikan jika video buram atau tampilan situs rusak", 14);
            }
            KEYS => {
                let sub = "Klik salah satu di bawah, lalu tekan kombinasi tombol yang baru";
                if self.set.keys.is_empty() {
                    self.set_note(c, f, "Ubah pintasan", sub);
                } else {
                    self.set_button(c, f, "Ubah pintasan", sub, "Kembalikan bawaan", 17, false);
                }
                // Find in page belongs to the web engine, so it comes last and cannot be changed.
                let shown: Vec<usize> = (0..=keys::ACTS.len()).filter(|i| self.want(f, &[keys::ACTS.get(*i).map_or("Cari di halaman", |a| a.label)])).collect();
                if shown.is_empty() {
                    return;
                }
                let gap = s(10);
                let cols = if f.w >= s(620) { 2 } else { 1 };
                let cw = (f.w - (cols - 1) * gap) / cols;
                let top = self.next(c, f, (shown.len() as i32 + cols - 1) / cols * s(58) + gap).top + gap;
                for (n, i) in shown.into_iter().enumerate() {
                    let n = n as i32;
                    let r = rect(f.x + n % cols * (cw + gap), top + n / cols * s(58), cw, s(50));
                    if r.bottom < area.top || r.top > area.bottom {
                        continue;
                    }
                    let (name, names, h) = match keys::ACTS.get(i) {
                        Some(a) => (a.label, keys::names(keys::now(i)), Some(Hit::Set(KEY, i as u8))),
                        None => ("Cari di halaman", vec!["Ctrl".into(), "F".into()], None),
                    };
                    self.card(c, &r, h.map_or(0.0, |h| self.glow(h)));
                    if let Some(h) = h {
                        self.hits.push((r, h));
                    }
                    let mut kx = r.right - s(12);
                    for key in names.iter().rev() {
                        let kw = (c.text_width(key, &self.fonts.semi) + s(18)).max(s(30));
                        self.key_cap(c, rect(kx - kw, r.top + s(11), kw, s(27)), key, &self.fonts.semi);
                        kx -= kw + s(6);
                    }
                    c.text(tr(name), &RECT { left: r.left + s(18), top: r.top, right: kx, bottom: r.bottom }, &self.fonts.bold, if h.is_some() { k.text } else { k.dim }, LEFT);
                }
            }
            ACCOUNT => {
                let has_google = crate::google::config(&self.dir).is_some();
                f.also = if has_google { "Google Sync Account" } else { "Local Profile Privacy" };
                if self.want(f, &["Akun", "Masuk dengan Google", "Keluar dari akun", "Local-first profile"]) {
                    let r = self.next(c, f, s(116));
                    self.account_card(c, rect(f.x, r.top, f.w, s(104)));
                }
                if self.account.is_some() || has_google {
                    self.set_note(c, f, "Privasi akun", "Hanya nama, email, dan foto yang disimpan, di komputer ini saja");
                    self.set_toggle(c, f, "Sinkron antarperangkat (opsional)", "Menyalin bookmark, riwayat, dan pengaturan ke Google Drive milikmu", 7);
                }
                self.group(f, "Data");
                f.also = "Chrome Edge Firefox";
                self.set_button(c, f, "Impor bookmark dan riwayat", "Dari browser lain di komputer ini, atau dari berkas HTML", "Impor", 9, false);
                if !self.private {
                    self.set_button(c, f, "Impor kata sandi", "Berkas CSV hasil ekspor dari browser atau pengelola kata sandi lain", "Impor", 15, false);
                }
                self.set_button(c, f, "Ekspor bookmark", "Berkas HTML yang bisa dibuka browser lain", "Ekspor", 10, false);
                let dir = self.dir.display().to_string();
                self.set_button(c, f, "Folder data", &dir, "Buka folder", 3, false);
            }
            _ => {
                f.also = "Browso WebView2";
                let v = trf("Versi {}", &[&env!("CARGO_PKG_VERSION")]);
                if self.want(f, &[&v]) {
                    let y = self.next(c, f, s(112)).top;
                    c.logo(f.x, y + s(4), s(84));
                    c.text("Browso", &rect(f.x + s(108), y + s(2), f.w - s(108), s(40)), &self.fonts.head, k.text, LEFT);
                    c.text(&v, &rect(f.x + s(108), y + s(42), f.w - s(108), s(24)), &self.fonts.bold, ac, LEFT);
                    let e = trf("Aplikasi ditulis dengan Rust  ·  Mesin web: WebView2 {}", &[&engine::version()]);
                    c.text(&e, &rect(f.x + s(108), y + s(66), f.w - s(108), s(24)), &self.fonts.ui, k.dim, LEFT);
                }
                self.group(f, "What's inside Browso");
                self.set_note(c, f, "Browsing & Privacy", "Ad & tracker blocker, DNS-over-HTTPS (dns:), Private windows, Ephemeral tabs, TrySuspend sleeping, Reader mode & live translate");
                self.set_note(c, f, "Media Grabber & Player (browso://player)", "Grabs MP4, WebM, HLS (.m3u8 incl. AES-128), and non-DRM DASH (.mpd with fMP4 muxing). Plays or downloads in one click");
                self.set_note(c, f, "Accelerated Downloads (Ctrl+J)", "IDM-style multi-segment downloads (up to 8 parallel connections), pause/resume, speed meter & dl: address prefix");
                self.set_note(c, f, "Pure-Rust EPUB Reader (browso://epub)", "Zero-HTML EPUB 2.0 & 3.0 reader with Apple Books two-page spread, Unicode/Devanagari shaping, TOC, bookmarks & search");
                self.set_note(c, f, "Browso Notes (browso://notes)", "Local-first block & database workspace with 9 views, formulas, Mermaid, LaTeX, page templates (/templates) & .html import/export");
                self.set_note(c, f, "Extensions & Sync", "Chrome .crx and unpacked extensions, Chrome/Edge/Firefox bookmark & CSV password import, optional Google Drive sync");
                self.set_note(c, f, "Themes & UI Styles", "Auto, Light, Sepia, Nordic, Dark & Oled modes with Classic, Minimal (Notes), and Safari (macOS Sequoia) styles");
                self.group(f, "Updates & Setup");
                if crate::store::package().is_none() {
                    self.set_toggle(c, f, "Beri tahu versi baru", "Browso menanyakan rilis terbaru ke GitHub", 4);
                }
                self.set_button(c, f, "Putar ulang sambutan", "Animasi pembuka dan pilihan awal", "Putar", 6, false);
            }
        }
    }

    /// Width of the settings menu on the left. In a narrow window only its icons are left.
    fn nav_w(&self, w: i32) -> (bool, i32) {
        let wide = w >= self.s(820);
        (wide, self.s(if wide { 256 } else { 64 }))
    }

    /// Box around the search in the settings: in the menu, or above the settings when the menu is narrow.
    pub(super) fn find_rect(&self) -> RECT {
        let s = |v: i32| self.s(v);
        let w = self.content.right - self.content.left;
        let (wide, nw) = self.nav_w(w);
        if wide {
            rect(s(16), self.content.top + s(20), nw - s(32), s(38))
        } else {
            rect(nw + s(26), self.content.top + s(12), (w - nw - s(52)).max(s(120)), s(38))
        }
    }

    fn paint_settings(&mut self, buf: &Surface) {
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let area = self.content;
        let (ga, gb) = self.grad();
        let ac = self.ac();
        c.fill(&area, k.page);

        let (wide, nw) = self.nav_w(area.right);
        let side = if area.right >= s(1040) { s(60) } else { s(34) };
        let x = nw + side;
        let w = (area.right - x - side).clamp(s(200), s(860));
        let sec = self.section.min(SECTIONS.len() - 1);
        let words: Vec<String> = self.seek.to_lowercase().split_whitespace().map(str::to_string).collect();
        let finding = !words.is_empty();
        let pin = if wide { 0 } else { s(54) };
        let y0 = area.top + pin + s(26) - self.scroll;

        self.flat.set(true);
        self.last_row.set((i32::MIN, 0));
        let mut f = Flow { x, w, y: y0 + s(96), first: true, words, ..Default::default() };
        let (title, sub) = if finding {
            for (i, (name, ..)) in SECTIONS.iter().enumerate() {
                (f.place, f.sub, f.head) = (tr(name).into(), String::new(), Some(tr(name).into()));
                self.paint_section(&c, buf, &mut f, i);
            }
            if f.found == 0 {
                self.empty(&c, rect(x, f.y, w, s(160)), "\u{E721}", tr("Tidak ada pengaturan dengan kata itu"));
                f.y += s(160);
            }
            (tr("Cari pengaturan").to_string(), trf("{} pengaturan cocok", &[&f.found]))
        } else {
            self.paint_section(&c, buf, &mut f, sec);
            (tr(SECTIONS[sec].0).to_string(), tr(SECTIONS[sec].1).to_string())
        };
        self.flat.set(false);
        self.last_row.set((i32::MIN, 0));

        // title, with the Madify volcano in Classic mode or a calm editorial hairline divider in Minimal/Safari mode
        let minimal = self.minimal_ui() || self.safari_ui();
        let hill = if !minimal && w >= s(480) { s(200) } else { 0 };
        c.text(&title, &rect(x, y0, w - hill, s(40)), &self.fonts.head, k.text, LEFT);
        c.text(&sub, &rect(x, y0 + s(40), w - hill, s(24)), &self.fonts.ui, k.dim, LEFT);
        if hill > 0 {
            c.volcano(&RECT { left: x + w - hill, top: y0 + s(4), right: x + w, bottom: y0 + s(68) }, op(lerp(k.page, ga, 0.24)), op(gb));
        } else if minimal {
            c.fill(&rect(x, y0 + s(76), w, 1), k.hover);
        }
        self.scroll_max = (f.y + self.scroll + s(28) - area.bottom).max(0);

        // the menu and the search box, drawn last so that they are always on top
        if !wide {
            c.fill(&RECT { bottom: area.top + pin, ..area }, k.page);
            self.hits.iter_mut().for_each(|(r, _)| r.top = r.top.max(area.top + pin));
        }
        c.fill(&RECT { right: nw, ..area }, if minimal { k.bar } else { k.page });
        c.fill(&RECT { left: nw - 1, right: nw, ..area }, k.hover);
        // In short windows the spacing tightens so that every entry stays visible.
        let top = area.top + if wide { s(64) } else { s(16) };
        let groups = SECTIONS.iter().filter(|x| !x.3.is_empty()).count() as i32;
        let full = area.bottom - top - s(12);
        let head = if wide && full >= groups * s(30) + SECTIONS.len() as i32 * s(28) { s(30) } else { 0 };
        let step = ((full - groups * head) / SECTIONS.len() as i32).clamp(s(20), s(42));
        let mut y = top;
        for (i, (name, _, g, group)) in SECTIONS.iter().enumerate() {
            if !group.is_empty() && head > 0 {
                c.text(tr(group), &rect(s(28), y, nw - s(40), head), &self.fonts.small, k.dim, LEFT);
                y += head;
            }
            let hit = Hit::Nav(i);
            let edge = if wide { s(16) } else { s(9) };
            let r = rect(edge, y, nw - 2 * edge, step - s(3).min(step / 8));
            y += step;
            let v = self.glow(hit);
            let on = i == sec && !finding;
            if minimal {
                if on {
                    c.round(&r, s(6), op(k.hover));
                } else if v > 0.0 {
                    c.round(&r, s(6), ((v * 180.0) as u32) << 24 | k.hover & 0xffffff);
                }
            } else if on {
                c.round2(&r, s(10), 0x59 << 24 | ga & 0xffffff, 0x2b << 24 | gb & 0xffffff);
            } else if v > 0.0 {
                c.round(&r, s(10), ((v * 255.0) as u32) << 24 | k.field);
            }
            let fg = if on { k.text } else { lerp(k.dim, k.text, v.max(0.5)) };
            if self.safari_ui() {
                let bsz = (r.bottom - r.top - s(8)).clamp(s(18), s(24));
                let badge = rect(r.left + s(10), (r.top + r.bottom - bsz) / 2, bsz, bsz);
                let tint = if on { ac } else { lerp(k.hover, k.dim, 0.25) };
                c.round(&badge, s(6), op(tint));
                c.text(g, &badge, &self.fonts.icon, if on { 0xffffff } else { k.text }, CENTER);
            } else {
                let icon_fg = if minimal {
                    if on { k.text } else { lerp(k.dim, k.text, v) }
                } else if on {
                    ac
                } else {
                    lerp(k.dim, k.text, v)
                };
                c.text(g, &rect(r.left + s(12), r.top, s(22), r.bottom - r.top), &self.fonts.icon, icon_fg, CENTER);
            }
            if wide {
                c.text(tr(name), &rect(r.left + s(46), r.top, r.right - r.left - s(54), r.bottom - r.top), if minimal && !on { &self.fonts.ui } else { &self.fonts.bold }, fg, LEFT);
            }
            self.hits.push((r, hit));
        }
        self.paint_seek_box(&c, self.find_rect(), "Cari pengaturan");
    }

    /// Header ribbon: gradient + volcano in Classic mode, or calm flat editorial header + hairline in Minimal/Safari mode.
    pub(super) fn hero(&self, c: &Canvas, r: RECT, title: &str, sub: &str, taken: i32) {
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        if self.minimal_ui() || self.safari_ui() {
            c.fill(&rect(r.left, r.bottom - 1, r.right - r.left, 1), k.hover);
            let w = (r.right - r.left - s(20) - taken).max(s(80));
            c.text(title, &rect(r.left + s(4), r.top + s(12), w, s(38)), &self.fonts.head, k.text, LEFT);
            c.text(sub, &rect(r.left + s(4), r.top + s(50), w, s(22)), &self.fonts.ui, k.dim, LEFT);
            return;
        }
        let (a, b) = self.grad();
        let (a, b) = (a & 0xffffff, b & 0xffffff);
        // Darker behind the title, so that white stays readable in every theme.
        let (d0, d1) = (op(lerp(a, 0, 0.22)), op(lerp(a, 0, 0.18)));
        c.ribbon(&r, s(16), &[(d0, 0.0), (d0, 0.12), (d1, 0.26), (op(lerp(a, b, 0.28)), 0.62), (op(b), 1.0)]);
        let mut right = r.right - s(20) - taken;
        if right - r.left >= s(560) {
            c.volcano(&RECT { left: right - s(240), top: r.top + s(10), right, bottom: r.bottom }, 0xd11d1020, op(b));
            right -= s(240);
        }
        let w = right - r.left - s(36);
        c.text(title, &rect(r.left + s(24), r.top + s(13), w, s(38)), &self.fonts.head, 0xffffff, LEFT);
        c.text(sub, &rect(r.left + s(24), r.top + s(50), w, s(22)), &self.fonts.bold, 0xffffff, LEFT);
    }

    /// One key of a shortcut, drawn as a key cap.
    fn key_cap(&self, c: &Canvas, r: RECT, name: &str, font: &Font) {
        let (k, s) = (self.col(), |v: i32| self.s(v));
        c.round(&RECT { bottom: r.bottom + s(2), ..r }, s(7), op(lerp(k.hover, self.ac(), 0.35)));
        c.round(&r, s(7), op(k.hover));
        c.text(name, &r, font, k.text, CENTER);
    }

    /// Card for a list that is still empty.
    pub(super) fn empty(&self, c: &Canvas, r: RECT, glyph: &str, text: &str) {
        let s = |v: i32| self.s(v);
        self.card(c, &r, 0.0);
        self.chip(c, (r.left + r.right) / 2 - s(26), r.top + s(56), s(52), glyph);
        c.text(text, &rect(r.left + s(16), r.top + s(94), r.right - r.left - s(32), s(32)), &self.fonts.bold, self.col().dim, CENTER);
    }

    /// Thumbnails of every built-in wallpaper and procedural theme, rebuilt when their size changes.
    pub(super) fn make_thumbs(&mut self, dc: HDC, w: i32, h: i32) {
        if self.thumbs.first().is_none_or(|t| t.w != w || t.h != h) {
            let mut list: Vec<Surface> = BUILTIN_WALLS
                .iter()
                .map(|(_, _, bytes)| {
                    let sf = Surface::new(dc, w, h);
                    if let Some(img) = Image::from_bytes(bytes) {
                        Canvas::hq(sf.dc).cover(&img, w, h);
                    }
                    sf
                })
                .collect();
            list.extend(
                (0..scene::NAMES.len())
                    .map(|i| Surface::from_pixels(dc, &scene::render(i, 0.5, 3, w as usize, h as usize), w, h)),
            );
            self.thumbs = list;
        }
    }

    /// One wallpaper tile; the index after the last theme means the user's own image. `bg` = the color behind it.
    pub(super) fn wall_tile(&mut self, c: &Canvas, buf: &Surface, r: RECT, i: usize, bg: u32) {
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let (ga, gb) = self.grad();
        let ac = self.ac();
        let hit = Hit::Set(WALL, i as u8);
        let (last, plain) = (i == OWN_TILE, i == PLAIN_TILE);
        let own = self.set.wallpaper.starts_with("file:");
        let on = if last {
            own
        } else if plain {
            self.plain_wall()
        } else if i < BUILTIN_N {
            self.set.wallpaper == format!("wall:{}", BUILTIN_WALLS[i].0)
        } else {
            self.set.wallpaper == format!("tema:{}", i - BUILTIN_N)
        };
        let g = self.glow(hit);
        if plain {
            c.fill(&r, k.page);
        } else if last && !own {
            c.fill(&r, k.page);
            c.text("\u{E710}", &r, &self.fonts.big, lerp(k.dim, ac, g), CENTER);
        } else if last {
            if let Some((_, t)) = &self.own_thumb {
                t.place(buf, r.left, r.top);
            }
        } else {
            self.thumbs[i].place(buf, r.left, r.top);
        }
        c.corners(&r, s(14), op(bg));
        if plain || last && !own {
            // These two have the color of the page, so an outline shows where they are.
            c.ring(&r, s(14), 1, op(k.hover), op(k.hover));
        }
        if on {
            c.ring(&inset(&r, -s(3)), s(17), s(3), ga, gb);
            let b = rect(r.right - s(32), r.top + s(8), s(24), s(24));
            c.round2(&b, s(12), ga, gb);
            c.text("\u{E73E}", &b, &self.fonts.tiny, 0xffffff, CENTER);
        } else if g > 0.0 {
            let a = ((g * 255.0) as u32) << 24;
            c.ring(&inset(&r, -s(2)), s(16), s(2), a | ga & 0xffffff, a | gb & 0xffffff);
        }
        let name = if last {
            "Gambar sendiri"
        } else if plain {
            "Polos"
        } else if i < BUILTIN_N {
            BUILTIN_WALLS[i].1
        } else {
            scene::NAMES[i - BUILTIN_N]
        };
        c.text(tr(name), &rect(r.left + s(4), r.bottom + s(5), r.right - r.left - s(8), s(24)), &self.fonts.semi, if on { k.text } else { lerp(k.dim, k.text, g) }, LEFT);
        self.hits.push((RECT { bottom: r.bottom + s(28), ..r }, hit));
    }

    pub(super) fn accent_row(&mut self, c: &Canvas, r: RECT) {
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let left = r.right - s(14) - THEMES.len() as i32 * s(37);
        self.row_card(c, r, "Tema", THEMES[self.set.accent.min(THEMES.len() - 1)].0, left, 0.0);
        for (i, a) in THEMES.iter().enumerate() {
            let hit = Hit::Set(ACCENT, i as u8);
            let d = rect(left + i as i32 * s(37) + s(5), r.top + s(20), s(28), s(28));
            let g = self.glow(hit);
            if self.set.accent == i {
                c.ring(&inset(&d, -s(4)), s(18), s(2), op(a.1), op(a.2));
            }
            let p = inset(&d, s(2) - (g * s(2) as f32) as i32);
            c.round2(&p, (p.right - p.left) / 2, op(a.1), op(a.2));
            if self.set.accent == i {
                c.text("\u{E73E}", &d, &self.fonts.icon, 0xffffff, CENTER);
            }
            self.hits.push((d, hit));
        }
    }

    // ---- DNS ----

    /// The chosen DoH address; empty means the system default.
    pub(super) fn dns_url(&self) -> String {
        match self.set.dns {
            0 => String::new(),
            i if i < DNS.len() - 1 => DNS[i].2.into(),
            _ => self.set.dns_own.clone(),
        }
    }

    fn pick_dns(&mut self, i: usize) {
        let own = DNS.len() - 1;
        if i >= own && (self.set.dns_own.is_empty() || self.set.dns == own) {
            // The address is typed into the address box, the only permanent input box in Madify.
            self.set_edit("dns:https://");
            self.typed = true;
            unsafe {
                let _ = SetFocus(Some(self.edit));
                SendMessageW(self.edit, 0x00B1, Some(WPARAM(99)), Some(LPARAM(99))); // EM_SETSEL: cursor at the end
            }
            return;
        }
        self.set.dns = i.min(own);
    }

    /// Handle "dns:https://…" typed by the user. True when it really was a DNS command.
    pub(super) fn typed_dns(&mut self, t: &str) -> bool {
        let Some(v) = t.trim().strip_prefix("dns:") else { return false };
        match store::doh_url(v) {
            Some(u) => {
                self.set.dns_own = u;
                self.set.dns = DNS.len() - 1;
                self.save_settings();
            }
            None => self.modals.push(Modal::Msg(tr("Alamat DNS harus berupa server DoH, contohnya dns:https://dns.google/dns-query").into())),
        }
        self.typed = false;
        self.shown_url.1 = "\0".into();
        self.section = DNS_SEC;
        self.open_page(Page::Settings);
        true
    }

    fn paint_dns(&mut self, c: &Canvas, x: i32, mut y: i32, w: i32) -> i32 {
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let gap = s(12);
        let (ga, gb) = self.grad();
        let cols = if w >= s(640) { 4 } else { 2 };
        let tw = (w - (cols - 1) * gap) / cols;
        for (i, d) in DNS.iter().enumerate() {
            let r = rect(x + (i as i32 % cols) * (tw + gap), y + (i as i32 / cols) * (s(100) + gap), tw, s(100));
            let hit = Hit::Set(DNSKEY, i as u8);
            let on = self.set.dns == i;
            let g = self.glow(hit);
            if on {
                c.round2(&inset(&r, -s(2)), s(18), ga, gb);
                c.round(&r, s(16), op(lerp(k.field, k.hover, g * 0.35)));
            } else {
                self.card(c, &r, g);
            }
            let glyph = match i { 0 => "\u{E7F8}", 3 => "\u{EA18}", 4 => "\u{E733}", 6 => "\u{E716}", 7 => "\u{E70F}", _ => "\u{E774}" };
            self.chip(c, r.left + s(14), r.top + s(30), s(34), glyph);
            if on {
                c.text("\u{E73E}", &rect(r.right - s(38), r.top + s(16), s(28), s(28)), &self.fonts.icon, self.ac(), CENTER);
            }
            let sub = if i + 1 < DNS.len() { tr(d.1) } else if self.set.dns_own.is_empty() { tr("Server DoH pilihanmu") } else { host_of(&self.set.dns_own) };
            c.text(tr(d.0), &rect(r.left + s(16), r.top + s(50), tw - s(28), s(24)), &self.fonts.bold, k.text, LEFT);
            c.text(sub, &rect(r.left + s(16), r.top + s(72), tw - s(28), s(20)), &self.fonts.small, k.dim, LEFT);
            self.hits.push((r, hit));
        }
        y += (DNS.len() as i32 + cols - 1) / cols * (s(100) + gap);
        let r = rect(x - s(18), y, w + s(36), s(68));
        if self.env.is_some() && engine::dns_active() != self.dns_url() {
            self.button_row(c, r, "Terapkan sekarang", "Semua halaman yang terbuka akan dimuat ulang", "Terapkan", 7, true);
        } else {
            let safe = if self.set.dns == 0 { "DNS Windows kamu tidak diubah" } else { "Terenkripsi, dan hanya berlaku di Browso" };
            let t = if self.set.dns == 0 { "DNS bawaan sistem dipakai" } else { "DNS pilihanmu dipakai" };
            self.row_card(c, r, t, safe, r.right - s(18), 0.0);
        }
        y + s(68) + s(10)
    }

    // ---- error page ----

    fn paint_error(&mut self, c: &Canvas, title: &str, sub: &str) {
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let a = self.content;
        c.fill(&a, k.page);
        let w = s(620).min(a.right - s(40));
        let x = (a.right - w) / 2;
        let y = ((a.top + a.bottom) / 2 - s(170)).max(a.top + s(16));
        self.card(c, &rect(x, y, w, s(320)), 0.0);
        let (ga, gb) = self.grad();
        c.round2(&rect(a.right / 2 - s(40), y + s(30), s(80), s(80)), s(26), 0x38 << 24 | ga & 0xffffff, 0x38 << 24 | gb & 0xffffff);
        c.logo(a.right / 2 - s(24), y + s(46), s(48));
        c.text(tr(title), &rect(x + s(16), y + s(126), w - s(32), s(40)), &self.fonts.head, k.text, CENTER);
        let host = host_of(&self.tabs[self.active].url).to_string();
        c.text(&host, &rect(x + s(16), y + s(166), w - s(32), s(24)), &self.fonts.semi, self.ac(), CENTER);
        c.text(tr(sub), &rect(x + s(16), y + s(192), w - s(32), s(24)), &self.fonts.ui, k.dim, CENTER);
        let bw = c.text_width(tr("Coba lagi"), &self.fonts.semi) + s(70);
        let dw = c.text_width(tr("Pilih DNS"), &self.fonts.semi) + s(70);
        let l = a.right / 2 - (bw + dw + s(10)) / 2;
        self.pill(c, rect(l, y + s(242), bw, s(42)), "\u{E72C}", "Coba lagi", Hit::Reload, true);
        self.pill(c, rect(l + bw + s(10), y + s(242), dw, s(42)), "\u{E774}", "Pilih DNS", Hit::PickDns, false);
    }

    pub(super) fn mode_row(&mut self, c: &Canvas, r: RECT) {
        self.pick_row(c, r, "Mode warna", "Auto follows Windows. Choose Light, Sepia, Nordic, Dark, or Oled", &MODE_LABELS, mode_to_seg(self.set.mode), MODE);
    }

    pub(super) fn limit_row(&mut self, c: &Canvas, r: RECT) {
        let sel = LIMITS.iter().position(|v| *v == self.set.mem_limit).unwrap_or(2);
        self.pick_row(c, r, "Batas memori", "Lewat batas, tab lain langsung ditidurkan", &["Mati", "500 MB", "800 MB", "1.5 GB"], sel, LIMIT);
    }

    /// A row with a segmented choice on the right.
    #[allow(clippy::too_many_arguments)]
    /// The built-in search engine to mark as chosen; past the end when the user's own is in use.
    pub(super) fn engine_shown(&self) -> usize {
        if self.set.own_search().is_some() { ENGINES.len() } else { self.set.engine }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick_row(&mut self, c: &Canvas, r: RECT, title: &str, sub: &str, labels: &[&str], sel: usize, key: u8) {
        let right = r.right - self.s(18);
        let l = self.probe(c, right, labels);
        self.row_card(c, r, title, sub, l, 0.0);
        self.segments(c, right, (r.top + r.bottom) / 2, labels, sel, key);
    }

    /// Left edge of a segmented choice, without drawing it.
    pub(super) fn probe(&self, c: &Canvas, right: i32, labels: &[&str]) -> i32 {
        right - self.s(8) - labels.iter().map(|l| c.text_width(tr(l), &self.fonts.semi) + self.s(26)).sum::<i32>()
    }

    pub(super) fn toggle_row(&mut self, c: &Canvas, r: RECT, title: &str, sub: &str, i: usize) {
        let hit = Hit::Set(TOGGLE, i as u8);
        let right = r.right - self.s(18);
        self.row_card(c, r, title, sub, right - self.s(50), self.glow(hit));
        self.toggle(c, right, (r.top + r.bottom) / 2, i);
        self.hits.push((r, hit));
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn button_row(&mut self, c: &Canvas, r: RECT, title: &str, sub: &str, label: &str, id: u8, main: bool) {
        let bw = c.text_width(tr(label), &self.fonts.semi) + self.s(40);
        let right = r.right - self.s(18);
        self.row_card(c, r, title, sub, right - bw, 0.0);
        let cy = (r.top + r.bottom) / 2;
        self.pill(c, rect(right - bw, cy - self.s(18), bw, self.s(36)), "", label, Hit::Set(BUTTON, id), main);
    }

    fn toggle_drive(&mut self) {
        self.set.drive_sync = !self.set.drive_sync;
        if !self.set.drive_sync {
            self.forget_sync(); // the Drive permission is removed from this computer too
        } else if self.refresh.is_some() {
            self.start_sync();
        } else {
            let m = if self.account.is_some() { "Keluar dari akun lalu masuk lagi, supaya Google menanyakan izin Drive." } else { "Sinkron mulai setelah kamu masuk dengan Google." };
            self.modals.push(Modal::Msg(tr(m).into()));
        }
    }

    pub(super) fn set_option(&mut self, key: u8, v: u8) {
        let i = v as usize;
        match key {
            WALL if i < BUILTIN_N => self.handle(Ev::Wallpaper(format!("wall:{}", BUILTIN_WALLS[i].0))),
            WALL if i < OWN_TILE => self.handle(Ev::Wallpaper(format!("tema:{}", i - BUILTIN_N))),
            WALL if i == PLAIN_TILE => self.handle(Ev::Wallpaper(PLAIN.into())),
            WALL => self.modals.push(Modal::PickImage),
            ACCENT => {
                self.set.accent = i.min(THEMES.len() - 1);
                self.apply_mode();
            }
            UNWAKE if i < self.set.awake.len() => {
                self.set.awake.remove(i);
            }
            UNWAKE => {}
            DNSKEY => self.pick_dns(i),
            MODE => {
                self.set.mode = MODE_ORDER.get(i).copied().unwrap_or(0);
                self.apply_mode();
            }
            UI_STYLE => {
                self.set.ui_style = (i as u8).min(2);
                self.sync();
            }
            DL_SEG => self.set.dl_segments = DL_SEGMENTS[i.min(DL_SEGMENTS.len() - 1)],
            DL_LIMIT => {
                self.set.dl_speed_limit_kbps = DL_SPEED_LIMITS_KBPS[i.min(DL_SPEED_LIMITS_KBPS.len() - 1)];
                crate::idm::set_speed_limit_kbps(self.set.dl_speed_limit_kbps);
            }
            PL_VOL => self.set.player_volume = PLAYER_VOLUMES[i.min(PLAYER_VOLUMES.len() - 1)],
            PL_SPD => self.set.player_speed = (i as u8).min(4),
            PL_FIT => self.set.player_fit = (i as u8).min(3),
            PL_LOOP => self.set.player_loop = (i as u8).min(2),
            EPUB_FONT => {
                self.set.epub_font = (i as u8).min(2);
                if let Some(r) = self.epub_reader.as_mut() {
                    r.font_idx = self.set.epub_font as usize;
                    r.cache_key.0 = usize::MAX;
                }
            }
            EPUB_SIZE => {
                self.set.epub_size = (i as u8).min(EPUB_SIZES.len() as u8 - 1);
                if let Some(r) = self.epub_reader.as_mut() {
                    r.font_px = EPUB_SIZES[self.set.epub_size as usize];
                    r.cache_key.0 = usize::MAX;
                }
            }
            EPUB_SPACE => {
                self.set.epub_spacing = (i as u8).min(2);
                if let Some(r) = self.epub_reader.as_mut() {
                    r.spacing = self.set.epub_spacing;
                    r.cache_key.0 = usize::MAX;
                }
            }
            UNTR_SITE if i < self.set.tr_sites.len() => {
                self.set.tr_sites.remove(i);
            }
            UNTR_SITE => {}
            UNTR_NEVER if i < self.set.tr_never.len() => {
                self.set.tr_never.remove(i);
            }
            UNTR_NEVER => {}
            SCALE => {
                self.set.scale = SCALES[i.min(4)];
                self.rescale();
            }
            SLEEP => self.set.sleep_secs = SLEEPS[i.min(3)],
            DISCARD => self.set.discard_min = DISCARDS[i.min(3)],
            SIDE => {
                (self.set.side_shut, self.set.side_slim) = (i == 0, i == 2);
                self.side_show(false);
            }
            LIMIT => self.set.mem_limit = LIMITS[i.min(3)],
            BURN => self.set.burn_min = BURNS[i.min(3)],
            LANG => {
                self.set.lang = i.min(lang::LANGS.len() - 1);
                lang::set(self.set.lang);
                self.turn_around();
            }
            ENGINE => {
                self.set.engine = i.min(ENGINES.len() - 1);
                self.set.search_own.clear();
            }
            OWN_USE => {
                if let Some(u) = self.set.searches.get(i) {
                    self.set.search_own = u.clone();
                }
            }
            OWN_EDIT => self.handle(Ev::SearchEdit(i)),
            OWN_DROP if i < self.set.searches.len() => {
                if self.set.searches.remove(i) == self.set.search_own {
                    self.set.search_own.clear();
                }
            }
            OWN_DROP => {}
            KEY => self.open_keys(i.min(keys::ACTS.len() - 1)),
            TOGGLE => match i {
                0 => {
                    self.set.adblock = !self.set.adblock;
                    self.switch_blocker();
                }
                1 => self.set.bookmark_bar = !self.set.bookmark_bar,
                2 => self.set.restore = !self.set.restore,
                3 => self.set.live_wall = !self.set.live_wall,
                5 => self.side_turn(),
                8 => self.set.bar_home = !self.set.bar_home,
                9 => self.set.side_slim = !self.set.side_slim,
                10 => self.set.compact = !self.set.compact,
                11 => self.set.mark_icons = !self.set.mark_icons,
                12 => {
                    self.set.no_autoplay = !self.set.no_autoplay;
                    self.sync_still();
                }
                7 => self.toggle_drive(),
                6 => {
                    self.set.ram_cache = !self.set.ram_cache;
                    self.ask_engine();
                }
                13 => {
                    self.set.ask_dl = !self.set.ask_dl;
                    engine::ASK.set(self.set.ask_dl);
                }
                14 => {
                    self.set.no_gpu = !self.set.no_gpu;
                    self.ask_engine();
                }
                15 => {
                    self.set.web_dark = !self.set.web_dark;
                    self.apply_mode();
                }
                16 => self.set.plain_icons = !self.set.plain_icons,
                17 => self.set.no_notes = !self.set.no_notes,
                18 => self.set.no_complete = !self.set.no_complete,
                19 => {
                    self.set.media_grab = !self.set.media_grab;
                    if !self.set.media_grab {
                        for t in &mut self.tabs {
                            t.media.clear();
                        }
                    }
                }
                20 => self.set.dl_show_page = !self.set.dl_show_page,
                21 => self.set.dl_auto_play = !self.set.dl_auto_play,
                22 => self.set.player_autoplay = !self.set.player_autoplay,
                23 => {
                    self.set.epub_spread = !self.set.epub_spread;
                    if let Some(r) = self.epub_reader.as_mut() {
                        r.spread = self.set.epub_spread;
                        r.cache_key.0 = usize::MAX;
                    }
                }
                24 => {
                    self.set.tr_auto = !self.set.tr_auto;
                    self.sync_translate_cfg();
                }
                25 => {
                    self.set.tr_quick = !self.set.tr_quick;
                    self.sync_translate_cfg();
                }
                _ => self.set.updates = !self.set.updates,
            },
            _ => match i {
                0 => self.modals.push(Modal::ConfirmClearHistory),
                1 => self.modals.push(Modal::ConfirmClearData),
                2 => self.open_page(Page::Memory),
                3 => {
                    let _ = std::process::Command::new("explorer.exe").arg(&self.dir).spawn();
                }
                4 => self.command(Cmd::Burn),
                6 => self.intro_start(),
                7 => self.restart_engine(),
                8 => {
                    if let Err(e) = crate::shell::ask_default() {
                        self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Pengaturan Windows tidak bisa dibuka."))));
                    }
                }
                9 => self.modals.push(Modal::ImportMenu),
                15 => self.modals.push(Modal::ImportPass),
                11 => self.modals.push(Modal::ToolMenu),
                12 => self.modals.push(Modal::HomeMenu),
                13 => self.open_name(AWAKE_NEW, ""),
                16 => {
                    self.search_for = None;
                    self.open_name(SEARCH_NEW, "");
                }
                14 => self.modals.push(Modal::DownloadDir),
                10 => self.modals.push(Modal::ExportMarks),
                18 => self.walls_all = !self.walls_all,
                19 => self.modals.push(Modal::PickImage),
                17 => {
                    self.set.keys.clear();
                    keys::set(&[]);
                    self.save_settings();
                }
                20 => self.open_page(Page::Downloads),
                21 => self.open_page(Page::Player),
                22 => {
                    self.media_lib.clear();
                    self.save_media_lib();
                }
                23 => self.open_page(Page::Epub),
                24 => self.open_page(Page::Notes),
                25 => {
                    let dir = self.dir.join("notes");
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
                }
                26 => {
                    self.set.dl_segments = 8;
                    self.set.dl_speed_limit_kbps = 0;
                    crate::idm::set_speed_limit_kbps(0);
                    self.set.media_grab = true;
                    self.set.dl_show_page = true;
                    self.set.dl_auto_play = false;
                    self.set.player_volume = 100;
                    self.set.player_speed = 1;
                    self.set.player_fit = 0;
                    self.set.player_loop = 0;
                    self.set.player_autoplay = true;
                    self.set.epub_font = 0;
                    self.set.epub_size = 2;
                    self.set.epub_spacing = 1;
                    self.set.epub_spread = true;
                    if let Some(r) = self.epub_reader.as_mut() {
                        r.font_idx = 0;
                        r.font_px = EPUB_SIZES[2];
                        r.spacing = 1;
                        r.spread = true;
                        r.cache_key.0 = usize::MAX;
                    }
                    self.save_settings();
                }
                27 => self.modals.push(Modal::TranslateLangs),
                28 => self.open_name(TR_SITE_NEW, ""),
                29 => self.open_name(TR_NEVER_NEW, ""),
                _ => self.handle(Ev::Douse),
            },
        }
        if key != BUTTON {
            self.save_settings();
        }
    }

    /// Offer to restart the engine when it still runs with the old settings.
    fn ask_engine(&mut self) {
        if self.env.is_some() && self.engine_differs() {
            self.modals.push(Modal::AskEngineRestart);
        }
    }

    // ---- history, bookmarks, memory ----

    fn paint_list(&mut self, buf: &Surface) {
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let area = self.content;
        let (ga, gb) = self.grad();
        c.fill(&area, k.page);
        let page = self.tabs[self.active].page;
        let w = s(860).min(area.right - s(40));
        let x = (area.right - w) / 2;
        let rh = s(64);
        let marks = if page == Page::Bookmarks { self.mark_rows() } else { Vec::new() };
        let n = if page == Page::Bookmarks { marks.len() } else { self.row_count() };
        let finding = page == Page::Bookmarks && !self.seek.trim().is_empty();
        let pin = if self.seek_shown() { s(48) } else { 0 };
        let from = self.hits.len();
        self.scroll_max = (pin + s(130) + n as i32 * rh + s(20) - (area.bottom - area.top)).max(0);
        let y0 = area.top + pin + s(20) - self.scroll;
        let hero = rect(x, y0, w, s(88));
        let (glyph, sub) = match page {
            Page::Bookmarks if finding => ("\u{E721}", trf("{} bookmark cocok", &[&n])),
            Page::History => ("\u{E81C}", trf("{} kunjungan tersimpan di komputer ini", &[&n])),
            Page::Bookmarks if self.open_dir().is_empty() => ("\u{E735}", trf("{} situs tersimpan", &[&self.marks.len()])),
            Page::Bookmarks => ("\u{E8B7}", trf("{} situs tersimpan", &[&(n - 1)])),
            _ => ("\u{E950}", trf("Total {} MB  ·  diperbarui otomatis", &[&self.mem_total()])),
        };
        let head = match page {
            Page::Bookmarks if !finding && !self.open_dir().is_empty() => self.open_dir().to_string(),
            _ => tr(page.info().map_or("", |p| p.2)).to_string(),
        };
        let button = match page {
            Page::History if n > 0 => tr("Hapus semua"),
            Page::Bookmarks => tr("Tambah"),
            _ => "",
        };
        let bw = if button.is_empty() { 0 } else { c.text_width(button, &self.fonts.semi) + s(62) };
        self.hero(&c, hero, &head, &sub, bw);
        if page == Page::History && n > 0 {
            self.pill(&c, rect(hero.right - s(20) - bw, y0 + s(25), bw, s(38)), "\u{E74D}", "Hapus semua", Hit::ClearHistory, false);
        } else if page == Page::Bookmarks {
            self.pill(&c, rect(hero.right - s(20) - bw, y0 + s(25), bw, s(38)), "\u{E710}", "Tambah", Hit::AddMark, false);
        }
        let y1 = y0 + s(100);
        if n == 0 {
            let m = if page == Page::History { tr("Belum ada riwayat") } else if finding { tr("Tidak ada bookmark dengan judul atau alamat itu") } else { tr("Belum ada bookmark. Klik bintang di kotak alamat untuk menambah.") };
            self.empty(&c, rect(x, y1, w, s(160)), glyph, m);
        }
        let first = ((area.top - y1) / rh).max(0) as usize;
        for i in first..n {
            let y = y1 + i as i32 * rh;
            if y > area.bottom {
                break;
            }
            let (title, sub, right, del) = self.row(i, &marks);
            let r = rect(x, y, w, rh - s(8));
            let g = self.glow(Hit::Row(i)).max(self.glow(Hit::RowDel(i)));
            self.card(&c, &r, if page == Page::Memory { 0.0 } else { g });
            if page != Page::Memory {
                self.hits.push((r, Hit::Row(i)));
            }
            let cy = (r.top + r.bottom) / 2;
            let mut end = r.right - s(16);
            let mut l = x + s(18);
            if page == Page::Memory {
                self.chip(&c, l, cy, s(34), if i == 0 { "\u{ECAD}" } else { "\u{E950}" });
                l += s(48);
                let max = self.mem.iter().map(|m| m.1).max().unwrap_or(1).max(1);
                let full = s(240).min(w / 3);
                let bar = rect(end - s(84) - full, cy - s(4), full, s(8));
                c.round(&bar, s(4), op(k.hover));
                let bw = (full as u64 * self.mem[i].1 / max) as i32;
                c.round2(&rect(bar.left, bar.top, bw.max(s(8)), s(8)), s(4), ga, gb);
                c.text(&right, &rect(end - s(78), r.top, s(78), r.bottom - r.top), &self.fonts.semi, k.text, RIGHT);
                end = bar.left - s(12);
            } else {
                match marks.get(i) {
                    Some(e) => self.mark_badge(&c, *e, l, cy - s(13), s(26)),
                    None => self.badge(&c, &sub, &title, l, cy - s(13), s(26), self.logo(host_of(&sub)).as_ref()),
                }
                l += s(42);
                if del {
                    let d = rect(end - s(32), cy - s(16), s(32), s(32));
                    let v = self.glow(Hit::RowDel(i));
                    if v > 0.0 {
                        c.round(&d, s(10), ((v * 255.0) as u32) << 24 | 0xe0263c);
                    }
                    if g > 0.0 {
                        c.text("\u{E74D}", &d, &self.fonts.icon, lerp(k.dim, 0xffffff, v), CENTER);
                    }
                    self.hits.push((d, Hit::RowDel(i)));
                    end -= s(42);
                }
                if !right.is_empty() {
                    let tw = c.text_width(&right, &self.fonts.small) + s(4);
                    c.text(&right, &rect(end - tw, r.top, tw, r.bottom - r.top), &self.fonts.small, k.dim, RIGHT);
                    end -= tw + s(12);
                }
            }
            let title = if title.is_empty() { &sub } else { &title };
            if sub.is_empty() {
                c.text(title, &RECT { left: l, top: r.top, right: end, bottom: r.bottom }, &self.fonts.bold, k.text, LEFT);
            } else {
                c.text(title, &RECT { left: l, top: cy - s(21), right: end, bottom: cy + s(1) }, &self.fonts.bold, k.text, LEFT);
                c.text(&sub, &RECT { left: l, top: cy, right: end, bottom: cy + s(20) }, &self.fonts.small, k.dim, LEFT);
            }
        }
        if pin > 0 {
            self.paint_seek(&c, from);
        }
    }

    pub fn paint_suggest(&self, dc: HDC) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.popup, &mut r) };
        let buf = Surface::new(dc, r.right, r.bottom);
        let k = self.col();
        let c = Canvas::new(&buf);
        c.fill(&r, k.field);
        let h = self.s(40);
        for (i, b) in self.sugg.iter().enumerate() {
            let y = i as i32 * h;
            if i as i32 == self.sugg_sel {
                c.round(&rect(self.s(4), y + self.s(2), r.right - self.s(8), h - self.s(4)), self.s(8), op(k.hover));
            }
            self.badge(&c, &b.url, &b.title, self.s(12), y + self.s(12), self.s(16), self.logo(host_of(&b.url)).as_ref());
            let x = self.s(38);
            let w = r.right - x - self.s(10);
            c.text(&b.title, &rect(x, y + self.s(3), w, self.s(18)), &self.fonts.ui, k.text, LEFT);
            c.text(&b.url, &rect(x, y + self.s(20), w, self.s(16)), &self.fonts.small, k.dim, LEFT);
        }
        buf.copy_to(dc, 0, 0);
    }

    // ---- menus and dialogs ----

    /// Turn menu and dialog requests into our own windows; the rest goes back to the queue.
    pub(super) fn flush_modals(&mut self) {
        for m in std::mem::take(&mut self.modals) {
            let item = |glyph, text: &str, key: &str, ev| Item { look: Look::Row, glyph, text: tr(text).into(), key: key.into(), on: false, ev };
            // The shortcut shown is the one in use; `key` is for commands without a changeable one.
            let cmd = |glyph, text: &str, key: &str, c| {
                let own = keys::text(c);
                item(glyph, text, if own.is_empty() { key } else { &own }, Some(Ev::Cmd(c)))
            };
            let sep = || Item { look: Look::Row, glyph: "", text: String::new(), key: String::new(), on: false, ev: None };
            match m {
                Modal::MainMenu => {
                    let t = &self.tabs[self.active];
                    let zoom = t.view.as_ref().filter(|_| t.page == Page::Web).map(|v| v.zoom_now());
                    let slim = |glyph, text: &str, c| Item { look: Look::Slim, ..cmd(glyph, text, "", c) };
                    let half = |glyph, text: &str, c| Item { look: Look::Half, ..cmd(glyph, text, "", c) };
                    let step = |glyph, text: &str, c| Item { look: Look::Zoom, ev: zoom.map(|_| Ev::Cmd(c)), ..item(glyph, text, "", None) };
                    let foot = |glyph, text: &str, ev| Item { look: Look::Foot, ..item(glyph, text, "", Some(ev)) };
                    let mut v = vec![
                        slim("\u{E710}", "Tab baru", Cmd::NewTab),
                        slim("\u{E727}", "Jendela privat", Cmd::Private),
                        slim("\u{ECAD}", "Tab Bara", Cmd::Burn),
                        slim("\u{E7A7}", "Buka lagi tab tertutup", Cmd::Reopen),
                        slim("\u{E721}", "Command Palette", Cmd::Palette),
                        sep(),
                        Item { look: Look::Half, ..item("\u{E768}", "Media Player", "", Some(Ev::OpenMark("browso://player".into()))) },
                        Item { look: Look::Half, ..item("\u{E736}", "EPUB Reader", "", Some(Ev::OpenMark("browso://epub".into()))) },
                        Item { look: Look::Half, ..item("\u{E70B}", "Notes", "", Some(Ev::OpenMark("browso://notes".into()))) },
                        Item { look: Look::Half, ..item("\u{E72E}", "Passwords", "", Some(Ev::OpenMark("browso://passwords".into()))) },
                        Item { look: Look::Half, ..item("\u{E7C8}", "Screen Recorder", "", Some(Ev::OpenMark("browso://recorder".into()))) },
                        half("\u{E8E5}", "Buka berkas media", Cmd::OpenMedia),
                        Item { look: Look::Slim, ..item("\u{E737}", if self.split_active().is_some() { "Close split view" } else { "Split view" }, "", Some(Ev::SplitToggle(None))) },
                        sep(),
                        step("\u{E738}", "", Cmd::ZoomOut),
                        step("", &format!("{:.0}%", zoom.unwrap_or(1.0) * 100.0), Cmd::ZoomReset),
                        step("\u{E710}", "", Cmd::ZoomIn),
                        Item { look: Look::Zoom, ..item("\u{E740}", "", "", Some(Ev::Cmd(Cmd::Fullscreen))) },
                        half("\u{F2B7}", if t.translated { "Tampilkan halaman asli" } else { "Terjemahkan" }, Cmd::Translate),
                        half("\u{E736}", "Mode Baca", Cmd::Reader),
                        half("\u{E8A7}", "Jendela kecil", Cmd::Pip),
                        half("\u{E714}", "Unduh media", Cmd::Media),
                        half("\u{E74E}", "Simpan", Cmd::SavePage),
                        Item { key: "Ctrl+P".into(), ..half("\u{E749}", "Cetak", Cmd::Print) },
                        sep(),
                        half("\u{E81C}", "Riwayat", Cmd::History),
                        half("\u{E734}", "Bookmark", Cmd::Bookmarks),
                        half("\u{E896}", "Unduhan", Cmd::Downloads),
                        half("\u{EA86}", "Ekstensi", Cmd::Extensions),
                        foot("\u{ECAD}", &format!("{} MB", self.mem_total()), Ev::Cmd(Cmd::Memory)),
                        foot("\u{E771}", "Tema", Ev::ThemeMenu),
                        foot("\u{E77B}", "Profil", Ev::ProfileMenu),
                        foot("\u{E713}", "Pengaturan", Ev::Cmd(Cmd::Settings)),
                        foot("\u{E7E8}", "Keluar", Ev::Cmd(Cmd::Quit)),
                    ];
                    self.widen(&mut v, 328);
                    self.open_menu(v, 328, 1, Some(Hit::Menu));
                }
                Modal::ProfileMenu => {
                    let cur = self.current_profile();
                    let row = |name: String, on: bool, ev| Item { look: Look::Row, glyph: "\u{E77B}", text: name, key: String::new(), on, ev: Some(ev) };
                    let mut v = vec![
                        Item { look: Look::Banner, ..item("", "Tiap profil punya bookmark, riwayat, dan akun sendiri", "", None) },
                        row(tr("Utama").to_string(), cur == "default", Ev::SwitchProfile("default".into())),
                    ];
                    for p in crate::store::profiles() {
                        let on = cur == p;
                        v.push(row(p.clone(), on, Ev::SwitchProfile(p)));
                    }
                    v.push(sep());
                    v.push(item("\u{E710}", "Profil baru…", "", Some(Ev::NewProfile)));
                    self.open_menu(v, 320, 9, None);
                }
                Modal::ThemeMenu => {
                    let row = |name: &str, mode: u8| Item {
                        look: Look::Row,
                        glyph: "\u{EB42}",
                        text: name.into(),
                        key: String::new(),
                        on: self.set.mode == mode,
                        ev: Some(Ev::SetMode(mode)),
                    };
                    let v = vec![
                        row("Light", 2),
                        row("Sepia", 4),
                        row("Nordic", 5),
                        row("Dark", 1),
                        row("Oled", 3),
                        sep(),
                        row("Auto (Windows)", 0),
                        item("\u{E790}", "All themes & wallpapers…", "", Some(Ev::Section(LOOK))),
                    ];
                    self.open_menu(v, 210, 9, None);
                }
                Modal::Meter => {
                    let n = self.sleepable();
                    let limit = if self.set.mem_limit == 0 { tr("tanpa batas").to_string() } else { trf("batas {} MB", &[&self.set.mem_limit]) };
                    let v = vec![
                        item("", &trf("{} MB terpakai, {}", &[&self.mem_total(), &limit]), "", None),
                        sep(),
                        item("\u{E708}", &if n > 0 { trf("Padamkan {} tab lain", &[&n]) } else { "Padamkan tab lain".into() }, "", Some(Ev::Douse)),
                        cmd("\u{E950}", "Rincian memori", "", Cmd::Memory),
                        item("\u{E713}", "Atur batas memori", "", Some(Ev::Section(SPEED))),
                    ];
                    self.open_menu(v, 280, 2, Some(Hit::Meter));
                }
                Modal::PageMenu(id, m) => {
                    let v = self.page_menu(id, m.ask, m.items, m.at, &m.link, &m.text);
                    self.pop_closed = None;
                    self.menu_at = Some(m.at);
                    self.open_menu(v, 310, 9, None);
                }
                Modal::TabMenu(id, muted) => {
                    let mut v = vec![
                        item("\u{E8C8}", "Duplikat tab", "", Some(Ev::Duplicate(id))),
                        item(if muted { "\u{E767}" } else { "\u{E74F}" }, if muted { "Bunyikan tab" } else { "Bisukan tab" }, "", Some(Ev::Mute(id))),
                    ];
                    if self.index(id).is_some_and(|i| self.tabs[i].burn.is_some()) {
                        v.push(item("\u{ECAD}", "Isi ulang waktu hangus", "", Some(Ev::Refuel(id))));
                    }
                    let side = if self.set.side_tabs { "Tab mendatar" } else { "Tab vertikal" };
                    v.push(cmd("\u{E8FD}", side, "", Cmd::SideTabs));
                    if id != self.tabs[self.active].id {
                        let lbl = if self.split_tab == Some(id) { "Close split view" } else { "Open in split view" };
                        v.push(item("\u{E737}", lbl, "", Some(Ev::SplitToggle(Some(id)))));
                    }
                    let pinned = self.index(id).is_some_and(|i| self.tabs[i].pinned);
                    v.push(item(if pinned { "\u{E77A}" } else { "\u{E718}" }, if pinned { "Lepas sematan" } else { "Sematkan tab" }, "", Some(Ev::Pin(id))));
                    // Ember tabs and private windows must not leave site names in the settings.
                    let site = self.index(id).map(|i| &self.tabs[i]).filter(|t| t.page == Page::Web && t.burn.is_none() && !self.private);
                    if let Some(u) = site.map(|t| t.url.clone()).filter(|u| store::site_of(u).is_some()) {
                        v.push(Item { on: store::on_site(&self.set.awake, &u), ..item("\u{E706}", "Jangan tidurkan situs ini", "", Some(Ev::Awake(u))) });
                    }
                    let site = self.index(id).and_then(|i| crate::note::origin(&self.tabs[i].url)).map(String::from);
                    if let Some(o) = site.filter(|o| self.set.notes.contains(o)) {
                        v.push(Item { on: true, ..item("\u{EA8F}", "Notifikasi situs ini", "", Some(Ev::NoteForget(o))) });
                    }
                    v.push(item("\u{E790}", "Grup warna", "", Some(Ev::GroupMenu(id))));
                    v.push(sep());
                    v.push(item("\u{E711}", "Tutup tab", &keys::text(Cmd::CloseTab), Some(Ev::CloseTab(id))));
                    v.push(item("\u{E8BB}", "Tutup tab lainnya", "", Some(Ev::CloseOthers(id))));
                    for after in [false, true] {
                        if !self.beside(id, after).is_empty() {
                            // In a right-to-left window the next tab is on the left.
                            let text = match (self.set.side_tabs, after != lang::rtl()) {
                                (true, _) if after => "Tutup tab di bawahnya",
                                (true, _) => "Tutup tab di atasnya",
                                (_, true) => "Tutup tab di sebelah kanan",
                                (_, false) => "Tutup tab di sebelah kiri",
                            };
                            v.push(item("\u{E8BB}", text, "", Some(Ev::CloseSide(id, after))));
                        }
                    }
                    if !self.closed.is_empty() {
                        v.push(sep());
                        v.push(cmd("\u{E7A7}", "Buka lagi tab tertutup", "Ctrl+Shift+T", Cmd::Reopen));
                    }
                    self.open_menu(v, 300, 3, None);
                }
                Modal::GroupMenu(id) => {
                    let cur = self.index(id).map_or(0, |i| self.tabs[i].group);
                    let mut v = vec![item("\u{E710}", "Grup baru", "", Some(Ev::NewGroup(id)))];
                    for (gi, grp) in self.groups.iter().enumerate() {
                        let gid = gi as u8 + 1;
                        v.push(Item { look: Look::Row, glyph: "\u{EA3B}", text: grp.name.clone(), key: String::new(), on: cur == gid, ev: Some(Ev::Group(id, gid)) });
                    }
                    if cur != 0 {
                        let collapsed = self.groups.get(cur as usize - 1).is_some_and(|g| g.collapsed);
                        let color = self.groups.get(cur as usize - 1).map_or(0, |g| g.color);
                        v.push(sep());
                        v.push(item("\u{E8AC}", "Ganti nama grup", "", Some(Ev::RenameGroup(cur))));
                        v.push(item(if collapsed { "\u{E710}" } else { "\u{E738}" }, if collapsed { "Buka grup" } else { "Lipat grup" }, "", Some(Ev::Collapse(cur))));
                        for (n, name) in ["Merah", "Oranye", "Kuning", "Hijau", "Biru", "Ungu"].iter().enumerate() {
                            let c = n as u8 + 1;
                            v.push(Item { look: Look::Row, glyph: "\u{EA3B}", text: tr(name).to_string(), key: String::new(), on: color == c, ev: Some(Ev::Recolor(cur, c)) });
                        }
                        v.push(sep());
                        v.push(item("\u{E711}", "Keluarkan dari grup", "", Some(Ev::Group(id, 0))));
                    }
                    self.open_menu(v, 240, 3, None);
                }
                Modal::MarkMenu(i) => {
                    let Some(b) = self.marks.get(i) else { continue };
                    let v = vec![
                        item("\u{E8A7}", "Buka di tab baru", "", Some(Ev::Go(b.url.clone()))),
                        item("\u{E8AC}", "Ganti nama", "", Some(Ev::MarkRename(i))),
                        item("\u{E8DE}", "Pindahkan ke folder", "", Some(Ev::MoveMenu(i))),
                        sep(),
                        item("\u{E74D}", "Hapus bookmark", "", Some(Ev::DelBookmark(i))),
                    ];
                    self.open_menu(v, 230, 4, None);
                }
                Modal::MoveMenu(i) => {
                    let Some(here) = self.marks.get(i).map(|m| m.folder.clone()) else { continue };
                    let mut names: Vec<&String> = self.marks.iter().map(|m| &m.folder).filter(|f| !f.is_empty()).collect();
                    names.sort();
                    names.dedup();
                    let row = |glyph, text: String, on, ev| Item { look: Look::Row, glyph, text, key: String::new(), on, ev: Some(ev) };
                    let mut v: Vec<Item> = names.into_iter().take(FOLDER_SHOW).map(|f| row("\u{E8B7}", f.clone(), *f == here, Ev::MoveMark(i, f.clone()))).collect();
                    if !v.is_empty() {
                        v.push(sep());
                    }
                    v.push(item("\u{E8F4}", "Folder baru…", "", Some(Ev::FolderNew(i))));
                    if !here.is_empty() {
                        v.push(item("\u{E711}", "Keluarkan dari folder", "", Some(Ev::MoveMark(i, String::new()))));
                    }
                    self.open_menu(v, 250, 9, None);
                }
                Modal::FolderList(i) => {
                    let Some(f) = self.marks.get(i).map(|m| m.folder.clone()) else { continue };
                    let all: Vec<&Bookmark> = self.marks.iter().filter(|m| m.folder == f).collect();
                    let row = |glyph, text: String, ev| Item { look: Look::Row, glyph, text, key: String::new(), on: false, ev: Some(ev) };
                    let mut v: Vec<Item> = all.iter().take(FOLDER_SHOW).map(|m| row("", m.title.clone(), Ev::OpenMark(m.url.clone()))).collect();
                    v.push(sep());
                    v.push(row("\u{E8B7}", trf("Lihat semua ({})", &[&all.len()]), Ev::MarkDir(f.clone())));
                    self.open_menu(v, 290, 10, Some(Hit::Folder(i)));
                }
                Modal::MoreMarks(n) => {
                    // As many as fit on the screen; the rest is on the Bookmarks page.
                    let room = (unsafe { GetSystemMetrics(SM_CYFULLSCREEN) } / self.s(38) - 4).clamp(5, 18) as usize;
                    let row = |glyph, text: String, ev| Item { look: Look::Row, glyph, text, key: String::new(), on: false, ev: Some(ev) };
                    let mut v: Vec<Item> = entries(&self.marks, "").into_iter().skip(n).take(room).filter_map(|e| match e {
                        Entry::Mark(i) => Some(row("", self.marks[i].title.clone(), Ev::OpenMark(self.marks[i].url.clone()))),
                        Entry::Folder(i, _) => Some(row("\u{E8B7}", self.marks[i].folder.clone(), Ev::MarkDir(self.marks[i].folder.clone()))),
                        Entry::Up => None,
                    }).collect();
                    v.push(sep());
                    v.push(cmd("\u{E734}", "Semua bookmark", "Ctrl+Shift+O", Cmd::Bookmarks));
                    self.open_menu(v, 260, 12, Some(Hit::MoreMarks(n)));
                }
                Modal::FolderMenu(i) => {
                    let Some(f) = self.marks.get(i).map(|m| m.folder.clone()) else { continue };
                    let v = vec![
                        item("\u{E8A7}", "Buka semua di tab baru", "", Some(Ev::FolderOpen(f.clone()))),
                        item("\u{E8AC}", "Ganti nama folder", "", Some(Ev::FolderRename(i))),
                        item("\u{E711}", "Keluarkan semua isinya", "", Some(Ev::FolderFree(f.clone()))),
                        sep(),
                        item("\u{E74D}", "Hapus folder dan isinya", "", Some(Ev::FolderAsk(f))),
                    ];
                    self.open_menu(v, 270, 11, None);
                }
                Modal::AskNotes(ask, o) => {
                    let host = o.split("://").nth(1).unwrap_or(&o).to_string();
                    self.open_ask(trf("Izinkan {} mengirim notifikasi Windows? Tabnya tidak akan ditidurkan supaya pesan tetap masuk.", &[&host]), "Izinkan", Some(Ev::NoteAllow(ask, o)), true)
                }
                Modal::NotesOff => self.open_ask("Notifikasi sedang dimatikan di Windows, jadi pesan dari situs belum akan muncul. Buka pengaturan Windows untuk menyalakannya?".into(), "Buka", Some(Ev::WinNotes), true),
                Modal::AskFolder(f) => {
                    let n = self.marks.iter().filter(|m| m.folder == f).count();
                    self.open_ask(trf("Hapus folder {} beserta {} bookmark di dalamnya? Tindakan ini tidak bisa dibatalkan.", &[&f, &n]), "Hapus", Some(Ev::FolderDel(f)), true)
                }
                Modal::WallMenu => {
                    let cur = self.set.wallpaper.clone();
                    let mut v: Vec<Item> = BUILTIN_WALLS
                        .iter()
                        .map(|(id, name, _)| {
                            let w = format!("wall:{id}");
                            Item { look: Look::Row, glyph: "\u{E91B}", text: (*name).to_string(), key: String::new(), on: cur == w, ev: Some(Ev::Wallpaper(w)) }
                        })
                        .collect();
                    v.push(sep());
                    v.extend(scene::NAMES.iter().enumerate().map(|(i, n)| {
                        let w = format!("tema:{i}");
                        Item { look: Look::Row, glyph: "\u{E91B}", text: tr(n).to_string(), key: String::new(), on: cur == w, ev: Some(Ev::Wallpaper(w)) }
                    }));
                    v.push(Item { look: Look::Row, glyph: "\u{E91B}", text: tr("Polos").into(), key: String::new(), on: cur == PLAIN, ev: Some(Ev::Wallpaper(PLAIN.into())) });
                    v.push(sep());
                    v.push(Item { look: Look::Row, glyph: "\u{E8B9}", text: tr("Pilih gambar sendiri").into(), key: String::new(), on: cur.starts_with("file:"), ev: Some(Ev::PickImage) });
                    v.push(item("\u{E713}", "Pengaturan tampilan", "", Some(Ev::Section(LOOK))));
                    self.open_menu(v, 250, 5, Some(Hit::Wall));
                }
                Modal::ImportMenu => {
                    let mut v: Vec<Item> = crate::shell::sources().into_iter().map(|(n, f)| item("\u{E734}", &n, "", Some(Ev::Import(f)))).collect();
                    if !v.is_empty() {
                        v.push(sep());
                    }
                    v.push(item("\u{E8E5}", "Dari berkas HTML…", "", Some(Ev::ImportFile)));
                    self.open_menu(v, 260, 6, Some(Hit::Set(BUTTON, 9)));
                }
                Modal::RowMenu(i) => {
                    let page = self.tabs[self.active].page;
                    let url = match page {
                        Page::Bookmarks => self.marks.get(i).map(|b| b.url.clone()),
                        Page::History => {
                            let n = self.history.len();
                            n.checked_sub(1 + i).and_then(|k| self.history.get(k)).map(|v| v.url.clone())
                        }
                        _ => None,
                    };
                    let Some(url) = url else { continue };
                    let del = if page == Page::Bookmarks { Ev::DelBookmark(i) } else { Ev::DelHistory(i) };
                    let name = if page == Page::Bookmarks { "Hapus bookmark" } else { "Hapus dari riwayat" };
                    let v = vec![
                        item("\u{E8A7}", "Buka di tab baru", "", Some(Ev::Go(url))),
                        sep(),
                        item("\u{E74D}", name, "", Some(del)),
                    ];
                    self.open_menu(v, 240, 8, None);
                }
                Modal::ExtMenu => {
                    let mut v: Vec<Item> = self.ext_items().into_iter().map(|(id, name, on)| Item { look: Look::Row, glyph: "\u{EA86}", text: name, key: if on { "" } else { tr("Nonaktif") }.into(), on: false, ev: Some(Ev::Ext(ExtEv::Open(id))) }).collect();
                    v.push(sep());
                    v.push(item("\u{E8E5}", "Muat dari berkas .crx", "", Some(Ev::LoadCrx)));
                    v.push(item("\u{E8B7}", "Muat dari folder", "", Some(Ev::LoadFolder)));
                    v.push(cmd("\u{E713}", "Kelola ekstensi", "", Cmd::Extensions));
                    self.open_menu(v, 280, 7, Some(Hit::Ext(0, super::ext::PUZZLE)));
                }
                Modal::ToolMenu => {
                    let mut v = vec![item("", "Tombol di toolbar", "", None)];
                    v.extend(TOOLS.iter().enumerate().map(|(i, t)| Item { on: self.tool(i), ..item(t.0, t.1, "", Some(Ev::Tool(i as u8))) }));
                    v.push(sep());
                    v.push(item("\u{E7A7}", "Kembalikan bawaan", "", Some(Ev::Tool(TOOL_RESET))));
                    self.open_menu(v, 280, 14, None);
                }
                Modal::HomeMenu => {
                    let mut v = vec![item("", "Yang tampil di halaman awal", "", None)];
                    v.extend(HOMES.iter().enumerate().map(|(i, t)| Item { on: self.part(i), ..item(t.0, t.1, "", Some(Ev::HomePart(i as u8))) }));
                    v.push(sep());
                    v.push(item("\u{E7A7}", "Kembalikan bawaan", "", Some(Ev::HomePart(TOOL_RESET))));
                    self.open_menu(v, 290, 15, None);
                }
                Modal::LoadMenu => {
                    let v = vec![
                        item("\u{E8E5}", "Muat dari berkas .crx", "", Some(Ev::LoadCrx)),
                        item("\u{E8B7}", "Muat dari folder", "", Some(Ev::LoadFolder)),
                    ];
                    self.open_menu(v, 260, 10, Some(Hit::Ext(0, super::ext::LOAD)));
                }
                Modal::EditMenu => {
                    let (mut a, mut b) = (0u32, 0u32);
                    unsafe { SendMessageW(self.edit, 0x00B0 /* EM_GETSEL */, Some(WPARAM(&mut a as *mut _ as usize)), Some(LPARAM(&mut b as *mut _ as isize))) };
                    let clip = crate::clip_has_text();
                    let act = |glyph, text: &str, key: &str, m: u32, on: bool| item(glyph, text, key, on.then_some(Ev::EditDo(m)));
                    let v = vec![
                        act("\u{E8C6}", "Potong", "Ctrl+X", WM_CUT, a != b),
                        act("\u{E8C8}", "Salin", "Ctrl+C", WM_COPY, a != b),
                        act("\u{E77F}", "Tempel", "Ctrl+V", WM_PASTE, clip),
                        item("\u{E8A7}", "Tempel dan buka", "Ctrl+Shift+V", clip.then_some(Ev::PasteGo)),
                        sep(),
                        act("\u{E8B3}", "Pilih semua", "Ctrl+A", 0x00B1, !self.edit_text().is_empty()),
                    ];
                    self.open_menu(v, 280, 11, None);
                }
                Modal::TranslateMenu => {
                    let t = &self.tabs[self.active];
                    let slim = |glyph, text: String, key: String, on, ev| Item { look: Look::Slim, glyph, text, key, on, ev };
                    let mut v = vec![if t.translating {
                        slim("\u{E711}", tr("Menerjemahkan… klik untuk batal").into(), String::new(), false, Some(Ev::TrRestore))
                    } else if t.translated {
                        slim("\u{E72C}", tr("Tampilkan halaman asli").into(), keys::text(Cmd::Translate), false, Some(Ev::TrRestore))
                    } else {
                        slim("\u{F2B7}", tr("Terjemahkan halaman").into(), keys::text(Cmd::Translate), false, Some(Ev::TrPage))
                    }];
                    let is_web = t.page == Page::Web && t.url.starts_with("http");
                    if is_web {
                        if let Some(host) = store::site_of(&t.url) {
                            let always = store::on_site(&self.set.tr_sites, &t.url);
                            let never = store::on_site(&self.set.tr_never, &t.url);
                            v.push(sep());
                            v.push(slim("\u{E8FB}", format!("Always translate {host}"), String::new(), always, Some(Ev::TrSiteToggle(host.clone()))));
                            v.push(slim("\u{E711}", format!("Never translate {host}"), String::new(), never, Some(Ev::TrNeverToggle(host))));
                        }
                    }
                    v.push(sep());
                    v.push(slim("\u{E774}", "Auto-translate all websites".into(), String::new(), self.set.tr_auto, Some(Ev::TrAuto)));
                    v.push(slim("\u{E8AC}", tr("Terjemahan cepat saat memilih teks").into(), String::new(), self.set.tr_quick, Some(Ev::TrQuick)));
                    v.push(sep());
                    let now = crate::translate::valid_target(&self.set.tr_lang);
                    let cur_name = crate::translate::TARGETS.iter().find(|(c, _)| *c == now).map_or(now, |(_, n)| *n);
                    let chevron = if lang::rtl() { "‹" } else { "›" };
                    v.push(slim("\u{F2B7}", tr("Bahasa tujuan").into(), format!("{cur_name}  {chevron}"), false, Some(Ev::TrLangMenu)));
                    let at = (t.page == Page::Web).then_some(Hit::Translate);
                    self.open_menu(v, 310, 15, at);
                }
                Modal::TranslateLangs => {
                    let t = &self.tabs[self.active];
                    let on_settings = t.page == Page::Settings;
                    let mut v = Vec::with_capacity(crate::translate::TARGETS.len() + 2);
                    if on_settings {
                        v.push(Item { look: Look::Slim, glyph: "\u{F2B7}", text: tr("Bahasa tujuan").into(), key: String::new(), on: false, ev: None });
                    } else {
                        let back_g = if lang::rtl() { "\u{E76C}" } else { "\u{E76B}" };
                        v.push(Item { look: Look::Slim, glyph: back_g, text: tr("Bahasa tujuan").into(), key: String::new(), on: false, ev: Some(Ev::TrMenu) });
                    }
                    v.push(sep());
                    let now = crate::translate::valid_target(&self.set.tr_lang);
                    for (code, name) in crate::translate::TARGETS {
                        let ev = if on_settings { Ev::TrLangDefault(code.into()) } else { Ev::TrLang(code.into()) };
                        v.push(Item { look: Look::Half, glyph: "", text: name.into(), key: String::new(), on: now == code, ev: Some(ev) });
                    }
                    let at = (t.page == Page::Web).then_some(Hit::Translate);
                    self.open_menu(v, 360, 16, at);
                }
                Modal::MediaMenu => {
                    let row = |glyph, text, key: &str, ev| Item { look: Look::Row, glyph, text, key: key.into(), on: false, ev };
                    let mut v = vec![row("\u{E714}", tr("Media di halaman ini").into(), "", None), sep()];
                    // As many as fit on a small screen; the best ones come first.
                    for m in self.tabs[self.active].media.iter().take(7) {
                        let glyph = if m.kind == crate::media::Kind::Audio { "\u{E8D6}" } else { "\u{E768}" };
                        v.push(row(glyph, m.display_label(), &format!("DL · {}", m.badge()), Some(Ev::MediaDl(m.clone()))));
                        v.push(row("\u{E768}", format!("Play  ·  {}", m.display_label()), m.badge(), Some(Ev::MediaPlay(m.clone()))));
                    }
                    v.push(sep());
                    v.push(cmd("\u{E896}", "Buka daftar unduhan", "Ctrl+J", Cmd::Downloads));
                    let at = if self.has_media() { Hit::Media } else { Hit::Menu };
                    self.open_menu(v, 400, 18, Some(at));
                }
                Modal::ExtOne(i) => {
                    if let Some((id, name, on, pinned)) = self.ext_at(i) {
                        let mut v = vec![Item { look: Look::Row, glyph: "\u{EA86}", text: name, key: String::new(), on: false, ev: None }];
                        v.push(sep());
                        if on {
                            v.push(item("\u{E8A7}", "Buka", "", Some(Ev::Ext(ExtEv::Open(id.clone())))));
                        }
                        v.push(item("\u{E7E8}", if on { "Nonaktifkan" } else { "Aktifkan" }, "", Some(Ev::Ext(ExtEv::Switch(id.clone())))));
                        v.push(item("\u{E718}", if pinned { "Lepas dari toolbar" } else { "Sematkan ke toolbar" }, "", Some(Ev::Ext(ExtEv::Pin(id.clone())))));
                        v.push(sep());
                        v.push(item("\u{E74D}", "Hapus", "", Some(Ev::Ext(ExtEv::Confirm(id)))));
                        self.open_menu(v, 240, 8, Some(Hit::Ext(i, super::ext::OPEN)));
                    }
                }
                Modal::AskExt(id, i) => {
                    let mut t = format!("{}\n\n", trf("Pasang {}?", &[&i.name]));
                    if i.access.is_empty() {
                        t.push_str(tr("Ekstensi ini tidak meminta izin khusus."));
                    } else {
                        t.push_str(tr("Ekstensi ini bisa:"));
                        i.access.iter().for_each(|a| t.push_str(&format!("\n·  {a}")));
                    }
                    self.open_ask(t, "Pasang", Some(Ev::Ext(ExtEv::Install(id))), true)
                }
                Modal::AskEngineRestart => self.open_ask(
                    "Setelan ini berlaku setelah mesin web dinyalakan ulang. Semua tab akan dimuat ulang. Lanjutkan sekarang?".into(),
                    "Nyalakan ulang",
                    Some(Ev::Ext(ExtEv::Restart)),
                    true,
                ),
                Modal::AskPass(v, skipped) => {
                    let mut t = trf("Impor {} kata sandi? Mesin web dinyalakan ulang dan semua tab dimuat ulang.", &[&v.len()]);
                    if skipped > 0 {
                        t = format!("{t}\n\n{}", trf("{} baris dilewati karena bukan untuk situs web atau tanpa kata sandi.", &[&skipped]));
                    }
                    self.open_ask(t, "Impor", Some(Ev::PassGo(v)), true)
                }
                Modal::AskExtRestart(name) => self.open_ask(
                    trf("{} perlu menyalakan ulang mesin web supaya bisa mengatur suara tab. Semua tab akan dimuat ulang. Lanjutkan sekarang?", &[&name]),
                    "Nyalakan ulang",
                    Some(Ev::Ext(ExtEv::Restart)),
                    true,
                ),
                Modal::AskExtGone(id) => {
                    let name = self.ext_items().into_iter().find(|e| e.0 == id).map(|e| e.1).unwrap_or_default();
                    self.open_ask(trf("Hapus {}? Pengaturan ekstensi ini ikut terhapus.", &[&name]), "Hapus", Some(Ev::Ext(ExtEv::Remove(id))), true)
                }
                Modal::Msg(t) => self.open_ask(t, "Oke", None, false),
                Modal::ConfirmClose(id) => {
                    self.open_ask("Tab ini masih mengunduh berkas. Tutup dan batalkan unduhannya?".into(), "Tutup tab", Some(Ev::ForceClose(id)), true)
                }
                Modal::ConfirmQuit => {
                    self.open_ask("Masih ada unduhan yang berjalan. Keluar dan batalkan unduhannya?".into(), "Keluar", Some(Ev::ForceQuit), true)
                }
                Modal::ConfirmClearHistory => {
                    self.open_ask("Hapus semua riwayat? Tindakan ini tidak bisa dibatalkan.".into(), "Hapus", Some(Ev::ClearHistory), true)
                }
                Modal::ConfirmClearData => self.open_ask(
                    "Hapus semua cookie, cache, data situs, dan password tersimpan? Kamu akan keluar dari semua akun di Browso.".into(),
                    "Hapus",
                    Some(Ev::ClearData),
                    true,
                ),
                other => self.modals.push(other),
            }
        }
    }

    /// The page's right-click menu: the engine's entries with Madify's icons, plus Madify's own.
    fn page_menu(&self, id: u64, ask: Rc<engine::PageAsk>, items: Vec<engine::PageItem>, at: POINT, link: &str, text: &str) -> Vec<Item> {
        let row = |glyph, text: String, key: &str, ev| Item { look: Look::Row, glyph, text, key: key.into(), on: false, ev };
        let mut v = Vec::new();
        if id != 0 && !text.is_empty() {
            let mut short: String = text.chars().take(24).collect();
            if text.chars().count() > 24 {
                short.push('…');
            }
            v.push(row("\u{E721}", trf("Cari “{}” di web", &[&short]), "", Some(Ev::Search(id, text.chars().take(500).collect()))));
            // The translator only runs on websites.
            if self.tabs[self.active].url.starts_with("http") && text.chars().any(char::is_alphabetic) {
                // A longer text is cut off, and the dots show it.
                let max = crate::translate::QUICK_MAX_CHARS;
                let part = if text.chars().count() > max { text.chars().take(max - 1).chain(['…']).collect() } else { text.to_string() };
                let mut p = at;
                let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
                let p = POINT { x: p.x - self.content.left, y: p.y - self.content.top };
                v.push(row("\u{F2B7}", tr("Terjemahkan teks yang dipilih").into(), "", Some(Ev::TrText(id, part, p))));
            }
            let clip_text: String = text.chars().take(1000).collect();
            let tab = &self.tabs[self.active];
            let clip = notes_clip::ClipPayload {
                text: clip_text,
                source_title: tab.label().to_string(),
                source_url: tab.address().to_string(),
                kind: "Web",
            };
            v.push(row("\u{E70B}", "Save to Browso Notes".into(), "", Some(Ev::ClipToNotes(clip))));
        }
        if id != 0 && link.starts_with("http") {
            v.push(row("\u{E8A7}", tr("Buka di tab baru").into(), "", Some(Ev::OpenTab(id, link.into()))));
            v.push(row("\u{E7C4}", tr("Buka tautan di tab latar belakang").into(), "", Some(Ev::OpenBack(id, link.into()))));
        }
        for i in items {
            // A new window is a tab in Madify, and that entry is already there.
            if i.name == "openLinkInNewWindow" && link.starts_with("http") {
                continue;
            }
            if i.label.is_empty() {
                if v.last().is_some_and(|l| !l.text.is_empty()) {
                    v.push(row("", String::new(), "", None));
                }
                continue;
            }
            let (glyph, key, own) = page_look(&i.name);
            let key = match i.name.as_str() {
                "back" => keys::text(Cmd::Back),
                "forward" => keys::text(Cmd::Forward),
                "reload" => keys::text(Cmd::Reload),
                "saveAs" => keys::text(Cmd::SavePage),
                _ => key.into(),
            };
            let text = if own.is_empty() { i.label } else { tr(own).to_string() };
            let mut it = if i.more.is_empty() {
                Item { on: i.on, ..row(glyph, text, &key, Some(Ev::PagePick(ask.clone(), i.id))) }
            } else {
                let m = engine::PageMenu { ask: ask.clone(), items: i.more, at, link: String::new(), text: String::new() };
                row(glyph, text, if lang::rtl() { "‹" } else { "›" }, Some(Ev::PageMore(m)))
            };
            if !i.live {
                (it.look, it.ev) = (Look::Off, None);
            }
            v.push(it);
        }
        while v.last().is_some_and(|l| l.text.is_empty()) {
            v.pop();
        }
        v
    }

    /// Names too long for half a row, as in some languages, get a whole row, together with their neighbor.
    fn widen(&self, v: &mut [Item], width: i32) {
        let room = (self.s(width) - self.s(12)) / 2 - self.s(47);
        let dc = unsafe { GetDC(Some(self.hwnd)) };
        {
            let c = Canvas::measure(dc);
            let mut i = 0;
            while i < v.len() {
                if v[i].look != Look::Half {
                    i += 1;
                    continue;
                }
                let n = 1 + v.get(i + 1).is_some_and(|x| x.look == Look::Half) as usize;
                let pair = &mut v[i..i + n];
                if pair.iter().any(|x| c.text_width(&x.text, &self.fonts.ui) > room) {
                    pair.iter_mut().for_each(|x| x.look = Look::Slim);
                }
                i += n;
            }
        }
        unsafe { ReleaseDC(Some(self.hwnd), dc) };
    }

    fn open_menu(&mut self, v: Vec<Item>, width: i32, tag: u8, anchor: Option<Hit>) {
        // A second click on the same button closes the menu instead of opening it again.
        if self.pop_closed.is_some_and(|(t, at)| t == tag && at.elapsed() < Duration::from_millis(250)) {
            self.pop_closed = None;
            return;
        }
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) };
        let m = mi.rcWork;
        let measure = |a: &Self| (a.s(width), a.menu_rects(&v, a.s(width)).last().map_or(0, |r| r.bottom) + a.s(6));
        let (mut w, mut h) = measure(self);
        let mut small = None;
        let room = m.bottom - m.top;
        if room > 0 && h > room {
            // The rows are rounded one by one, so leave a little room for that.
            let dpi = (self.dpi * (room - v.len() as i32) / h).max(60);
            let normal = std::mem::replace(&mut self.dpi, dpi);
            (w, h) = measure(self);
            self.dpi = normal;
            small = Some((dpi, Fonts::new(dpi)));
        }
        let mut p = POINT::default();
        let a = anchor.and_then(|a| self.hits.iter().rev().find(|x| x.1 == a).map(|x| x.0));
        unsafe {
            match a {
                Some(r) => {
                    p = POINT { x: side_x(r.right - w, w, self.client_w()), y: r.bottom + self.s(6) };
                    let _ = ClientToScreen(self.hwnd, &mut p);
                }
                None => {
                    match self.menu_at.take() {
                        Some(at) => p = at,
                        None => _ = GetCursorPos(&mut p),
                    }
                    // Right-click menus open in the reading direction.
                    if lang::rtl() {
                        p.x -= w;
                    }
                }
            }
            if p.y + h > m.bottom {
                p.y = match a {
                    Some(r) => p.y - (r.bottom - r.top) - self.s(12) - h,
                    None => p.y - h,
                };
            }
            p.x = p.x.min(m.right - w).max(m.left);
            p.y = p.y.min(m.bottom - h).max(m.top);
        }
        self.show_pop(Pop { kind: Kind::Menu(v), sel: -1, tag, w, h, small }, p);
    }

    /// Position of every menu item.
    fn menu_rects(&self, v: &[Item], w: i32) -> Vec<RECT> {
        let s = |n: i32| self.s(n);
        let mut y = s(6);
        let mut out: Vec<RECT> = Vec::with_capacity(v.len());
        for (i, it) in v.iter().enumerate() {
            let same = |j: usize| v[j].look == it.look;
            let first = (0..=i).rev().take_while(|j| same(*j)).last().unwrap_or(i);
            let n = (first..v.len()).take_while(|j| same(*j)).count() as i32;
            let at = (i - first) as i32;
            let (r, h) = match it.look {
                Look::Row if it.text.is_empty() => (rect(s(6), y, w - s(12), s(11)), s(11)),
                Look::Row | Look::Off => (rect(s(6), y, w - s(12), s(38)), s(38)),
                Look::Banner => (rect(s(6), y, w - s(12), s(66)), s(74)),
                Look::Slim => (rect(s(6), y, w - s(12), s(32)), s(32)),
                Look::Half => {
                    let cw = (w - s(12)) / 2;
                    (rect(s(6) + at % 2 * cw, y, cw, s(32)), s(32))
                }
                // the word "Zoom" on the left, the buttons on the right
                Look::Zoom => {
                    let wide = |j: usize| if v[j].text.is_empty() { s(36) } else { s(52) };
                    let after: i32 = (i..first + n as usize).map(wide).sum();
                    (rect(w - s(8) - after, y + s(2), wide(i), s(30)), s(36))
                }
                Look::Foot if at == 0 => (rect(s(6), y + s(11), w - s(12) - (n - 1) * s(36), s(32)), s(43)),
                Look::Foot => (rect(w - s(6) - (n - at) * s(36), y + s(11), s(36), s(32)), s(43)),
            };
            out.push(r);
            if at == n - 1 || matches!(it.look, Look::Row | Look::Off | Look::Slim) || it.look == Look::Half && at % 2 == 1 {
                y += h;
            }
        }
        out
    }

    /// Dialog for adding a login to the DPAPI Password Vault (`origin`, `user`, masked `pass`).
    pub(super) fn open_add_vault(&mut self) {
        let (w, h) = (self.s(430), self.s(296));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.menu, GWLP_HINSTANCE) } as *mut _);
        let mk = |y: i32, secret: bool| -> HWND {
            let extra = if secret { ES_PASSWORD as u32 } else { 0 };
            unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0), w!("EDIT"), None,
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32 | extra),
                    self.s(20), y, w - self.s(40), self.s(30),
                    Some(self.menu), None, Some(inst), None,
                ).unwrap_or_default()
            }
        };
        let (origin, user, pass) = (mk(self.s(50), false), mk(self.s(120), false), mk(self.s(190), true));
        for e in [origin, user, pass] {
            unsafe { SendMessageW(e, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1))); }
        }
        [origin, user, pass].into_iter().for_each(crate::edit_side);
        self.show_pop(Pop { kind: Kind::AddVault { origin, user, pass }, sel: 1, tag: 0, w, h, small: None }, p);
        let _ = unsafe { SetFocus(Some(origin)) };
    }

    /// Dialog for adding a bookmark by hand: two native EDIT boxes on top of the menu window.
    pub(super) fn open_add_mark(&mut self) {
        let (w, h) = (self.s(430), self.s(226));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.menu, GWLP_HINSTANCE) } as *mut _);
        let mk = |y: i32| -> HWND {
            unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0), w!("EDIT"), None,
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                    self.s(20), y, w - self.s(40), self.s(30),
                    Some(self.menu), None, Some(inst), None,
                ).unwrap_or_default()
            }
        };
        let (title, url) = (mk(self.s(50)), mk(self.s(120)));
        for e in [title, url] {
            unsafe { SendMessageW(e, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1))); }
        }
        [title, url].into_iter().for_each(crate::edit_side);
        self.show_pop(Pop { kind: Kind::AddMark { title, url }, sel: 1, tag: 0, w, h, small: None }, p);
        let _ = unsafe { SetFocus(Some(title)) };
    }

    /// Name of the running profile ("default" = the main one).
    pub(super) fn current_profile(&self) -> String {
        if self.dir.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some("profiles") {
            self.dir.file_name().and_then(|n| n.to_str()).unwrap_or("default").to_string()
        } else {
            "default".to_string()
        }
    }

    /// Start Madify for another profile (a separate window). The new instance creates its own folder.
    pub(super) fn switch_profile(&self, name: &str) {
        if name == self.current_profile() {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg(format!("--profile={name}")).spawn();
        }
    }

    pub(super) fn open_new_profile(&mut self) {
        self.open_name(PROFILE_NEW, "");
    }

    /// Dialog for renaming a tab group.
    pub(super) fn open_rename(&mut self, group: u8) {
        let Some(name) = self.groups.get(group as usize - 1).map(|g| g.name.clone()) else { return };
        self.open_name(group, &name);
    }

    /// Dialog with one input box: a group, profile, or bookmark folder name, depending on the marker.
    pub(super) fn open_name(&mut self, group: u8, text: &str) {
        let (w, h) = (self.s(430), self.s(156));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.menu, GWLP_HINSTANCE) } as *mut _);
        let edit = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("EDIT"), None,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                self.s(20), self.s(50), w - self.s(40), self.s(30),
                Some(self.menu), None, Some(inst), None,
            ).unwrap_or_default()
        };
        let hs = HSTRING::from(text);
        unsafe {
            let _ = SendMessageW(edit, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
            let _ = SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(hs.as_ptr() as isize)));
            let _ = SendMessageW(edit, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
        crate::edit_side(edit);
        self.show_pop(Pop { kind: Kind::Rename { edit, group }, sel: 1, tag: 0, w, h, small: None }, p);
        let _ = unsafe { SetFocus(Some(edit)) };
    }

    fn open_ask(&mut self, text: String, ok: &'static str, ev: Option<Ev>, cancel: bool) {
        let text = tr(&text).to_string();
        let w = self.s(430);
        let body = unsafe {
            let dc = GetDC(Some(self.hwnd));
            let h = Canvas::measure(dc).para_height(&text, w - self.s(108), &self.fonts.bold);
            ReleaseDC(Some(self.hwnd), dc);
            h
        };
        let h = self.s(112) + body.max(self.s(44));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        // Actions that delete something: Cancel has the initial focus.
        let sel = if cancel { 0 } else { 1 };
        self.show_pop(Pop { kind: Kind::Ask(text, ok, ev, cancel), sel, tag: 0, w, h, small: None }, p);
    }

    fn show_pop(&mut self, pop: Pop, p: POINT) {
        let (w, h) = (pop.w, pop.h);
        // Dialogs with an EDIT box must not capture the mouse, so that the box can be clicked.
        let grab = !matches!(pop.kind, Kind::AddMark { .. } | Kind::AddVault { .. } | Kind::Rename { .. });
        self.hide_suggest();
        KEYS_WAIT.set(matches!(pop.kind, Kind::Keys { .. }));
        self.pop = Some(pop);
        POP_OPEN.set(true);
        unsafe {
            let _ = SetWindowPos(self.menu, Some(HWND_TOP), p.x, p.y, w, h, SWP_SHOWWINDOW);
            let _ = SetForegroundWindow(self.menu);
            let _ = SetFocus(Some(self.menu));
            if grab {
                SetCapture(self.menu);
            }
            let _ = InvalidateRect(Some(self.menu), None, false);
        }
    }

    /// What is open is a question dialog, not a menu.
    pub(super) fn asking(&self) -> bool {
        matches!(self.pop, Some(Pop { kind: Kind::Ask(..), .. }))
    }

    pub(super) fn close_pop(&mut self) {
        if self.pop.is_some() {
            let _ = unsafe { ReleaseCapture() };
        }
        if let Some(p) = self.pop.take() {
            match &p.kind {
                Kind::AddMark { title, url } => unsafe {
                    let _ = DestroyWindow(*title);
                    let _ = DestroyWindow(*url);
                },
                Kind::AddVault { origin, user, pass } => unsafe {
                    let _ = DestroyWindow(*origin);
                    let _ = DestroyWindow(*user);
                    let _ = DestroyWindow(*pass);
                },
                Kind::Rename { edit, .. } => unsafe {
                    let _ = DestroyWindow(*edit);
                },
                _ => {}
            }
            POP_OPEN.set(false);
            KEYS_WAIT.set(false);
            self.pop_closed = Some((p.tag, Instant::now()));
            let _ = unsafe { ShowWindow(self.menu, SW_HIDE) };
            // The page's own menu gives the keyboard back to the page, unless the user went to another program.
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
            if p.tag == 9 && (pid == 0 || pid == std::process::id()) {
                post(Ev::Focus);
            }
        }
    }

    fn ask_buttons(&self, p: &Pop) -> [RECT; 2] {
        let s = |v: i32| self.s(v);
        let y = p.h - s(56);
        [rect(p.w - s(20) - s(120) - s(10) - s(110), y, s(110), s(38)), rect(p.w - s(20) - s(120), y, s(120), s(38))]
    }

    /// Cancel, Save, and "Restore defaults" on the left.
    fn key_buttons(&self, p: &Pop) -> [RECT; 3] {
        let [a, b] = self.ask_buttons(p);
        [a, b, RECT { left: self.s(20), right: a.left - self.s(10), ..a }]
    }

    fn open_keys(&mut self, act: usize) {
        let (w, h) = (self.s(470), self.s(206));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        self.show_pop(Pop { kind: Kind::Keys { act, chord: keys::now(act), note: String::new() }, sel: 1, tag: 0, w, h, small: None }, p);
    }

    /// A key pressed in the shortcut dialog, with the modifiers already held. False when the dialog should treat it
    /// as an ordinary key (Tab, Enter, Esc).
    fn key_caught(&mut self, vk: u16) -> bool {
        let Some(Pop { kind: Kind::Keys { act, chord, note }, sel, .. }) = &mut self.pop else { return false };
        let k = VIRTUAL_KEY(vk);
        let new = keys::held(vk);
        if k == VK_ESCAPE || new & (keys::CTRL | keys::ALT) == 0 && matches!(k, VK_RETURN | VK_SPACE | VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
            return false;
        }
        if matches!(k, VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN | VK_CAPITAL | VK_NUMLOCK | VK_PROCESSKEY) {
            return true;
        }
        if !keys::allowed(new) {
            *note = tr("Tidak bisa dipakai. Coba Ctrl atau Alt dengan satu huruf.").into();
        } else if let Some(other) = keys::taken(*act, new) {
            *note = trf("{} sudah dipakai untuk {}", &[&keys::names(new).join("+"), &tr(other.label)]);
        } else {
            (*chord, *sel) = (new, 1);
            note.clear();
        }
        let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
        true
    }

    /// Swap in the size of a shrunken menu; calling it again puts the normal size back.
    fn swap_size(&mut self) {
        if let Some((dpi, fonts)) = self.pop.as_mut().and_then(|p| p.small.as_mut()) {
            std::mem::swap(&mut self.dpi, dpi);
            std::mem::swap(&mut self.fonts, fonts);
        }
    }

    fn pop_at(&mut self, x: i32, y: i32) -> i32 {
        self.swap_size();
        let at = self.pop_find(x, y);
        self.swap_size();
        at
    }

    fn pop_find(&self, x: i32, y: i32) -> i32 {
        let Some(p) = &self.pop else { return -1 };
        match &p.kind {
            Kind::Menu(v) => {
                let rs = self.menu_rects(v, p.w);
                (0..v.len()).find(|i| v[*i].ev.is_some() && hit(&rs[*i], x, y)).map_or(-1, |i| i as i32)
            }
            Kind::Ask(.., cancel) => {
                let b = self.ask_buttons(p);
                (0..2).find(|i| (*i == 1 || *cancel) && hit(&b[*i as usize], x, y)).unwrap_or(-1)
            }
            Kind::AddMark { .. } | Kind::AddVault { .. } | Kind::Rename { .. } => {
                let b = self.ask_buttons(p);
                (0..2).find(|i| hit(&b[*i as usize], x, y)).unwrap_or(-1)
            }
            Kind::Keys { act, chord, .. } => {
                let b = self.key_buttons(p);
                let n = if *chord == keys::ACTS[*act].main { 2 } else { 3 };
                (0..n).find(|i| hit(&b[*i as usize], x, y)).unwrap_or(-1)
            }
        }
    }

    pub(super) fn pop_move(&mut self, x: i32, y: i32) {
        let at = self.pop_at(x, y);
        if let Some(p) = &mut self.pop {
            if p.sel != at && (at >= 0 || matches!(p.kind, Kind::Menu(_))) {
                p.sel = at;
                let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
            }
        }
    }

    pub(super) fn pop_click(&mut self, x: i32, y: i32) {
        let at = self.pop_at(x, y);
        if at >= 0 {
            self.pop_choose(at);
        }
    }

    /// Save the search address from the dialog, and use it when it is new.
    fn keep_search(&mut self, text: &str) {
        let Some(u) = store::search_template(text) else {
            if !text.trim().is_empty() {
                self.modals.push(Modal::Msg("Alamat pencariannya belum lengkap. Tulis %s di tempat kata kunci, contohnya https://kagi.com/search?q=%s".into()));
            }
            return;
        };
        let old = self.search_for.take().filter(|i| *i < self.set.searches.len());
        if let Some(i) = self.set.searches.iter().position(|x| *x == u) {
            // Already on the list.
            if old.is_none() {
                self.set.search_own = self.set.searches[i].clone();
            }
        } else if let Some(i) = old {
            let was = std::mem::replace(&mut self.set.searches[i], u.clone());
            if was == self.set.search_own {
                self.set.search_own = u;
            }
        } else if self.set.searches.len() < SEARCH_MAX {
            self.set.searches.push(u.clone());
            self.set.search_own = u;
        }
        self.save_settings();
    }

    fn pop_choose(&mut self, at: i32) {
        if let Some(Pop { kind: Kind::Keys { act, chord, note }, .. }) = &mut self.pop {
            let (i, new) = (*act, *chord);
            if at == 2 {
                let main = keys::ACTS[i].main;
                if let Some(other) = keys::taken(i, main) {
                    *note = trf("{} sudah dipakai untuk {}", &[&keys::names(main).join("+"), &tr(other.label)]);
                } else {
                    *chord = main;
                    note.clear();
                }
                self.pop.as_mut().unwrap().sel = 1;
                let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
                return;
            }
            if at == 1 {
                self.set.keys = keys::choose(i, new);
                self.save_settings();
            }
            self.close_pop();
            let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
            return;
        }
        // Zoom buttons can be clicked repeatedly: the menu stays open. Full screen sits beside them but closes it.
        if let Some(Kind::Menu(v)) = self.pop.as_ref().map(|p| &p.kind) {
            if let Some(Item { look: Look::Zoom, ev: Some(Ev::Cmd(c)), .. }) = v.get(at as usize) {
                let c = *c;
                if c == Cmd::Fullscreen {
                    self.close_pop();
                    self.pop_closed = None;
                    post(Ev::Cmd(c));
                    return;
                }
                self.command(c);
                let t = &self.tabs[self.active];
                let z = t.view.as_ref().map_or(1.0, |v| v.zoom_now());
                if let Some(Kind::Menu(v)) = self.pop.as_mut().map(|p| &mut p.kind) {
                    if let Some(i) = v.iter_mut().find(|i| i.look == Look::Zoom && !i.text.is_empty()) {
                        i.text = format!("{:.0}%", z * 100.0);
                    }
                }
                let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
                return;
            }
        }
        // So can the toolbar and start page choices: several can be set in one go.
        let tool = match self.pop.as_ref().map(|p| &p.kind) {
            Some(Kind::Menu(v)) => v.get(at as usize).and_then(|i| match i.ev {
                Some(Ev::Tool(t)) => Some(Ev::Tool(t)),
                Some(Ev::HomePart(t)) => Some(Ev::HomePart(t)),
                _ => None,
            }),
            _ => None,
        };
        if let Some(ev) = tool {
            self.handle(ev);
            let (set, home) = (self.set.tools, self.set.home);
            if let Some(Kind::Menu(v)) = self.pop.as_mut().map(|p| &mut p.kind) {
                for i in v {
                    match i.ev {
                        Some(Ev::Tool(t @ 0..TOOL_RESET)) => i.on = set & 1 << t != 0,
                        Some(Ev::HomePart(t @ 0..TOOL_RESET)) => i.on = home & 1 << t != 0,
                        _ => {}
                    }
                }
            }
            let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
            return;
        }
        if let Some(Kind::AddVault { origin, user, pass }) = self.pop.as_ref().map(|p| &p.kind) {
            let (oe, ue, pe) = (*origin, *user, *pass);
            if at == 1 {
                let (o, u, pw) = (win_text(oe), win_text(ue), win_text(pe));
                if !o.trim().is_empty() && !pw.is_empty() {
                    self.upsert_vault_login(o.trim().to_string(), u.trim().to_string(), pw);
                }
            }
            self.close_pop();
            self.pop_closed = None;
            return;
        }
        if let Some(Kind::AddMark { title, url }) = self.pop.as_ref().map(|p| &p.kind) {
            let (te, ue) = (*title, *url);
            if at == 1 {
                let (name, addr) = (win_text(te), win_text(ue));
                if !addr.trim().is_empty() {
                    let u = store::resolve(addr.trim(), self.set.search_base());
                    let title = if name.trim().is_empty() { host_of(&u).to_string() } else { name.trim().to_string() };
                    if !self.marks.iter().any(|m| m.url == u) {
                        if let Some(bytes) = self.fav_bytes.get(host_of(&u)) {
                            let _ = std::fs::write(store::icon_file(&self.dir, host_of(&u)), bytes);
                        }
                        let folder = if self.tabs[self.active].page == Page::Bookmarks { self.open_dir().to_string() } else { String::new() };
                        self.marks.push(Bookmark { url: u, title, folder });
                        self.save_marks();
                        self.load_icons();
                    }
                }
            }
            self.close_pop();
            self.pop_closed = None;
            return;
        }
        if let Some(Kind::Rename { edit, group }) = self.pop.as_ref().map(|p| &p.kind) {
            let (ed, g) = (*edit, *group);
            if at == 1 {
                let name = win_text(ed);
                if g == PROFILE_NEW {
                    let clean = crate::store::clean_profile(&name);
                    if !clean.is_empty() && clean != "default" {
                        self.switch_profile(&clean);
                    }
                } else if g == AWAKE_NEW {
                    if !name.trim().is_empty() && store::site_of(&name).is_none() {
                        self.modals.push(Modal::Msg("Alamat situsnya belum lengkap. Contoh: spotify.com".into()));
                    }
                    self.keep_awake(&name);
                    self.save_settings();
                } else if g == SEARCH_NEW {
                    self.keep_search(&name);
                } else if g == IDM_NEW {
                    let u = name.trim().to_string();
                    if u.starts_with("http://") || u.starts_with("https://") {
                        self.dl_idm(u);
                    } else if !u.is_empty() {
                        self.modals.push(Modal::Msg("Please enter a valid http:// or https:// download URL.".into()));
                    }
                } else if g == PLAYER_URL {
                    let u = name.trim().to_string();
                    if u.starts_with("http://") || u.starts_with("https://") || (u.contains('.') && u.contains('/')) {
                        self.play_media_source(&u);
                    } else if !u.is_empty() {
                        self.modals.push(Modal::Msg("Please enter a valid http:// or https:// media stream URL.".into()));
                    }
                } else if g == EPUB_SEARCH {
                    self.epub_search_run(&name);
                } else if g == NOTE_NEW {
                    self.create_notebook(&name);
                } else if g == TR_SITE_NEW {
                    if let Some(d) = store::site_of(&name) {
                        self.set.tr_never.retain(|x| x != &d);
                        if !self.set.tr_sites.contains(&d) && self.set.tr_sites.len() < AWAKE_MAX {
                            self.set.tr_sites.push(d);
                        }
                        self.save_settings();
                    } else if !name.trim().is_empty() {
                        self.modals.push(Modal::Msg("Please enter a valid website domain, e.g. example.jp".into()));
                    }
                } else if g == TR_NEVER_NEW {
                    if let Some(d) = store::site_of(&name) {
                        self.set.tr_sites.retain(|x| x != &d);
                        if !self.set.tr_never.contains(&d) && self.set.tr_never.len() < AWAKE_MAX {
                            self.set.tr_never.push(d);
                        }
                        self.save_settings();
                    } else if !name.trim().is_empty() {
                        self.modals.push(Modal::Msg("Please enter a valid website domain, e.g. github.com".into()));
                    }
                } else if g == MARK_NAME {
                    let name: String = name.trim().chars().take(200).collect();
                    if let (Some(m), false) = (self.marks.get_mut(self.mark_for), name.is_empty()) {
                        m.title = name;
                        self.save_marks();
                    }
                } else if g == FOLDER_NEW || g == FOLDER_NAME {
                    let name: String = name.trim().chars().take(60).collect();
                    let old = self.marks.get(self.mark_for).map(|m| m.folder.clone());
                    if let (Some(old), false) = (old, name.is_empty()) {
                        if g == FOLDER_NEW {
                            self.marks[self.mark_for].folder = name;
                        } else {
                            self.marks.iter_mut().filter(|m| m.folder == old).for_each(|m| m.folder = name.clone());
                            if self.mark_dir == old {
                                self.mark_dir = name;
                            }
                        }
                        self.save_marks();
                    }
                } else if !name.trim().is_empty() {
                    if let Some(info) = self.groups.get_mut(g as usize - 1) {
                        info.name = name.trim().to_string();
                        self.save_all();
                    }
                }
            }
            self.close_pop();
            self.pop_closed = None;
            return;
        }
        let ev = match self.pop.as_mut().map(|p| &mut p.kind) {
            Some(Kind::Menu(v)) => v.get_mut(at as usize).and_then(|i| i.ev.take()),
            Some(Kind::Ask(_, _, ev, _)) if at == 1 => ev.take(),
            _ => None,
        };
        if let (Some(p), Some(Ev::PageMore(_) | Ev::TrMenu | Ev::TrLangMenu)) = (&mut self.pop, &ev) {
            p.tag = 0; // another menu follows: the page must not take the keyboard back in between
        }
        self.close_pop();
        self.pop_closed = None;
        if let Some(ev) = ev {
            post(ev);
        }
    }

    /// The entry of the main menu one line below or above the selected one, as close to its column as possible.
    /// Past the last line it goes on at the other end.
    fn pop_beside(&self, down: bool) -> i32 {
        let Some(Pop { kind: Kind::Menu(v), sel, w, .. }) = &self.pop else { return -1 };
        let rs = self.menu_rects(v, *w);
        let Some(from) = rs.get(*sel as usize) else { return -1 };
        let live = || (0..v.len()).filter(|i| v[*i].ev.is_some());
        let line = |i: usize| (rs[i].top + rs[i].bottom) / 2;
        let here = (from.top + from.bottom) / 2;
        let next = if down {
            live().map(line).filter(|y| *y > here + 4).min().or_else(|| live().map(line).min())
        } else {
            live().map(line).filter(|y| *y < here - 4).max().or_else(|| live().map(line).max())
        };
        let Some(y) = next else { return *sel };
        live().filter(|i| (line(*i) - y).abs() <= 4).min_by_key(|i| (rs[*i].left - from.left).abs()).map_or(*sel, |i| i as i32)
    }

    pub(super) fn pop_key(&mut self, vk: u16) {
        if self.key_caught(vk) {
            return;
        }
        let Some(p) = &mut self.pop else { return };
        match VIRTUAL_KEY(vk) {
            VK_ESCAPE => return self.close_pop(),
            VK_RETURN | VK_SPACE => {
                let sel = p.sel;
                if sel >= 0 {
                    self.pop_choose(sel);
                }
                return;
            }
            VK_DOWN | VK_UP if p.tag == 1 && p.sel >= 0 => {
                let at = self.pop_beside(VIRTUAL_KEY(vk) == VK_DOWN);
                self.pop.as_mut().unwrap().sel = at;
            }
            VK_DOWN | VK_UP | VK_LEFT | VK_RIGHT | VK_TAB => match &p.kind {
                Kind::Menu(v) => {
                    let n = v.len() as i32;
                    let back = match VIRTUAL_KEY(vk) {
                        VK_LEFT => !lang::rtl(),
                        VK_RIGHT => lang::rtl(),
                        VK_TAB => unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 },
                        k => k == VK_UP,
                    };
                    let d = if back { -1 } else { 1 };
                    let mut i = if p.sel < 0 && d < 0 { n } else { p.sel };
                    for _ in 0..n {
                        i = (i + d).rem_euclid(n);
                        if v[i as usize].ev.is_some() {
                            break;
                        }
                    }
                    p.sel = i;
                }
                Kind::Ask(.., cancel) => p.sel = if *cancel { 1 - p.sel.clamp(0, 1) } else { 1 },
                Kind::AddMark { .. } | Kind::AddVault { .. } | Kind::Rename { .. } => p.sel = 1 - p.sel.clamp(0, 1),
                Kind::Keys { act, chord, .. } => {
                    let n = if *chord == keys::ACTS[*act].main { 2 } else { 3 };
                    p.sel = (p.sel + 1).rem_euclid(n);
                }
            },
            _ => return,
        }
        let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
    }

    pub fn paint_pop(&mut self, dc: HDC) {
        self.swap_size();
        self.paint_menu(dc);
        self.swap_size();
    }

    fn paint_menu(&self, dc: HDC) {
        let Some(p) = &self.pop else { return };
        let buf = Surface::new(dc, p.w, p.h);
        let c = Canvas::new(&buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let (ga, gb) = self.grad();
        let safari = self.safari_ui();
        let bg = if safari {
            if self.dark { lerp(k.bar, k.field, 0.45) } else { lerp(k.field, 0xffffff, 0.65) }
        } else {
            lerp(k.field, k.bar, 0.35)
        };
        let sep_col = if safari { lerp(bg, k.dim, 0.22) } else { k.hover };
        c.fill(&rect(0, 0, p.w, p.h), bg);
        if safari {
            // Subtle macOS Sequoia popover rim.
            c.round(&rect(0, 0, p.w, p.h), s(12), op(lerp(bg, k.dim, 0.28)));
            c.round(&inset(&rect(0, 0, p.w, p.h), 1), s(11), op(bg));
        }
        match &p.kind {
            Kind::Menu(v) => {
                let rs = self.menu_rects(v, p.w);
                for (i, it) in v.iter().enumerate() {
                    let r = rs[i];
                    let on = p.sel == i as i32;
                    match it.look {
                        Look::Banner => {
                            c.round2(&r, s(14), ga, gb);
                            c.round(&rect(r.right - s(64), r.top, s(66), s(66)), s(33), 0x1cffffff);
                            c.round(&rect(r.right - s(38), r.top + s(20), s(38), s(38)), s(19), 0x22ffffff);
                            if self.account.is_some() {
                                self.avatar(&c, &rect(r.left + s(12), r.top + s(11), s(44), s(44)));
                            } else {
                                c.round(&rect(r.left + s(12), r.top + s(11), s(44), s(44)), s(14), 0xf01a1522);
                                c.logo(r.left + s(19), r.top + s(18), s(30));
                            }
                            let who = self.account.as_ref().map_or("Browso", |a| &a.name);
                            c.text(who, &RECT { left: r.left + s(68), top: r.top + s(10), right: r.right - s(10), bottom: r.top + s(36) }, &self.fonts.title, 0xffffff, LEFT);
                            c.text(&it.text, &RECT { left: r.left + s(68), top: r.top + s(35), right: r.right - s(10), bottom: r.top + s(55) }, &self.fonts.small, 0xffffff, LEFT);
                            continue;
                        }
                        Look::Slim | Look::Half => {
                            if on {
                                if safari {
                                    c.round(&inset(&r, s(1)), s(8), op(self.deep()));
                                } else {
                                    c.round(&r, s(9), op(k.hover));
                                }
                            }
                            let has_check = it.on;
                            let head_check = it.look == Look::Half && it.glyph.is_empty();
                            let icon_fg = if on && safari { 0xffffff } else if on || has_check { self.ac() } else { k.dim };
                            let text_fg = if on && safari { 0xffffff } else if it.ev.is_none() { k.dim } else { k.text };
                            let key_fg = if on && safari { 0xe5e7eb } else { k.dim };
                            let glyph = if head_check && has_check { "\u{E73E}" } else { it.glyph };
                            let gx = if head_check { s(6) } else { s(8) };
                            let tx = if head_check { s(32) } else { s(40) };
                            c.text(glyph, &rect(r.left + gx, r.top, s(24), s(32)), &self.fonts.icon, icon_fg, CENTER);
                            let key = if it.look == Look::Slim { it.key.as_str() } else { "" };
                            let trail_check = has_check && !head_check;
                            let kw = if !key.is_empty() {
                                c.text_width(key, &self.fonts.small) + s(18)
                            } else if trail_check {
                                s(30)
                            } else {
                                s(6)
                            };
                            c.text(&it.text, &RECT { left: r.left + tx, right: r.right - kw, ..r }, &self.fonts.ui, text_fg, LEFT);
                            if !key.is_empty() {
                                c.text(key, &RECT { right: r.right - s(10), ..r }, &self.fonts.small, key_fg, RIGHT);
                            } else if trail_check {
                                c.text("\u{E73E}", &rect(r.right - s(28), r.top, s(20), s(32)), &self.fonts.icon, if on && safari { 0xffffff } else { self.ac() }, CENTER);
                            }
                            continue;
                        }
                        Look::Zoom => {
                            if v[i - 1].look != Look::Zoom {
                                let end = (i..v.len()).take_while(|j| v[*j].look == Look::Zoom).last().unwrap_or(i);
                                let pill_r = RECT { right: rs[end].right, ..r };
                                if safari {
                                    c.round(&pill_r, s(15), op(sep_col));
                                    c.round(&inset(&pill_r, 1), s(14), op(lerp(bg, k.hover, 0.45)));
                                    c.fill(&rect(rs[end].left, r.top + s(5), 1, (r.bottom - r.top - s(10)).max(1)), sep_col);
                                } else {
                                    c.round(&pill_r, s(9), op(lerp(k.field, k.hover, 0.45)));
                                    c.fill(&rect(rs[end].left, r.top, 1, r.bottom - r.top), k.hover);
                                }
                                c.text("\u{E8A3}", &rect(s(14), r.top, s(24), s(30)), &self.fonts.icon, k.dim, CENTER);
                                c.text(tr("Zoom"), &rect(s(46), r.top, r.left - s(52), s(30)), &self.fonts.ui, k.text, LEFT);
                            }
                            let live = it.ev.is_some();
                            if on {
                                c.round(&inset(&r, s(2)), if safari { s(13) } else { s(9) }, op(if safari { self.deep() } else { k.hover }));
                            }
                            let fg = if !live { lerp(bg, k.dim, 0.45) } else if on && safari { 0xffffff } else if on { self.ac() } else { k.text };
                            if it.text.is_empty() {
                                c.text(it.glyph, &r, &self.fonts.icon, fg, CENTER);
                            } else {
                                c.text(&it.text, &r, &self.fonts.semi, fg, CENTER);
                            }
                            continue;
                        }
                        Look::Foot => {
                            if v[i - 1].look == Look::Foot {
                                if on {
                                    c.round(&inset(&r, s(2)), if safari { s(14) } else { s(9) }, op(if safari { self.deep() } else { k.hover }));
                                }
                                c.text(it.glyph, &r, &self.fonts.icon, if on && safari { 0xffffff } else if on { self.ac() } else { k.text }, CENTER);
                                continue;
                            }
                            c.fill(&rect(s(14), r.top - s(6), p.w - s(28), 1), sep_col);
                            if safari {
                                let chip_bg = if on { self.deep() } else { lerp(bg, k.hover, 0.65) };
                                c.round(&inset(&r, s(1)), s(14), op(chip_bg));
                            } else if on {
                                c.round(&r, s(9), op(k.hover));
                            }
                            // The selected icon's name, or the selected entry's shortcut, stands here for the moment.
                            let sel = v.get(p.sel.max(0) as usize).filter(|_| p.sel >= 0);
                            let (glyph, text, fg) = match sel {
                                Some(x) if x.look == Look::Foot => (x.glyph, &x.text, if on && safari { 0xffffff } else { self.ac() }),
                                Some(x) if x.look == Look::Half && !x.key.is_empty() => (x.glyph, &x.key, k.dim),
                                _ => (it.glyph, &it.text, if on && safari { 0xffffff } else { self.flame() }),
                            };
                            let text_fg = if on && safari { 0xffffff } else { k.text };
                            c.text(glyph, &rect(r.left + s(8), r.top, s(24), s(32)), &self.fonts.icon, fg, CENTER);
                            c.text(text, &RECT { left: r.left + s(40), ..r }, &self.fonts.semi, text_fg, LEFT);
                            continue;
                        }
                        Look::Off => {
                            let fg = lerp(k.bar, k.dim, 0.5);
                            c.text(it.glyph, &rect(r.left + s(7), r.top + s(5), s(28), s(28)), &self.fonts.icon, fg, CENTER);
                            c.text(&it.text, &RECT { left: r.left + s(44), ..r }, &self.fonts.ui, fg, LEFT);
                            c.text(&it.key, &RECT { right: r.right - s(12), ..r }, &self.fonts.small, fg, RIGHT);
                            continue;
                        }
                        Look::Row => {}
                    }
                    if it.text.is_empty() {
                        c.fill(&rect(s(14), r.top + s(5), p.w - s(28), 1), sep_col);
                        continue;
                    }
                    if it.ev.is_none() {
                        // Section title; only the Fire Meter menu uses the memory bar.
                        if p.tag != 2 {
                            c.text(&it.text, &rect(r.left + s(12), r.top, r.right - s(24), s(38)), &self.fonts.semi, k.dim, LEFT);
                            continue;
                        }
                        c.text(&it.text, &rect(r.left + s(12), r.top, r.right - s(24), s(24)), &self.fonts.semi, k.text, LEFT);
                        let b = rect(r.left + s(12), r.top + s(27), r.right - r.left - s(24), s(5));
                        c.round(&b, s(2), op(k.hover));
                        let w = ((b.right - b.left) as f32 * self.heat()) as i32;
                        c.round2(&RECT { right: b.left + w.max(s(5)), ..b }, s(2), ga, gb);
                        continue;
                    }
                    if on {
                        if safari {
                            c.round(&inset(&r, s(1)), s(8), op(self.deep()));
                        } else {
                            c.round2(&r, s(10), 0x4c << 24 | ga & 0xffffff, 0x24 << 24 | gb & 0xffffff);
                        }
                    }
                    let g = rect(r.left + s(7), r.top + s(5), s(28), s(28));
                    let fg = if on && safari { 0xffffff } else if on || it.on { self.ac() } else { k.dim };
                    let text_fg = if on && safari { 0xffffff } else { k.text };
                    let key_fg = if on && safari { 0xe5e7eb } else { k.dim };
                    match &it.ev {
                        Some(Ev::OpenMark(u)) => self.badge(&c, u, &it.text, g.left + s(5), g.top + s(5), s(18), self.logo(host_of(u)).as_ref()),
                        _ => c.text(it.glyph, &g, &self.fonts.icon, fg, CENTER),
                    }
                    let kw = if it.key.is_empty() { s(12) } else { c.text_width(&it.key, &self.fonts.small) + s(18) };
                    c.text(&it.text, &RECT { left: r.left + s(44), top: r.top, right: r.right - kw, bottom: r.bottom }, &self.fonts.ui, text_fg, LEFT);
                    c.text(&it.key, &RECT { right: r.right - s(12), ..r }, &self.fonts.small, key_fg, RIGHT);
                    if it.on {
                        c.text("\u{E73E}", &rect(r.right - s(34), r.top, s(22), s(38)), &self.fonts.icon, if on && safari { 0xffffff } else { self.ac() }, CENTER);
                    }
                }
            }
            Kind::Rename { group, .. } => {
                let (head, label, ok) = match *group {
                    PROFILE_NEW => (tr("Profil baru"), tr("Nama profil"), tr("Buat")),
                    AWAKE_NEW => (tr("Situs yang tidak ditidurkan"), tr("Alamat situs, misalnya spotify.com"), tr("Tambah")),
                    SEARCH_NEW => (tr("Mesin pencari sendiri"), tr("Alamat pencarian, dengan %s di tempat kata kunci"), tr("Simpan")),
                    IDM_NEW => ("New Accelerated Download", "Paste HTTP or HTTPS link (IDM multi-segment)", "Download"),
                    TR_SITE_NEW => ("Always Translate Site", "Website domain, e.g. example.jp (includes subpages)", "Add"),
                    TR_NEVER_NEW => ("Never Translate Site", "Website domain, e.g. github.com (includes subdomains)", "Exclude"),
                    PLAYER_URL => ("Open Stream URL", "Paste MP4, WEBM, HLS (.m3u8), or DASH (.mpd) link", "Play"),
                    EPUB_SEARCH => ("Search in Book", "Enter a word or phrase to find across all chapters", "Search"),
                    NOTE_NEW => ("New Notebook", "Enter a name for your local-first notebook", "Create"),
                    MARK_NAME => (tr("Ganti nama bookmark"), tr("Nama"), tr("Simpan")),
                    FOLDER_NEW => (tr("Folder baru"), tr("Nama folder"), tr("Buat")),
                    FOLDER_NAME => (tr("Ganti nama folder"), tr("Nama folder"), tr("Simpan")),
                    _ => (tr("Ganti nama grup"), tr("Nama grup"), tr("Simpan")),
                };
                c.round2(&rect(-s(4), -s(6), p.w + s(8), s(10)), s(2), ga, gb);
                c.text(head, &rect(s(20), s(9), p.w - s(40), s(24)), &self.fonts.title, k.text, LEFT);
                c.text(label, &rect(s(22), s(34), p.w - s(40), s(16)), &self.fonts.small, k.dim, LEFT);
                let b = self.ask_buttons(p);
                for (i, rect_b) in b.iter().enumerate() {
                    let on = p.sel == i as i32;
                    if on {
                        c.round2(&inset(rect_b, -s(3)), s(22), 0x60 << 24 | ga & 0xffffff, 0x60 << 24 | gb & 0xffffff);
                    }
                    if i == 1 {
                        c.round2(rect_b, s(19), ga, gb);
                    } else {
                        c.round(rect_b, s(19), op(k.hover));
                    }
                    c.text(if i == 1 { ok } else { tr("Batal") }, rect_b, &self.fonts.semi, if i == 1 { 0xffffff } else { k.text }, CENTER);
                }
            }
            Kind::AddVault { .. } => {
                c.round2(&rect(-s(4), -s(6), p.w + s(8), s(10)), s(2), ga, gb);
                c.text("Add login", &rect(s(20), s(9), p.w - s(40), s(24)), &self.fonts.title, k.text, LEFT);
                c.text("Website or origin", &rect(s(22), s(34), p.w - s(40), s(16)), &self.fonts.small, k.dim, LEFT);
                c.text("Username or email", &rect(s(22), s(104), p.w - s(40), s(16)), &self.fonts.small, k.dim, LEFT);
                c.text("Password", &rect(s(22), s(174), p.w - s(40), s(16)), &self.fonts.small, k.dim, LEFT);
                let b = self.ask_buttons(p);
                for (i, rect_b) in b.iter().enumerate() {
                    let on = p.sel == i as i32;
                    if on {
                        c.round2(&inset(rect_b, -s(3)), s(22), 0x60 << 24 | ga & 0xffffff, 0x60 << 24 | gb & 0xffffff);
                    }
                    if i == 1 {
                        c.round2(rect_b, s(19), ga, gb);
                    } else {
                        c.round(rect_b, s(19), op(k.hover));
                    }
                    c.text(if i == 1 { "Save" } else { "Cancel" }, rect_b, &self.fonts.semi, if i == 1 { 0xffffff } else { k.text }, CENTER);
                }
            }
            Kind::AddMark { .. } => {
                c.round2(&rect(-s(4), -s(6), p.w + s(8), s(10)), s(2), ga, gb);
                c.text(tr("Tambah bookmark"), &rect(s(20), s(9), p.w - s(40), s(24)), &self.fonts.title, k.text, LEFT);
                c.text(tr("Nama"), &rect(s(22), s(34), p.w - s(40), s(16)), &self.fonts.small, k.dim, LEFT);
                c.text(tr("Alamat"), &rect(s(22), s(104), p.w - s(40), s(16)), &self.fonts.small, k.dim, LEFT);
                let b = self.ask_buttons(p);
                for (i, rect_b) in b.iter().enumerate() {
                    let on = p.sel == i as i32;
                    if on {
                        c.round2(&inset(rect_b, -s(3)), s(22), 0x60 << 24 | ga & 0xffffff, 0x60 << 24 | gb & 0xffffff);
                    }
                    if i == 1 {
                        c.round2(rect_b, s(19), ga, gb);
                    } else {
                        c.round(rect_b, s(19), op(k.hover));
                    }
                    c.text(tr(if i == 1 { "Simpan" } else { "Batal" }), rect_b, &self.fonts.semi, if i == 1 { 0xffffff } else { k.text }, CENTER);
                }
            }
            Kind::Keys { act, chord, note } => {
                c.round2(&rect(-s(4), -s(6), p.w + s(8), s(10)), s(2), ga, gb);
                c.text(tr(keys::ACTS[*act].label), &rect(s(20), s(14), p.w - s(40), s(26)), &self.fonts.title, k.text, LEFT);
                let line = rect(s(22), s(42), p.w - s(44), s(20));
                if note.is_empty() {
                    c.text(tr("Tekan kombinasi tombol yang baru"), &line, &self.fonts.small, k.dim, LEFT);
                } else {
                    c.text("\u{E7BA}", &RECT { right: line.left + s(16), ..line }, &self.fonts.icon, 0xe0263c, CENTER);
                    c.text(note, &RECT { left: line.left + s(24), ..line }, &self.fonts.small, k.text, LEFT);
                }
                let names = keys::names(*chord);
                let wide: Vec<i32> = names.iter().map(|n| (c.text_width(n, &self.fonts.title) + s(28)).max(s(46))).collect();
                let mut x = (p.w - wide.iter().sum::<i32>() - (wide.len() as i32 - 1) * s(8)) / 2;
                for (name, w) in names.iter().zip(wide) {
                    self.key_cap(&c, rect(x, s(82), w, s(42)), name, &self.fonts.title);
                    x += w + s(8);
                }
                let b = self.key_buttons(p);
                let n = if *chord == keys::ACTS[*act].main { 2 } else { 3 };
                for (i, r) in b.iter().enumerate().take(n) {
                    if p.sel == i as i32 {
                        c.round2(&inset(r, -s(3)), s(22), 0x60 << 24 | ga & 0xffffff, 0x60 << 24 | gb & 0xffffff);
                    }
                    if i == 1 {
                        c.round2(r, s(19), ga, gb);
                    } else {
                        c.round(r, s(19), op(k.hover));
                    }
                    c.text(tr(["Batal", "Simpan", "Kembalikan bawaan"][i]), r, &self.fonts.semi, if i == 1 { 0xffffff } else { k.text }, CENTER);
                }
            }
            Kind::Ask(text, ok, ev, cancel) => {
                c.round2(&rect(-s(4), -s(6), p.w + s(8), s(10)), s(2), ga, gb);
                self.chip(&c, s(22), s(24) + s(22), s(44), if ev.is_some() { "\u{E7BA}" } else { "\u{E946}" });
                c.para(text, &RECT { left: s(84), top: s(30), right: p.w - s(24), bottom: p.h - s(66) }, &self.fonts.bold, k.text);
                let b = self.ask_buttons(p);
                for (i, rect_b) in b.iter().enumerate() {
                    if i == 0 && !cancel {
                        continue;
                    }
                    let on = p.sel == i as i32;
                    if on {
                        c.round2(&inset(rect_b, -s(3)), s(22), 0x60 << 24 | ga & 0xffffff, 0x60 << 24 | gb & 0xffffff);
                    }
                    if i == 1 {
                        c.round2(rect_b, s(19), ga, gb);
                    } else {
                        c.round(rect_b, s(19), op(k.hover));
                    }
                    c.text(tr(if i == 1 { ok } else { "Batal" }), rect_b, &self.fonts.semi, if i == 1 { 0xffffff } else { k.text }, CENTER);
                }
            }
        }
        buf.copy_to(dc, 0, 0);
    }
}
