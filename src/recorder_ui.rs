//! Native `browso://recorder` hub — combines the zero-WebView2 pure-Rust H.264 `.mp4`
//! screen recorder (`crate::recorder`) with the `https://recorder.browso.local` WebView2
//! `getDisplayMedia` + `MediaRecorder` mini-app. All finished recordings save straight into
//! Browso Downloads and launch immediately in `browso://player`.

use std::fs::{self, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::RECT;

use crate::recorder::{self, AudioDeviceDesc, MonitorDesc, RecConfig, RecSession, BITRATES, FPS_OPTIONS};
use super::ui::{lerp, op};
use super::*;

pub const OP_TOGGLE_NATIVE: u8 = 0;
pub const OP_OPEN_WEB: u8 = 1;
pub const OP_CYCLE_MON: u8 = 2;
pub const OP_FPS: u8 = 3;
pub const OP_QUALITY: u8 = 4;
pub const OP_CURSOR: u8 = 5;
pub const OP_PLAY: u8 = 6;
pub const OP_FOLDER: u8 = 7;
pub const OP_REMOVE: u8 = 8;
pub const OP_OPEN_DOWNLOADS: u8 = 9;
pub const OP_AUDIO: u8 = 10;
pub const OP_AUDIO_DEV: u8 = 11;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecItem {
    pub path: PathBuf,
    pub engine: String, // "MP4 · NATIVE" or "WEBM · WEB"
    pub duration_ms: u64,
    pub size_bytes: u64,
    pub created_at: u64,
}

impl RecItem {
    fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Recording".into())
    }
}

/// 4 MB shared-memory ring slot used to stream raw WebM bytes from WebView2 without base64 overhead.
pub const REC_SB_BYTES: usize = 4 * 1024 * 1024;

/// Owned handle to a mapped WebView2 `ICoreWebView2SharedBuffer` for `https://recorder.browso.local`.
pub struct RecSharedBuf {
    pub _buf: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2SharedBuffer,
    pub ptr: *mut u8,
    pub size: usize,
    pub tab_id: u64,
}

/// Active streaming write handle for `https://recorder.browso.local` WebM chunks.
pub struct WebRecStream {
    pub id: String,
    pub tmp_path: PathBuf,
    pub final_path: PathBuf,
    pub file: Option<BufWriter<fs::File>>,
    pub bytes: u64,
    pub error: Option<String>,
}

pub struct RecorderState {
    pub items: Vec<RecItem>,
    pub monitors: Vec<MonitorDesc>,
    pub monitor_idx: usize,
    pub fps_idx: usize,
    pub quality_idx: usize,
    pub show_cursor: bool,
    pub show_audio: bool,
    pub audio_devices: Vec<AudioDeviceDesc>,
    /// `0` = Windows Default Output; `1..=len` = specific endpoint in `audio_devices`.
    pub audio_dev_idx: usize,
    pub active: Option<Arc<RecSession>>,
    pub active_started_at: u64,
    pub web_stream: Option<WebRecStream>,
    pub shared_buf: Option<RecSharedBuf>,
    pub last_status: String,
}

impl Default for RecorderState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            monitors: Vec::new(),
            monitor_idx: 0,
            fps_idx: 0,
            quality_idx: 1, // High (8 Mbps)
            show_cursor: true,
            show_audio: true, // Capture system / web audio via WASAPI loopback by default
            audio_devices: Vec::new(),
            audio_dev_idx: 0,
            active: None,
            active_started_at: 0,
            web_stream: None,
            shared_buf: None,
            last_status: String::new(),
        }
    }
}

impl RecorderState {
    pub fn is_active(&self) -> bool {
        self.active.as_ref().is_some_and(|s| s.is_active())
    }
}

fn format_bytes(b: u64) -> String {
    if b >= 1_073_741_824 {
        format!("{:.2} GB", b as f64 / 1_073_741_824.0)
    } else if b >= 1_048_576 {
        format!("{:.1} MB", b as f64 / 1_048_576.0)
    } else {
        format!("{:.0} KB", (b as f64 / 1024.0).max(1.0))
    }
}

/// Pure-Rust RFC 4648 base64 decoder (zero external dependency).
fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut i = 0;
    while i < clean.len() {
        let a = val(*clean.get(i)?)?;
        let b = val(*clean.get(i + 1)?)?;
        out.push((a << 2) | (b >> 4));
        let c_byte = clean.get(i + 2).copied().unwrap_or(b'=');
        if c_byte == b'=' {
            break;
        }
        let c = val(c_byte)?;
        out.push((b << 4) | (c >> 2));
        let d_byte = clean.get(i + 3).copied().unwrap_or(b'=');
        if d_byte == b'=' {
            break;
        }
        let d = val(d_byte)?;
        out.push((c << 6) | d);
        i += 4;
    }
    Some(out)
}

impl App {
    pub(super) fn load_recorder_lib(&mut self) {
        self.rec.items = load::<Vec<RecItem>>(&self.dir, "recordings.json").unwrap_or_default();
    }

    pub(super) fn save_recorder_lib(&self) {
        if !self.private {
            store::save_async(&self.dir, "recordings.json", &self.rec.items);
        }
    }

    fn recorder_dir(&self) -> PathBuf {
        if self.set.downloads.trim().is_empty() {
            crate::media::default_dir()
        } else {
            PathBuf::from(self.set.downloads.trim())
        }
    }

    pub(super) fn ensure_recorder_app(&self) -> PathBuf {
        let dir = self.dir.join("apps").join("recorder");
        let _ = fs::create_dir_all(&dir);
        Self::write_asset_if_changed(
            &dir.join("recorder.html"),
            include_bytes!("../assets/recorder/recorder.html"),
        );
        Self::write_asset_if_changed(
            &dir.join("recorder.css"),
            include_bytes!("../assets/recorder/recorder.css"),
        );
        Self::write_asset_if_changed(
            &dir.join("recorder.js"),
            include_bytes!("../assets/recorder/recorder.js"),
        );
        dir
    }

    fn refresh_monitors(&mut self) {
        self.rec.monitors = recorder::list_monitors();
        if !self.rec.monitors.is_empty() {
            self.rec.monitor_idx %= self.rec.monitors.len();
        } else {
            self.rec.monitor_idx = 0;
        }
        self.rec.audio_devices = recorder::list_audio_devices();
        if self.rec.audio_dev_idx > self.rec.audio_devices.len() {
            self.rec.audio_dev_idx = 0;
        }
    }

    fn selected_audio_device_id(&self) -> Option<String> {
        self.rec
            .audio_dev_idx
            .checked_sub(1)
            .and_then(|i| self.rec.audio_devices.get(i))
            .map(|d| d.id.clone())
    }

    fn selected_audio_label(&self) -> String {
        let name = self
            .rec
            .audio_dev_idx
            .checked_sub(1)
            .and_then(|i| self.rec.audio_devices.get(i))
            .map_or("Default Output", |d| d.name.as_str());
        if name.chars().count() > 22 {
            let cut: String = name.chars().take(21).collect();
            format!("{cut}…")
        } else {
            name.to_string()
        }
    }

    pub(super) fn poll_recorder(&mut self) -> bool {
        let Some(session) = self.rec.active.clone() else {
            return false;
        };
        let st = session.state();
        match st {
            recorder::STATE_DONE => {
                let dur = session.elapsed_ms.load(std::sync::atomic::Ordering::Relaxed);
                let bytes = session.bytes.load(std::sync::atomic::Ordering::Relaxed);
                let has_audio = session.audio_active.load(std::sync::atomic::Ordering::Relaxed);
                let path = session.out_path.clone();
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let engine = if has_audio {
                    "MP4 · H264 + AAC"
                } else {
                    "MP4 · VIDEO ONLY"
                };
                self.rec.active = None;
                self.rec.last_status = format!("Saved {name} ({engine}, {})", format_bytes(bytes));
                self.rec.items.insert(
                    0,
                    RecItem {
                        path: path.clone(),
                        engine: engine.into(),
                        duration_ms: dur,
                        size_bytes: bytes,
                        created_at: now(),
                    },
                );
                self.rec.items.truncate(100);
                self.save_recorder_lib();
                self.tell("Recording saved".into(), name, Some(path));
                true
            }
            recorder::STATE_ERROR => {
                let err = session.error();
                self.rec.active = None;
                self.rec.last_status = format!("Error: {err}");
                self.modals
                    .push(Modal::Msg(format!("Screen recording failed:\n{err}")));
                true
            }
            _ => true,
        }
    }

    pub(super) fn open_web_recorder(&mut self) {
        let _ = self.ensure_recorder_app();
        let theme = self.theme_key();
        let ac = format!("{:06x}", self.deep() & 0xffffff);
        let ach = format!("{:06x}", self.ac() & 0xffffff);
        let url = format!(
            "https://recorder.browso.local/recorder.html?theme={theme}&accent={ac}&accentHover={ach}"
        );
        let burn = self.cur().burn;
        self.open_with(&url, burn);
    }

    /// Notify `https://recorder.browso.local` of a save error so the UI never hangs on "Saving…".
    fn report_web_rec_error(&self, tab_id: u64, msg: &str) {
        if let Ok(m_js) = serde_json::to_string(msg) {
            let js = format!("window.__browsoRecError && window.__browsoRecError({m_js});");
            if let Some(i) = self.index(tab_id) {
                if let Some(view) = self.tabs[i].view.as_ref() {
                    view.exec_js(&js);
                }
            }
        }
    }

    /// Handles `chrome.webview.postMessage({ __browso_rec: ... })` from `https://recorder.browso.local`.
    pub(super) fn handle_recorder_msg(&mut self, tab_id: u64, raw_msg: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw_msg) else {
            return;
        };
        let action = v["__browso_rec"].as_str().unwrap_or("");
        match action {
            "init_sb" => {
                if let (Some(env), Some(i)) = (self.env.as_ref(), self.index(tab_id)) {
                    if let Some(view) = self.tabs[i].view.as_ref() {
                        if let Some((buf, ptr, size)) = view.share_recorder_buffer(env, REC_SB_BYTES) {
                            self.rec.shared_buf = Some(RecSharedBuf { _buf: buf, ptr, size, tab_id });
                        }
                    }
                }
            }
            "start" => {
                // Close any stale abandoned stream before starting a fresh session.
                if let Some(old) = self.rec.web_stream.take() {
                    drop(old.file);
                    let _ = fs::remove_file(&old.tmp_path);
                }
                let id = v["id"].as_str().unwrap_or("web").to_string();
                let ext = match v["ext"].as_str() {
                    Some("mp4") => "mp4",
                    _ => "webm",
                };
                let final_path = recorder::unique_output_path(&self.recorder_dir(), ext);
                let tmp_path = final_path.with_extension(format!("{ext}.tmp"));
                let _ = fs::remove_file(&tmp_path);
                let file = match OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&tmp_path)
                {
                    Ok(f) => Some(BufWriter::with_capacity(crate::media::IO_BUF_BYTES, f)),
                    Err(e) => {
                        let msg = format!("Cannot open output file: {e}");
                        self.rec.last_status = msg.clone();
                        self.report_web_rec_error(tab_id, &msg);
                        return;
                    }
                };
                self.rec.web_stream = Some(WebRecStream {
                    id,
                    tmp_path,
                    final_path,
                    file,
                    bytes: 0,
                    error: None,
                });
            }
            "chunk_sb" => {
                let id = v["id"].as_str().unwrap_or("");
                let len = v["len"].as_u64().unwrap_or(0) as usize;
                let seq = v["seq"].as_u64().unwrap_or(0);
                let slice_opt = self
                    .rec
                    .shared_buf
                    .as_ref()
                    .filter(|sb| sb.tab_id == tab_id && len <= sb.size)
                    .map(|sb| unsafe { std::slice::from_raw_parts(sb.ptr, len) });
                if let (Some(raw), Some(ws)) = (slice_opt, self.rec.web_stream.as_mut().filter(|s| s.id == id)) {
                    if let Some(f) = ws.file.as_mut() {
                        if let Err(e) = f.write_all(raw) {
                            ws.error = Some(format!("Disk write failed: {e}"));
                        } else {
                            ws.bytes = ws.bytes.saturating_add(raw.len() as u64);
                        }
                    }
                }
                if let Some(i) = self.index(tab_id) {
                    if let Some(view) = self.tabs[i].view.as_ref() {
                        view.exec_js(&format!("window.__browsoRecAck && window.__browsoRecAck({seq});"));
                    }
                }
            }
            "chunk" => {
                let id = v["id"].as_str().unwrap_or("");
                let Some(b64) = v["data"].as_str() else {
                    return;
                };
                let Some(ws) = self.rec.web_stream.as_mut().filter(|s| s.id == id) else {
                    return;
                };
                let Some(raw) = decode_base64(b64) else {
                    ws.error = Some("Invalid media chunk received from WebView2".into());
                    return;
                };
                if ws.file.is_none() {
                    ws.file = OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&ws.tmp_path)
                        .ok()
                        .map(|f| BufWriter::with_capacity(crate::media::IO_BUF_BYTES, f));
                }
                match ws.file.as_mut() {
                    Some(f) => {
                        if let Err(e) = f.write_all(&raw) {
                            ws.error = Some(format!("Disk write failed: {e}"));
                        } else {
                            ws.bytes = ws.bytes.saturating_add(raw.len() as u64);
                        }
                    }
                    None => {
                        ws.error = Some("Temporary recording file could not be opened".into());
                    }
                }
            }
            "finish" => {
                let id = v["id"].as_str().unwrap_or("");
                let dur_ms = v["duration_ms"].as_u64().unwrap_or(0);
                let had_js_errors = v["had_errors"].as_bool().unwrap_or(false);
                if self.rec.web_stream.as_ref().is_none_or(|s| s.id != id) {
                    self.report_web_rec_error(tab_id, "Recording session was closed before saving");
                    return;
                }
                let Some(mut ws) = self.rec.web_stream.take() else {
                    return;
                };
                if let Some(mut f) = ws.file.take() {
                    let _ = f.flush();
                }
                if let Some(err) = ws.error {
                    let _ = fs::remove_file(&ws.tmp_path);
                    self.rec.last_status = format!("Save failed: {err}");
                    self.report_web_rec_error(tab_id, &err);
                    return;
                }
                if had_js_errors {
                    let _ = fs::remove_file(&ws.tmp_path);
                    let msg = "One or more video chunks failed while encoding".to_string();
                    self.rec.last_status = msg.clone();
                    self.report_web_rec_error(tab_id, &msg);
                    return;
                }
                let tmp_len = fs::metadata(&ws.tmp_path).map(|m| m.len()).unwrap_or(0);
                if tmp_len == 0 {
                    let _ = fs::remove_file(&ws.tmp_path);
                    let msg = "No video data was captured".to_string();
                    self.rec.last_status = msg.clone();
                    self.report_web_rec_error(tab_id, &msg);
                    return;
                }
                let ok = fs::rename(&ws.tmp_path, &ws.final_path).is_ok()
                    || (fs::copy(&ws.tmp_path, &ws.final_path).is_ok()
                        && fs::remove_file(&ws.tmp_path).is_ok());
                if !ok {
                    let _ = fs::remove_file(&ws.tmp_path);
                    let msg = "Failed to finalize recording file in Browso Downloads".to_string();
                    self.rec.last_status = msg.clone();
                    self.report_web_rec_error(tab_id, &msg);
                    return;
                }
                let real_bytes = fs::metadata(&ws.final_path)
                    .map(|m| m.len())
                    .unwrap_or(tmp_len);
                let name = ws
                    .final_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let path_str = ws.final_path.to_string_lossy().to_string();
                self.rec.last_status = format!("Saved {name} ({})", format_bytes(real_bytes));
                self.rec.items.insert(
                    0,
                    RecItem {
                        path: ws.final_path.clone(),
                        engine: "WEBM · WEB".into(),
                        duration_ms: dur_ms,
                        size_bytes: real_bytes,
                        created_at: now(),
                    },
                );
                self.rec.items.truncate(100);
                self.save_recorder_lib();
                self.tell("Recording saved".into(), name.clone(), Some(ws.final_path));
                if let (Ok(n_js), Ok(p_js)) = (
                    serde_json::to_string(&name),
                    serde_json::to_string(&path_str),
                ) {
                    let js = format!(
                        "window.__browsoRecSaved && window.__browsoRecSaved({n_js}, {p_js}, {real_bytes});"
                    );
                    if let Some(i) = self.index(tab_id) {
                        if let Some(view) = self.tabs[i].view.as_ref() {
                            view.exec_js(&js);
                        }
                    }
                }
            }
            "play" => {
                if let Some(p) = v["path"].as_str() {
                    self.play_media_source(p);
                }
            }
            "hub" => self.navigate("browso://recorder"),
            "downloads" => self.open_page(Page::Downloads),
            _ => {}
        }
    }

    pub(super) fn recorder_act(&mut self, op: u8, idx: usize) {
        match op {
            OP_TOGGLE_NATIVE => {
                if let Some(s) = &self.rec.active {
                    if s.is_active() {
                        s.request_stop();
                        self.rec.last_status = "Finalizing MP4…".into();
                        return;
                    }
                }
                self.refresh_monitors();
                let Some(mon) = self.rec.monitors.get(self.rec.monitor_idx).cloned() else {
                    self.modals
                        .push(Modal::Msg("No display monitor detected for capture.".into()));
                    return;
                };
                let fps = FPS_OPTIONS[self.rec.fps_idx.min(FPS_OPTIONS.len() - 1)];
                let bitrate = BITRATES[self.rec.quality_idx.min(BITRATES.len() - 1)].0;
                let out_path = recorder::unique_output_path(&self.recorder_dir(), "mp4");
                let session = recorder::start_native(RecConfig {
                    monitor: mon,
                    fps,
                    bitrate,
                    show_cursor: self.rec.show_cursor,
                    record_audio: self.rec.show_audio,
                    audio_device_id: self.selected_audio_device_id(),
                    out_path,
                });
                self.rec.active = Some(session);
                self.rec.active_started_at = now();
                self.rec.last_status = if self.rec.show_audio {
                    "Recording H.264 + WASAPI web/system audio…".into()
                } else {
                    "Recording native H.264 MP4 (video only)…".into()
                };
            }
            OP_OPEN_WEB => self.open_web_recorder(),
            OP_CYCLE_MON => {
                self.refresh_monitors();
                if !self.rec.monitors.is_empty() {
                    self.rec.monitor_idx = (self.rec.monitor_idx + 1) % self.rec.monitors.len();
                }
            }
            OP_FPS => self.rec.fps_idx = (self.rec.fps_idx + 1) % FPS_OPTIONS.len(),
            OP_QUALITY => self.rec.quality_idx = (self.rec.quality_idx + 1) % BITRATES.len(),
            OP_AUDIO => self.rec.show_audio = !self.rec.show_audio,
            OP_AUDIO_DEV => {
                self.rec.audio_devices = recorder::list_audio_devices();
                let total = self.rec.audio_devices.len() + 1;
                self.rec.audio_dev_idx = (self.rec.audio_dev_idx + 1) % total.max(1);
            }
            OP_CURSOR => self.rec.show_cursor = !self.rec.show_cursor,
            OP_PLAY => {
                if let Some(item) = self.rec.items.get(idx) {
                    let p = item.path.to_string_lossy().to_string();
                    self.play_media_source(&p);
                }
            }
            OP_FOLDER => {
                if let Some(item) = self.rec.items.get(idx) {
                    if item.path.exists() {
                        show_file(&item.path);
                    } else {
                        self.modals
                            .push(Modal::Msg("Recording file was moved or deleted.".into()));
                    }
                }
            }
            OP_REMOVE => {
                if idx < self.rec.items.len() {
                    self.rec.items.remove(idx);
                    self.save_recorder_lib();
                }
            }
            OP_OPEN_DOWNLOADS => self.open_page(Page::Downloads),
            _ => {}
        }
    }

    pub(super) fn paint_recorder(&mut self, buf: &Surface) {
        if self.rec.monitors.is_empty() {
            self.refresh_monitors();
        }
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let area = self.content;
        let safari = self.safari_ui();
        let minimal = self.minimal_ui();
        c.fill(&area, k.page);

        let w = s(860).min(area.right - s(40));
        let x = (area.right - w) / 2;
        let recording = self.rec.is_active();
        let (elapsed_ms, bytes_now, frames_now, audio_on, finalizing) = match &self.rec.active {
            Some(sess) => (
                sess.elapsed_ms.load(std::sync::atomic::Ordering::Relaxed),
                sess.bytes.load(std::sync::atomic::Ordering::Relaxed),
                sess.frames.load(std::sync::atomic::Ordering::Relaxed),
                sess.audio_active.load(std::sync::atomic::Ordering::Relaxed),
                sess.state() == recorder::STATE_FINALIZING,
            ),
            None => (0, 0, 0, false, false),
        };

        let rh = s(78);
        let cfg_h = s(106);
        let list_h = if self.rec.items.is_empty() {
            s(164)
        } else {
            self.rec.items.len() as i32 * rh
        };
        self.scroll_max = (s(20) + s(108) + cfg_h + s(48) + list_h + s(28) - (area.bottom - area.top)).max(0);
        let y0 = area.top + s(20) - self.scroll;

        let sub = if finalizing {
            "Finalizing H.264 MP4 container…".to_string()
        } else if recording {
            format!(
                "● Recording{}  {}  ·  {} frames  ·  {}",
                if audio_on { " + Audio" } else { "" },
                recorder::format_duration(elapsed_ms),
                frames_now,
                format_bytes(bytes_now)
            )
        } else if !self.rec.last_status.is_empty() {
            self.rec.last_status.clone()
        } else {
            "Native H.264 + WASAPI Web Audio MP4  ·  Web getDisplayMedia recorder".to_string()
        };

        let rec_lbl = if finalizing {
            "Saving…"
        } else if recording {
            "Stop & Save"
        } else {
            "Record MP4"
        };
        let web_lbl = "Web Recorder";
        let rec_w = c.text_width(rec_lbl, &self.fonts.semi) + s(50);
        let web_w = c.text_width(web_lbl, &self.fonts.semi) + s(46);
        let bw = rec_w + web_w + s(18);
        self.hero(&c, rect(x, y0, w, s(88)), "Screen Recorder", &sub, bw);
        let right = x + w - s(20);
        if recording {
            let sr = rect(right - rec_w, y0 + s(25), rec_w, s(38));
            let sg = self.glow(Hit::Rec(OP_TOGGLE_NATIVE, 0));
            c.round(&sr, s(19), op(lerp(0xe11d48, 0xf43f5e, sg)));
            c.text("\u{E71A}", &rect(sr.left + s(12), sr.top, s(22), s(38)), &self.fonts.icon, 0xffffff, CENTER);
            c.text(rec_lbl, &RECT { left: sr.left + s(34), right: sr.right - s(10), ..sr }, &self.fonts.semi, 0xffffff, CENTER);
            self.hits.push((sr, Hit::Rec(OP_TOGGLE_NATIVE, 0)));
        } else {
            self.pill(&c, rect(right - rec_w, y0 + s(25), rec_w, s(38)), "\u{E7C8}", rec_lbl, Hit::Rec(OP_TOGGLE_NATIVE, 0), true);
        }
        self.pill(&c, rect(right - rec_w - s(8) - web_w, y0 + s(25), web_w, s(38)), "\u{E774}", web_lbl, Hit::Rec(OP_OPEN_WEB, 0), false);

        // Native capture settings strip
        let cy = y0 + s(102);
        let cr = rect(x, cy, w, cfg_h - s(12));
        self.card(&c, &cr, 0.0);
        let mon_lbl = self
            .rec
            .monitors
            .get(self.rec.monitor_idx)
            .map_or("Primary Display", |m| m.label.as_str());
        let fps_lbl = format!("{} FPS", FPS_OPTIONS[self.rec.fps_idx.min(FPS_OPTIONS.len() - 1)]);
        let qual_lbl = BITRATES[self.rec.quality_idx.min(BITRATES.len() - 1)].1;
        let audio_lbl = if self.rec.show_audio { "Audio: On" } else { "Audio: Off" };
        let audio_dev_lbl = self.selected_audio_label();
        let cur_lbl = if self.rec.show_cursor { "Cursor: On" } else { "Cursor: Off" };

        c.text(
            "Native OBS-lite Engine (WASAPI Loopback Audio → AAC)  ·  Saves to Browso Downloads",
            &rect(cr.left + s(18), cr.top + s(10), w - s(36), s(20)),
            &self.fonts.small,
            k.dim,
            LEFT,
        );
        let mut bx = cr.left + s(16);
        let by = cr.top + s(40);
        let mut items_cfg: Vec<(&str, String, u8, bool)> = vec![
            ("\u{E7F4}", mon_lbl.to_string(), OP_CYCLE_MON, false),
            ("\u{E916}", fps_lbl, OP_FPS, false),
            ("\u{E790}", qual_lbl.to_string(), OP_QUALITY, false),
            (if self.rec.show_audio { "\u{E767}" } else { "\u{E74F}" }, audio_lbl.to_string(), OP_AUDIO, self.rec.show_audio),
        ];
        if self.rec.show_audio {
            items_cfg.push(("\u{E7F5}", audio_dev_lbl, OP_AUDIO_DEV, false));
        }
        items_cfg.push(("\u{E8B0}", cur_lbl.to_string(), OP_CURSOR, self.rec.show_cursor));
        for (glyph, lbl, op_id, active) in items_cfg {
            let pw = c.text_width(&lbl, &self.fonts.semi) + s(38);
            if bx + pw > cr.right - s(10) {
                break;
            }
            self.pill(&c, rect(bx, by, pw, s(34)), glyph, &lbl, Hit::Rec(op_id, 0), active);
            bx += pw + s(6);
        }

        // Section heading
        let hy = cy + cfg_h + s(6);
        c.text(
            "Recent Recordings",
            &rect(x + s(4), hy, w - s(140), s(28)),
            &self.fonts.title,
            k.text,
            LEFT,
        );
        let dl_lbl = "Open Downloads";
        let dl_w = c.text_width(dl_lbl, &self.fonts.semi) + s(32);
        self.pill(&c, rect(x + w - dl_w, hy - s(2), dl_w, s(30)), "", dl_lbl, Hit::Rec(OP_OPEN_DOWNLOADS, 0), false);

        let ly = hy + s(38);
        if self.rec.items.is_empty() {
            let er = rect(x, ly, w, s(156));
            self.empty(&c, er, "\u{E7C8}", "No recordings yet — click Record MP4 for native capture or Web Recorder for tab + mic");
            return;
        }

        let items_snap: Vec<RecItem> = self.rec.items.clone();
        for (i, item) in items_snap.iter().enumerate() {
            let r = rect(x, ly + i as i32 * rh, w, rh - s(10));
            if r.top > area.bottom {
                break;
            }
            if r.bottom < area.top {
                continue;
            }
            let play_hit = Hit::Rec(OP_PLAY, i);
            let dir_hit = Hit::Rec(OP_FOLDER, i);
            let del_hit = Hit::Rec(OP_REMOVE, i);
            let g = self.glow(play_hit).max(self.glow(dir_hit)).max(self.glow(del_hit));
            self.card(&c, &r, g);

            let mid = (r.top + r.bottom) / 2;
            self.chip(&c, r.left + s(16), mid, s(40), "\u{E714}");

            let mut end = r.right - s(14);
            let del_r = rect(end - s(32), mid - s(16), s(32), s(32));
            let dg = self.glow(del_hit);
            if dg > 0.0 {
                c.round(&del_r, s(if safari { 16 } else if minimal { 6 } else { 9 }), ((dg * 215.0) as u32) << 24 | 0xe0263c);
            }
            c.text("\u{E74D}", &del_r, &self.fonts.icon, lerp(k.dim, 0xffffff, dg), CENTER);
            self.hits.push((del_r, del_hit));
            end -= s(38);

            let fw = c.text_width("Folder", &self.fonts.semi) + s(44);
            self.pill(&c, rect(end - fw, mid - s(16), fw, s(32)), "\u{E8B7}", "Folder", dir_hit, false);
            end -= fw + s(6);

            let pw = c.text_width("Play", &self.fonts.semi) + s(44);
            self.pill(&c, rect(end - pw, mid - s(16), pw, s(32)), "\u{E768}", "Play", play_hit, true);
            end -= pw + s(12);

            let tx = r.left + s(68);
            let tw = (end - tx).max(s(80));
            c.text(&item.file_name(), &rect(tx, r.top + s(12), tw, s(22)), &self.fonts.bold, k.text, LEFT);
            let meta = format!(
                "{}  ·  {}  ·  {}",
                item.engine,
                recorder::format_duration(item.duration_ms),
                format_bytes(item.size_bytes)
            );
            c.text(&meta, &rect(tx, r.top + s(35), tw, s(18)), &self.fonts.small, k.dim, LEFT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_base64_roundtrip() {
        assert_eq!(decode_base64("").unwrap(), b"");
        assert_eq!(decode_base64("SGVsbG8gQnJvd3NvIQ==").unwrap(), b"Hello Browso!");
        assert_eq!(decode_base64("YWJj\n").unwrap(), b"abc");
        assert!(decode_base64("@@@").is_none());
    }
}
