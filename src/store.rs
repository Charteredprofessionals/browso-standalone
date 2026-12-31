//! Stored data (settings, bookmarks, history, session), the address parser, and the block list.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HISTORY_MAX: usize = 5000;

pub const ENGINES: [(&str, &str); 5] = [
    ("Google", "https://www.google.com/search?q="),
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave", "https://search.brave.com/search?q="),
    ("Ecosia", "https://www.ecosia.org/search?q="),
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub engine: usize,
    pub adblock: bool,
    /// Seconds before an inactive tab is put to sleep.
    pub sleep_secs: u64,
    /// Minutes before a sleeping tab is dropped from memory entirely. 0 = never.
    pub discard_min: u64,
    pub restore: bool,
    pub bookmark_bar: bool,
    /// The bookmarks bar only shows on the start page.
    pub bar_home: bool,
    /// "tema:N" or "file:file-name" in the data folder.
    pub wallpaper: String,
    pub accent: usize,
    /// 0 = follow Windows, 1 = dark, 2 = light.
    pub mode: u8,
    /// The Crater wallpaper follows memory use and the time of day.
    pub live_wall: bool,
    /// MB; above this, other tabs are put to sleep at once. 0 = no limit.
    pub mem_limit: u64,
    /// Minutes until an Ember tab burns out.
    pub burn_min: u64,
    /// Index in `lang::LANGS`; 0 = English.
    pub lang: usize,
    /// Index in `ui::DNS`, and a DoH address typed by the user.
    pub dns: usize,
    pub dns_own: String,
    /// Ask GitHub whether there is a new version.
    pub updates: bool,
    /// The first-run welcome has been completed.
    pub welcomed: bool,
    /// Tabs line up downwards on the left side.
    pub side_tabs: bool,
    /// The vertical tabs stay closed until the cursor touches the edge of the window.
    pub side_shut: bool,
    /// A shorter tab bar and toolbar.
    pub compact: bool,
    /// Visible toolbar buttons, one bit per button (in the order of `ui::TOOLS`).
    pub tools: u32,
    /// Visible parts of the start page, one bit per part (in the order of `ui::HOMES`).
    pub home: u32,
    /// Sites whose tabs are never put to sleep, including their subdomains.
    pub awake: Vec<String>,
    /// Vertical tabs show only icons, and widen when the cursor touches them.
    pub side_slim: bool,
    /// Target language for translation; empty = same as the interface.
    pub tr_lang: String,
    /// The translate button appears when text on a page is selected.
    pub tr_quick: bool,
    /// Automatically translate every website (main page and subpages) into `tr_lang`.
    #[serde(default)]
    pub tr_auto: bool,
    /// Sites always auto-translated into `tr_lang` (matches subdomains), even when `tr_auto` is off.
    #[serde(default)]
    pub tr_sites: Vec<String>,
    /// Sites excluded from auto-translation (matches subdomains).
    #[serde(default)]
    pub tr_never: Vec<String>,
    /// The web cache is not written to disk, which reduces writes to the SSD.
    pub ram_cache: bool,
    /// Copy bookmarks, history, and settings to the user's Google Drive. Off unless turned on.
    pub drive_sync: bool,
    /// The bookmarks bar shows only logos, without names. Folders keep their names.
    pub mark_icons: bool,
    /// Video and sound on a page wait until the user touches the page.
    pub no_autoplay: bool,
    /// Shortcuts the user changed: a name from `keys::ACTS` and the new keys.
    pub keys: Vec<(String, u32)>,
    /// Destination folder for downloads; empty = "Browso Downloads" inside the Windows Downloads folder.
    pub downloads: String,
    /// Ask where to save each file.
    pub ask_dl: bool,
    /// The web engine draws without the graphics card.
    pub no_gpu: bool,
    /// Sites without a dark mode are darkened while Madify itself is dark.
    pub web_dark: bool,
    /// Menu icons use the theme color instead of one color each.
    pub plain_icons: bool,
    /// Websites may not ask for or show notifications.
    pub no_notes: bool,
    /// Origins the user allowed to show notifications.
    pub notes: Vec<String>,
    /// Search addresses added by the user, with `%s` where the words go.
    pub searches: Vec<String>,
    /// The one from `searches` in use; empty = `engine`.
    pub search_own: String,
    /// The address box does not complete site names.
    pub no_complete: bool,
    /// Size of Madify's own interface in percent; web pages have their own zoom.
    pub scale: u32,
    /// Internal pages & Settings visual style: 0 = Classic (gradient/pill), 1 = Minimal (editorial, matches Browso Notes), 2 = Safari (macOS Sequoia glass, default).
    #[serde(default = "default_ui_style")]
    pub ui_style: u8,
    // --- IDM / Download Manager ---
    /// Parallel byte-range connections for IDM-accelerated downloads (1..=16).
    #[serde(default = "default_dl_segments")]
    pub dl_segments: usize,
    /// Global IDM download speed limit in KB/s (`0` = unlimited).
    #[serde(default)]
    pub dl_speed_limit_kbps: u64,
    /// Enable Media Grabber sniffing for MP4/WebM/HLS/DASH streams.
    #[serde(default = "default_true")]
    pub media_grab: bool,
    /// Automatically open the Downloads page when starting a `dl:` download.
    #[serde(default = "default_true")]
    pub dl_show_page: bool,
    /// Auto-open finished audio/video downloads in Browso Media Player.
    #[serde(default)]
    pub dl_auto_play: bool,
    // --- Media Player (`browso://player`) ---
    /// Default volume percentage (25..=150; >100 uses WebAudio gain boost).
    #[serde(default = "default_player_volume")]
    pub player_volume: u8,
    /// Default playback speed index into `PLAYER_SPEEDS`.
    #[serde(default = "default_player_speed")]
    pub player_speed: u8,
    /// Default video fit mode: 0 = Fit (contain), 1 = Fill (cover), 2 = Stretch (fill).
    #[serde(default)]
    pub player_fit: u8,
    /// Default loop mode: 0 = Off, 1 = All, 2 = One.
    #[serde(default)]
    pub player_loop: u8,
    /// Automatically start playback when opening a media file or stream.
    #[serde(default = "default_true")]
    pub player_autoplay: bool,
    // --- EPUB Reader (`browso://epub`) ---
    /// Default font family index: 0 = Serif (Georgia), 1 = Sans (Segoe UI), 2 = Mono (Consolas).
    #[serde(default)]
    pub epub_font: u8,
    /// Default body font size index into `EPUB_SIZES`.
    #[serde(default = "default_epub_size")]
    pub epub_size: u8,
    /// Default paragraph spacing: 0 = Compact, 1 = Normal, 2 = Relaxed.
    #[serde(default = "default_epub_spacing")]
    pub epub_spacing: u8,
    /// Default two-page spread mode on wide windows (Apple Books layout).
    #[serde(default = "default_true")]
    pub epub_spread: bool,
}

pub const DL_SEGMENTS: [usize; 5] = [1, 2, 4, 8, 16];
pub const DL_SPEED_LIMITS_KBPS: [u64; 5] = [0, 512, 1024, 5120, 10240];
pub const PLAYER_VOLUMES: [u8; 5] = [25, 50, 75, 100, 150];
pub const PLAYER_SPEEDS: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];
pub const EPUB_SIZES: [i32; 5] = [15, 17, 19, 22, 26];

fn default_true() -> bool { true }
fn default_ui_style() -> u8 { 2 }
fn default_dl_segments() -> usize { 8 }
fn default_player_volume() -> u8 { 100 }
fn default_player_speed() -> u8 { 1 }
fn default_epub_size() -> u8 { 2 }
fn default_epub_spacing() -> u8 { 1 }

/// Buttons visible from the start: forward through extensions + Downloads (`1 << 9`).
pub const TOOLS_DEFAULT: u32 = 0x27f;

/// Every part of the start page except the 12-hour clock.
pub const HOME_DEFAULT: u32 = 0b11101;

impl Default for Settings {
    fn default() -> Self {
        Self {
            engine: 0,
            adblock: true,
            sleep_secs: 30,
            discard_min: 0,
            restore: true,
            bookmark_bar: true,
            bar_home: false,
            wallpaper: "wall:aurora-glass".into(),
            accent: 2,
            mode: 0,
            live_wall: true,
            mem_limit: 800,
            burn_min: 10,
            lang: 0,
            dns: 0,
            dns_own: String::new(),
            updates: true,
            welcomed: false,
            side_tabs: false,
            side_shut: false,
            compact: false,
            tools: TOOLS_DEFAULT,
            home: HOME_DEFAULT,
            awake: Vec::new(),
            side_slim: false,
            tr_lang: String::new(),
            tr_quick: false,
            tr_auto: false,
            tr_sites: Vec::new(),
            tr_never: Vec::new(),
            ram_cache: false,
            drive_sync: false,
            mark_icons: false,
            no_autoplay: false,
            keys: Vec::new(),
            downloads: String::new(),
            ask_dl: false,
            no_gpu: false,
            web_dark: false,
            plain_icons: false,
            no_notes: false,
            notes: Vec::new(),
            searches: Vec::new(),
            search_own: String::new(),
            no_complete: false,
            scale: 100,
            ui_style: 2,
            dl_segments: 8,
            dl_speed_limit_kbps: 0,
            media_grab: true,
            dl_show_page: true,
            dl_auto_play: false,
            player_volume: 100,
            player_speed: 1,
            player_fit: 0,
            player_loop: 0,
            player_autoplay: true,
            epub_font: 0,
            epub_size: 2,
            epub_spacing: 1,
            epub_spread: true,
        }
    }
}

impl Settings {
    /// Place on the list of the user's own search engine in use.
    pub fn own_search(&self) -> Option<usize> {
        self.searches.iter().position(|u| *u == self.search_own)
    }

    /// Whether a web URL should be auto-translated into `self.tr_lang` on load.
    pub fn tr_auto_match(&self, url: &str) -> bool {
        let low = url.to_ascii_lowercase();
        if !low.starts_with("http://") && !low.starts_with("https://") {
            return false;
        }
        let host = host_of(url);
        if host.is_empty() || host.ends_with(".browso.local") {
            return false;
        }
        if on_site(&self.tr_never, url) {
            return false;
        }
        // Never auto-translate verification, sign-in, or translator pages (also avoids background
        // translate.googleapis.com bursts while the user searches or completes a challenge).
        let is_google = host == "google.com" || host.ends_with(".google.com") || host.starts_with("www.google.");
        if host == "accounts.google.com"
            || host == "translate.google.com"
            || host == "consent.google.com"
            || host.contains("recaptcha")
            || (is_google && (low.contains("/sorry") || low.contains("/search")))
        {
            return false;
        }
        self.tr_auto || on_site(&self.tr_sites, url)
    }
    pub fn search_base(&self) -> &str {
        match self.own_search() {
            Some(i) => &self.searches[i],
            None => ENGINES.get(self.engine).unwrap_or(&ENGINES[0]).1,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[derive(Default)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    /// Folder name, empty when outside any folder. A folder exists as long as it has content.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub time: u64,
}

/// One tab saved for the session: address, title, and whether it is pinned or in a color group.
#[derive(Clone, Serialize, Deserialize)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub group: u8,
}

/// Tab group: color (1..=6), name, and whether it is collapsed.
#[derive(Clone, Serialize, Deserialize)]
pub struct Group {
    pub color: u8,
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    pub active: usize,
    #[serde(default)]
    pub groups: Vec<Group>,
}

/// Last window position: left, top, right, bottom, and whether it was maximized.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place(pub i32, pub i32, pub i32, pub i32, pub bool);

/// Package family name when Madify was installed from the Microsoft Store (MSIX), otherwise None.
pub fn package() -> Option<String> {
    let (mut b, mut n) = ([0u16; 128], 128u32);
    let r = unsafe {
        windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName(&mut n, Some(windows::core::PWSTR(b.as_mut_ptr())))
    };
    (r.0 == 0 && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
}

/// The base data folder (the main profile). Named profiles are nested under `profiles/`.
fn base_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("BROWSO_DATA").or_else(|| std::env::var_os("MADIFY_DATA")) {
        return d.into();
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()));
    // Store package: Windows does not redirect LocalState, so Madify and WebView2 see the same files.
    if let Some(p) = package() {
        return local.join("Packages").join(p).join("LocalState");
    }
    // Portable mode: a "data" folder next to madify.exe.
    if let Some(d) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("data"))) {
        if d.is_dir() {
            return d;
        }
    }
    local.join("Browso")
}

/// Strip unsafe characters from a profile name (prevents leaving the folder, limits the length).
pub fn clean_profile(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(40)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Data folder of a profile. `None`, empty, or "default" means the main profile (the base).
pub fn data_dir_for(profile: Option<&str>) -> PathBuf {
    let base = base_dir();
    if let Some(name) = profile {
        let clean = clean_profile(name);
        if !clean.is_empty() && clean != "default" {
            // Windows ignores letter case: "work" and "Work" are the same folder, so use the spelling that already
            // exists to keep two processes from opening the same data.
            let known = profiles().into_iter().find(|p| p.to_lowercase() == clean.to_lowercase());
            return base.join("profiles").join(known.unwrap_or(clean));
        }
    }
    base
}

/// Names of the existing named profiles (besides the main one), sorted alphabetically.
pub fn profiles() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(base_dir().join("profiles"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    v.sort();
    v
}

pub fn load<T: DeserializeOwned>(dir: &Path, name: &str) -> Option<T> {
    let path = dir.join(name);
    let raw = std::fs::read(&path).ok()?;
    match serde_json::from_slice(&raw) {
        Ok(v) => Some(v),
        Err(_) => {
            // Never overwrite a damaged file silently: keep a copy.
            let _ = std::fs::rename(&path, dir.join(format!("{name}.rusak")));
            None
        }
    }
}

/// Write to a temporary file and then swap, so that the old data is safe if this fails halfway.
pub fn save<T: Serialize + ?Sized>(dir: &Path, name: &str, value: &T) -> bool {
    match serde_json::to_vec(value) {
        Ok(raw) => save_bytes(dir, name, &raw),
        Err(_) => false,
    }
}

fn save_bytes(dir: &Path, name: &str, raw: &[u8]) -> bool {
    let tmp = dir.join(format!("{name}.tmp"));
    std::fs::write(&tmp, raw)
        .and_then(|_| std::fs::rename(&tmp, dir.join(name)))
        .is_ok()
}

/// Coalescing background persistence queue so UI-thread toggles never block on disk I/O.
struct PersistState {
    pending: std::collections::HashMap<(PathBuf, String), Vec<u8>>,
    order: std::collections::VecDeque<(PathBuf, String)>,
    in_flight: usize,
}

fn persist_queue() -> &'static std::sync::Arc<(std::sync::Mutex<PersistState>, std::sync::Condvar, std::sync::Condvar)> {
    use std::sync::{Arc, Condvar, Mutex, OnceLock};
    static Q: OnceLock<Arc<(Mutex<PersistState>, Condvar, Condvar)>> = OnceLock::new();
    Q.get_or_init(|| {
        let q = Arc::new((
            Mutex::new(PersistState {
                pending: std::collections::HashMap::new(),
                order: std::collections::VecDeque::new(),
                in_flight: 0,
            }),
            Condvar::new(), // work available
            Condvar::new(), // flushed
        ));
        let wq = q.clone();
        let _ = std::thread::Builder::new().name("browso-persist".into()).spawn(move || loop {
            let item = {
                let (lock, work_cv, done_cv) = &*wq;
                let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                while st.order.is_empty() {
                    if st.in_flight == 0 {
                        done_cv.notify_all();
                    }
                    st = work_cv.wait(st).unwrap_or_else(|e| e.into_inner());
                }
                let key = st.order.pop_front().unwrap();
                let bytes = st.pending.remove(&key);
                st.in_flight += 1;
                bytes.map(|b| (key, b))
            };
            if let Some(((dir, name), bytes)) = item {
                let _ = save_bytes(&dir, &name, &bytes);
            }
            let (lock, _, done_cv) = &*wq;
            let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
            st.in_flight = st.in_flight.saturating_sub(1);
            if st.order.is_empty() && st.in_flight == 0 {
                done_cv.notify_all();
            }
        });
        q
    })
}

/// Queue an atomic JSON save on the background `browso-persist` thread, coalescing duplicate writes.
pub fn save_async<T: Serialize + ?Sized>(dir: &Path, name: &str, value: &T) -> bool {
    let Ok(raw) = serde_json::to_vec(value) else { return false };
    let (lock, work_cv, _) = &**persist_queue();
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    let key = (dir.to_path_buf(), name.to_string());
    if !st.pending.contains_key(&key) {
        st.order.push_back(key.clone());
    }
    st.pending.insert(key, raw);
    work_cv.notify_one();
    true
}

/// Wait until every queued background save has been atomically committed to disk.
pub fn flush_persist() {
    let (lock, _, done_cv) = &**persist_queue();
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    while !st.order.is_empty() || st.in_flight > 0 {
        st = done_cv.wait(st).unwrap_or_else(|e| e.into_inner());
    }
}

/// Encrypt data with DPAPI (only the same Windows account can open it). For the Google refresh token.
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let mut input = data.to_vec();
    let indata = CRYPT_INTEGER_BLOB { cbData: input.len() as u32, pbData: input.as_mut_ptr() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&indata, windows::core::PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

/// Open data encrypted by `protect`.
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let mut input = data.to_vec();
    let indata = CRYPT_INTEGER_BLOB { cbData: input.len() as u32, pbData: input.as_mut_ptr() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&indata, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn encode_query(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Turn what the user typed into a URL, or into a search when it is not an address. Pasted text becomes one line:
/// an address broken across lines is joined again, a sentence gets spaces.
pub fn one_line(t: &str) -> String {
    let t: String = t.trim().chars().take(32_000).collect();
    let lower = t.to_ascii_lowercase();
    let glue = if lower.starts_with("http://") || lower.starts_with("https://") { "" } else { " " };
    t.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(glue)
}

/// `base`: see `search`.
pub fn resolve(input: &str, base: &str) -> String {
    let text = input.trim();
    let lower = text.to_ascii_lowercase();
    if ["http://", "https://", "file:///", "browso://", "madify://", "view-source:", "chrome-extension://"].iter().any(|p| lower.starts_with(p))
        || lower == "about:blank"
    {
        return text.to_string();
    }
    let b = text.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        let path = text.replace('\\', "/").replace('%', "%25").replace(' ', "%20").replace('#', "%23");
        return format!("file:///{path}");
    }
    if !text.contains(char::is_whitespace) {
        let host_port = text.split(['/', '?', '#']).next().unwrap_or("");
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (host_port, None),
        };
        let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok());
        let local = host.eq_ignore_ascii_case("localhost");
        let ip = host.parse::<std::net::Ipv4Addr>().is_ok();
        let tld_ok = host.rsplit_once('.').is_some_and(|(name, tld)| {
            !name.is_empty() && tld.chars().count() >= 2 && tld.chars().all(|c| c.is_alphabetic() || c == '-')
                || tld.starts_with("xn--")
        });
        let chars_ok = !host.starts_with('.')
            && !host.contains("..")
            && host.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.' || c == '_');
        if port_ok && (local || ip) {
            return format!("http://{text}");
        }
        if port_ok && chars_ok && tld_ok {
            return format!("https://{text}");
        }
    }
    search(text, base)
}

/// Search address for `text`, even when it looks like a site address. `base` comes from `Settings::search_base`:
/// the words replace `%s`, or go at the end when there is none.
pub fn search(text: &str, base: &str) -> String {
    let words = encode_query(text.trim());
    match base.split_once("%s") {
        // The words may be part of a path, where `+` is not a space.
        Some((a, b)) => format!("{a}{}{b}", words.replace('+', "%20")),
        None => format!("{base}{words}"),
    }
}

/// Tidy up a search address typed by the user, with `%s` where the words go. None when it cannot be used.
pub fn search_template(t: &str) -> Option<String> {
    let mut t = t.trim().replace("{searchTerms}", "%s");
    if t.ends_with('=') && !t.contains("%s") {
        t.push_str("%s");
    }
    // Words in the site name would send every search to a different site.
    let (site, words) = t.split_once("%s")?;
    let site = resolve(site, "");
    let good = (site.starts_with("http://") || site.starts_with("https://"))
        && !host_of(&site).is_empty()
        && site.split_once("://").is_some_and(|x| x.1.contains(['/', '?']))
        && !(site.clone() + words).contains(|c: char| c.is_whitespace() || c.is_control());
    good.then(|| format!("{site}%s{words}"))
}

/// Complete the start of a site name with a site the user knows: bookmarked, or visited more than once.
/// Returns the completed text and the address to open.
pub fn complete(q: &str, marks: &[Bookmark], history: &[Visit]) -> Option<(String, String)> {
    if q.len() < 2 || !q.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b)) {
        return None;
    }
    let low = q.to_ascii_lowercase();
    // Name, address of the site, and how well the user knows it.
    let mut known: Vec<(&str, &str, u32)> = Vec::new();
    // The newest visit comes first, so its address wins between http and https.
    let all = history.iter().rev().map(|v| (v.url.as_str(), 1)).chain(marks.iter().map(|m| (m.url.as_str(), 2)));
    for (url, worth) in all {
        let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { continue };
        let full = rest.split(['/', '?', '#']).next().unwrap_or("");
        let name = if low.starts_with("www") { full } else { full.strip_prefix("www.").unwrap_or(full) };
        if name.len() <= low.len() || !name.starts_with(&low) || full.contains('@') {
            continue;
        }
        match known.iter_mut().find(|k| k.0 == name) {
            Some(k) => k.2 += worth,
            None => known.push((name, &url[..url.len() - rest.len() + full.len()], worth)),
        }
    }
    let mut best: Option<(&str, &str, u32)> = None;
    for k in known {
        if k.2 >= 2 && best.is_none_or(|b| k.2 > b.2) {
            best = Some(k);
        }
    }
    best.map(|(name, site, _)| (format!("{q}{}", &name[q.len()..]), format!("{site}/")))
}

/// Ctrl+Enter in the address box: "site" becomes https://www.site.com. None when it is not one plain word.
pub fn dotcom(text: &str) -> Option<String> {
    let t = text.trim();
    let ok = !t.is_empty() && !t.starts_with('-') && !t.ends_with('-') && t.chars().all(|c| c.is_alphanumeric() || c == '-');
    ok.then(|| format!("https://www.{}.com", t.to_lowercase()))
}

pub fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |x| x.1);
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = auth.rsplit_once('@').map_or(auth, |x| x.1);
    host.split(':').next().unwrap_or("")
}

/// Site name from user input or a page address, without `www.`. None when it is not a site name.
pub fn site_of(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase();
    let t = if t.contains("://") { t } else { format!("https://{t}") };
    let h = host_of(&t).trim_start_matches("*.").trim_start_matches("www.").trim_matches('.').to_string();
    let ok = (h.contains('.') || h == "localhost") && h.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'));
    ok.then_some(h)
}

/// Whether this address belongs to one of the listed sites, or to a subdomain of one.
pub fn on_site(list: &[String], url: &str) -> bool {
    if list.is_empty() {
        return false;
    }
    let h = host_of(url).to_lowercase();
    list.iter().any(|d| h == *d || h.strip_suffix(d.as_str()).is_some_and(|r| r.ends_with('.')))
}

/// Third-party ad and tracker domains. Blocking them saves memory and data.
pub const BLOCKED: &[&str] = &[
    "doubleclick.net", "googlesyndication.com", "googleadservices.com", "google-analytics.com",
    "adservice.google.com", "amazon-adsystem.com", "adnxs.com", "adsrvr.org", "criteo.com",
    "criteo.net", "taboola.com", "outbrain.com", "rubiconproject.com", "pubmatic.com", "openx.net",
    "casalemedia.com", "scorecardresearch.com", "quantserve.com", "moatads.com", "adform.net",
    "smartadserver.com", "bidswitch.net", "yieldmo.com", "sharethrough.com", "3lift.com",
    "teads.tv", "mgid.com", "revcontent.com", "propellerads.com", "popads.net", "popcash.net",
    "adsterra.com", "exoclick.com", "hotjar.com", "mouseflow.com", "fullstory.com",
    "crazyegg.com", "chartbeat.com", "adcolony.com", "serving-sys.com", "media.net",
    "zedo.com", "adroll.com", "demdex.net", "bluekai.com", "innity.com", "innity.net",
    "googletagservices.com", "googletagmanager.com", "app-measurement.com", "branch.io", "amplitude.com",
    "mixpanel.com", "segment.io", "segment.com", "heapanalytics.com", "kissmetrics.com", "ads-twitter.com",
    "static.ads-twitter.com", "analytics.tiktok.com", "ads.tiktok.com", "pixel.spotify.com",
    "adeventtracker.spotify.com", "analytics.spotify.com", "ads.yahoo.com", "advertising.com",
    // Additional ad exchanges and networks (broader coverage, Brave style).
    "2mdn.net", "indexww.com", "contextweb.com", "lijit.com", "sonobi.com", "spotxchange.com",
    "spotx.tv", "adsafeprotected.com", "adsymptotic.com", "agkn.com", "rlcdn.com", "crwdcntrl.net",
    "everesttech.net", "gumgum.com", "districtm.io", "sharethrough.com", "yieldlab.net",
    "improvedigital.com", "onetag.com", "richaudience.com", "adyoulike.com", "connatix.com",
    "vidazoo.com", "aniview.com", "primis.tech", "smaato.net", "inmobi.com", "applovin.com",
    "vungle.com", "chartboost.com", "mopub.com", "tapad.com", "liadm.com", "id5-sync.com",
    "pubnative.net", "adkernel.com", "smartclip.net", "adtelligent.com", "yieldmo.com",
    // Additional trackers and analytics.
    "clarity.ms", "mc.yandex.ru", "matomo.cloud", "stats.wp.com", "quantcast.com",
    "cxense.com", "permutive.com", "tynt.com", "parsely.com", "nr-data.net", "bugsnag.com",
    // Popunders and aggressive ads.
    "juicyads.com", "trafficjunky.com", "hilltopads.net", "clickadu.com", "a-mo.net",
    "admaven.com", "mgid.net", "revcontent.net",
];

/// The file of a saved site logo (favicon), so that bookmarks keep their logo after reopening.
pub fn icon_file(dir: &Path, host: &str) -> PathBuf {
    let folder = dir.join("ikon");
    let _ = std::fs::create_dir_all(&folder);
    let safe: String = host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    folder.join(format!("{safe}.png"))
}

/// Scripts of an ad network that changes its domain all the time but keeps the shape of its addresses. They cover the
/// page or send the whole tab to an advertiser. `#` stands for 32 characters, checked again in `is_ad_script`.
pub const AD_SCRIPTS: [&str; 3] = ["*://*/?/#", "*://*/??/#", "*://*/#/invoke.js"];

/// `/22/<32 hex digits>` or `/<32 hex digits>/invoke.js`, loaded from another site than `page`.
pub fn is_ad_script(url: &str, page: &str) -> bool {
    let key = |s: &str| s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let path: Vec<&str> = url.split_once("://").map_or("", |x| x.1).split('/').skip(1).collect();
    let shape = match path[..] {
        [k, "invoke.js"] => key(k),
        [n, k] => matches!(n.len(), 1 | 2) && n.bytes().all(|b| b.is_ascii_digit()) && key(k),
        _ => false,
    };
    let base = |h: &str| h.rsplitn(3, '.').take(2).collect::<Vec<_>>().join(".");
    shape && base(host_of(url)) != base(host_of(page))
}

pub fn is_blocked(url: &str) -> bool {
    let host = host_of(url).to_ascii_lowercase();
    BLOCKED.iter().any(|d| host == *d || host.strip_suffix(d).is_some_and(|p| p.ends_with('.')))
}

/// One row in the bookmark list. The number is the bookmark's index; for a folder, that of its first bookmark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Up,
    Folder(usize, usize),
    Mark(usize),
}

/// The content of folder `dir`, or the top level when empty: a folder appears where its first bookmark is.
pub fn entries(marks: &[Bookmark], dir: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    if !dir.is_empty() {
        out.push(Entry::Up);
        out.extend((0..marks.len()).filter(|i| marks[*i].folder == dir).map(Entry::Mark));
        return out;
    }
    let mut at: std::collections::HashMap<&str, usize> = Default::default();
    for (i, m) in marks.iter().enumerate() {
        if m.folder.is_empty() {
            out.push(Entry::Mark(i));
        } else if let Some(Entry::Folder(_, n)) = at.get(m.folder.as_str()).and_then(|k| out.get_mut(*k)) {
            *n += 1;
        } else {
            at.insert(&m.folder, out.len());
            out.push(Entry::Folder(i, 1));
        }
    }
    out
}

/// Bookmarks whose title or address contains every word of `words`, from all folders.
pub fn seek_marks(marks: &[Bookmark], words: &str) -> Vec<Entry> {
    let words = words.to_lowercase();
    let words: Vec<&str> = words.split_whitespace().collect();
    let fits = |m: &Bookmark| {
        let (t, u) = (m.title.to_lowercase(), m.url.to_lowercase());
        words.iter().all(|w| t.contains(w) || u.contains(w))
    };
    (0..marks.len()).filter(|i| fits(&marks[*i])).map(Entry::Mark).collect()
}

/// Move a bookmark to the end of folder `to`, without moving the folder itself. Empty: take it out of its folder.
pub fn move_mark(marks: &mut Vec<Bookmark>, i: usize, to: String) {
    let mut m = marks.remove(i);
    let near = if to.is_empty() { &m.folder } else { &to };
    let at = marks.iter().rposition(|b| b.folder == *near).map_or(i, |k| k + 1);
    m.folder = to;
    marks.insert(at, m);
}

/// Drag bookmark `from` to the place of bookmark `to`; `whole`: its whole folder moves along. Returns the new
/// position.
pub fn shift_mark(marks: &mut Vec<Bookmark>, from: usize, to: usize, whole: bool) -> usize {
    let folder = marks[from].folder.clone();
    if !whole && !folder.is_empty() {
        // Inside a folder: its content trades places, the folder itself stays put.
        let at: Vec<usize> = (0..marks.len()).filter(|i| marks[*i].folder == folder).collect();
        let (Some(a), Some(b)) = (at.iter().position(|i| *i == from), at.iter().position(|i| *i == to)) else { return from };
        let mut k = a;
        while k != b {
            let n = if b > k { k + 1 } else { k - 1 };
            marks.swap(at[k], at[n]);
            k = n;
        }
        return to;
    }
    let mine = |i: usize, m: &Bookmark| if whole { m.folder == folder } else { i == from };
    if mine(to, &marks[to]) {
        return from;
    }
    let before = (0..to).filter(|i| !mine(*i, &marks[*i])).count();
    let at = before + (to > from) as usize;
    let (mut block, mut rest) = (Vec::new(), Vec::new());
    for (i, m) in std::mem::take(marks).into_iter().enumerate() {
        if if whole { m.folder == folder } else { i == from } { block.push(m) } else { rest.push(m) }
    }
    rest.splice(at..at, block);
    *marks = rest;
    at
}

/// Find suggestions for the address box: bookmarks first, then recent history.
pub fn suggest(q: &str, marks: &[Bookmark], history: &[Visit], max: usize) -> Vec<Bookmark> {
    let q = q.trim().to_lowercase();
    let mut out: Vec<Bookmark> = Vec::new();
    if q.is_empty() {
        return out;
    }
    let all = marks
        .iter()
        .map(|b| (&b.url, &b.title))
        .chain(history.iter().rev().map(|v| (&v.url, &v.title)));
    for (url, title) in all {
        if (url.to_lowercase().contains(&q) || title.to_lowercase().contains(&q))
            && !out.iter().any(|o| o.url == *url)
        {
            out.push(Bookmark { url: url.clone(), title: title.clone(), ..Default::default() });
            if out.len() == max {
                break;
            }
        }
    }
    out
}

/// Tidy up a DoH server address. "1.1.1.1" or just a server name is completed into a full address.
pub fn doh_url(t: &str) -> Option<String> {
    let t = t.trim().trim_end_matches('/');
    let rest = t.strip_prefix("https://").unwrap_or(t);
    let (host, path) = rest.split_once('/').map_or((rest, "dns-query"), |(h, p)| (h, p));
    let good = host.contains('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c))
        && path.chars().all(|c| c.is_ascii_graphic());
    good.then(|| format!("https://{host}/{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    const G: &str = ENGINES[0].1;

    #[test]
    fn ad_scripts_by_shape() {
        let (k, page) = ("7c5d18168169efd7dba1a2b646b19c78", "https://s0ft4pc.com/a/b");
        for u in [format!("https://bellnewyork.org/22/{k}"), format!("https://x.com/1/{k}"), format!("//x.com/{k}/invoke.js").replacen("//", "https://", 1)] {
            assert!(is_ad_script(&u, page), "{u}");
        }
        for u in [
            format!("https://s0ft4pc.com/22/{k}"),
            format!("https://cdn.s0ft4pc.com/22/{k}"),
            format!("https://x.com/22/{k}.js"),
            format!("https://x.com/js/{k}"),
            format!("https://x.com/a/22/{k}"),
            format!("https://x.com/22/{}", k.to_uppercase()),
            format!("https://x.com/{k}/main.js"),
            "https://x.com/22/jquery".into(),
        ] {
            assert!(!is_ad_script(&u, page), "{u}");
        }
    }

    #[test]
    fn geser_bookmark() {
        let buat = |t: &str| t.split(' ').map(|w| {
            let (f, n) = w.split_once('/').unwrap_or(("", w));
            Bookmark { url: n.into(), title: n.into(), folder: f.into() }
        }).collect::<Vec<_>>();
        let geser = |t: &str, a, b, whole| {
            let mut m = buat(t);
            let at = shift_mark(&mut m, a, b, whole);
            (m.iter().map(|m| m.title.as_str()).collect::<Vec<_>>().join(""), at)
        };
        assert_eq!(geser("a b c d", 0, 2, false), ("bcad".into(), 2));
        assert_eq!(geser("a b c d", 3, 1, false), ("adbc".into(), 1));
        assert_eq!(geser("a F/x b F/y c", 1, 4, true), ("abcxy".into(), 3));
        assert_eq!(geser("a F/x b F/y c", 1, 0, true), ("xyabc".into(), 0));
        assert_eq!(geser("a F/x b F/y F/z", 1, 4, false), ("aybzx".into(), 4));
        assert_eq!(geser("a F/x b F/y F/z", 4, 1, false), ("azbxy".into(), 1));
        assert_eq!(geser("a F/x F/y b", 0, 1, false), ("xayb".into(), 1));
        assert_eq!(geser("F/x F/y", 0, 1, true), ("xy".into(), 0));
    }

    #[test]
    fn situs_anti_tidur() {
        let s = |t: &str| site_of(t).unwrap_or_default();
        assert_eq!((s(" https://WWW.Spotify.com/x?y "), s("*.discord.com"), s("web.whatsapp.com:443/a")), ("spotify.com".into(), "discord.com".into(), "web.whatsapp.com".into()));
        assert_eq!((s(""), s("musik saya"), s("spotify"), s("localhost:80")), ("".into(), "".into(), "".into(), "localhost".into()));
        let l = ["spotify.com".to_string()];
        assert!(on_site(&l, "https://open.spotify.com/a") && on_site(&l, "https://www.spotify.com") && on_site(&l, "https://spotify.com/"));
        assert!(!on_site(&l, "https://notspotify.com/") && !on_site(&l, "https://spotify.com.evil.net/") && !on_site(&[], "https://spotify.com"));
    }

    #[test]
    fn seek_bookmark() {
        let m = |t: &str, u: &str, f: &str| Bookmark { title: t.into(), url: u.into(), folder: f.into() };
        let l = [m("Resep Kopi", "https://dapur.id/kopi", ""), m("GitHub", "https://github.com/", "Kerja"), m("Émile", "https://x.org/KOPI", "Kerja")];
        let hits = |q: &str| seek_marks(&l, q).iter().map(|e| if let Entry::Mark(i) = e { *i } else { 99 }).collect::<Vec<_>>();
        assert_eq!(hits("kopi"), [0, 2]);
        assert_eq!(hits("KOPI resep"), [0]);
        assert_eq!(hits("github.com"), [1]);
        assert_eq!(hits("émile"), [2]);
        assert!(hits("kopi github").is_empty());
    }

    #[test]
    fn folder_bookmark() {
        let b = |u: &str, f: &str| Bookmark { url: u.into(), title: u.into(), folder: f.into() };
        let m = [b("1", ""), b("2", "A"), b("3", "B"), b("4", "A"), b("5", "")];
        assert_eq!(entries(&m, ""), [Entry::Mark(0), Entry::Folder(1, 2), Entry::Folder(2, 1), Entry::Mark(4)]);
        assert_eq!(entries(&m, "A"), [Entry::Up, Entry::Mark(1), Entry::Mark(3)]);
        let mut l = m.to_vec();
        move_mark(&mut l, 0, "B".into());
        assert_eq!(l.iter().map(|b| b.url.as_str()).collect::<String>(), "23145");
        assert_eq!(entries(&l, ""), [Entry::Folder(0, 2), Entry::Folder(1, 2), Entry::Mark(4)]);
        move_mark(&mut l, 0, String::new());
        assert_eq!(l.iter().map(|b| b.url.as_str()).collect::<String>(), "31425");
        // Files from old versions without folders still load, and bookmarks without one are written as before.
        let old: Bookmark = serde_json::from_str(r#"{"url":"u","title":"t"}"#).unwrap();
        assert!(old.folder.is_empty() && !serde_json::to_string(&old).unwrap().contains("folder"));
    }

    #[test]
    fn alamat_dns() {
        assert_eq!(doh_url(" 1.1.1.1 ").as_deref(), Some("https://1.1.1.1/dns-query"));
        assert_eq!(doh_url("https://dns.nextdns.io/abc12").as_deref(), Some("https://dns.nextdns.io/abc12"));
        assert_eq!(doh_url("http://dns.google/dns-query"), None);
        assert_eq!(doh_url("https://"), None);
        assert_eq!(doh_url("bukan alamat"), None);
    }

    #[test]
    fn alamat_dan_pencarian() {
        assert_eq!(resolve("youtube.com", G), "https://youtube.com");
        assert_eq!(resolve(" https://a.b/c ", G), "https://a.b/c");
        assert_eq!(resolve("localhost:3000/x", G), "http://localhost:3000/x");
        assert_eq!(resolve("192.168.1.1", G), "http://192.168.1.1");
        assert_eq!(resolve("tokopedia.com/cari?q=a", G), "https://tokopedia.com/cari?q=a");
        assert_eq!(resolve("C:\\a b\\x.html", G), "file:///C:/a%20b/x.html");
        assert_eq!(dotcom(" Madify ").as_deref(), Some("https://www.madify.com"));
        assert!(dotcom("dua kata").is_none() && dotcom("situs.id").is_none() && dotcom("").is_none());
        assert_eq!(search("situs.com & b", G), "https://www.google.com/search?q=situs.com+%26+b");
        assert_eq!(resolve("harga beras", G), "https://www.google.com/search?q=harga+beras");
        assert_eq!(resolve("1+1=2 & é", ENGINES[1].1), "https://duckduckgo.com/?q=1%2B1%3D2+%26+%C3%A9");
        assert!(resolve("javascript:alert(1)", G).starts_with("https://www.google.com/search"));
        assert!(resolve("3.14", G).starts_with("https://www.google.com/search"));
        assert!(resolve("node.js:abc", G).starts_with("https://www.google.com/search"));
    }

    #[test]
    fn own_search_engines() {
        let own = "https://s.example/cari/%s?a=1";
        assert_eq!(search("a b+c/é", own), "https://s.example/cari/a%20b%2Bc%2F%C3%A9?a=1");
        assert_eq!(search("%s", own), "https://s.example/cari/%25s?a=1");
        assert_eq!(resolve("situs.com", own), "https://situs.com");
        assert_eq!(search_template(" kagi.com/search?q=%s ").as_deref(), Some("https://kagi.com/search?q=%s"));
        assert_eq!(search_template("localhost:8080/search?q=").as_deref(), Some("http://localhost:8080/search?q=%s"));
        assert_eq!(search_template("https://x.y/?q={searchTerms}").as_deref(), Some("https://x.y/?q=%s"));
        for bad in ["", "kagi.com", "https://%s.com/", "%s", "javascript:%s", "file:///c/%s", "https://a.b/c d?q=%s", "https:///?q=%s"] {
            assert_eq!(search_template(bad), None, "{bad}");
        }
        let mut s = Settings { engine: 99, ..Default::default() };
        assert_eq!(s.search_base(), G);
        s.search_own = own.into();
        assert_eq!(s.search_base(), G); // not on the list
        s.searches.push(own.into());
        assert_eq!(s.search_base(), own);
    }

    #[test]
    fn completes_known_sites() {
        let v = |u: &str| Visit { url: u.into(), title: String::new(), time: 1 };
        let h = vec![v("https://www.youtube.com/a"), v("https://www.youtube.com/b"), v("https://youth.org/"), v("http://localhost:3000/x"), v("http://localhost:3000/y"), v("madify://settings")];
        let m = vec![Bookmark { url: "https://yo.example/p".into(), ..Default::default() }];
        let got = |q: &str| complete(q, &m, &h);
        assert_eq!(got("you"), Some(("youtube.com".into(), "https://www.youtube.com/".into())));
        assert_eq!(got("YOu"), Some(("YOutube.com".into(), "https://www.youtube.com/".into())));
        assert_eq!(got("www.yo"), Some(("www.youtube.com".into(), "https://www.youtube.com/".into())));
        assert_eq!(got("yo.").map(|x| x.1).as_deref(), Some("https://yo.example/"));
        assert_eq!(got("loc"), Some(("localhost:3000".into(), "http://localhost:3000/".into())));
        // One visit is not enough, and neither is one letter. Nothing is left to add to a full name.
        for q in ["yout h", "youth", "y", "", "youtube.com", "youtube.com/", "tube", "é1"] {
            assert_eq!(got(q), None, "{q}");
        }
    }

    #[test]
    fn blokir_hanya_domain_yang_tepat() {
        assert!(is_blocked("https://ad.doubleclick.net/x"));
        assert!(is_blocked("https://doubleclick.net"));
        assert!(!is_blocked("https://notdoubleclick.net/"));
        assert!(!is_blocked("https://example.com/?u=https://ad.doubleclick.net/"));
        assert!(!is_blocked("https://www.youtube.com/watch?v=1"));
        assert!(!is_blocked("https://doubleclick.net@example.com/"));
    }

    #[test]
    fn saran_tanpa_duplikat() {
        let m = vec![Bookmark { url: "https://y.com/".into(), title: "YouTube".into(), ..Default::default() }];
        let h = vec![
            Visit { url: "https://y.com/".into(), title: "YouTube".into(), time: 1 },
            Visit { url: "https://z.com/you".into(), title: "Z".into(), time: 2 },
        ];
        assert_eq!(suggest("YOU", &m, &h, 7).len(), 2);
        assert_eq!(suggest("you", &m, &h, 1).len(), 1);
        assert!(suggest("  ", &m, &h, 7).is_empty());
    }

    #[test]
    fn simpan_muat_dan_berkas_rusak() {
        let d = std::env::temp_dir().join(format!("madify-uji-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let s = Settings { engine: 2, ..Default::default() };
        assert!(save(&d, "a.json", &s) && save(&d, "a.json", &s));
        assert_eq!(load::<Settings>(&d, "a.json").unwrap().engine, 2);
        // Verify coalescing async persist worker commits atomically on flush.
        assert!(save_async(&d, "b.json", &Settings { engine: 1, ..Default::default() }));
        assert!(save_async(&d, "b.json", &Settings { engine: 4, ..Default::default() }));
        flush_persist();
        assert_eq!(load::<Settings>(&d, "b.json").unwrap().engine, 4);
        std::fs::write(d.join("a.json"), b"{rusak").unwrap();
        assert!(load::<Settings>(&d, "a.json").is_none());
        assert!(d.join("a.json.rusak").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn app_settings_defaults_backward_compat() {
        let legacy: Settings = serde_json::from_str(r#"{"engine":1,"mode":2,"ui_style":2}"#).unwrap();
        assert_eq!(legacy.ui_style, 2);
        assert_eq!(legacy.dl_segments, 8);
        assert!(legacy.media_grab);
        assert!(legacy.dl_show_page);
        assert!(!legacy.dl_auto_play);
        assert_eq!(legacy.player_volume, 100);
        assert_eq!(legacy.player_speed, 1);
        assert_eq!(legacy.player_fit, 0);
        assert_eq!(legacy.player_loop, 0);
        assert!(legacy.player_autoplay);
        assert_eq!(legacy.epub_font, 0);
        assert_eq!(legacy.epub_size, 2);
        assert_eq!(legacy.epub_spacing, 1);
        assert!(legacy.epub_spread);
        assert!(!legacy.tr_auto);
        assert!(legacy.tr_sites.is_empty());
        assert!(legacy.tr_never.is_empty());
    }

    #[test]
    fn auto_translate_site_matching() {
        let mut s = Settings::default();
        assert!(!s.tr_auto_match("https://example.jp/articles/1"));
        s.tr_sites.push("example.jp".into());
        assert!(s.tr_auto_match("https://example.jp/"));
        assert!(s.tr_auto_match("https://sub.example.jp/docs/page2"));
        assert!(!s.tr_auto_match("https://other.org/"));
        assert!(!s.tr_auto_match("https://notes.browso.local/notes.html"));
        s.tr_auto = true;
        assert!(s.tr_auto_match("https://other.org/sub"));
        s.tr_never.push("github.com".into());
        assert!(!s.tr_auto_match("https://github.com/org/repo"));
        assert!(!s.tr_auto_match("https://docs.github.com/en"));
        assert!(!s.tr_auto_match("https://www.google.com/sorry/index?continue=https://www.google.com/search"));
        assert!(!s.tr_auto_match("https://www.google.com/search?q=movies"));
        assert!(!s.tr_auto_match("https://accounts.google.com/signin"));
    }
}
