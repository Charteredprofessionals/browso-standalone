//! Native Rust Media Player home screen (`browso://player`).
//! Renders instantly on `Canvas` with zero WebView2 startup overhead, using the active
//! browser theme, accent colors, and typography. Launching a file or stream hands off
//! seamlessly to the compact WebView2 player (`https://player.browso.local`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::RECT;

use super::*;
use super::ui::{inset, op};

pub const OP_OPEN_FILE: u8 = 0;
pub const OP_STREAM_URL: u8 = 1;
pub const OP_PLAY: u8 = 2;
pub const OP_REMOVE: u8 = 3;
pub const OP_WEB_PLAYER: u8 = 4;
pub const OP_CLEAR: u8 = 5;

const MAX_RECENT: usize = 40;
const FORMATS_LINE: &str = "MP4  ·  MKV  ·  WEBM  ·  MOV  ·  AVI  ·  MP3  ·  FLAC  ·  WAV  ·  M4A  ·  M3U8  ·  MPD  ·  SRT  ·  VTT  ·  ASS";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaItem {
    pub title: String,
    /// Absolute local file path or HTTP/HTTPS stream URL.
    pub source: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub added_at: u64,
}

impl MediaItem {
    pub fn from_path(path: &Path) -> Self {
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Media")
            .to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("FILE")
            .to_ascii_uppercase();
        Self {
            title,
            source: path.to_string_lossy().to_string(),
            kind: ext,
            added_at: now(),
        }
    }

    pub fn from_url(url: &str) -> Self {
        let clean = url.trim();
        let low = clean.to_ascii_lowercase();
        let kind = if low.contains(".m3u8") {
            "HLS"
        } else if low.contains(".mpd") {
            "DASH"
        } else {
            "STREAM"
        };
        let tail = clean
            .rsplit('/')
            .next()
            .unwrap_or(clean)
            .split('?')
            .next()
            .unwrap_or(clean);
        let title = if tail.is_empty() { clean.to_string() } else { tail.to_string() };
        Self {
            title,
            source: clean.to_string(),
            kind: kind.to_string(),
            added_at: now(),
        }
    }

    pub fn is_url(&self) -> bool {
        self.source.starts_with("http://") || self.source.starts_with("https://")
    }

    pub fn is_audio(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "MP3" | "FLAC" | "WAV" | "OGG" | "M4A" | "AAC" | "OPUS" | "WMA" | "AIF" | "AIFF"
        )
    }

    pub fn location_label(&self) -> String {
        if self.is_url() {
            host_of(&self.source).to_string()
        } else {
            Path::new(&self.source)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        }
    }
}

/// Encode a path segment safely for `https://media.browso.local/...`.
pub fn encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl App {
    pub(super) fn load_media_lib(&mut self) {
        self.media_lib = load::<Vec<MediaItem>>(&self.dir, "media_library.json").unwrap_or_default();
    }

    pub(super) fn save_media_lib(&self) {
        if !self.private {
            store::save_async(&self.dir, "media_library.json", &self.media_lib);
        }
    }

    pub(super) fn player_base_query(&self) -> String {
        let theme = self.theme_key();
        let ac = format!("{:06x}", self.deep() & 0xffffff);
        let ach = format!("{:06x}", self.ac() & 0xffffff);
        let vol = self.set.player_volume.clamp(25, 150);
        let spd = PLAYER_SPEEDS.get(self.set.player_speed as usize).copied().unwrap_or(1.0);
        let fit = match self.set.player_fit {
            1 => "cover",
            2 => "16-9",
            3 => "4-3",
            _ => "contain",
        };
        let lp = match self.set.player_loop {
            1 => "all",
            2 => "one",
            _ => "off",
        };
        let auto = if self.set.player_autoplay { 1 } else { 0 };
        let tr_lang = encode_segment(crate::translate::valid_target(&self.set.tr_lang));
        format!("theme={theme}&accent={ac}&accentHover={ach}&volume={vol}&speed={spd}&fit={fit}&loop={lp}&autoplay={auto}&trLang={tr_lang}")
    }

    pub(super) fn remember_media(&mut self, item: MediaItem) {
        self.media_lib.retain(|m| !m.source.eq_ignore_ascii_case(&item.source));
        self.media_lib.insert(0, item);
        self.media_lib.truncate(MAX_RECENT);
        self.save_media_lib();
    }

    pub(super) fn play_media_source(&mut self, source: &str) {
        let mut trimmed = source.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        // Normalize bare web URLs pasted without a scheme
        if !trimmed.starts_with("http://")
            && !trimmed.starts_with("https://")
            && !Path::new(&trimmed).exists()
            && !trimmed.contains('\\')
            && trimmed.contains('.')
            && trimmed.contains('/')
        {
            trimmed = format!("https://{trimmed}");
        }
        let pl_url = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            let item = MediaItem::from_url(&trimmed);
            self.remember_media(item.clone());
            let _ = self.ensure_bundled_apps();
            let base = self.player_base_query();
            // Full percent-encoding preserves ?, &, =, +, #, spaces cleanly for URLSearchParams
            let enc_src = encode_segment(&trimmed);
            let enc_name = encode_segment(&item.title);
            let enc_kind = encode_segment(&item.kind);
            format!("https://player.browso.local/player.html?{base}&src={enc_src}&name={enc_name}&kind={enc_kind}")
        } else {
            let p = PathBuf::from(&trimmed);
            if !p.exists() {
                self.modals.push(Modal::Msg(format!("File not found:\n{trimmed}")));
                return;
            }
            self.remember_media(MediaItem::from_path(&p));
            self.ensure_player_url(Some(&p))
        };
        let burn = self.cur().burn;
        self.open_with(&pl_url, burn);
    }

    pub(super) fn play_grabbed_media(&mut self, m: &crate::media::MediaItem) {
        let title = if m.title.is_empty() {
            MediaItem::from_url(&m.url).title
        } else {
            m.title.clone()
        };
        let kind = match m.kind {
            crate::media::Kind::Hls => "HLS".to_string(),
            crate::media::Kind::Dash => "DASH".to_string(),
            _ if !m.ext.is_empty() => m.ext.to_ascii_uppercase(),
            _ => MediaItem::from_url(&m.url).kind,
        };
        self.remember_media(MediaItem {
            title: title.clone(),
            source: m.url.clone(),
            kind: kind.clone(),
            added_at: now(),
        });
        let _ = self.ensure_bundled_apps();
        let base = self.player_base_query();
        let enc_src = encode_segment(&m.url);
        let enc_name = encode_segment(&title);
        let enc_kind = encode_segment(&kind);
        let sub_q = self
            .cur()
            .subs
            .first()
            .map(|u| format!("&sub={}", encode_segment(u)))
            .unwrap_or_default();
        let pl_url = format!(
            "https://player.browso.local/player.html?{base}&src={enc_src}&name={enc_name}&kind={enc_kind}{sub_q}"
        );
        let burn = self.cur().burn;
        self.open_with(&pl_url, burn);
    }

    pub(super) fn player_act(&mut self, op: u8, idx: usize) {
        match op {
            OP_OPEN_FILE => {
                if let Some(p) = crate::pick_media_file(self.hwnd) {
                    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    if ext == "epub" {
                        self.add_and_open_epub(&p);
                    } else {
                        self.play_media_source(&p.to_string_lossy());
                    }
                }
            }
            OP_STREAM_URL => {
                self.open_name(ui::PLAYER_URL, "");
            }
            OP_WEB_PLAYER => {
                let pl_url = self.ensure_player_url(None);
                let burn = self.cur().burn;
                self.open_with(&pl_url, burn);
            }
            OP_PLAY => {
                if let Some(item) = self.media_lib.get(idx).cloned() {
                    self.play_media_source(&item.source);
                }
            }
            OP_REMOVE => {
                if idx < self.media_lib.len() {
                    self.media_lib.remove(idx);
                    self.save_media_lib();
                }
            }
            OP_CLEAR => {
                self.media_lib.clear();
                self.save_media_lib();
            }
            _ => {}
        }
    }

    pub(super) fn paint_player(&mut self, buf: &Surface) {
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let area = self.content;
        c.fill(&area, k.page);

        let w = s(860).min(area.right - s(40));
        let x = (area.right - w) / 2;
        let rh = s(78);
        let n = self.media_lib.len();
        let fmt_h = s(40);
        self.scroll_max = (s(164) + fmt_h + n as i32 * rh - (area.bottom - area.top)).max(0);
        let y0 = area.top + s(20) - self.scroll;

        let sub = if n == 0 {
            "Open a local video/audio file or play a network stream".to_string()
        } else if n == 1 {
            "1 recent item  ·  Instant native shelf".to_string()
        } else {
            format!("{n} recent items  ·  Instant native shelf")
        };

        let open_w = c.text_width("Open File", &self.fonts.semi) + s(50);
        let url_w = c.text_width("Stream URL", &self.fonts.semi) + s(50);
        let web_w = c.text_width("Full Player", &self.fonts.semi) + s(46);
        let clear_w = if n > 0 { c.text_width("Clear", &self.fonts.semi) + s(42) + s(8) } else { 0 };
        let bw = open_w + url_w + web_w + s(16) + clear_w;

        self.hero(&c, rect(x, y0, w, s(88)), "Media Player", &sub, bw);
        let mut right = x + w - s(20);
        self.pill(&c, rect(right - open_w, y0 + s(25), open_w, s(38)), "\u{E8E5}", "Open File", Hit::Player(OP_OPEN_FILE, 0), true);
        right -= open_w + s(8);
        self.pill(&c, rect(right - url_w, y0 + s(25), url_w, s(38)), "\u{E71B}", "Stream URL", Hit::Player(OP_STREAM_URL, 0), false);
        right -= url_w + s(8);
        self.pill(&c, rect(right - web_w, y0 + s(25), web_w, s(38)), "\u{E768}", "Full Player", Hit::Player(OP_WEB_PLAYER, 0), false);
        right -= web_w + s(8);
        if n > 0 {
            let cw = c.text_width("Clear", &self.fonts.semi) + s(42);
            self.pill(&c, rect(right - cw, y0 + s(25), cw, s(38)), "\u{E74D}", "Clear", Hit::Player(OP_CLEAR, 0), false);
        }

        // Compact supported formats bar
        let fy = y0 + s(100);
        let fr = rect(x, fy, w, fmt_h - s(8));
        c.round(&fr, s(12), op(k.hover));
        c.round(&inset(&fr, 1), s(11), op(k.field));
        c.text(FORMATS_LINE, &fr, &self.fonts.small, k.dim, CENTER);

        let y1 = fy + fmt_h + s(6);
        if n == 0 {
            self.empty(&c, rect(x, y1, w, s(180)), "\u{E768}", "No recent media yet — click Open File or Stream URL");
            return;
        }

        for i in 0..n {
            let r = rect(x, y1 + i as i32 * rh, w, rh - s(10));
            if r.top > area.bottom {
                break;
            }
            if r.bottom < area.top {
                continue;
            }
            let play_hit = Hit::Player(OP_PLAY, i);
            let del_hit = Hit::Player(OP_REMOVE, i);
            let g = self.glow(play_hit);
            self.card(&c, &r, g);

            // Push card body hit FIRST so Play / Remove buttons pushed after take priority.
            self.hits.push((RECT { right: r.right - s(48), ..r }, play_hit));

            let item = self.media_lib[i].clone();
            let cy = (r.top + r.bottom) / 2;
            let glyph = if item.is_url() {
                "\u{E774}"
            } else if item.is_audio() {
                "\u{E8D6}"
            } else {
                "\u{E768}"
            };
            self.chip(&c, r.left + s(16), cy, s(40), glyph);

            // Right actions
            let mut end = r.right - s(14);
            self.button(&c, rect(end - s(32), cy - s(16), s(32), s(32)), "\u{E711}", del_hit, true, Some(k.dim));
            end -= s(38);
            let pw = c.text_width("Play", &self.fonts.semi) + s(50);
            self.pill(&c, rect(end - pw, cy - s(16), pw, s(32)), "\u{E768}", "Play", play_hit, g > 0.05);
            end -= pw + s(12);

            // Format badge
            let badge_w = c.text_width(&item.kind, &self.fonts.small) + s(18);
            let br = rect(end - badge_w, cy - s(11), badge_w, s(22));
            c.round(&br, s(6), op(k.hover));
            c.text(&item.kind, &br, &self.fonts.small, k.dim, CENTER);
            end -= badge_w + s(12);

            let tx = r.left + s(70);
            let loc = item.location_label();
            c.text(&item.title, &RECT { left: tx, top: cy - s(20), right: end, bottom: cy + s(1) }, &self.fonts.bold, k.text, LEFT);
            c.text(&loc, &RECT { left: tx, top: cy + s(1), right: end, bottom: cy + s(19) }, &self.fonts.small, k.dim, LEFT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_media_items_and_encodes_segments() {
        let f = MediaItem::from_path(Path::new(r"C:\Videos\My Movie (1080p).mp4"));
        assert_eq!(f.kind, "MP4");
        assert!(!f.is_url());
        assert!(!f.is_audio());

        let a = MediaItem::from_path(Path::new(r"C:\Music\track.flac"));
        assert!(a.is_audio());

        let h = MediaItem::from_url("https://cdn.example.com/live/master.m3u8?tok=1");
        assert_eq!(h.kind, "HLS");
        assert!(h.is_url());
        assert_eq!(h.location_label(), "cdn.example.com");

        assert_eq!(encode_segment("My Movie.mp4"), "My%20Movie.mp4");
    }
}
