//! Native pure-Rust screen recorder ("OBS-lite"): captures a display monitor via Win32 GDI
//! (`BitBlt` + optional cursor overlay) AND optional system/web audio via WASAPI Loopback
//! (`IAudioClient` + `AUDCLNT_STREAMFLAGS_LOOPBACK`), encoding straight to H.264 + AAC `.mp4`
//! via Windows Media Foundation (`IMFSinkWriter`). Zero ffmpeg, zero WebView2, low RAM overhead.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{BOOL, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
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

const AAC_SAMPLE_RATE_DEFAULT: u32 = 48_000;
const AAC_CHANNELS: u32 = 2;
const AAC_BITRATE: u32 = 192_000;
const WAVE_FORMAT_PCM_TAG: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const KSDATAFORMAT_SUBTYPE_PCM: GUID =
    GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDeviceDesc {
    pub id: String,
    pub name: String,
}

/// Read the friendly display name for a WASAPI render endpoint ID directly from the Windows registry.
fn audio_device_friendly_name(endpoint_id: &str) -> Option<String> {
    // Endpoint IDs look like "{0.0.0.00000000}.{guid}"; registry uses the trailing "{guid}".
    let guid = endpoint_id.rsplit('.').next().unwrap_or(endpoint_id);
    if !guid.starts_with('{') || !guid.ends_with('}') {
        return None;
    }
    let subkey = format!(
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\Render\\{guid}\\Properties"
    );
    let subkey_w = HSTRING::from(subkey);
    let val_name = HSTRING::from("{a45c254e-df1c-4efd-8020-67d146a850e0},14");
    let mut size = 0u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(val_name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if status.0 != 0 || size < 2 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(val_name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if status.0 != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Enumerate active Windows audio render endpoints for native WASAPI loopback capture.
/// Zero PowerShell, zero admin rights. Returns empty on headless systems with no audio hardware.
pub fn list_audio_devices() -> Vec<AudioDeviceDesc> {
    let mut out = Vec::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return out;
        };
        let Ok(coll) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        let count = coll.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(dev) = coll.Item(i) else { continue };
            let Ok(pw) = dev.GetId() else { continue };
            let id = pw.to_string().unwrap_or_default();
            CoTaskMemFree(Some(pw.0 as *const std::ffi::c_void));
            if id.is_empty() {
                continue;
            }
            let name = audio_device_friendly_name(&id)
                .unwrap_or_else(|| format!("Output {}", i + 1));
            out.push(AudioDeviceDesc { id, name });
        }
    }
    out
}

/// Configuration for a native MP4 screen capture session.
#[derive(Clone, Debug)]
pub struct RecConfig {
    pub monitor: MonitorDesc,
    pub fps: u32,
    pub bitrate: u32,
    pub show_cursor: bool,
    pub record_audio: bool,
    /// Specific WASAPI render endpoint ID, or `None` for the Windows default output device.
    pub audio_device_id: Option<String>,
    pub out_path: PathBuf,
}

/// Live thread-safe handle to an active or recently finished native recording.
pub struct RecSession {
    pub state: AtomicU8,
    pub stop: AtomicBool,
    pub audio_active: AtomicBool,
    pub frames: AtomicU64,
    pub elapsed_ms: AtomicU64,
    pub bytes: AtomicU64,
    pub out_path: PathBuf,
    pub err: Mutex<String>,
    worker: Mutex<Option<JoinHandle<()>>>,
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
    /// Request stop and block until the worker finishes `IMFSinkWriter::Finalize()`,
    /// guaranteeing the MP4 `moov` atom is flushed before process exit.
    pub fn finalize_blocking(&self) {
        self.request_stop();
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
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

/// Start native H.264 (+ optional WASAPI loopback AAC) `.mp4` recording on a background thread.
pub fn start_native(cfg: RecConfig) -> Arc<RecSession> {
    let session = Arc::new(RecSession {
        state: AtomicU8::new(STATE_RECORDING),
        stop: AtomicBool::new(false),
        audio_active: AtomicBool::new(false),
        frames: AtomicU64::new(0),
        elapsed_ms: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        out_path: cfg.out_path.clone(),
        err: Mutex::new(String::new()),
        worker: Mutex::new(None),
    });
    let s = Arc::clone(&session);
    let out_cleanup = cfg.out_path.clone();
    match thread::Builder::new()
        .name("browso-rec".into())
        .spawn(move || {
            if let Err(e) = record_loop(&s, &cfg) {
                let _ = fs::remove_file(&out_cleanup);
                s.set_error(e);
            }
        }) {
        Ok(handle) => {
            *session.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
        }
        Err(e) => {
            session.set_error(format!("Failed to start recorder thread: {e}"));
        }
    }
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

#[derive(Clone, Copy, Debug)]
enum AudioSampleFmt {
    Float32,
    Pcm16,
    Pcm24,
    Pcm32,
}

/// Convert arbitrary WASAPI mix-format frames into stereo signed 16-bit PCM (`i16` interleaved).
fn convert_audio_to_stereo_i16(
    src: &[u8],
    frames: usize,
    channels: usize,
    bits_per_sample: usize,
    fmt: AudioSampleFmt,
    silent: bool,
) -> Vec<i16> {
    if frames == 0 {
        return Vec::new();
    }
    if silent || channels == 0 {
        return vec![0i16; frames * 2];
    }
    let bytes_per_sample = (bits_per_sample / 8).max(1);
    let frame_stride = channels * bytes_per_sample;
    let mut out = Vec::with_capacity(frames * 2);

    let read_i16 = |offset: usize| -> i16 {
        let Some(slice) = src.get(offset..offset + bytes_per_sample) else {
            return 0;
        };
        match fmt {
            AudioSampleFmt::Float32 if slice.len() >= 4 => {
                let v = f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
                let c = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
                (c * 32767.0) as i16
            }
            AudioSampleFmt::Pcm16 if slice.len() >= 2 => {
                i16::from_le_bytes([slice[0], slice[1]])
            }
            AudioSampleFmt::Pcm24 if slice.len() >= 3 => {
                let raw = ((slice[2] as i32) << 24)
                    | ((slice[1] as i32) << 16)
                    | ((slice[0] as i32) << 8);
                (raw >> 16) as i16
            }
            AudioSampleFmt::Pcm32 if slice.len() >= 4 => {
                (i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) >> 16) as i16
            }
            _ => 0,
        }
    };

    for f in 0..frames {
        let base = f * frame_stride;
        let l = read_i16(base);
        let r = if channels >= 2 {
            read_i16(base + bytes_per_sample)
        } else {
            l
        };
        out.push(l);
        out.push(r);
    }
    out
}

/// Linear resampler for interleaved stereo `i16` when device rate differs from AAC output rate.
fn resample_stereo_i16(input: &[i16], src_rate: u32, dst_rate: u32) -> Vec<i16> {
    if input.is_empty() || src_rate == dst_rate || src_rate == 0 || dst_rate == 0 {
        return input.to_vec();
    }
    let in_frames = input.len() / 2;
    let out_frames = ((in_frames as u64) * (dst_rate as u64) / (src_rate as u64)).max(1) as usize;
    let mut out = Vec::with_capacity(out_frames * 2);
    let ratio = (in_frames as f64 - 1.0).max(0.0) / (out_frames as f64 - 1.0).max(1.0);
    for i in 0..out_frames {
        let pos = i as f64 * ratio;
        let idx = (pos.floor() as usize).min(in_frames.saturating_sub(1));
        let next = (idx + 1).min(in_frames.saturating_sub(1));
        let frac = pos - idx as f64;
        let l = input[idx * 2] as f64 * (1.0 - frac) + input[next * 2] as f64 * frac;
        let r = input[idx * 2 + 1] as f64 * (1.0 - frac) + input[next * 2 + 1] as f64 * frac;
        out.push(l.round().clamp(-32768.0, 32767.0) as i16);
        out.push(r.round().clamp(-32768.0, 32767.0) as i16);
    }
    out
}

struct WasapiLoopback {
    audio_client: IAudioClient,
    capture_client: IAudioCaptureClient,
    src_rate: u32,
    dst_rate: u32,
    channels: usize,
    bits: usize,
    fmt: AudioSampleFmt,
}

impl WasapiLoopback {
    fn start(device_id: Option<&str>) -> Result<Self, String> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("MMDeviceEnumerator: {e}"))?;
            let device = match device_id.filter(|s| !s.is_empty()) {
                Some(id) => enumerator
                    .GetDevice(&HSTRING::from(id))
                    .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
                    .map_err(|e| format!("GetDevice: {e}"))?,
                None => enumerator
                    .GetDefaultAudioEndpoint(eRender, eConsole)
                    .map_err(|e| format!("GetDefaultAudioEndpoint: {e}"))?,
            };
            let audio_client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("Activate IAudioClient: {e}"))?;

            let fmt_ptr = audio_client
                .GetMixFormat()
                .map_err(|e| format!("GetMixFormat: {e}"))?;
            if fmt_ptr.is_null() {
                return Err("GetMixFormat returned null".into());
            }

            let wf = std::ptr::read_unaligned(fmt_ptr);
            let src_rate = wf.nSamplesPerSec;
            let channels = wf.nChannels as usize;
            let bits = wf.wBitsPerSample as usize;
            let fmt = if wf.wFormatTag == WAVE_FORMAT_IEEE_FLOAT_TAG {
                AudioSampleFmt::Float32
            } else if wf.wFormatTag == WAVE_FORMAT_PCM_TAG {
                match bits {
                    16 => AudioSampleFmt::Pcm16,
                    24 => AudioSampleFmt::Pcm24,
                    32 => AudioSampleFmt::Pcm32,
                    _ => AudioSampleFmt::Pcm16,
                }
            } else if wf.wFormatTag == WAVE_FORMAT_EXTENSIBLE_TAG {
                let ext = std::ptr::read_unaligned(fmt_ptr as *const WAVEFORMATEXTENSIBLE);
                let sub = std::ptr::addr_of!(ext.SubFormat).read_unaligned();
                if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
                    AudioSampleFmt::Float32
                } else if sub == KSDATAFORMAT_SUBTYPE_PCM {
                    match bits {
                        16 => AudioSampleFmt::Pcm16,
                        24 => AudioSampleFmt::Pcm24,
                        32 => AudioSampleFmt::Pcm32,
                        _ => AudioSampleFmt::Pcm16,
                    }
                } else {
                    AudioSampleFmt::Float32
                }
            } else {
                AudioSampleFmt::Float32
            };

            // 200 ms shared loopback buffer avoids drops during 30/60 FPS video encoding.
            let buffer_dur_100ns = 2_000_000i64;
            let init_res = audio_client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                buffer_dur_100ns,
                0,
                fmt_ptr,
                None,
            );
            CoTaskMemFree(Some(fmt_ptr as *const std::ffi::c_void));
            init_res.map_err(|e| format!("IAudioClient::Initialize(LOOPBACK): {e}"))?;

            let capture_client: IAudioCaptureClient = audio_client
                .GetService()
                .map_err(|e| format!("GetService(IAudioCaptureClient): {e}"))?;
            audio_client
                .Start()
                .map_err(|e| format!("IAudioClient::Start: {e}"))?;

            // Media Foundation's AAC encoder supports 44100 Hz and 48000 Hz natively.
            let dst_rate = if src_rate == 44_100 || src_rate == 48_000 {
                src_rate
            } else {
                AAC_SAMPLE_RATE_DEFAULT
            };

            Ok(Self {
                audio_client,
                capture_client,
                src_rate,
                dst_rate,
                channels,
                bits,
                fmt,
            })
        }
    }

    /// Drain all queued loopback packets into stereo 16-bit PCM samples at `dst_rate`.
    fn drain_pcm(&self) -> Vec<i16> {
        let mut raw_stereo = Vec::new();
        let frame_bytes = (self.channels * (self.bits / 8).max(1)).max(1);
        unsafe {
            loop {
                let Ok(packet_frames) = self.capture_client.GetNextPacketSize() else {
                    break;
                };
                if packet_frames == 0 {
                    break;
                }
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut frames_avail = 0u32;
                let mut flags = 0u32;
                if self
                    .capture_client
                    .GetBuffer(&mut data_ptr, &mut frames_avail, &mut flags, None, None)
                    .is_err()
                {
                    break;
                }
                let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data_ptr.is_null();
                let n = frames_avail as usize;
                let chunk = if silent {
                    convert_audio_to_stereo_i16(&[], n, self.channels, self.bits, self.fmt, true)
                } else {
                    let bytes = std::slice::from_raw_parts(data_ptr, n * frame_bytes);
                    convert_audio_to_stereo_i16(bytes, n, self.channels, self.bits, self.fmt, false)
                };
                let _ = self.capture_client.ReleaseBuffer(frames_avail);
                raw_stereo.extend_from_slice(&chunk);
            }
        }
        resample_stereo_i16(&raw_stereo, self.src_rate, self.dst_rate)
    }
}

impl Drop for WasapiLoopback {
    fn drop(&mut self) {
        unsafe {
            let _ = self.audio_client.Stop();
        }
    }
}

/// Pack `(hi, lo)` as required by `MFSetAttributeSize` / `MFSetAttributeRatio`.
#[inline]
fn pack_u64(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

fn create_mp4_writer(
    out_path: &Path,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
    audio_rate: Option<u32>,
    hw_accel: bool,
) -> Result<(IMFSinkWriter, u32, Option<u32>), String> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create folder: {e}"))?;
    }
    let url = HSTRING::from(out_path.as_os_str());
    let attrs: IMFAttributes = unsafe {
        let mut a: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut a, 2).map_err(|e| format!("MFCreateAttributes: {e}"))?;
        let a = a.ok_or("MFCreateAttributes returned null")?;
        let _ = a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, if hw_accel { 1 } else { 0 });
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

    let video_idx = unsafe {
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
            .SetInputMediaType(video_idx, &in_type, None)
            .map_err(|e| format!("SetInputMediaType(RGB32): {e}"))?;
    }

    // Optional AAC audio stream (stereo 16-bit PCM input -> AAC-LC 192 kbps output).
    let audio_idx = if let Some(sr) = audio_rate {
        unsafe {
            let a_out = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(a_out): {e}"))?;
            a_out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| format!("a_out major: {e}"))?;
            a_out.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)
                .map_err(|e| format!("a_out AAC: {e}"))?;
            a_out.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                .map_err(|e| format!("a_out bits: {e}"))?;
            a_out.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sr)
                .map_err(|e| format!("a_out sr: {e}"))?;
            a_out.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AAC_CHANNELS)
                .map_err(|e| format!("a_out ch: {e}"))?;
            a_out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AAC_BITRATE / 8)
                .map_err(|e| format!("a_out bitrate: {e}"))?;
            let idx = writer
                .AddStream(&a_out)
                .map_err(|e| format!("AddStream(AAC): {e}"))?;

            let a_in = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(a_in): {e}"))?;
            a_in.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| format!("a_in major: {e}"))?;
            a_in.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                .map_err(|e| format!("a_in PCM: {e}"))?;
            a_in.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                .map_err(|e| format!("a_in bits: {e}"))?;
            a_in.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sr)
                .map_err(|e| format!("a_in sr: {e}"))?;
            a_in.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AAC_CHANNELS)
                .map_err(|e| format!("a_in ch: {e}"))?;
            let block_align = AAC_CHANNELS * 2;
            a_in.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block_align)
                .map_err(|e| format!("a_in align: {e}"))?;
            a_in.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, sr * block_align)
                .map_err(|e| format!("a_in avg: {e}"))?;
            writer
                .SetInputMediaType(idx, &a_in, None)
                .map_err(|e| format!("SetInputMediaType(PCM): {e}"))?;
            Some(idx)
        }
    } else {
        None
    };

    unsafe {
        writer
            .BeginWriting()
            .map_err(|e| format!("BeginWriting: {e}"))?;
    }

    Ok((writer, video_idx, audio_idx))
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

        let sample: IMFSample = MFCreateSample().map_err(|e| format!("MFCreateSample: {e}"))?;
        sample.AddBuffer(&buf).map_err(|e| format!("AddBuffer: {e}"))?;
        sample
            .SetSampleTime(timestamp_100ns)
            .map_err(|e| format!("SetSampleTime: {e}"))?;
        sample
            .SetSampleDuration(duration_100ns)
            .map_err(|e| format!("SetSampleDuration: {e}"))?;
        writer
            .WriteSample(stream_idx, &sample)
            .map_err(|e| format!("WriteSample(video): {e}"))?;
    }
    Ok(())
}

fn write_pcm_audio(
    writer: &IMFSinkWriter,
    stream_idx: u32,
    samples_i16: &[i16],
    sample_rate: u32,
    timestamp_100ns: i64,
) -> Result<(), String> {
    if samples_i16.is_empty() {
        return Ok(());
    }
    let frames = (samples_i16.len() / 2) as u64;
    let byte_len = samples_i16.len() * 2;
    let dur_100ns = ((frames * 10_000_000) / (sample_rate.max(1) as u64)).max(1) as i64;
    unsafe {
        let buf: IMFMediaBuffer = MFCreateMemoryBuffer(byte_len as u32)
            .map_err(|e| format!("MFCreateMemoryBuffer(audio): {e}"))?;
        let mut dst: *mut u8 = std::ptr::null_mut();
        buf.Lock(&mut dst, None, None)
            .map_err(|e| format!("Audio buffer Lock: {e}"))?;
        std::ptr::copy_nonoverlapping(samples_i16.as_ptr() as *const u8, dst, byte_len);
        let _ = buf.Unlock();
        buf.SetCurrentLength(byte_len as u32)
            .map_err(|e| format!("Audio SetCurrentLength: {e}"))?;

        let sample: IMFSample =
            MFCreateSample().map_err(|e| format!("MFCreateSample(audio): {e}"))?;
        sample
            .AddBuffer(&buf)
            .map_err(|e| format!("Audio AddBuffer: {e}"))?;
        sample
            .SetSampleTime(timestamp_100ns)
            .map_err(|e| format!("Audio SetSampleTime: {e}"))?;
        sample
            .SetSampleDuration(dur_100ns)
            .map_err(|e| format!("Audio SetSampleDuration: {e}"))?;
        writer
            .WriteSample(stream_idx, &sample)
            .map_err(|e| format!("WriteSample(audio): {e}"))?;
    }
    Ok(())
}

/// Confirm the finalized MP4 file contains both `ftyp` and `moov` atoms.
fn verify_mp4_valid(path: &Path) -> Result<u64, String> {
    let bytes = fs::read(path).map_err(|e| format!("Cannot read saved MP4: {e}"))?;
    if bytes.len() < 256 || &bytes[4..8] != b"ftyp" {
        return Err("Saved MP4 header is invalid or empty".into());
    }
    if !bytes.windows(4).any(|w| w == b"moov") {
        return Err("Saved MP4 is missing its moov index atom".into());
    }
    Ok(bytes.len() as u64)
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

fn pump_audio(
    loopback: &WasapiLoopback,
    writer: &IMFSinkWriter,
    audio_idx: u32,
    elapsed_ms: u64,
    audio_frames_written: &mut u64,
) -> Result<(), String> {
    let mut pcm = loopback.drain_pcm();
    let expected_frames = (elapsed_ms * loopback.dst_rate as u64) / 1000;
    let captured_frames = (pcm.len() / 2) as u64;
    let after_capture = *audio_frames_written + captured_frames;
    // Pad silence when Windows stops emitting loopback packets (no app playing sound)
    // so the AAC track stays tightly locked to the video clock.
    if expected_frames > after_capture {
        let gap = (expected_frames - after_capture).min(loopback.dst_rate as u64 * 2);
        let mut padded = Vec::with_capacity((gap as usize) * 2 + pcm.len());
        padded.resize((gap as usize) * 2, 0);
        padded.extend_from_slice(&pcm);
        pcm = padded;
    }
    if !pcm.is_empty() {
        let ts_100ns = ((*audio_frames_written * 10_000_000) / loopback.dst_rate as u64) as i64;
        write_pcm_audio(writer, audio_idx, &pcm, loopback.dst_rate, ts_100ns)?;
        *audio_frames_written += (pcm.len() / 2) as u64;
    }
    Ok(())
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

    // Try WASAPI loopback when audio capture is enabled; fall back gracefully to video-only on headless systems.
    let loopback = if cfg.record_audio {
        WasapiLoopback::start(cfg.audio_device_id.as_deref()).ok()
    } else {
        None
    };
    let audio_rate = loopback.as_ref().map(|l| l.dst_rate);

    // Prefer hardware-accelerated H.264 MFT, falling back cleanly to software MFT when drivers reject it.
    let (writer, video_idx, audio_idx, loopback) =
        match create_mp4_writer(&cfg.out_path, width, height, fps, cfg.bitrate, audio_rate, true) {
            Ok((w, vi, ai)) => (w, vi, ai, loopback),
            Err(_) => {
                match create_mp4_writer(
                    &cfg.out_path,
                    width,
                    height,
                    fps,
                    cfg.bitrate,
                    audio_rate,
                    false,
                ) {
                    Ok((w, vi, ai)) => (w, vi, ai, loopback),
                    Err(e) if audio_rate.is_some() => {
                        // Retry video-only if AAC stream negotiation fails on this Windows installation.
                        let (w, vi, _) = create_mp4_writer(
                            &cfg.out_path,
                            width,
                            height,
                            fps,
                            cfg.bitrate,
                            None,
                            false,
                        )
                        .map_err(|ve| format!("{ve} (audio error: {e})"))?;
                        (w, vi, None, None)
                    }
                    Err(e) => return Err(e),
                }
            }
        };
    session
        .audio_active
        .store(audio_idx.is_some() && loopback.is_some(), Relaxed);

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
    let mut last_video_ts = -1i64;
    let mut audio_frames_written = 0u64;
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
        // Strictly monotonic video timestamps prevent Media Foundation Finalize() failures.
        let raw_ts = (elapsed_ms as i64) * 10_000;
        let ts_100ns = if last_video_ts < 0 {
            raw_ts
        } else {
            raw_ts.max(last_video_ts + 10_000)
        };
        last_video_ts = ts_100ns;

        let slice = unsafe { std::slice::from_raw_parts(bits as *const u8, frame_bytes) };
        if let Err(e) = write_bgra_frame(&writer, video_idx, slice, ts_100ns, frame_dur_100ns) {
            write_err = Some(e);
            break;
        }

        if let (Some(lb), Some(ai)) = (&loopback, audio_idx) {
            if let Err(e) = pump_audio(lb, &writer, ai, elapsed_ms, &mut audio_frames_written) {
                write_err = Some(e);
                break;
            }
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

    // Drain any final audio samples captured right before stop.
    if write_err.is_none() {
        if let (Some(lb), Some(ai)) = (&loopback, audio_idx) {
            let final_ms = start.elapsed().as_millis() as u64;
            let _ = pump_audio(lb, &writer, ai, final_ms, &mut audio_frames_written);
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
    if frame_idx == 0 {
        return Err("Recording stopped before any frame was captured".into());
    }

    session.state.store(STATE_FINALIZING, Relaxed);
    unsafe {
        writer
            .Finalize()
            .map_err(|e| format!("Finalize MP4: {e}"))?;
    }
    let size = verify_mp4_valid(&cfg.out_path)?;
    session.bytes.store(size, Relaxed);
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
    fn enumerates_audio_devices_safely() {
        let devs = list_audio_devices();
        for d in devs {
            assert!(!d.id.is_empty());
            assert!(!d.name.is_empty());
        }
    }

    #[test]
    fn converts_and_resamples_audio_to_stereo_i16() {
        let mut f32_bytes = Vec::new();
        for s in [0.5f32, -0.5f32, 1.5f32, -1.5f32] {
            f32_bytes.extend_from_slice(&s.to_le_bytes());
        }
        let pcm = convert_audio_to_stereo_i16(&f32_bytes, 2, 2, 32, AudioSampleFmt::Float32, false);
        assert_eq!(pcm.len(), 4);
        assert!(pcm[0] > 16000 && pcm[1] < -16000);
        assert_eq!(pcm[2], 32767);
        assert_eq!(pcm[3], -32767);

        let silent = convert_audio_to_stereo_i16(&[], 4, 2, 32, AudioSampleFmt::Float32, true);
        assert_eq!(silent, vec![0i16; 8]);

        let mono = [1000i16.to_le_bytes(), (-1000i16).to_le_bytes()].concat();
        let stereo = convert_audio_to_stereo_i16(&mono, 2, 1, 16, AudioSampleFmt::Pcm16, false);
        assert_eq!(stereo, vec![1000, 1000, -1000, -1000]);

        let resampled = resample_stereo_i16(&[1000i16; 96], 48_000, 96_000);
        assert_eq!(resampled.len(), 192);
    }

    #[test]
    fn encodes_valid_h264_aac_mp4_via_media_foundation() {
        let dir = std::env::temp_dir().join(format!("browso-rec-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let out = dir.join("sample_av.mp4");

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let _com = ComGuard;
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).expect("MFStartup");
        }
        let _mf = MfGuard;

        let (w, h, fps, sr) = (320u32, 180u32, 30u32, 48_000u32);
        let (writer, video_idx, audio_idx) =
            create_mp4_writer(&out, w, h, fps, 1_000_000, Some(sr), false)
                .expect("create A/V writer");
        let audio_idx = audio_idx.expect("AAC audio stream missing");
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
            write_bgra_frame(&writer, video_idx, &frame, i * dur, dur).expect("write video");
        }
        // 0.33 s of 440 Hz stereo sine wave
        let frames_audio = (sr / 3) as usize;
        let mut pcm = Vec::with_capacity(frames_audio * 2);
        for n in 0..frames_audio {
            let s = ((n as f32 * 440.0 * std::f32::consts::TAU / sr as f32).sin() * 12000.0) as i16;
            pcm.push(s);
            pcm.push(s);
        }
        write_pcm_audio(&writer, audio_idx, &pcm, sr, 0).expect("write audio");
        unsafe {
            writer.Finalize().expect("finalize");
        }
        let size = verify_mp4_valid(&out).expect("valid MP4");
        assert!(size > 512, "MP4 too small: {size} bytes");
        let bytes = fs::read(&out).expect("read mp4");
        assert!(bytes.windows(4).any(|w| w == b"vide"), "missing video track");
        assert!(bytes.windows(4).any(|w| w == b"soun"), "missing AAC audio track");
        let _ = fs::remove_dir_all(&dir);
    }
}
