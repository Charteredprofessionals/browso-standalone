//! Downloads: the numbers come straight from the engine four times per second, and the speed is computed from the
//! bytes actually received, not estimated.
use super::ui::*;
use super::*;
use std::sync::atomic::Ordering::Relaxed;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, FILE_SHARE_READ, FILE_SHARE_WRITE};

#[derive(Clone, Copy, PartialEq)]
enum State { Run, Paused, Done, Stopped }

pub struct Dl {
    tab: u64,
    op: Option<ICoreWebView2DownloadOperation>,
    /// Set instead of `op` when Browso downloads the file itself (media).
    job: Option<std::sync::Arc<crate::media::Job>>,
    /// Set instead of `op` for multi-segment IDM-accelerated downloads.
    idm: Option<std::sync::Arc<crate::idm::IdmJob>>,
    /// Written to the download list on disk (not for private windows and Ember tabs).
    keep: bool,
    path: PathBuf,
    host: String,
    got: i64,
    total: i64,
    state: State,
    why: &'static str,
    marks: VecDeque<(Instant, i64)>,
    speed: f64,
    /// Time spent downloading, without pauses.
    active: Duration,
    last: Instant,
    /// Finished, but the file has since been moved or deleted.
    gone: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Saved { path: PathBuf, host: String, size: i64 }

/// Delay after the last byte before a complete file counts as finished.
const SETTLE: Duration = Duration::from_secs(2);
/// Button number for clearing downloads whose file is gone.
const TIDY: u8 = 6;
pub(super) const PAUSE_ALL: u8 = 7;
pub(super) const RESUME_ALL: u8 = 8;
pub(super) const CANCEL_ALL: u8 = 9;

/// The file at its final location has its full size. While downloading, the content is in a temporary file.
fn complete(path: &std::path::Path, total: i64) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() as i64 == total)
}

/// The file is no longer there. Files on a network are not checked: a server that does not answer would freeze the
/// window.
fn missing(path: &std::path::Path) -> bool {
    let root: std::path::PathBuf = path.components().take(2).collect();
    let far = unsafe { GetDriveTypeW(&HSTRING::from(root.as_path())) } == 4; // DRIVE_REMOTE
    !far && !path.as_os_str().to_string_lossy().starts_with("\\\\") && matches!(path.try_exists(), Ok(false))
}

/// Bytes per second from the trail (time, bytes). When data stops arriving, the number drops too.
fn rate(m: &VecDeque<(Instant, i64)>, now: Instant) -> f64 {
    let (Some(a), Some(b)) = (m.front(), m.back()) else { return 0.0 };
    let quiet = now.duration_since(b.0).as_secs_f64();
    if quiet > 5.0 {
        return 0.0;
    }
    let secs = b.0.duration_since(a.0).as_secs_f64() + (quiet - 1.0).max(0.0);
    if secs < 0.2 { 0.0 } else { (b.1 - a.1) as f64 / secs }
}

fn bulk_options(states: impl Iterator<Item = State>) -> (bool, bool, bool) {
    states.fold((false, false, false), |(pause, resume, cancel), state| {
        (
            pause || state == State::Run,
            resume || state == State::Paused,
            cancel || matches!(state, State::Run | State::Paused),
        )
    })
}

pub fn size(b: f64) -> String {
    let (v, u) = match b {
        b if b >= 1e9 => (b / 1073741824.0, "GB"),
        b if b >= 1e6 => (b / 1048576.0, "MB"),
        b => (b / 1024.0, "KB"),
    };
    if u == "KB" || v >= 100.0 { format!("{v:.0} {u}") } else { format!("{v:.1} {u}") }
}

fn left(secs: f64) -> String {
    let t = secs.ceil().max(1.0) as u64;
    match t {
        0..=59 => trf("{} dtk", &[&t]),
        60..=3599 => trf("{} mnt {} dtk", &[&(t / 60), &(t % 60)]),
        _ => trf("{} jam {} mnt", &[&(t / 3600), &(t % 3600 / 60)]),
    }
}

/// The state of a media download, in the same shape as one the engine handles.
fn job_read(job: &crate::media::Job) -> engine::DlRead {
    let end = match job.state.load(Relaxed) {
        crate::media::DONE => Some(engine::DlEnd::Done),
        crate::media::STOPPED => Some(engine::DlEnd::Stopped(job.why())),
        // The thread may still be waiting for the network; for the user it is over.
        _ if job.canceled.load(Relaxed) => Some(engine::DlEnd::Stopped("Canceled")),
        _ if job.paused.load(Relaxed) => Some(engine::DlEnd::Paused),
        _ => None,
    };
    engine::DlRead { path: job.path(), got: job.got.load(Relaxed), total: job.total.load(Relaxed), end }
}

fn idm_read(job: &crate::idm::IdmJob) -> engine::DlRead {
    let end = match job.state.load(Relaxed) {
        crate::idm::DONE => Some(engine::DlEnd::Done),
        crate::idm::STOPPED => Some(engine::DlEnd::Stopped(job.why())),
        _ if job.canceled.load(Relaxed) => Some(engine::DlEnd::Stopped("Canceled")),
        _ if job.paused.load(Relaxed) => Some(engine::DlEnd::Paused),
        _ => None,
    };
    engine::DlRead { path: job.path(), got: job.got.load(Relaxed), total: job.total.load(Relaxed), end }
}

fn is_media_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(),
            "mp4" | "m4v" | "webm" | "mkv" | "mov" | "avi" | "wmv" | "ts" | "m2ts"
            | "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg" | "opus"))
}

impl Dl {
    fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
    fn part(&self) -> f32 {
        if self.state == State::Done { 1.0 } else if self.total > 0 { (self.got as f32 / self.total as f32).clamp(0.0, 1.0) } else { 0.0 }
    }
    /// `true`: the engine is done with this download and does not need to be asked again.
    fn poll(&mut self) -> bool {
        let now = Instant::now();
        let r = match (&self.op, &self.job, &self.idm) {
            (Some(op), _, _) => engine::dl_read(op),
            (None, Some(job), _) => job_read(job),
            (None, None, Some(job)) => idm_read(job),
            _ => return true,
        };
        // The tab or its engine was closed while a complete file was still being checked: the file remains.
        if self.settled() && matches!(r.end, Some(engine::DlEnd::Stopped("Dibatalkan"))) && complete(&self.path, self.total) {
            return true;
        }
        if !r.path.as_os_str().is_empty() {
            self.path = r.path;
        }
        if r.got != self.got || self.marks.is_empty() {
            self.marks.push_back((now, r.got));
        }
        self.got = r.got;
        self.total = r.total;
        while self.marks.len() > 2 && now.duration_since(self.marks[0].0) > Duration::from_secs(3) {
            self.marks.pop_front();
        }
        // Time spent on the antivirus check after the last byte is not counted.
        if self.state == State::Run && !self.whole() {
            self.active += now.duration_since(self.last);
        }
        self.last = now;
        let ended = matches!(r.end, Some(engine::DlEnd::Done))
            || (self.job.is_some() || self.idm.is_some()) && matches!(r.end, Some(engine::DlEnd::Stopped(_)));
        let state = match r.end {
            // Every byte has been received and the file has its real name, but the engine is still waiting for the
            // antivirus, sometimes for minutes. The file is complete, so the download counts as finished.
            None if self.whole() && (self.state == State::Done || self.marks.back().is_none_or(|m| now.duration_since(m.0) > SETTLE)) && complete(&self.path, self.total) => State::Done,
            None => State::Run,
            Some(engine::DlEnd::Done) => State::Done,
            Some(engine::DlEnd::Paused) => State::Paused,
            Some(engine::DlEnd::Stopped(why)) => {
                self.why = why;
                State::Stopped
            }
        };
        if state != self.state {
            self.marks.clear();
        }
        self.state = state;
        self.speed = if state == State::Run { rate(&self.marks, now) } else { 0.0 };
        ended
    }
    /// The file is complete, but the web engine has not declared it finished yet.
    fn settled(&self) -> bool {
        self.state == State::Done && self.op.is_some()
    }
    /// Every byte has been received.
    fn whole(&self) -> bool {
        self.total > 0 && self.got >= self.total
    }
    fn info(&self) -> String {
        let (got, total, speed) = (size(self.got as f64), size(self.total as f64), size(self.speed));
        match self.state {
            State::Done if self.gone => tr("Berkasnya sudah dipindah atau dihapus").into(),
            State::Run if self.whole() => trf("Memeriksa berkas…  ·  {}", &[&got]),
            State::Run if self.total > 0 && self.speed > 0.0 => {
                trf("{} dari {}  ·  {}/dtk  ·  sisa {}", &[&got, &total, &speed, &left((self.total - self.got) as f64 / self.speed)])
            }
            State::Run => trf("{}  ·  {}/dtk", &[&got, &speed]),
            State::Paused => trf("Dijeda  ·  {} dari {}", &[&got, &total]),
            State::Done if self.active.as_secs_f64() > 0.3 => {
                trf("Selesai  ·  {}  ·  rata-rata {}/dtk", &[&got, &size(self.got as f64 / self.active.as_secs_f64())])
            }
            State::Done => trf("Selesai  ·  {}", &[&got]),
            State::Stopped => tr(self.why).into(),
        }
    }
}

thread_local! {
    /// When the finished files were last looked up.
    static LOOKED: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    /// Files being protected, the web engine's process id, and since when they are held.
    static HELD: std::cell::RefCell<Vec<(std::fs::File, u32, Instant)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Mark the file as coming from the internet if the engine had no time to, so that Windows still checks it when it
/// is opened.
pub(crate) fn mark_web(path: &std::path::Path, host: &str) {
    let mut s = path.as_os_str().to_owned();
    s.push(":Zone.Identifier");
    let local = host.is_empty() || host.starts_with("localhost") || host.starts_with("127.");
    if !local && std::fs::metadata(path).is_ok() && std::fs::read(&s).is_err() {
        let _ = std::fs::write(&s, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
}

/// Release files that have been held long enough; the engine has finished canceling them.
pub fn release_old() {
    HELD.with(|h| h.borrow_mut().retain(|x| x.2.elapsed() < Duration::from_secs(30)));
}

/// When Madify exits: hold the files until the web engine has really stopped, for at most 8 seconds.
pub fn release_after_engine() {
    let held = HELD.with(|h| std::mem::take(&mut *h.borrow_mut()));
    let Some(pid) = held.iter().map(|x| x.1).find(|p| *p != 0) else { return };
    engine::wait_exit(pid, 8000);
}

impl App {
    pub(super) fn load_dls(&mut self) {
        crate::idm::set_speed_limit_kbps(self.set.dl_speed_limit_kbps);
        if self.private {
            return;
        }
        let dl_dir = if self.set.downloads.trim().is_empty() {
            crate::media::default_dir()
        } else {
            PathBuf::from(self.set.downloads.trim())
        };
        let segs = self.set.dl_segments.clamp(1, 16);
        for cp in crate::idm::load_incomplete_checkpoints(&dl_dir) {
            let got: i64 = cp.segments.iter().map(|s| s.done as i64).sum();
            let total = cp.total as i64;
            let host = cp.host.clone();
            let path = cp.dest.clone();
            let job = crate::idm::resume_paused(cp, segs);
            self.dls.push(Dl {
                tab: 0, op: None, job: None, idm: Some(job), keep: true, path, host,
                got, total, state: State::Paused, why: "",
                marks: VecDeque::new(), speed: 0.0, active: Duration::ZERO, last: Instant::now(), gone: false,
            });
        }
        for d in load::<Vec<Saved>>(&self.dir, "unduhan.json").unwrap_or_default() {
            self.dls.push(Dl {
                tab: 0, op: None, job: None, idm: None, keep: true, path: d.path, host: d.host, got: d.size, total: d.size, state: State::Done, why: "",
                marks: VecDeque::new(), speed: 0.0, active: Duration::ZERO, last: Instant::now(), gone: false,
            });
        }
    }

    fn save_dls(&mut self) {
        let v: Vec<Saved> = self.dls.iter().filter(|d| d.keep && d.state == State::Done)
            .map(|d| Saved { path: d.path.clone(), host: d.host.clone(), size: d.got }).collect();
        let v = &v[v.len().saturating_sub(100)..];
        if !self.private {
            Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "unduhan.json", v);
        }
    }

    pub(super) fn dl_new(&mut self, tab: u64, op: ICoreWebView2DownloadOperation) {
        let i = self.index(tab);
        let keep = !self.private && i.is_none_or(|i| self.tabs[i].burn.is_none());
        let mut d = Dl {
            tab,
            host: host_of(&engine::dl_url(&op)).into(), op: Some(op), job: None, idm: None, keep, path: PathBuf::new(), got: 0, total: 0, state: State::Run,
            why: "", marks: VecDeque::new(), speed: 0.0, active: Duration::ZERO, last: Instant::now(), gone: false,
        };
        d.poll();
        self.dls.push(d);
    }

    /// Start downloading an item from the media menu. It no longer depends on the tab it came from.
    pub(super) fn dl_media(&mut self, item: crate::media::MediaItem, cookie: String, keep: bool, dir: Option<PathBuf>) {
        let dir = dir.map_or_else(|| self.set.downloads.clone(), |d| d.display().to_string());
        let job = crate::media::start_download(item, cookie, &dir);
        let mut d = Dl {
            tab: 0, host: job.host.clone(), op: None, job: Some(job), idm: None, keep, path: PathBuf::new(), got: 0, total: 0, state: State::Run,
            why: "", marks: VecDeque::new(), speed: 0.0, active: Duration::ZERO, last: Instant::now(), gone: false,
        };
        d.poll();
        self.dls.push(d);
    }

    /// Start an IDM-style multi-segment accelerated HTTP/HTTPS download (configurable 1–16 parallel connections).
    pub(super) fn dl_idm(&mut self, url: String) {
        let segs = self.set.dl_segments.clamp(1, 16);
        let job = crate::idm::start(url, &self.set.downloads, segs);
        let mut d = Dl {
            tab: 0, host: job.host.clone(), op: None, job: None, idm: Some(job), keep: !self.private, path: PathBuf::new(), got: 0, total: 0, state: State::Run,
            why: "", marks: VecDeque::new(), speed: 0.0, active: Duration::ZERO, last: Instant::now(), gone: false,
        };
        d.poll();
        self.dls.push(d);
    }

    /// Whether downloads of `tab` (or of all tabs) are really still running. Files only waiting to be checked do
    /// not count, because `dl_guard` protects them.
    pub(super) fn dl_busy(&mut self, tab: Option<u64>) -> bool {
        self.dl_poll();
        let ours = |id: u64| tab.is_none_or(|t| t == id);
        let open: i32 = self.tabs.iter().filter(|t| ours(t.id)).map(|t| t.downloads).sum();
        let media = tab.is_none() && self.dls.iter().any(|d| d.job.is_some() || d.idm.is_some());
        media || open > self.dls.iter().filter(|d| ours(d.tab) && d.settled()).count() as i32
    }

    /// Called before a tab or the web engine is closed. The engine cancels downloads that are still being checked
    /// and deletes their files even though they are complete. While a file is held, it cannot be deleted.
    pub(super) fn dl_guard(&mut self, tab: Option<u64>) {
        use std::os::windows::fs::OpenOptionsExt;
        let engine = self.tabs.iter().find_map(|t| t.view.as_ref()).map_or(0, |v| v.process());
        for d in self.dls.iter().filter(|d| d.settled() && tab.is_none_or(|t| t == d.tab)) {
            let share = FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0; // without permission to delete
            if let Ok(f) = std::fs::OpenOptions::new().read(true).share_mode(share).open(&d.path) {
                mark_web(&d.path, &d.host);
                HELD.with(|h| h.borrow_mut().push((f, engine, Instant::now())));
            }
        }
    }

    pub(super) fn dl_running(&self) -> bool {
        self.dls.iter().any(|d| d.state == State::Run)
    }

    /// Refresh every download that has not finished.
    pub(super) fn dl_poll(&mut self) {
        let mut changed = false;
        let mut ended = Vec::new();
        let mut auto_play = Vec::new();
        let want_autoplay = self.set.dl_auto_play;
        for d in self.dls.iter_mut().filter(|d| d.op.is_some() || d.job.is_some() || d.idm.is_some()) {
            let before = d.state;
            let was = d.state == State::Done;
            if d.poll() {
                d.op = None;
                d.job = None;
                d.idm = None;
            }
            changed |= was != (d.state == State::Done);
            if before != d.state && d.state == State::Done && want_autoplay && is_media_file(&d.path) {
                auto_play.push(d.path.clone());
            }
            // Private windows and Ember tabs leave no file names in the notification center.
            if d.keep && before != d.state {
                let name = d.path.file_name().unwrap_or_default().to_string_lossy().to_string();
                match d.state {
                    State::Done => ended.push(("Unduhan selesai", name, Some(d.path.clone()))),
                    State::Stopped if d.why != "Dibatalkan" && d.why != "Canceled" => ended.push(("Unduhan gagal", format!("{name}\n{}", tr(d.why)), None)),
                    _ => {}
                }
            }
        }
        for (title, name, file) in ended {
            self.tell(tr(title).into(), name, file);
        }
        if let Some(p) = auto_play.into_iter().last() {
            self.play_media_source(&p.to_string_lossy());
        }
        if changed {
            self.save_dls();
        }
    }

    /// Mark finished downloads whose file is gone, at most every two seconds.
    fn dl_look(&mut self) {
        if LOOKED.get().is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        for d in &mut self.dls {
            d.gone = d.state == State::Done && missing(&d.path);
        }
        LOOKED.set(Some(Instant::now()));
    }

    /// Take every download whose file is gone off the list. No file is touched.
    fn dl_tidy(&mut self) {
        LOOKED.set(None);
        self.dl_look();
        self.dls.retain(|d| !d.gone);
        self.save_dls();
    }

    pub(super) fn dl_act(&mut self, i: usize, what: u8) {
        if what == TIDY {
            return self.dl_tidy();
        }
        let Some(d) = self.dls.get_mut(i) else { return };
        match (what, &d.op) {
            (0 | 3, _) if !d.path.exists() => {
                LOOKED.set(None);
                self.modals.push(Modal::Msg(tr("Berkasnya sudah tidak ada di folder unduhan.").into()));
            }
            (0, _) => unsafe {
                windows::Win32::UI::Shell::ShellExecuteW(Some(self.hwnd), w!("open"), &HSTRING::from(d.path.as_path()), None, None, SW_SHOWNORMAL);
            },
            (1, Some(op)) => {
                let _ = unsafe { if d.state == State::Run { op.Pause() } else { op.Resume() } };
                d.marks.clear();
            }
            (2, Some(op)) => {
                let _ = unsafe { op.Cancel() };
            }
            (1, None) => {
                if let Some(job) = &d.job {
                    job.paused.store(d.state == State::Run, Relaxed);
                    d.marks.clear();
                } else if let Some(job) = &d.idm {
                    job.paused.store(d.state == State::Run, Relaxed);
                    d.marks.clear();
                }
            }
            (2, None) => {
                if let Some(job) = &d.job {
                    job.cancel();
                } else if let Some(job) = &d.idm {
                    job.cancel();
                }
            }
            (6, _) => {
                let p = d.path.to_string_lossy().to_string();
                self.play_media_source(&p);
                return;
            }
            (3, _) => {
                show_file(&d.path);
            }
            // Files held by the security check are decided in the engine's own panel.
            (5, _) => {
                if let Some(v) = self.tabs.iter().find_map(|t| t.view.as_ref()) {
                    v.downloads();
                }
            }
            (4, _) => {
                self.dls.remove(i);
                self.save_dls();
            }
            _ => {}
        }
        self.dl_poll();
    }

    pub(super) fn dl_bulk_options(&self) -> (bool, bool, bool) {
        bulk_options(self.dls.iter().map(|d| d.state))
    }

    pub(super) fn dl_bulk_act(&mut self, what: u8) {
        for d in &mut self.dls {
            match (what, d.state) {
                (PAUSE_ALL, State::Run) => {
                    if let Some(op) = &d.op {
                        let _ = unsafe { op.Pause() };
                    } else if let Some(job) = &d.job {
                        job.paused.store(true, Relaxed);
                    } else if let Some(job) = &d.idm {
                        job.paused.store(true, Relaxed);
                    }
                    d.marks.clear();
                }
                (RESUME_ALL, State::Paused) => {
                    if let Some(op) = &d.op {
                        let _ = unsafe { op.Resume() };
                    } else if let Some(job) = &d.job {
                        job.paused.store(false, Relaxed);
                    } else if let Some(job) = &d.idm {
                        job.paused.store(false, Relaxed);
                    }
                    d.marks.clear();
                }
                (CANCEL_ALL, State::Run | State::Paused) => {
                    if let Some(op) = &d.op {
                        let _ = unsafe { op.Cancel() };
                    } else if let Some(job) = &d.job {
                        job.cancel();
                    } else if let Some(job) = &d.idm {
                        job.cancel();
                    }
                }
                _ => {}
            }
        }
        self.dl_poll();
    }

    /// Width of the download pill on the toolbar; 0 when this session has no downloads.
    pub(super) fn dl_pill_w(&self, w: i32) -> i32 {
        let show = self.dls.iter().any(|d| d.op.is_some() || d.job.is_some() || d.idm.is_some() || d.active > Duration::ZERO);
        if show && w > self.s(700) { self.s(150) } else { 0 }
    }

    pub(super) fn paint_dl_pill(&mut self, c: &Canvas, r: RECT) {
        let k = self.col();
        let s = |v: i32| self.s(v);
        let g = self.glow(Hit::Downloads);
        if g > 0.0 {
            c.round(&r, s(16), ((g * 255.0) as u32) << 24 | k.hover);
        }
        let run: Vec<&Dl> = self.dls.iter().filter(|d| d.state == State::Run).collect();
        let (got, total) = run.iter().fold((0i64, 0i64), |a, d| (a.0 + d.got, a.1 + d.total.max(d.got)));
        let part = if run.is_empty() { 1.0 } else { got as f32 / total.max(1) as f32 };
        let bar = rect(r.left + s(9), (r.top + r.bottom) / 2 - s(2), s(24), s(5));
        c.round(&bar, s(2), op(lerp(k.hover, k.dim, 0.35)));
        c.round(&RECT { right: bar.left + ((s(24) as f32 * part) as i32).max(s(5)), ..bar }, s(2), op(self.ac()));
        let text = if run.is_empty() {
            let d = self.dls.iter().rev().find(|d| d.op.is_some() || d.active > Duration::ZERO);
            tr(match d.map(|d| d.state) { Some(State::Paused) => "Dijeda", Some(State::Stopped) => "Unduhan", _ => "Selesai" }).to_string()
        } else {
            format!("{:.0}%  ·  {}/s", part * 100.0, size(run.iter().map(|d| d.speed).sum()))
        };
        c.text(&text, &RECT { left: r.left + s(40), right: r.right - s(2), ..r }, &self.fonts.small, k.text, LEFT);
        self.hits.push((r, Hit::Downloads));
    }

    pub(super) fn paint_downloads(&mut self, buf: &Surface) {
        self.dl_look();
        let c = Canvas::new(buf);
        let k = self.col();
        let dpi = self.dpi;
        let s = move |v: i32| v * dpi / 96;
        let area = self.content;
        let (ga, gb) = self.grad();
        c.fill(&area, k.page);
        let w = s(860).min(area.right - s(40));
        let x = (area.right - w) / 2;
        let rh = s(92);
        let n = self.dls.len();
        self.scroll_max = (s(130) + n as i32 * rh - (area.bottom - area.top)).max(0);
        let y0 = area.top + s(20) - self.scroll;
        let run = self.dls.iter().filter(|d| d.state == State::Run).count();
        let sub = if run > 0 {
            trf("{} berjalan  ·  {}/dtk", &[&run, &size(self.dls.iter().map(|d| d.speed).sum())])
        } else {
            trf("{} berkas", &[&n])
        };
        let gone = self.dls.iter().filter(|d| d.gone).count();
        let (can_pause, can_resume, can_cancel) = self.dl_bulk_options();
        let mut controls: Vec<(&str, &str, u8)> = Vec::new();
        if can_pause {
            controls.push(("\u{E769}", "Jeda semua", PAUSE_ALL));
        }
        if can_resume {
            controls.push(("\u{E768}", "Lanjutkan semua", RESUME_ALL));
        }
        if can_cancel {
            controls.push(("\u{E711}", "Batalkan semua", CANCEL_ALL));
        }
        let mut widths: Vec<i32> = controls.iter().map(|(_, label, _)| c.text_width(tr(label), &self.fonts.semi) + s(56)).collect();
        let tidy_width = if gone > 0 { c.text_width(tr("Bersihkan yang hilang"), &self.fonts.semi) + s(62) } else { 0 };
        let new_url_w = c.text_width("New URL", &self.fonts.semi) + s(50);
        let bw = widths.iter().sum::<i32>() + (widths.len().saturating_sub(1) as i32 * s(8))
            + tidy_width
            + new_url_w + s(8)
            + if tidy_width > 0 && !widths.is_empty() { s(8) } else { 0 };
        let sub = if gone > 0 { format!("{sub}  ·  {}", trf("{} hilang", &[&gone])) } else { sub };
        self.hero(&c, rect(x, y0, w, s(88)), tr("Unduhan"), &sub, bw);
        let mut right = x + w - s(20);
        self.pill(&c, rect(right - new_url_w, y0 + s(25), new_url_w, s(38)), "\u{E710}", "New URL", Hit::DlNew, true);
        right -= new_url_w + s(8);
        for ((glyph, label, action), width) in controls.into_iter().zip(widths.drain(..)).rev() {
            self.pill(&c, rect(right - width, y0 + s(25), width, s(38)), glyph, label, Hit::DlAll(action), action == RESUME_ALL);
            right -= width + s(8);
        }
        if gone > 0 {
            self.pill(&c, rect(right - tidy_width, y0 + s(25), tidy_width, s(38)), "\u{E74D}", "Bersihkan yang hilang", Hit::Dl(0, TIDY), false);
        }
        let y1 = y0 + s(100);
        if n == 0 {
            self.empty(&c, rect(x, y1, w, s(160)), "\u{E896}", tr("Belum ada unduhan"));
        }
        for at in 0..n {
            let i = n - 1 - at; // newest first
            let r = rect(x, y1 + at as i32 * rh, w, rh - s(10));
            if r.top > area.bottom {
                break;
            }
            if r.bottom < area.top {
                continue;
            }
            self.card(&c, &r, 0.0);
            let d = &self.dls[i];
            let (state, part, name, host, info, why) = (d.state, d.part(), d.name(), d.host.clone(), d.info(), d.why);
            let gone = d.gone;
            let resumable = d.op.as_ref().is_some_and(engine::dl_can_resume);
            // buttons, from right to left
            let segs = d.idm.as_ref().map(|j| j.seg_snapshot()).unwrap_or_default();
            let is_media = is_media_file(&d.path);
            let mut acts: Vec<(&str, &str, u8, bool)> = match state {
                State::Run => vec![("\u{E711}", "Batal", 2, false), ("\u{E769}", "Jeda", 1, false)],
                State::Paused => vec![("\u{E711}", "Batal", 2, false), ("\u{E768}", "Lanjut", 1, true)],
                State::Done if gone => vec![("\u{E8BB}", "", 4, false)],
                State::Done if is_media => vec![("\u{E8BB}", "", 4, false), ("\u{E8B7}", "Folder", 3, false), ("\u{E8A7}", "Buka", 0, false), ("\u{E768}", "Play", 6, true)],
                State::Done => vec![("\u{E8BB}", "", 4, false), ("\u{E8B7}", "Folder", 3, false), ("\u{E8A7}", "Buka", 0, false)],
                State::Stopped => vec![("\u{E8BB}", "", 4, false)],
            };
            if state == State::Stopped && why == engine::DL_HELD {
                acts.push(("\u{EA18}", "Tinjau", 5, true));
            } else if state == State::Stopped && resumable {
                acts.push(("\u{E768}", "Lanjut", 1, true));
            }
            // Running downloads have a progress line below, so their text and buttons sit a little higher.
            let going = matches!(state, State::Run | State::Paused);
            let mid = if going { s(35) } else { (r.bottom - r.top) / 2 };
            let mut end = r.right - s(18);
            for (g, label, what, main) in acts {
                let hit = Hit::Dl(i, what);
                if label.is_empty() {
                    self.button(&c, rect(end - s(32), r.top + mid - s(16), s(32), s(32)), g, hit, true, Some(k.dim));
                    end -= s(38);
                } else {
                    let bw = c.text_width(tr(label), &self.fonts.semi) + s(56);
                    self.pill(&c, rect(end - bw, r.top + mid - s(17), bw, s(34)), g, label, hit, main);
                    end -= bw + s(8);
                }
            }
            if going {
                let pct = format!("{:.0}%", part * 100.0);
                let pw = c.text_width("100%", &self.fonts.head) + s(6);
                c.text(&pct, &rect(end - s(6) - pw, r.top + mid - s(20), pw, s(40)), &self.fonts.head, k.text, RIGHT);
                end -= pw + s(14);
            }
            let mut l = r.left + s(20);
            c.text(&name, &RECT { left: l, top: r.top + mid - s(21), right: end - s(8), bottom: r.top + mid + s(1) }, &self.fonts.bold, if gone { k.dim } else { k.text }, LEFT);
            let info = if !segs.is_empty() && going {
                format!("{} seg  ·  {info}", segs.len())
            } else {
                info
            };
            let info = if host.is_empty() { info } else { format!("{info}  ·  {host}") };
            let line = RECT { left: l, top: r.top + mid + s(1), right: end - s(8), bottom: r.top + mid + s(21) };
            if state == State::Stopped || gone {
                c.text("\u{E7BA}", &RECT { right: l + s(16), ..line }, &self.fonts.icon, 0xe0263c, CENTER);
                l += s(22);
            }
            c.text(&info, &RECT { left: l, ..line }, &self.fonts.small, k.dim, LEFT);
            if going {
                let bar = rect(r.left + s(20), r.bottom - s(17), r.right - r.left - s(38), s(6));
                if segs.len() > 1 {
                    let gap = s(3);
                    let total_w = bar.right - bar.left - gap * (segs.len() as i32 - 1);
                    let sw = (total_w / segs.len() as i32).max(s(6));
                    let mut sx = bar.left;
                    for seg in &segs {
                        let slot = rect(sx, bar.top, sw, bar.bottom - bar.top);
                        c.round(&slot, s(2), op(k.hover));
                        let fill = ((sw as f32) * seg.frac()) as i32;
                        if fill > 0 {
                            c.round2(&RECT { right: slot.left + fill.max(s(3)), ..slot }, s(2), ga, gb);
                        }
                        sx += sw + gap;
                    }
                } else {
                    c.round(&bar, s(2), op(k.hover));
                    let fill = ((bar.right - bar.left) as f32 * part) as i32;
                    if fill > 0 {
                        c.round2(&RECT { right: bar.left + fill.max(s(5)), ..bar }, s(2), ga, gb);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_controls_match_active_download_states() {
        assert_eq!(bulk_options([].into_iter()), (false, false, false));
        assert_eq!(bulk_options([State::Run, State::Done].into_iter()), (true, false, true));
        assert_eq!(bulk_options([State::Paused, State::Stopped].into_iter()), (false, true, true));
        assert_eq!(bulk_options([State::Done, State::Stopped].into_iter()), (false, false, false));
    }

    #[test]
    fn berkas_utuh() {
        let f = std::env::temp_dir().join(format!("madify-uji-{}", std::process::id()));
        std::fs::write(&f, [0; 5]).unwrap();
        assert!(complete(&f, 5) && !complete(&f, 6));
        std::fs::remove_file(&f).unwrap();
        assert!(!complete(&f, 5));
    }

    #[test]
    fn berkas_hilang() {
        let f = std::env::temp_dir().join(format!("madify-hilang-{}", std::process::id()));
        std::fs::write(&f, [0; 5]).unwrap();
        assert!(!missing(&f));
        std::fs::remove_file(&f).unwrap();
        assert!(missing(&f));
        // A network path is never looked up, so it never counts as gone.
        assert!(!missing(std::path::Path::new(r"\\madify.invalid\x\y.zip")));
    }

    #[test]
    fn kecepatan_asli() {
        let t = Instant::now();
        let at = |ms: u64| t + Duration::from_millis(ms);
        // 2 MB per second, recorded every 500 ms
        let m: VecDeque<_> = (0..=6).map(|i| (at(i * 500), i as i64 * 1_000_000)).collect();
        assert_eq!(rate(&m, at(3000)).round(), 2_000_000.0);
        assert_eq!(rate(&m, at(3400)).round(), 2_000_000.0);
        assert!(rate(&m, at(6000)) < 1_300_000.0);
        assert_eq!(rate(&m, at(9000)), 0.0);
        assert_eq!(rate(&VecDeque::from([(t, 0)]), t), 0.0);
    }

    #[test]
    fn tulisan_ukuran() {
        assert_eq!(size(512.0 * 1024.0), "512 KB");
        assert_eq!(size(12.34 * 1048576.0), "12.3 MB");
        assert_eq!(size(2.5 * 1073741824.0), "2.5 GB");
        assert_eq!(left(75.0), "1 min 15 s");
        assert_eq!(left(3700.0), "1 h 1 min");
    }
}
