//! Native pure-Rust screen recorder ("OBS-lite"): captures a display monitor via Win32 GDI
//! (`BitBlt` + optional cursor overlay) and encodes straight to H.264 `.mp4` in memory using
//! Windows Media Foundation (`IMFSinkWriter`). Zero ffmpeg, zero WebView2, low RAM overhead.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, ICONINFO,
};

pub const STATE_RECORDING: u8 = 1;
pub const STATE_FINALIZING: u8 = 2;
pub const STATE_DONE: u8 = 3;
pub const STATE_ERROR: u8 = 4;

/// Bitrate presets for H.264 encoding (bits per second).
pub const BITRATES: [(u32, &str); 3] = [
    (4_000_000, "Standard"),
    (8_000_000, "High"),
    (16_000_000, "Ultra"),
];

pub const FPS_OPTIONS: [u32; 2] = [30, 60];

#[derive(Clone, Debug, PartialEq)]
pub struct MonitorDesc {
    pub index: usize,
    pub label: String,
    pub rect: RECT,
    pub primary: bool,
}

impl MonitorDesc {
    pub fn width(&self) -> i32 {
        (self.rect.right - self.rect.left).max(0)
    }
    pub fn height(&self) -> i32 {
        (self.rect.bottom - self.rect.top).max(0)
    }
}

/// Enumerate connected display monitors for native capture.
pub fn list_monitors() -> Vec<MonitorDesc> {
    let mut out: Vec<(RECT, bool)> = Vec::new();
    unsafe extern "system" fn cb(hm: HMONITOR, _dc: HDC, _rc: *mut RECT, data: LPARAM) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<(RECT, bool)>);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hm, &mut info).as_bool() {
            let primary = (info.dwFlags & 1) != 0; // MONITORINFOF_PRIMARY
            list.push((info.rcMonitor, primary));
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(cb),
            LPARAM(&mut out as *mut Vec<(RECT, bool)> as isize),
        );
    }
    // Primary monitor first so index 0 is always the user's main display.
    out.sort_by_key(|(_, primary)| !*primary);
    out.into_iter()
        .enumerate()
        .map(|(i, (rect, primary))| {
            let w = (rect.right - rect.left).max(0);
            let h = (rect.bottom - rect.top).max(0);
            let label = if primary {
                format!("Primary ({w}×{h})")
            } else {
                format!("Display {} ({w}×{h})", i + 1)
            };
            MonitorDesc {
                index: i,
                label,
                rect,
                primary,
            }
        })
        .collect()
}

/// Configuration for a native MP4 screen capture session.
#[derive(Clone, Debug)]
pub struct RecConfig {
    pub monitor: MonitorDesc,
    pub fps: u32,
    pub bitrate: u32,
    pub show_cursor: bool,
    pub out_path: PathBuf,
}

/// Live thread-safe handle to an active or recently finished native recording.
pub struct RecSession {
    pub state: AtomicU8,
    pub stop: AtomicBool,
    pub frames: AtomicU64,
    pub elapsed_ms: AtomicU64,
    pub bytes: AtomicU64,
    pub out_path: PathBuf,
    pub err: Mutex<String>,
}

impl RecSession {
    pub fn state(&self) -> u8 {
        self.state.load(Relaxed)
    }
    pub fn is_active(&self) -> bool {
        matches!(self.state(), STATE_RECORDING | STATE_FINALIZING)
    }
    pub fn error(&self) -> String {
        self.err.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn request_stop(&self) {
        self.stop.store(true, Relaxed);
    }
    fn set_error(&self, msg: String) {
        *self.err.lock().unwrap_or_else(|e| e.into_inner()) = msg;
        self.state.store(STATE_ERROR, Relaxed);
    }
}

/// Generate a collision-free output path inside `dir`.
pub fn unique_output_path(dir: &Path, ext: &str) -> PathBuf {
    let _ = fs::create_dir_all(dir);
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let stem = format!(
        "Browso-Recording-{:04}{:02}{:02}-{:02}{:02}{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    );
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    for n in 2..999 {
        let cand = dir.join(format!("{stem}-{n}.{ext}"));
        if !cand.exists() {
            return cand;
        }
    }
    dir.join(format!("{stem}-{}.{}", std::process::id(), ext))
}

/// Format milliseconds as `MM:SS` or `HH:MM:SS`.
pub fn format_duration(ms: u64) -> String {
    let secs = ms / 1000;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Start native H.264 `.mp4` recording on a background worker thread.
pub fn start_native(cfg: RecConfig) -> Arc<RecSession> {
    let session = Arc::new(RecSession {
        state: AtomicU8::new(STATE_RECORDING),
        stop: AtomicBool::new(false),
        frames: AtomicU64::new(0),
        elapsed_ms: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        out_path: cfg.out_path.clone(),
        err: Mutex::new(String::new()),
    });
    let s = Arc::clone(&session);
    thread::Builder::new()
        .name("browso-rec".into())
        .spawn(move || {
            if let Err(e) = record_loop(&s, &cfg) {
                s.set_error(e);
            }
        })
        .ok();
    session
}

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct MfGuard;
impl Drop for MfGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

/// Pack `(hi, lo)` as required by `MFSetAttributeSize` / `MFSetAttributeRatio`.
#[inline]
fn pack_u64(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

fn create_h264_writer(
    out_path: &Path,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
) -> Result<(IMFSinkWriter, u32), String> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create folder: {e}"))?;
    }
    let url = HSTRING::from(out_path.as_os_str());
    let attrs: IMFAttributes = unsafe {
        let mut a: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut a, 2).map_err(|e| format!("MFCreateAttributes: {e}"))?;
        let a = a.ok_or("MFCreateAttributes returned null")?;
        // Allow hardware-accelerated MFTs when available while falling back gracefully to software.
        let _ = a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
        let _ = a.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1);
        a
    };

    let writer: IMFSinkWriter = unsafe {
        MFCreateSinkWriterFromURL(PCWSTR(url.as_ptr()), None, &attrs)
            .map_err(|e| format!("MFCreateSinkWriterFromURL: {e}"))?
    };

    // Output H.264 stream (MP4 container).
    let out_type: IMFMediaType = unsafe {
        let t = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(out): {e}"))?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| format!("MT major: {e}"))?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
            .map_err(|e| format!("MT subtype H264: {e}"))?;
        t.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)
            .map_err(|e| format!("MT bitrate: {e}"))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|e| format!("MT interlace: {e}"))?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height))
            .map_err(|e| format!("MT frame size: {e}"))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1))
            .map_err(|e| format!("MT frame rate: {e}"))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
            .map_err(|e| format!("MT PAR: {e}"))?;
        t
    };

    let stream_idx = unsafe {
        writer
            .AddStream(&out_type)
            .map_err(|e| format!("AddStream(H264): {e}"))?
    };

    // Input RGB32 (bottom-up BGRA matches standard Win32 DIB directly with zero row flip).
    let in_type: IMFMediaType = unsafe {
        let t = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(in): {e}"))?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| format!("in MT major: {e}"))?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| format!("in MT subtype RGB32: {e}"))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|e| format!("in MT interlace: {e}"))?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height))
            .map_err(|e| format!("in MT frame size: {e}"))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1))
            .map_err(|e| format!("in MT frame rate: {e}"))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
            .map_err(|e| format!("in MT PAR: {e}"))?;
        t
    };

    unsafe {
        writer
            .SetInputMediaType(stream_idx, &in_type, None)
            .map_err(|e| format!("SetInputMediaType(RGB32): {e}"))?;
        writer
            .BeginWriting()
            .map_err(|e| format!("BeginWriting: {e}"))?;
    }

    Ok((writer, stream_idx))
}

fn write_bgra_frame(
    writer: &IMFSinkWriter,
    stream_idx: u32,
    pixels: &[u8],
    timestamp_100ns: i64,
    duration_100ns: i64,
) -> Result<(), String> {
    unsafe {
        let buf: IMFMediaBuffer = MFCreateMemoryBuffer(pixels.len() as u32)
            .map_err(|e| format!("MFCreateMemoryBuffer: {e}"))?;
        let mut dst: *mut u8 = std::ptr::null_mut();
        buf.Lock(&mut dst, None, None)
            .map_err(|e| format!("Buffer Lock: {e}"))?;
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), dst, pixels.len());
        let _ = buf.Unlock();
        buf.SetCurrentLength(pixels.len() as u32)
            .map_err(|e| format!("SetCurrentLength: {e}"))?;

        let sample: IMFSample =
            MFCreateSample().map_err(|e| format!("MFCreateSample: {e}"))?;
        sample
            .AddBuffer(&buf)
            .map_err(|e| format!("AddBuffer: {e}"))?;
        sample
            .SetSampleTime(timestamp_100ns)
            .map_err(|e| format!("SetSampleTime: {e}"))?;
        sample
            .SetSampleDuration(duration_100ns)
            .map_err(|e| format!("SetSampleDuration: {e}"))?;
        writer
            .WriteSample(stream_idx, &sample)
            .map_err(|e| format!("WriteSample: {e}"))?;
    }
    Ok(())
}

unsafe fn draw_cursor(mem_dc: HDC, mon_rect: RECT) {
    let mut ci = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    if GetCursorInfo(&mut ci).is_err() || (ci.flags.0 & CURSOR_SHOWING.0) == 0 {
        return;
    }
    let (mut hx, mut hy) = (0i32, 0i32);
    let mut ii = ICONINFO::default();
    if GetIconInfo(ci.hCursor.into(), &mut ii).is_ok() {
        hx = ii.xHotspot as i32;
        hy = ii.yHotspot as i32;
        if !ii.hbmMask.is_invalid() {
            let _ = DeleteObject(ii.hbmMask.into());
        }
        if !ii.hbmColor.is_invalid() {
            let _ = DeleteObject(ii.hbmColor.into());
        }
    }
    let x = ci.ptScreenPos.x - mon_rect.left - hx;
    let y = ci.ptScreenPos.y - mon_rect.top - hy;
    let _ = DrawIconEx(mem_dc, x, y, ci.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
}

fn record_loop(session: &RecSession, cfg: &RecConfig) -> Result<(), String> {
    let fps = cfg.fps.clamp(10, 60);
    // H.264 requires even width and height.
    let width = ((cfg.monitor.width().max(2) as u32) & !1).max(2);
    let height = ((cfg.monitor.height().max(2) as u32) & !1).max(2);
    let frame_bytes = (width as usize) * (height as usize) * 4;
    let frame_dur_100ns = 10_000_000i64 / fps as i64;
    let frame_interval = Duration::from_secs_f64(1.0 / fps as f64);

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let _com = ComGuard;
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| format!("MFStartup: {e}"))?;
    }
    let _mf = MfGuard;

    let (writer, stream_idx) =
        create_h264_writer(&cfg.out_path, width, height, fps, cfg.bitrate)?;

    // Allocate GDI DIB capture surface matching bottom-up RGB32.
    let screen_dc = unsafe { GetDC(None) };
    if screen_dc.is_invalid() {
        return Err("GetDC(screen) failed".into());
    }
    let mem_dc = unsafe { CreateCompatibleDC(Some(screen_dc)) };
    if mem_dc.is_invalid() {
        unsafe {
            ReleaseDC(None, screen_dc);
        }
        return Err("CreateCompatibleDC failed".into());
    }

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Positive height = bottom-up DIB matching MFVideoFormat_RGB32 directly.
            biHeight: height as i32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: frame_bytes as u32,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let dib = unsafe { CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }
        .map_err(|e| {
            unsafe {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
            }
            format!("CreateDIBSection failed: {e}")
        })?;
    if bits.is_null() {
        unsafe {
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
        }
        return Err("CreateDIBSection returned null buffer".into());
    }
    let old_bmp = unsafe { SelectObject(mem_dc, dib.into()) };

    let start = Instant::now();
    let mut frame_idx = 0u64;
    let mut write_err: Option<String> = None;

    while !session.stop.load(Relaxed) {
        let target = start + frame_interval.mul_f64(frame_idx as f64);
        let now = Instant::now();
        if target > now {
            let wait = target - now;
            if wait > Duration::from_millis(2) {
                thread::sleep(wait - Duration::from_millis(1));
            }
        }
        if session.stop.load(Relaxed) {
            break;
        }

        let src_x = cfg.monitor.rect.left;
        let src_y = cfg.monitor.rect.top;
        let blt_ok = unsafe {
            BitBlt(
                mem_dc,
                0,
                0,
                width as i32,
                height as i32,
                Some(screen_dc),
                src_x,
                src_y,
                SRCCOPY | CAPTUREBLT,
            )
        };
        if blt_ok.is_ok() && cfg.show_cursor {
            unsafe { draw_cursor(mem_dc, cfg.monitor.rect) };
        }
        let elapsed_ms = start.elapsed().as_millis() as u64;
        let ts_100ns = (elapsed_ms as i64) * 10_000;
        let slice = unsafe { std::slice::from_raw_parts(bits as *const u8, frame_bytes) };
        if let Err(e) = write_bgra_frame(&writer, stream_idx, slice, ts_100ns, frame_dur_100ns) {
            write_err = Some(e);
            break;
        }
        frame_idx += 1;
        session.frames.store(frame_idx, Relaxed);
        session.elapsed_ms.store(elapsed_ms, Relaxed);
        if frame_idx.is_multiple_of(15) {
            if let Ok(m) = fs::metadata(&cfg.out_path) {
                session.bytes.store(m.len(), Relaxed);
            }
        }
    }

    unsafe {
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
    }

    if let Some(e) = write_err {
        return Err(e);
    }

    session.state.store(STATE_FINALIZING, Relaxed);
    unsafe {
        writer
            .Finalize()
            .map_err(|e| format!("Finalize MP4: {e}"))?;
    }
    if let Ok(m) = fs::metadata(&cfg.out_path) {
        session.bytes.store(m.len(), Relaxed);
    }
    session.state.store(STATE_DONE, Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations_cleanly() {
        assert_eq!(format_duration(0), "00:00");
        assert_eq!(format_duration(65_000), "01:05");
        assert_eq!(format_duration(3_723_000), "01:02:03");
    }

    #[test]
    fn encodes_valid_h264_mp4_via_media_foundation() {
        let dir = std::env::temp_dir().join(format!("browso-rec-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let out = dir.join("sample.mp4");

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let _com = ComGuard;
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).expect("MFStartup");
        }
        let _mf = MfGuard;

        let (w, h, fps) = (320u32, 180u32, 30u32);
        let (writer, stream_idx) =
            create_h264_writer(&out, w, h, fps, 1_000_000).expect("create writer");
        let dur = 10_000_000i64 / fps as i64;
        let mut frame = vec![0u8; (w * h * 4) as usize];
        for i in 0..10i64 {
            let shade = (i * 20) as u8;
            for px in frame.chunks_exact_mut(4) {
                px[0] = shade;
                px[1] = 128;
                px[2] = 255u8.saturating_sub(shade);
                px[3] = 255;
            }
            write_bgra_frame(&writer, stream_idx, &frame, i * dur, dur).expect("write frame");
        }
        unsafe {
            writer.Finalize().expect("finalize");
        }
        let bytes = fs::read(&out).expect("read mp4");
        assert!(bytes.len() > 256, "MP4 too small: {} bytes", bytes.len());
        assert_eq!(&bytes[4..8], b"ftyp", "missing MP4 ftyp box");
        let _ = fs::remove_dir_all(&dir);
    }
}
