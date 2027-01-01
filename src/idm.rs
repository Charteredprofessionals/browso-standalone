//! IDM-style multi-segment parallel HTTP/HTTPS download accelerator built on native WinHTTP.
//! Probes `Accept-Ranges` + `Content-Length`, splits large downloads across up to 16 parallel
//! range workers writing directly into exact byte offsets of a `.part` file, persists atomic
//! `.part.browso-dl` JSON checkpoints for restart-safe resume, enforces a global token-bucket
//! bandwidth cap, tracks live per-segment progress blocks for the Downloads UI, and supports
//! Pause/Resume/Cancel.

use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

pub const RUN: u8 = 0;
pub const DONE: u8 = 1;
pub const STOPPED: u8 = 2;

const MIN_MULTI_SEG_BYTES: u64 = 128 * 1024; // 128 KB threshold for parallel splitting
const CHECKPOINT_INTERVAL_BYTES: u64 = 512 * 1024; // Save checkpoint every ~512 KB

/// Global bandwidth cap in bytes per second (`0` = unlimited).
static SPEED_LIMIT_BPS: AtomicU64 = AtomicU64::new(0);

struct TokenBucket {
    tokens: f64,
    last: Instant,
}

static TOKEN_BUCKET: OnceLock<Mutex<TokenBucket>> = OnceLock::new();

fn token_bucket() -> &'static Mutex<TokenBucket> {
    TOKEN_BUCKET.get_or_init(|| {
        Mutex::new(TokenBucket {
            tokens: 0.0,
            last: Instant::now(),
        })
    })
}

/// Set the global IDM download speed limit in KB/s (`0` = unlimited).
pub fn set_speed_limit_kbps(kbps: u64) {
    SPEED_LIMIT_BPS.store(kbps.saturating_mul(1024), Relaxed);
}

/// Return the current global IDM download speed limit in KB/s (`0` = unlimited).
#[cfg(test)]
pub fn speed_limit_kbps() -> u64 {
    SPEED_LIMIT_BPS.load(Relaxed) / 1024
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentProgress {
    pub start: u64,
    pub end: u64,
    pub done: u64,
}

impl SegmentProgress {
    pub fn len(self) -> u64 {
        self.end.saturating_sub(self.start) + 1
    }
    pub fn frac(self) -> f32 {
        let l = self.len();
        if l == 0 { 1.0 } else { (self.done as f32 / l as f32).clamp(0.0, 1.0) }
    }
}

/// Serializable per-segment byte offset state stored inside `.browso-dl` checkpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentState {
    pub start: u64,
    pub end: u64,
    pub done: u64,
}

impl SegmentState {
    fn len(self) -> u64 {
        self.end.saturating_sub(self.start) + 1
    }
}

/// Restart-safe persistent download checkpoint stored next to the `.part` file as `.part.browso-dl`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdmCheckpoint {
    pub url: String,
    pub dest: PathBuf,
    pub part_path: PathBuf,
    pub host: String,
    pub total: u64,
    pub accept_ranges: bool,
    pub segments: Vec<SegmentState>,
}

fn checkpoint_path_for(part_path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.browso-dl", part_path.display()))
}

fn save_checkpoint_atomic(cp_path: &Path, cp: &IdmCheckpoint) -> std::io::Result<()> {
    if let Some(parent) = cp_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let tmp = PathBuf::from(format!("{}.tmp", cp_path.display()));
    let data = serde_json::to_vec(cp)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    {
        let mut f = File::create(&tmp)?;
        f.write_all(&data)?;
        f.sync_all()?;
    }
    if fs::rename(&tmp, cp_path).is_err() {
        // Fallback when target cannot be replaced directly on Windows.
        let _ = fs::remove_file(cp_path);
        if let Err(e) = fs::rename(&tmp, cp_path) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
    }
    Ok(())
}

fn remove_checkpoint(cp_path: &Path) {
    let _ = fs::remove_file(cp_path);
    let tmp = PathBuf::from(format!("{}.tmp", cp_path.display()));
    let _ = fs::remove_file(tmp);
}

/// Scan `dir` for incomplete `*.browso-dl` checkpoint sidecars whose `.part` file still exists.
pub fn load_incomplete_checkpoints(dir: &Path) -> Vec<IdmCheckpoint> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let is_cp = p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.to_ascii_lowercase().ends_with(".browso-dl"));
        if !is_cp {
            continue;
        }
        let Ok(bytes) = fs::read(&p) else {
            continue;
        };
        let Ok(cp) = serde_json::from_slice::<IdmCheckpoint>(&bytes) else {
            continue;
        };
        if cp.part_path.is_file() {
            out.push(cp);
        }
    }
    out
}

struct CheckpointCtx {
    cp_path: PathBuf,
    url: String,
    dest: PathBuf,
    part_path: PathBuf,
    host: String,
    total: u64,
    accept_ranges: bool,
    last_saved_bytes: AtomicU64,
    write_lock: Mutex<()>,
}

impl CheckpointCtx {
    fn new(
        url: String,
        dest: PathBuf,
        part_path: PathBuf,
        host: String,
        total: u64,
        accept_ranges: bool,
        initial_got: u64,
    ) -> Self {
        Self {
            cp_path: checkpoint_path_for(&part_path),
            url,
            dest,
            part_path,
            host,
            total,
            accept_ranges,
            last_saved_bytes: AtomicU64::new(initial_got),
            write_lock: Mutex::new(()),
        }
    }

    fn maybe_persist(&self, job: &IdmJob) {
        let got = job.got.load(Relaxed).max(0) as u64;
        let last = self.last_saved_bytes.load(Relaxed);
        if got.saturating_sub(last) >= CHECKPOINT_INTERVAL_BYTES {
            self.persist(job, false);
        }
    }

    fn persist(&self, job: &IdmJob, force: bool) {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let got = job.got.load(Relaxed).max(0) as u64;
        if !force && got.saturating_sub(self.last_saved_bytes.load(Relaxed)) < CHECKPOINT_INTERVAL_BYTES {
            return;
        }
        let segments: Vec<SegmentState> = job
            .seg_snapshot()
            .into_iter()
            .map(|s| SegmentState { start: s.start, end: s.end, done: s.done })
            .collect();
        let cp = IdmCheckpoint {
            url: self.url.clone(),
            dest: self.dest.clone(),
            part_path: self.part_path.clone(),
            host: self.host.clone(),
            total: self.total,
            accept_ranges: self.accept_ranges,
            segments,
        };
        if save_checkpoint_atomic(&self.cp_path, &cp).is_ok() {
            self.last_saved_bytes.store(got, Relaxed);
        }
    }
}

pub struct IdmJob {
    pub host: String,
    pub got: AtomicI64,
    pub total: AtomicI64,
    pub state: AtomicU8,
    pub paused: AtomicBool,
    pub canceled: AtomicBool,
    pub segments: Mutex<Vec<SegmentProgress>>,
    path: Mutex<PathBuf>,
    part_path: Mutex<Option<PathBuf>>,
    cp_path: Mutex<Option<PathBuf>>,
    user_canceled: AtomicBool,
    why: Mutex<&'static str>,
}

impl IdmJob {
    pub fn path(&self) -> PathBuf {
        self.path.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn why(&self) -> &'static str {
        *self.why.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn cancel(&self) {
        self.user_canceled.store(true, Relaxed);
        self.canceled.store(true, Relaxed);
        self.paused.store(false, Relaxed);
    }
    pub fn seg_snapshot(&self) -> Vec<SegmentProgress> {
        self.segments.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn set_err(&self, msg: &'static str) {
        *self.why.lock().unwrap_or_else(|e| e.into_inner()) = msg;
        self.state.store(STOPPED, Relaxed);
    }
    fn cleanup_part(&self) {
        if let Some(p) = self.part_path.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = fs::remove_file(p);
        }
        if let Some(cp) = self.cp_path.lock().unwrap_or_else(|e| e.into_inner()).take() {
            remove_checkpoint(&cp);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedUrl {
    https: bool,
    host: String,
    port: u16,
    path_query: String,
}

fn parse_http_url(raw: &str) -> Result<ParsedUrl, &'static str> {
    let trimmed = raw.trim();
    let (https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("Only HTTP and HTTPS URLs are supported");
    };
    let (authority, path_query) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() {
        return Err("Missing host name");
    }
    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p.parse::<u16>().map_err(|_| "Invalid port")?;
        (h.to_string(), port)
    } else {
        (authority.to_string(), if https { 443 } else { 80 })
    };
    Ok(ParsedUrl { https, host, port, path_query })
}

pub fn plan_segments(total_bytes: u64, requested: usize) -> Vec<SegmentProgress> {
    if total_bytes == 0 {
        return Vec::new();
    }
    let count = if total_bytes < MIN_MULTI_SEG_BYTES {
        1
    } else {
        requested.clamp(1, 16).min((total_bytes / 16_384).max(1) as usize)
    };
    let base = total_bytes / count as u64;
    let rem = total_bytes % count as u64;
    let mut out = Vec::with_capacity(count);
    let mut cur = 0u64;
    for i in 0..count {
        let size = base + if (i as u64) < rem { 1 } else { 0 };
        let end = cur + size - 1;
        out.push(SegmentProgress { start: cur, end, done: 0 });
        cur = end + 1;
    }
    out
}

pub fn filename_from_url(url: &str) -> String {
    let without_q = url.split(['?', '#']).next().unwrap_or(url);
    let raw = without_q.rsplit('/').next().unwrap_or("download.bin");
    let clean: String = raw
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control())
        .collect();
    if clean.trim().is_empty() { "download.bin".into() } else { clean.trim().to_string() }
}

fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let _ = fs::create_dir_all(dir);
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("download");
    let ext = p.extension().and_then(|e| e.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
    for i in 1..1000 {
        let next = dir.join(format!("{stem} ({i}){ext}"));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem}_{}{ext}", std::process::id()))
}

struct WinHttpGuard(*mut c_void);
impl Drop for WinHttpGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { let _ = WinHttpCloseHandle(self.0); }
        }
    }
}

fn query_header_u64(req: *mut c_void, flag: u32) -> Option<u64> {
    if (flag & WINHTTP_QUERY_FLAG_NUMBER) != 0 {
        let mut val: u32 = 0;
        let mut len = std::mem::size_of::<u32>() as u32;
        let ok = unsafe { WinHttpQueryHeaders(req, flag, PCWSTR::null(), Some(&mut val as *mut u32 as _), &mut len, std::ptr::null_mut()) };
        if ok.is_ok() { Some(u64::from(val)) } else { None }
    } else {
        let mut buf = [0u16; 128];
        let mut len = (buf.len() * 2) as u32;
        let ok = unsafe { WinHttpQueryHeaders(req, flag, PCWSTR::null(), Some(buf.as_mut_ptr() as _), &mut len, std::ptr::null_mut()) };
        if ok.is_err() {
            return None;
        }
        let s = String::from_utf16_lossy(&buf[..(len as usize / 2)]);
        s.trim().parse::<u64>().ok()
    }
}

fn query_header_string(req: *mut c_void, flag: u32) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut len = (buf.len() * 2) as u32;
    let ok = unsafe { WinHttpQueryHeaders(req, flag, PCWSTR::null(), Some(buf.as_mut_ptr() as _), &mut len, std::ptr::null_mut()) };
    if ok.is_err() {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..(len as usize / 2)]);
    let t = s.trim();
    if t.is_empty() { None } else { Some(t.to_string()) }
}

fn open_request(url: &ParsedUrl, range: Option<(u64, u64)>) -> Result<(WinHttpGuard, WinHttpGuard, WinHttpGuard), &'static str> {
    let ua = w!("Browso/1.3 (IDM Accelerator)");
    let sess = unsafe { WinHttpOpen(ua, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, PCWSTR::null(), PCWSTR::null(), 0) };
    if sess.is_null() {
        return Err("WinHTTP init failed");
    }
    let sess = WinHttpGuard(sess);
    let host_h = HSTRING::from(url.host.as_str());
    let conn = unsafe { WinHttpConnect(sess.0, &host_h, url.port, 0) };
    if conn.is_null() {
        return Err("Connection failed");
    }
    let conn = WinHttpGuard(conn);
    let path_h = HSTRING::from(url.path_query.as_str());
    let flags = if url.https { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
    let req = unsafe { WinHttpOpenRequest(conn.0, w!("GET"), &path_h, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags) };
    if req.is_null() {
        return Err("Request failed");
    }
    let req = WinHttpGuard(req);
    unsafe {
        let _ = WinHttpSetTimeouts(req.0, 10_000, 15_000, 20_000, 30_000);
        if let Some((s, e)) = range {
            let hdr: Vec<u16> = format!("Range: bytes={s}-{e}\r\n").encode_utf16().collect();
            let _ = WinHttpAddRequestHeaders(req.0, &hdr, WINHTTP_ADDREQ_FLAG_ADD);
        }
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).map_err(|_| "Send request failed")?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|_| "Server did not respond")?;
    }
    Ok((sess, conn, req))
}

fn probe(url: &ParsedUrl) -> Result<(u64, bool), &'static str> {
    let (_s, _c, req) = open_request(url, Some((0, 0)))?;
    let status = query_header_u64(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER).unwrap_or(0);
    if status == 206 {
        // Parse total length from `Content-Range: bytes 0-0/12345`
        if let Some(cr) = query_header_string(req.0, WINHTTP_QUERY_CONTENT_RANGE) {
            if let Some((_, total_str)) = cr.rsplit_once('/') {
                if let Ok(total) = total_str.trim().parse::<u64>() {
                    return Ok((total, true));
                }
            }
        }
    }
    if (200..300).contains(&status) {
        let total = query_header_u64(req.0, WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER).unwrap_or(0);
        return Ok((total, false));
    }
    Err("Server refused download")
}

fn wait_if_paused(job: &IdmJob, cp: Option<&CheckpointCtx>) -> bool {
    let mut saved_on_pause = false;
    while job.paused.load(Relaxed) {
        if job.canceled.load(Relaxed) {
            return false;
        }
        if !saved_on_pause {
            if let Some(ctx) = cp {
                ctx.persist(job, true);
            }
            saved_on_pause = true;
        }
        thread::sleep(Duration::from_millis(80));
    }
    !job.canceled.load(Relaxed)
}

/// Smooth global token-bucket rate limiter. Returns `false` if the job was canceled while waiting.
fn throttle_bytes(n: u64, job: &IdmJob, cp: Option<&CheckpointCtx>) -> bool {
    let mut remaining = n as f64;
    while remaining > 0.0 {
        let limit = SPEED_LIMIT_BPS.load(Relaxed);
        if limit == 0 {
            return !job.canceled.load(Relaxed);
        }
        if job.canceled.load(Relaxed) {
            return false;
        }
        if job.paused.load(Relaxed) {
            if !wait_if_paused(job, cp) {
                return false;
            }
            continue;
        }
        let wait_dur = {
            let mut b = token_bucket().lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let elapsed = now.duration_since(b.last).as_secs_f64();
            b.last = now;
            let rate = limit as f64;
            let cap = (rate * 0.25).max(rate.min(64.0 * 1024.0));
            b.tokens = (b.tokens + elapsed * rate).min(cap);
            if b.tokens >= remaining {
                b.tokens -= remaining;
                remaining = 0.0;
                None
            } else {
                if b.tokens > 0.0 {
                    remaining -= b.tokens;
                    b.tokens = 0.0;
                }
                let secs = (remaining / rate).clamp(0.002, 0.05);
                Some(Duration::from_secs_f64(secs))
            }
        };
        if let Some(d) = wait_dur {
            thread::sleep(d);
        }
    }
    !job.canceled.load(Relaxed)
}

struct SegSpec<'a> {
    idx: usize,
    start: u64,
    end: u64,
    already_done: u64,
    use_range: bool,
    cp: Option<&'a CheckpointCtx>,
}

fn run_segment(job: &Arc<IdmJob>, url: &ParsedUrl, part_path: &Path, spec: SegSpec<'_>) -> Result<(), &'static str> {
    let SegSpec { idx: seg_idx, start, end, already_done, use_range, cp } = spec;
    if !wait_if_paused(job, cp) {
        return Err("Canceled");
    }
    let target_len = if end >= start { end - start + 1 } else { 0 };
    if target_len > 0 && already_done >= target_len {
        return Ok(());
    }
    let mut written = already_done;
    let req_start = start.saturating_add(already_done);
    let req_range = if use_range { Some((req_start, end)) } else { None };
    let (_s, _c, req) = open_request(url, req_range)?;
    let status = query_header_u64(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER).unwrap_or(0);
    if use_range && req_start > 0 && status != 206 {
        return Err("Server ignored Range header");
    }
    if use_range && status != 206 && status != 200 {
        return Err("Segment refused by server");
    }
    if !use_range && !(200..300).contains(&status) {
        return Err("Server returned an error");
    }
    let file: File = OpenOptions::new().write(true).create(true).truncate(false).open(part_path).map_err(|_| "Cannot write temp file")?;
    let mut writer = BufWriter::with_capacity(128 * 1024, file);
    writer.seek(SeekFrom::Start(req_start)).map_err(|_| "Seek failed")?;

    let mut buf = vec![0u8; 128 * 1024];
    loop {
        if !wait_if_paused(job, cp) {
            return Err("Canceled");
        }
        let mut read = 0u32;
        let ok = unsafe { WinHttpReadData(req.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut read) };
        if ok.is_err() {
            return Err("Connection lost");
        }
        if read == 0 {
            break;
        }
        let slice = if target_len > 0 {
            let rem = target_len.saturating_sub(written) as usize;
            &buf[..(read as usize).min(rem)]
        } else {
            &buf[..read as usize]
        };
        if slice.is_empty() {
            break;
        }
        let n = slice.len() as u64;
        if !throttle_bytes(n, job, cp) {
            return Err("Canceled");
        }
        writer.write_all(slice).map_err(|_| "Disk write failed")?;
        written += n;
        job.got.fetch_add(n as i64, Relaxed);
        if let Ok(mut segs) = job.segments.lock() {
            if let Some(s) = segs.get_mut(seg_idx) {
                s.done = written;
            }
        }
        if let Some(ctx) = cp {
            ctx.maybe_persist(job);
        }
        if target_len > 0 && written >= target_len {
            break;
        }
    }
    writer.flush().map_err(|_| "Flush failed")?;
    Ok(())
}

fn execute_download(
    j: &Arc<IdmJob>,
    parsed: ParsedUrl,
    dest: PathBuf,
    part: PathBuf,
    segs: Vec<SegmentProgress>,
    use_range: bool,
    cp_ctx: Option<Arc<CheckpointCtx>>,
) {
    if let Some(ctx) = &cp_ctx {
        *j.cp_path.lock().unwrap_or_else(|e| e.into_inner()) = Some(ctx.cp_path.clone());
        ctx.persist(j, true);
    }

    let mut handles = Vec::with_capacity(segs.len());
    for (i, seg) in segs.into_iter().enumerate() {
        let seg_len = if seg.end >= seg.start { seg.end - seg.start + 1 } else { 0 };
        if seg_len > 0 && seg.done >= seg_len {
            continue;
        }
        let jj = Arc::clone(j);
        let pu = parsed.clone();
        let pp = part.clone();
        let cc = cp_ctx.clone();
        handles.push(thread::spawn(move || {
            run_segment(
                &jj,
                &pu,
                &pp,
                SegSpec {
                    idx: i,
                    start: seg.start,
                    end: seg.end,
                    already_done: seg.done,
                    use_range,
                    cp: cc.as_deref(),
                },
            )
        }));
    }

    let mut first_err: Option<&'static str> = None;
    for h in handles {
        match h.join() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
                j.canceled.store(true, Relaxed);
            }
            Err(_) => {
                if first_err.is_none() {
                    first_err = Some("Worker crashed");
                }
                j.canceled.store(true, Relaxed);
            }
        }
    }

    if j.user_canceled.load(Relaxed) {
        j.cleanup_part();
        j.set_err("Canceled");
        return;
    }

    if let Some(err) = first_err {
        if let Some(ctx) = &cp_ctx {
            ctx.persist(j, true);
        } else {
            j.cleanup_part();
        }
        j.set_err(if err == "Canceled" { "Canceled" } else { err });
        return;
    }

    if fs::rename(&part, &dest).is_err() {
        // Fallback copy+remove across volumes
        if fs::copy(&part, &dest).is_ok() {
            let _ = fs::remove_file(&part);
        } else {
            j.cleanup_part();
            return j.set_err("Failed to finalize file");
        }
    }
    if let Some(ctx) = &cp_ctx {
        remove_checkpoint(&ctx.cp_path);
    }
    *j.part_path.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *j.cp_path.lock().unwrap_or_else(|e| e.into_inner()) = None;
    j.state.store(DONE, Relaxed);
}

fn new_job(_url: String, host: String, dest: PathBuf) -> Arc<IdmJob> {
    Arc::new(IdmJob {
        host,
        got: AtomicI64::new(0),
        total: AtomicI64::new(0),
        state: AtomicU8::new(RUN),
        paused: AtomicBool::new(false),
        canceled: AtomicBool::new(false),
        segments: Mutex::new(Vec::new()),
        path: Mutex::new(dest),
        part_path: Mutex::new(None),
        cp_path: Mutex::new(None),
        user_canceled: AtomicBool::new(false),
        why: Mutex::new(""),
    })
}

/// Launches a multi-segment IDM download in the background and returns its live handle.
pub fn start(url: String, dir: &str, max_segments: usize) -> Arc<IdmJob> {
    let dest_dir = if dir.trim().is_empty() { crate::media::default_dir() } else { PathBuf::from(dir.trim()) };
    let fname = filename_from_url(&url);
    let dest = unique_dest(&dest_dir, &fname);
    let host = parse_http_url(&url).map(|u| u.host).unwrap_or_default();

    let job = new_job(url.clone(), host.clone(), dest.clone());
    let j = Arc::clone(&job);
    thread::spawn(move || {
        let parsed = match parse_http_url(&url) {
            Ok(p) => p,
            Err(e) => return j.set_err(e),
        };
        let (total, range_ok) = match probe(&parsed) {
            Ok(v) => v,
            Err(e) => return j.set_err(e),
        };
        j.total.store(total as i64, Relaxed);

        let part = PathBuf::from(format!("{}.browso.part", dest.display()));
        *j.part_path.lock().unwrap_or_else(|e| e.into_inner()) = Some(part.clone());
        if let Ok(f) = OpenOptions::new().create(true).write(true).truncate(true).open(&part) {
            if total > 0 {
                let _ = f.set_len(total);
            }
        } else {
            return j.set_err("Cannot create download file");
        }

        let segs = if range_ok && total > 0 {
            plan_segments(total, max_segments.clamp(1, 16))
        } else if total > 0 {
            vec![SegmentProgress { start: 0, end: total - 1, done: 0 }]
        } else {
            vec![SegmentProgress { start: 0, end: 0, done: 0 }]
        };
        *j.segments.lock().unwrap_or_else(|e| e.into_inner()) = segs.clone();

        let use_range = range_ok && total > 0;
        let cp_ctx = if use_range {
            Some(Arc::new(CheckpointCtx::new(url, dest.clone(), part.clone(), host, total, true, 0)))
        } else {
            None
        };
        execute_download(&j, parsed, dest, part, segs, use_range, cp_ctx);
    });

    job
}

/// Resume an incomplete IDM download from its saved checkpoint without re-downloading completed bytes.
#[cfg(test)]
pub fn resume(cp: IdmCheckpoint, max_segments: usize) -> Arc<IdmJob> {
    resume_inner(cp, max_segments, false)
}

/// Queue an incomplete IDM download from disk in a paused state so no network traffic starts until the user clicks Resume.
pub fn resume_paused(cp: IdmCheckpoint, max_segments: usize) -> Arc<IdmJob> {
    resume_inner(cp, max_segments, true)
}

fn resume_inner(cp: IdmCheckpoint, max_segments: usize, start_paused: bool) -> Arc<IdmJob> {
    let host = if cp.host.is_empty() {
        parse_http_url(&cp.url).map(|u| u.host).unwrap_or_default()
    } else {
        cp.host.clone()
    };
    let job = new_job(cp.url.clone(), host.clone(), cp.dest.clone());
    job.total.store(cp.total as i64, Relaxed);
    if start_paused {
        job.paused.store(true, Relaxed);
    }
    *job.part_path.lock().unwrap_or_else(|e| e.into_inner()) = Some(cp.part_path.clone());
    if cp.accept_ranges && cp.total > 0 {
        *job.cp_path.lock().unwrap_or_else(|e| e.into_inner()) = Some(checkpoint_path_for(&cp.part_path));
    }

    let j = Arc::clone(&job);
    thread::spawn(move || {
        let parsed = match parse_http_url(&cp.url) {
            Ok(p) => p,
            Err(e) => return j.set_err(e),
        };

        if !cp.accept_ranges || cp.total == 0 {
            let (total, range_ok) = match probe(&parsed) {
                Ok(v) => v,
                Err(e) => return j.set_err(e),
            };
            j.total.store(total as i64, Relaxed);
            if let Some(parent) = cp.part_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(f) = OpenOptions::new().create(true).write(true).truncate(true).open(&cp.part_path) {
                if total > 0 {
                    let _ = f.set_len(total);
                }
            } else {
                return j.set_err("Cannot create download file");
            }
            let segs = if range_ok && total > 0 {
                plan_segments(total, max_segments.clamp(1, 16))
            } else if total > 0 {
                vec![SegmentProgress { start: 0, end: total - 1, done: 0 }]
            } else {
                vec![SegmentProgress { start: 0, end: 0, done: 0 }]
            };
            *j.segments.lock().unwrap_or_else(|e| e.into_inner()) = segs.clone();
            let use_range = range_ok && total > 0;
            let cp_ctx = if use_range {
                Some(Arc::new(CheckpointCtx::new(cp.url, cp.dest.clone(), cp.part_path.clone(), host, total, true, 0)))
            } else {
                None
            };
            execute_download(&j, parsed, cp.dest, cp.part_path, segs, use_range, cp_ctx);
            return;
        }

        let valid_segs = !cp.segments.is_empty()
            && cp.segments.iter().all(|s| s.start <= s.end && s.end < cp.total);
        let segs: Vec<SegmentProgress> = if valid_segs {
            cp.segments
                .iter()
                .map(|s| SegmentProgress {
                    start: s.start,
                    end: s.end,
                    done: s.done.min(s.len()),
                })
                .collect()
        } else {
            plan_segments(cp.total, max_segments.clamp(1, 16))
        };

        if let Some(parent) = cp.part_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match OpenOptions::new().create(true).write(true).truncate(false).open(&cp.part_path) {
            Ok(f) => {
                if f.metadata().map(|m| m.len()).unwrap_or(0) < cp.total {
                    let _ = f.set_len(cp.total);
                }
            }
            Err(_) => return j.set_err("Cannot open partial download file"),
        }

        let initial_got: u64 = segs.iter().map(|s| s.done).sum();
        j.got.store(initial_got as i64, Relaxed);
        *j.segments.lock().unwrap_or_else(|e| e.into_inner()) = segs.clone();

        let cp_ctx = Arc::new(CheckpointCtx::new(
            cp.url,
            cp.dest.clone(),
            cp.part_path.clone(),
            host,
            cp.total,
            true,
            initial_got,
        ));
        execute_download(&j, parsed, cp.dest, cp.part_path, segs, true, Some(cp_ctx));
    });

    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;

    #[test]
    fn splits_segments_across_exact_byte_ranges() {
        let segs = plan_segments(1_000_003, 8);
        assert_eq!(segs.len(), 8);
        assert_eq!(segs[0].start, 0);
        assert_eq!(segs.last().unwrap().end, 1_000_002);
        let covered: u64 = segs.iter().map(|s| s.len()).sum();
        assert_eq!(covered, 1_000_003);
        assert_eq!(plan_segments(50_000, 8).len(), 1);
    }

    #[test]
    fn multi_segment_download_reassembles_byte_for_byte() {
        let payload: Vec<u8> = (0..(256 * 1024)).map(|i| (i % 251) as u8).collect();
        let expected = payload.clone();
        let srv = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = srv.local_addr().unwrap();
        thread::spawn(move || {
            for stream in srv.incoming() {
                let Ok(mut s) = stream else { break };
                let payload = payload.clone();
                thread::spawn(move || {
                    let mut buf = [0u8; 2048];
                    let Ok(n) = s.read(&mut buf) else { return };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if let Some(line) = req.lines().find(|l| l.to_ascii_lowercase().starts_with("range: bytes=")) {
                        let spec = line.split('=').nth(1).unwrap_or("").trim();
                        let (a, b) = spec.split_once('-').unwrap_or(("0", "0"));
                        let start: usize = a.parse().unwrap_or(0);
                        let end: usize = b.parse().unwrap_or(payload.len() - 1).min(payload.len() - 1);
                        let body = &payload[start..=end];
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload.len(), body.len()
                        );
                        let _ = s.write_all(hdr.as_bytes());
                        let _ = s.write_all(body);
                    } else {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload.len()
                        );
                        let _ = s.write_all(hdr.as_bytes());
                        let _ = s.write_all(&payload);
                    }
                });
            }
        });

        let dir = std::env::temp_dir().join(format!("browso-idm-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let url = format!("http://{addr}/sample.bin");
        let job = start(url, &dir.to_string_lossy(), 4);
        for _ in 0..100 {
            if job.state.load(Relaxed) != RUN {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(job.state.load(Relaxed), DONE, "err={}", job.why());
        let data = fs::read(job.path()).unwrap();
        assert_eq!(data.len(), expected.len());
        assert_eq!(data, expected);
        assert!(job.seg_snapshot().len() >= 4);
        assert!(!checkpoint_path_for(&PathBuf::from(format!("{}.browso.part", job.path().display()))).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn checkpoint_save_load_remove_and_filter_missing_part() {
        let dir = std::env::temp_dir().join(format!("browso-idm-cp-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let dest1 = dir.join("video.mp4");
        let part1 = PathBuf::from(format!("{}.browso.part", dest1.display()));
        let cp1_path = checkpoint_path_for(&part1);
        fs::write(&part1, vec![0u8; 1024]).unwrap();

        let cp1 = IdmCheckpoint {
            url: "http://example.com/video.mp4".into(),
            dest: dest1,
            part_path: part1.clone(),
            host: "example.com".into(),
            total: 2048,
            accept_ranges: true,
            segments: vec![
                SegmentState { start: 0, end: 1023, done: 512 },
                SegmentState { start: 1024, end: 2047, done: 0 },
            ],
        };
        save_checkpoint_atomic(&cp1_path, &cp1).unwrap();
        assert!(cp1_path.is_file());
        assert!(!PathBuf::from(format!("{}.tmp", cp1_path.display())).exists());

        // Second checkpoint whose `.part` file is missing must be filtered out.
        let dest2 = dir.join("orphan.zip");
        let part2 = PathBuf::from(format!("{}.browso.part", dest2.display()));
        let cp2_path = checkpoint_path_for(&part2);
        let cp2 = IdmCheckpoint {
            url: "http://example.com/orphan.zip".into(),
            dest: dest2,
            part_path: part2,
            host: "example.com".into(),
            total: 4096,
            accept_ranges: true,
            segments: vec![SegmentState { start: 0, end: 4095, done: 1024 }],
        };
        save_checkpoint_atomic(&cp2_path, &cp2).unwrap();

        let loaded = load_incomplete_checkpoints(&dir);
        assert_eq!(loaded, vec![cp1.clone()]);

        // Atomic overwrite works cleanly.
        let mut cp1_updated = cp1;
        cp1_updated.segments[0].done = 1024;
        save_checkpoint_atomic(&cp1_path, &cp1_updated).unwrap();
        assert_eq!(load_incomplete_checkpoints(&dir), vec![cp1_updated]);

        remove_checkpoint(&cp1_path);
        remove_checkpoint(&cp2_path);
        assert!(load_incomplete_checkpoints(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resume_multi_segment_downloads_only_remaining_bytes() {
        let payload: Vec<u8> = (0..(256 * 1024)).map(|i| (i % 251) as u8).collect();
        let expected = payload.clone();
        let requested_ranges: Arc<Mutex<Vec<(usize, usize)>>> = Arc::new(Mutex::new(Vec::new()));
        let ranges_srv = Arc::clone(&requested_ranges);

        let srv = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = srv.local_addr().unwrap();
        thread::spawn(move || {
            for stream in srv.incoming() {
                let Ok(mut s) = stream else { break };
                let payload = payload.clone();
                let ranges = Arc::clone(&ranges_srv);
                thread::spawn(move || {
                    let mut buf = [0u8; 2048];
                    let Ok(n) = s.read(&mut buf) else { return };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if let Some(line) = req.lines().find(|l| l.to_ascii_lowercase().starts_with("range: bytes=")) {
                        let spec = line.split('=').nth(1).unwrap_or("").trim();
                        let (a, b) = spec.split_once('-').unwrap_or(("0", "0"));
                        let start: usize = a.parse().unwrap_or(0);
                        let end: usize = b.parse().unwrap_or(payload.len() - 1).min(payload.len() - 1);
                        ranges.lock().unwrap().push((start, end));
                        let body = &payload[start..=end];
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload.len(), body.len()
                        );
                        let _ = s.write_all(hdr.as_bytes());
                        let _ = s.write_all(body);
                    } else {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload.len()
                        );
                        let _ = s.write_all(hdr.as_bytes());
                        let _ = s.write_all(&payload);
                    }
                });
            }
        });

        let dir = std::env::temp_dir().join(format!("browso-idm-resume-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let dest = dir.join("resumed.bin");
        let part = PathBuf::from(format!("{}.browso.part", dest.display()));
        let cp_path = checkpoint_path_for(&part);

        // Pre-populate `.part`: segment 0 fully complete, segments 1..4 partially complete.
        let planned = plan_segments(expected.len() as u64, 4);
        assert_eq!(planned.len(), 4);
        let mut partial = vec![0xAAu8; expected.len()];
        let mut seg_states = Vec::with_capacity(4);
        let mut expected_ranges = Vec::new();
        for (i, seg) in planned.iter().enumerate() {
            let done = if i == 0 { seg.len() } else { seg.len() / 2 };
            let s = seg.start as usize;
            partial[s..s + done as usize].copy_from_slice(&expected[s..s + done as usize]);
            seg_states.push(SegmentState { start: seg.start, end: seg.end, done });
            if done < seg.len() {
                expected_ranges.push(((seg.start + done) as usize, seg.end as usize));
            }
        }
        fs::write(&part, &partial).unwrap();

        let cp = IdmCheckpoint {
            url: format!("http://{addr}/resumed.bin"),
            dest: dest.clone(),
            part_path: part.clone(),
            host: addr.ip().to_string(),
            total: expected.len() as u64,
            accept_ranges: true,
            segments: seg_states,
        };
        save_checkpoint_atomic(&cp_path, &cp).unwrap();

        let job = resume(cp, 4);
        for _ in 0..100 {
            if job.state.load(Relaxed) != RUN {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }

        assert_eq!(job.state.load(Relaxed), DONE, "err={}", job.why());
        let data = fs::read(&dest).unwrap();
        assert_eq!(data.len(), expected.len());
        assert_eq!(data, expected);
        assert_eq!(job.got.load(Relaxed) as usize, expected.len());
        assert!(!cp_path.exists());
        assert!(!part.exists());

        let mut got_ranges = requested_ranges.lock().unwrap().clone();
        got_ranges.sort_unstable();
        expected_ranges.sort_unstable();
        assert_eq!(got_ranges, expected_ranges);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn speed_limit_roundtrip_and_zero_fast_path() {
        struct ResetLimit;
        impl Drop for ResetLimit {
            fn drop(&mut self) {
                set_speed_limit_kbps(0);
            }
        }
        let _reset = ResetLimit;

        set_speed_limit_kbps(512);
        assert_eq!(speed_limit_kbps(), 512);
        set_speed_limit_kbps(0);
        assert_eq!(speed_limit_kbps(), 0);

        let dummy = new_job("http://localhost/file".into(), "localhost".into(), PathBuf::from("file"));
        let start = Instant::now();
        assert!(throttle_bytes(1024 * 1024, &dummy, None));
        assert!(start.elapsed() < Duration::from_millis(50));
    }
}
