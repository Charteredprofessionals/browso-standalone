#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod engine;
mod import;
mod integrations;
mod state;
mod ui;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use browso_core::adblock::FilterEngine;
use browso_core::model::{
    resolve_dns_server, BookmarksState, DownloadQueueState, ExtensionsState, HistoryState,
    NotesState, OAuthSession, PasswordsState, Settings, WindowPlace,
};
use browso_download::queue::DownloadQueue;
use browso_runtime::persist::{load_or_quarantine, PersistWorker, StoreKind};
use browso_runtime::pool::{CoalescedWakeup, ComputePool, FnWakeup, JobPriority, WorkerEvent};
use browso_runtime::telemetry::Telemetry;
use crossbeam_channel::Receiver;

use crate::engine::downloads::DownloadManager;
use crate::engine::webview::{WebViewHost, WebViewShared};
use crate::state::commands::{execute_deferred_action, DeferredUiAction};
use crate::state::events::UiEvent;
use crate::state::profiles::ProfileResolver;
use crate::state::tabs::{TabKind, TabManager};
use crate::state::AppState;

const MAX_EVENTS_PER_SLICE: usize = 32;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchArgs {
    pub private: bool,
    pub profile: Option<String>,
    pub urls: Vec<String>,
}

impl LaunchArgs {
    pub fn parse<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut parsed = Self::default();
        for raw in args.into_iter().map(Into::into) {
            if raw == "--private" {
                parsed.private = true;
            } else if let Some(name) = raw.strip_prefix("--profile=") {
                if !name.trim().is_empty() {
                    parsed.profile = Some(name.trim().to_string());
                }
            } else if !raw.starts_with("--") {
                parsed.urls.push(raw);
            }
        }
        parsed
    }
}

fn generate_session_nonce() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:x}_{:x}", std::process::id(), nanos)
}

fn load_minimal_startup_state(profile_dir: &Path) -> (WindowPlace, Settings, DownloadQueue) {
    let window = load_or_quarantine::<WindowPlace>(&profile_dir.join("window.json"));
    let settings = load_or_quarantine::<Settings>(&profile_dir.join("settings.json"));
    let dl_state = load_or_quarantine::<DownloadQueueState>(&profile_dir.join("downloads_queue.json"));
    (window, settings, DownloadQueue::from_persisted_state(dl_state))
}

fn drain_worker_events(
    rx: &Receiver<WorkerEvent>,
    wakeup: &CoalescedWakeup,
    state: &Rc<RefCell<AppState>>,
) -> (usize, Vec<DeferredUiAction>) {
    wakeup.clear();
    let t0 = Instant::now();
    let mut processed = 0usize;
    let mut deferred = Vec::new();
    {
        let mut st = state.borrow_mut();
        while processed < MAX_EVENTS_PER_SLICE {
            match rx.try_recv() {
                Ok(ev) => {
                    processed += 1;
                    if let Some(act) = st.handle_worker_event(ev) {
                        deferred.push(act);
                    }
                }
                Err(_) => break,
            }
        }
        st.telemetry.set_ui_event_drain_us(t0.elapsed().as_micros() as u64);
    }
    (processed, deferred)
}

fn run_deferred_actions(actions: Vec<DeferredUiAction>, state: &Rc<RefCell<AppState>>) {
    for action in actions {
        if let Some(ev) = execute_deferred_action(action) {
            let mut st = state.borrow_mut();
            let _ = st.dispatch_event(ev);
        }
    }
}

#[cfg(target_os = "windows")]
mod platform_win {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicIsize, Ordering};

    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, COLORREF, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT,
        POINT, RECT, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, ClientToScreen, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint,
        GetMonitorInfoW, InvalidateRect, MonitorFromWindow, SetBkColor, SetTextColor,
        FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, HBRUSH, HDC,
        HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, ReleaseMutex};
    use windows::Win32::UI::Controls::WM_MOUSELEAVE;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_ESCAPE,
        VK_F11, VK_F5, VK_F6, VK_HOME, VK_LEFT, VK_OEM_MINUS, VK_OEM_PLUS, VK_RETURN, VK_RIGHT,
        VK_SHIFT, VK_TAB,
    };
    use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CallWindowProcW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyMenu, DispatchMessageW, GetClientRect, GetMessageW,
        GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsZoomed, KillTimer,
        LoadCursorW, LoadIconW, MoveWindow, PostMessageW, PostQuitMessage, RegisterClassExW,
        SendMessageW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowLongW, SetWindowPos,
        SetWindowTextW, ShowWindow, TrackPopupMenu, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
        ES_AUTOHSCROLL, GWLP_WNDPROC, GWL_STYLE, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION,
        HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HWND_TOP, IDC_ARROW, IDC_HAND, IDC_IBEAM,
        MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SIZE_MAXIMIZED,
        SIZE_MINIMIZED, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
        SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, TPM_NONOTIFY, TPM_RETURNCMD,
        TPM_RIGHTALIGN, TPM_TOPALIGN, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_APP, WM_CHAR,
        WM_CTLCOLOREDIT, WM_DESTROY, WM_DROPFILES, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN,
        WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR, WM_SETFOCUS, WM_SIZE,
        WM_SYSKEYDOWN, WM_TIMER, WNDCLASSEXW, WNDPROC, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_POPUP,
        WS_VISIBLE,
    };

    use crate::ui::chrome::{gdiplus_paint, ChromeHit, DEFAULT_BOOKMARKS_BAR, TAB_BAR_HEIGHT};
    use crate::ui::theme::{normalize_color_mode, ThemePalette, COLOR_MODES};

    const EM_SETSEL: u32 = 0x00B1;
    const EM_SETCUEBANNER: u32 = 0x1501;
    const WM_SETFONT: u32 = 0x0030;

    pub const WM_APP_WORKER_DONE: u32 = WM_APP + 1;
    const TIMER_MAINT_ID: usize = 2;
    const TIMER_MAINT_MS: u32 = 60_000;

    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
    static EDIT_HWND: AtomicIsize = AtomicIsize::new(0);

    thread_local! {
        static TL_STATE: RefCell<Option<Rc<RefCell<AppState>>>> = const { RefCell::new(None) };
        static TL_RX: RefCell<Option<Receiver<WorkerEvent>>> = const { RefCell::new(None) };
        static TL_WAKEUP: RefCell<Option<CoalescedWakeup>> = const { RefCell::new(None) };
        static TL_SAVED_RECT: RefCell<Option<(i32, RECT)>> = const { RefCell::new(None) };
        static TL_TRACK_LEAVE: RefCell<bool> = const { RefCell::new(false) };
        static TL_ORIG_EDIT_PROC: RefCell<WNDPROC> = const { RefCell::new(None) };
        static TL_EDIT_BRUSH: RefCell<Option<(u32, isize)>> = const { RefCell::new(None) };
        static TL_EDIT_FONT: RefCell<isize> = const { RefCell::new(0) };
        static TL_LAST_EDIT_URL: RefCell<String> = const { RefCell::new(String::new()) };
    }

    fn edit_hwnd() -> Option<HWND> {
        let raw = EDIT_HWND.load(Ordering::Acquire);
        if raw != 0 {
            Some(HWND(raw as *mut core::ffi::c_void))
        } else {
            None
        }
    }

    fn main_hwnd() -> Option<HWND> {
        let raw = MAIN_HWND.load(Ordering::Acquire);
        if raw != 0 {
            Some(HWND(raw as *mut core::ffi::c_void))
        } else {
            None
        }
    }

    unsafe fn get_edit_brush(colorref: u32) -> HBRUSH {
        TL_EDIT_BRUSH.with(|c| {
            let mut b = c.borrow_mut();
            if let Some((col, raw)) = *b {
                if col == colorref && raw != 0 {
                    return HBRUSH(raw as *mut core::ffi::c_void);
                }
                if raw != 0 {
                    let _ = DeleteObject(HBRUSH(raw as *mut core::ffi::c_void).into());
                }
            }
            let nb = CreateSolidBrush(COLORREF(colorref));
            *b = Some((colorref, nb.0 as isize));
            nb
        })
    }

    unsafe fn sync_address_edit_layout() {
        let Some(eh) = edit_hwnd() else { return };
        let info = TL_STATE.with(|c| {
            c.borrow().as_ref().map(|s| {
                let st = s.borrow();
                let is_home = st.chrome.address_text.is_empty()
                    || st.chrome.address_text == "browso://home"
                    || st.chrome.address_text == "about:blank";
                (
                    st.chrome.fullscreen,
                    st.chrome.editing_address,
                    is_home,
                    st.chrome.toolbar_layout().omnibox,
                )
            })
        });
        let Some((is_fs, editing, is_home, omni)) = info else { return };
        if is_fs || omni.width() < 100 || (!editing && is_home) {
            let _ = ShowWindow(eh, SW_HIDE);
            return;
        }
        let x = omni.left + 34;
        let w = (omni.width() - 72).max(20);
        let h = 20;
        let y = omni.top + ((omni.bottom - omni.top) - h) / 2;
        let _ = MoveWindow(eh, x, y, w, h, true);
        let _ = ShowWindow(eh, SW_SHOW);
    }

    unsafe fn sync_address_edit_text(force: bool) {
        let Some(eh) = edit_hwnd() else { return };
        let (editing, display) = TL_STATE.with(|c| {
            c.borrow()
                .as_ref()
                .map(|s| {
                    let st = s.borrow();
                    let url = st.chrome.address_text.as_str();
                    let disp = if url == "browso://home" || url == "about:blank" {
                        String::new()
                    } else {
                        url.to_string()
                    };
                    (st.chrome.editing_address, disp)
                })
                .unwrap_or((false, String::new()))
        });
        if editing && !force {
            return;
        }
        let unchanged = TL_LAST_EDIT_URL.with(|l| *l.borrow() == display);
        if unchanged && !force {
            return;
        }
        TL_LAST_EDIT_URL.with(|l| *l.borrow_mut() = display.clone());
        let h = HSTRING::from(display);
        let _ = SetWindowTextW(eh, &h);
    }

    unsafe fn focus_address_edit() {
        let Some(eh) = edit_hwnd() else { return };
        TL_STATE.with(|c| {
            if let Some(st_rc) = c.borrow().as_ref() {
                st_rc.borrow_mut().chrome.editing_address = true;
            }
        });
        sync_address_edit_layout();
        sync_address_edit_text(true);
        let _ = SetFocus(Some(eh));
        let _ = SendMessageW(eh, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1isize)));
        if let Some(mh) = main_hwnd() {
            let _ = InvalidateRect(Some(mh), None, false);
        }
    }

    unsafe fn focus_webview_content() {
        TL_STATE.with(|c| {
            if let Some(st_rc) = c.borrow().as_ref() {
                st_rc.borrow().webview.focus();
            }
        });
    }

    unsafe fn read_window_text(hwnd: HWND) -> String {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    }

    unsafe extern "system" fn edit_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let orig = TL_ORIG_EDIT_PROC.with(|p| *p.borrow());
        match msg {
            WM_SETFOCUS => {
                TL_STATE.with(|c| {
                    if let Some(st_rc) = c.borrow().as_ref() {
                        st_rc.borrow_mut().chrome.editing_address = true;
                    }
                });
                let _ = PostMessageW(Some(hwnd), EM_SETSEL, WPARAM(0), LPARAM(-1isize));
                if let Some(mh) = main_hwnd() {
                    let _ = InvalidateRect(Some(mh), None, false);
                }
            }
            WM_KILLFOCUS => {
                TL_STATE.with(|c| {
                    if let Some(st_rc) = c.borrow().as_ref() {
                        st_rc.borrow_mut().chrome.editing_address = false;
                    }
                });
                sync_address_edit_layout();
                sync_address_edit_text(true);
                if let Some(mh) = main_hwnd() {
                    let _ = InvalidateRect(Some(mh), None, false);
                }
            }
            WM_KEYDOWN => {
                let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let shift_down = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                if wparam.0 == VK_RETURN.0 as usize {
                    let text = read_window_text(hwnd);
                    if let Some(mh) = main_hwnd() {
                        dispatch_ui_and_run_deferred(mh, UiEvent::SubmitAddressText(text));
                    }
                    sync_address_edit_text(true);
                    focus_webview_content();
                    return LRESULT(0);
                }
                if wparam.0 == VK_ESCAPE.0 as usize {
                    if let Some(mh) = main_hwnd() {
                        dispatch_ui_and_run_deferred(mh, UiEvent::CancelAddressEdit);
                    }
                    sync_address_edit_text(true);
                    focus_webview_content();
                    return LRESULT(0);
                }
                if ctrl_down && !shift_down && wparam.0 == 'A' as usize {
                    let _ = SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1isize)));
                    return LRESULT(0);
                }
                if ctrl_down && shift_down && wparam.0 == 'V' as usize {
                    if let Some(mh) = main_hwnd() {
                        if let Some(clip) = read_clipboard_text(mh) {
                            dispatch_ui_and_run_deferred(mh, UiEvent::PasteAndGo(clip));
                            sync_address_edit_text(true);
                            focus_webview_content();
                        }
                    }
                    return LRESULT(0);
                }
                // Forward browser-level shortcuts (leaving Ctrl+C/V/X/Z/A and editing keys alone)
                let is_app_shortcut = wparam.0 == VK_F11.0 as usize
                    || wparam.0 == VK_F5.0 as usize
                    || (ctrl_down
                        && matches!(
                            wparam.0 as u8,
                            b'T' | b'W' | b'R' | b'N' | b'E' | b'B' | b'O' | b'J' | b'H' | b'D'
                                | b'F' | b'S' | 0xBC
                        ))
                    || (ctrl_down && wparam.0 == VK_TAB.0 as usize)
                    || (ctrl_down && (b'1' as usize..=b'9' as usize).contains(&wparam.0));
                if is_app_shortcut {
                    if let Some(mh) = main_hwnd() {
                        return wnd_proc(mh, WM_KEYDOWN, wparam, lparam);
                    }
                }
            }
            WM_CHAR => {
                // Suppress Windows ding beep for Enter, Escape, and Ctrl+A
                if matches!(wparam.0, 0x01 | 0x0A | 0x0D | 0x1B) {
                    return LRESULT(0);
                }
            }
            _ => {}
        }
        CallWindowProcW(orig, hwnd, msg, wparam, lparam)
    }

    unsafe fn create_address_edit(parent: HWND, hinst: windows::Win32::Foundation::HINSTANCE) {
        let eh = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            120,
            56,
            400,
            20,
            Some(parent),
            None,
            Some(hinst),
            None,
        );
        let Ok(eh) = eh else { return };
        let font_name: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let hfont: HFONT = CreateFontW(
            -14,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            FONT_CHARSET(0),
            FONT_OUTPUT_PRECISION(0),
            FONT_CLIP_PRECISION(0),
            FONT_QUALITY(5),
            0,
            windows::core::PCWSTR(font_name.as_ptr()),
        );
        TL_EDIT_FONT.with(|f| *f.borrow_mut() = hfont.0 as isize);
        let _ = SendMessageW(eh, WM_SETFONT, Some(WPARAM(hfont.0 as usize)), Some(LPARAM(1)));
        let cue = HSTRING::from("Search or enter website name");
        let _ = SendMessageW(eh, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
        let prev = SetWindowLongPtrW(eh, GWLP_WNDPROC, edit_wnd_proc as *const () as usize as isize);
        if prev != 0 {
            let prev_proc: WNDPROC = Some(std::mem::transmute::<isize, unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>(prev));
            TL_ORIG_EDIT_PROC.with(|p| *p.borrow_mut() = prev_proc);
        }
        EDIT_HWND.store(eh.0 as isize, Ordering::Release);
        sync_address_edit_layout();
    }

    unsafe fn show_chrome_menu(hwnd: HWND) {
        let (anchor_x, anchor_y, bm_shown, cur_mode) = TL_STATE.with(|c| {
            c.borrow()
                .as_ref()
                .map(|s| {
                    let st = s.borrow();
                    let (ax, ay) = st.chrome.menu_anchor_xy();
                    (
                        ax,
                        ay,
                        st.settings.show_bookmarks_bar,
                        normalize_color_mode(&st.settings.color_mode),
                    )
                })
                .unwrap_or((300, 80, true, "dark"))
        });

        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(hmenu, MF_STRING, 101, w!("New tab\tCtrl+T"));
        let _ = AppendMenuW(hmenu, MF_STRING, 102, w!("New Ember tab\tCtrl+Shift+E"));
        let _ = AppendMenuW(hmenu, MF_STRING, 103, w!("New Private window\tCtrl+Shift+N"));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        if let Ok(theme_menu) = CreatePopupMenu() {
            for (idx, (id, label)) in COLOR_MODES.iter().enumerate() {
                let fl = MF_STRING | if *id == cur_mode { MF_CHECKED } else { MF_UNCHECKED };
                let lbl = HSTRING::from(*label);
                let _ = AppendMenuW(theme_menu, fl, 200 + idx, &lbl);
            }
            let _ = AppendMenuW(hmenu, MF_POPUP, theme_menu.0 as usize, w!("Theme"));
        }
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, 104, w!("Bookmarks\tCtrl+Shift+O"));
        let _ = AppendMenuW(hmenu, MF_STRING, 105, w!("History\tCtrl+H"));
        let _ = AppendMenuW(hmenu, MF_STRING, 106, w!("Downloads\tCtrl+J"));
        let _ = AppendMenuW(hmenu, MF_STRING, 107, w!("Media player\tCtrl+O"));
        let _ = AppendMenuW(hmenu, MF_STRING, 108, w!("Passwords"));
        let _ = AppendMenuW(hmenu, MF_STRING, 109, w!("Notes"));
        let _ = AppendMenuW(hmenu, MF_STRING, 110, w!("Extensions"));
        let _ = AppendMenuW(hmenu, MF_STRING, 111, w!("Memory saver"));
        let _ = AppendMenuW(hmenu, MF_STRING, 123, w!("Douse other tabs (Sleep)"));
        let _ = AppendMenuW(hmenu, MF_STRING, 112, w!("Translate\tAlt+T"));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let bm_flags = MF_STRING | if bm_shown { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(hmenu, bm_flags, 113, w!("Show bookmarks bar\tCtrl+Shift+B"));
        let _ = AppendMenuW(hmenu, MF_STRING, 114, w!("Find in page\tCtrl+F"));
        let _ = AppendMenuW(hmenu, MF_STRING, 115, w!("Save page\tCtrl+S"));
        let _ = AppendMenuW(hmenu, MF_STRING, 120, w!("Zoom in\tCtrl++"));
        let _ = AppendMenuW(hmenu, MF_STRING, 121, w!("Zoom out\tCtrl+-"));
        let _ = AppendMenuW(hmenu, MF_STRING, 122, w!("Reset zoom\tCtrl+0"));
        let _ = AppendMenuW(hmenu, MF_STRING, 116, w!("Full screen\tF11"));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, 117, w!("Settings\tCtrl+,"));
        let _ = AppendMenuW(hmenu, MF_STRING, 118, w!("Diagnostics"));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, 119, w!("Exit"));

        let mut pt = POINT { x: anchor_x, y: anchor_y };
        let _ = ClientToScreen(hwnd, &mut pt);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_RIGHTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);

        match cmd.0 {
            101 => dispatch_ui_and_run_deferred(hwnd, UiEvent::NewTab),
            102 => dispatch_ui_and_run_deferred(hwnd, UiEvent::NewEmberTab),
            103 => dispatch_ui_and_run_deferred(hwnd, UiEvent::NewPrivateWindow),
            104 => dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate("browso://bookmarks".to_string())),
            105 => dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate("browso://history".to_string())),
            106 => dispatch_ui_and_run_deferred(hwnd, UiEvent::OpenDownloads),
            107 => dispatch_ui_and_run_deferred(hwnd, UiEvent::RequestOpenMedia),
            108 => dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate("browso://passwords".to_string())),
            109 => dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate("browso://notes".to_string())),
            110 => dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate("browso://extensions".to_string())),
            111 => dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate("browso://memory".to_string())),
            112 => dispatch_ui_and_run_deferred(hwnd, UiEvent::TranslatePage),
            113 => dispatch_ui_and_run_deferred(hwnd, UiEvent::ToggleBookmarksBar),
            114 => dispatch_ui_and_run_deferred(hwnd, UiEvent::FindInPage),
            115 => dispatch_ui_and_run_deferred(hwnd, UiEvent::SavePage),
            116 => {
                dispatch_ui_and_run_deferred(hwnd, UiEvent::ToggleFullscreen);
                let enter_fs = TL_STATE.with(|c| {
                    c.borrow().as_ref().map(|s| s.borrow().chrome.fullscreen).unwrap_or(false)
                });
                apply_fullscreen_window(hwnd, enter_fs);
            }
            117 => dispatch_ui_and_run_deferred(hwnd, UiEvent::OpenSettings),
            118 => dispatch_ui_and_run_deferred(hwnd, UiEvent::OpenDiagnostics),
            119 => PostQuitMessage(0),
            120 => dispatch_ui_and_run_deferred(hwnd, UiEvent::ZoomIn),
            121 => dispatch_ui_and_run_deferred(hwnd, UiEvent::ZoomOut),
            122 => dispatch_ui_and_run_deferred(hwnd, UiEvent::ZoomReset),
            123 => dispatch_ui_and_run_deferred(hwnd, UiEvent::DouseOtherTabs),
            200..=204 => {
                if let Some((mode_id, _)) = COLOR_MODES.get((cmd.0 - 200) as usize) {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::SetColorMode((*mode_id).to_string()));
                }
            }
            _ => {}
        }
    }

    unsafe fn current_process_ram_mb() -> u32 {
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb).is_ok() {
            ((pmc.WorkingSetSize / (1024 * 1024)) as u32).max(1)
        } else {
            0
        }
    }

    unsafe fn read_clipboard_text(hwnd: HWND) -> Option<String> {
        const CF_UNICODETEXT: u32 = 13;
        if OpenClipboard(Some(hwnd)).is_err() {
            return None;
        }
        let result = (|| -> Option<String> {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let hglobal = windows::Win32::Foundation::HGLOBAL(handle.0);
            let ptr = GlobalLock(hglobal) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 4096 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hglobal);
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }

    unsafe fn apply_fullscreen_window(hwnd: HWND, enter: bool) {
        if enter {
            let cur_style = GetWindowLongW(hwnd, GWL_STYLE);
            let mut rc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rc);
            TL_SAVED_RECT.with(|c| {
                if c.borrow().is_none() {
                    *c.borrow_mut() = Some((cur_style, rc));
                }
            });
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                let m = mi.rcMonitor;
                let _ = SetWindowLongW(hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as i32);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    m.left,
                    m.top,
                    m.right - m.left,
                    m.bottom - m.top,
                    SWP_FRAMECHANGED | SWP_NOOWNERZORDER,
                );
            }
        } else {
            let saved = TL_SAVED_RECT.with(|c| c.borrow_mut().take());
            if let Some((style, rc)) = saved {
                let _ = SetWindowLongW(hwnd, GWL_STYLE, style);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    rc.left,
                    rc.top,
                    (rc.right - rc.left).max(480),
                    (rc.bottom - rc.top).max(360),
                    SWP_FRAMECHANGED | SWP_NOOWNERZORDER,
                );
            }
        }
    }

    pub struct ProfileMutex(HANDLE);

    impl ProfileMutex {
        pub fn acquire(profile_key: &str) -> Option<Self> {
            let clean: String = profile_key
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let name = HSTRING::from(format!("Local\\BrowsoProfile_{clean}"));
            let h = unsafe { CreateMutexW(None, true, &name) }.ok()?;
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe { let _ = CloseHandle(h); }
                return None;
            }
            Some(Self(h))
        }
    }

    impl Drop for ProfileMutex {
        fn drop(&mut self) {
            unsafe {
                let _ = ReleaseMutex(self.0);
                let _ = CloseHandle(self.0);
            }
        }
    }

    pub fn post_worker_done_wakeup() {
        let raw = MAIN_HWND.load(Ordering::Acquire);
        if raw != 0 {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_WORKER_DONE, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn dispatch_ui_and_run_deferred(hwnd: HWND, ev: UiEvent) {
        let deferred = TL_STATE.with(|cell| {
            let opt = cell.borrow();
            let st_rc = opt.as_ref()?;
            let mut st = st_rc.borrow_mut();
            st.dispatch_event(ev)
        });
        if let Some(act) = deferred {
            if let Some(st_rc) = TL_STATE.with(|c| c.borrow().clone()) {
                run_deferred_actions(vec![act], &st_rc);
            }
        }
        unsafe {
            sync_address_edit_layout();
            sync_address_edit_text(false);
            let _ = InvalidateRect(Some(hwnd), None, false);
            if let Some(eh) = edit_hwnd() {
                let _ = InvalidateRect(Some(eh), None, true);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_NCCALCSIZE => {
                // Remove standard Windows caption bar so tabs live cleanly inside the top chrome
                if wparam.0 != 0 {
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_NCHITTEST => {
                let mut pt = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                let mut wr = RECT::default();
                let _ = GetWindowRect(hwnd, &mut wr);
                let is_fs = TL_STATE.with(|c| {
                    c.borrow().as_ref().map(|s| s.borrow().chrome.fullscreen).unwrap_or(false)
                });
                if !is_fs && !IsZoomed(hwnd).as_bool() {
                    let b = 6;
                    let left = pt.x < wr.left + b;
                    let right = pt.x >= wr.right - b;
                    let top = pt.y < wr.top + b;
                    let bottom = pt.y >= wr.bottom - b;
                    if top && left { return LRESULT(HTTOPLEFT as isize); }
                    if top && right { return LRESULT(HTTOPRIGHT as isize); }
                    if bottom && left { return LRESULT(HTBOTTOMLEFT as isize); }
                    if bottom && right { return LRESULT(HTBOTTOMRIGHT as isize); }
                    if left { return LRESULT(HTLEFT as isize); }
                    if right { return LRESULT(HTRIGHT as isize); }
                    if top { return LRESULT(HTTOP as isize); }
                    if bottom { return LRESULT(HTBOTTOM as isize); }
                }
                let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
                if !is_fs && pt.y >= 0 && pt.y < TAB_BAR_HEIGHT {
                    let hit = TL_STATE.with(|cell| {
                        let opt = cell.borrow();
                        let st_rc = opt.as_ref()?;
                        let st = st_rc.borrow();
                        Some(st.chrome.hit_test(&st.tabs.tabs, pt.x, pt.y))
                    });
                    if matches!(hit, Some(ChromeHit::None)) {
                        return LRESULT(HTCAPTION as isize);
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CTLCOLOREDIT => {
                let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
                let pal = TL_STATE.with(|c| {
                    c.borrow()
                        .as_ref()
                        .map(|s| ThemePalette::from_settings(&s.borrow().settings))
                        .unwrap_or_else(|| ThemePalette::from_parts("dark", "ocean"))
                });
                let _ = SetTextColor(hdc, COLORREF(pal.text_colorref));
                let _ = SetBkColor(hdc, COLORREF(pal.pill_bg_colorref));
                let brush = get_edit_brush(pal.pill_bg_colorref);
                return LRESULT(brush.0 as isize);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = windows::Win32::Foundation::RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                TL_STATE.with(|cell| {
                    if let Some(st_rc) = cell.borrow().as_ref() {
                        let st = st_rc.borrow();
                        gdiplus_paint::paint_chrome(
                            hdc,
                            rc.right - rc.left,
                            &st.tabs.tabs,
                            st.tabs.active,
                            &st.chrome,
                            &st.settings,
                        );
                    }
                });
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_SIZE => {
                let width = (lparam.0 & 0xFFFF) as i16 as i32;
                let height = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if wparam.0 == SIZE_MINIMIZED as usize {
                    let _ = KillTimer(Some(hwnd), TIMER_MAINT_ID);
                } else {
                    let max_now = wparam.0 == SIZE_MAXIMIZED as usize || IsZoomed(hwnd).as_bool();
                    TL_STATE.with(|c| {
                        if let Some(st_rc) = c.borrow().as_ref() {
                            st_rc.borrow_mut().chrome.is_maximized = max_now;
                        }
                    });
                    let _ = SetTimer(Some(hwnd), TIMER_MAINT_ID, TIMER_MAINT_MS, None);
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::Resize(width, height));
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let tracking = TL_TRACK_LEAVE.with(|t| *t.borrow());
                if !tracking {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    TL_TRACK_LEAVE.with(|t| *t.borrow_mut() = true);
                }
                let changed = TL_STATE.with(|cell| {
                    let opt = cell.borrow();
                    let Some(st_rc) = opt.as_ref() else { return false };
                    let mut st = st_rc.borrow_mut();
                    let hit = st.chrome.hit_test(&st.tabs.tabs, x, y);
                    let hov_tab = match hit {
                        ChromeHit::Tab(i) | ChromeHit::CloseTab(i) => Some(i),
                        _ => None,
                    };
                    if st.chrome.hovered_hit != hit || st.chrome.hovered_tab != hov_tab {
                        st.chrome.hovered_hit = hit;
                        st.chrome.hovered_tab = hov_tab;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                TL_TRACK_LEAVE.with(|t| *t.borrow_mut() = false);
                let changed = TL_STATE.with(|cell| {
                    let opt = cell.borrow();
                    let Some(st_rc) = opt.as_ref() else { return false };
                    let mut st = st_rc.borrow_mut();
                    if st.chrome.hovered_hit != ChromeHit::None || st.chrome.hovered_tab.is_some() {
                        st.chrome.hovered_hit = ChromeHit::None;
                        st.chrome.hovered_tab = None;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_SETCURSOR => {
                let hit = TL_STATE.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .map(|s| s.borrow().chrome.hovered_hit)
                        .unwrap_or(ChromeHit::None)
                });
                if hit == ChromeHit::AddressBar {
                    if let Ok(cur) = LoadCursorW(None, IDC_IBEAM) {
                        SetCursor(Some(cur));
                        return LRESULT(1);
                    }
                } else if hit.is_interactive() {
                    if let Ok(cur) = LoadCursorW(None, IDC_HAND) {
                        SetCursor(Some(cur));
                        return LRESULT(1);
                    }
                } else if let Ok(cur) = LoadCursorW(None, IDC_ARROW) {
                    let ht_client = (lparam.0 & 0xFFFF) == 1;
                    if ht_client {
                        SetCursor(Some(cur));
                        return LRESULT(1);
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let hit = TL_STATE.with(|cell| {
                    let opt = cell.borrow();
                    let st_rc = opt.as_ref()?;
                    let st = st_rc.borrow();
                    if y < st.chrome.total_height() {
                        Some(st.chrome.hit_test(&st.tabs.tabs, x, y))
                    } else {
                        None
                    }
                });
                match hit {
                    Some(ChromeHit::Tab(i)) => dispatch_ui_and_run_deferred(hwnd, UiEvent::SelectTab(i)),
                    Some(ChromeHit::CloseTab(i)) => dispatch_ui_and_run_deferred(hwnd, UiEvent::CloseTab(i)),
                    Some(ChromeHit::NewTabButton) => dispatch_ui_and_run_deferred(hwnd, UiEvent::NewTab),
                    Some(ChromeHit::BackButton) => dispatch_ui_and_run_deferred(hwnd, UiEvent::GoBack),
                    Some(ChromeHit::ForwardButton) => dispatch_ui_and_run_deferred(hwnd, UiEvent::GoForward),
                    Some(ChromeHit::ReloadButton) => dispatch_ui_and_run_deferred(hwnd, UiEvent::Reload),
                    Some(ChromeHit::HomeButton) => dispatch_ui_and_run_deferred(hwnd, UiEvent::OpenHome),
                    Some(ChromeHit::AddressBar) => {
                        focus_address_edit();
                    }
                    Some(ChromeHit::BookmarkStarButton) => dispatch_ui_and_run_deferred(hwnd, UiEvent::BookmarkCurrentTab),
                    Some(ChromeHit::DownloadsButton) => dispatch_ui_and_run_deferred(hwnd, UiEvent::OpenDownloads),
                    Some(ChromeHit::OpenMediaButton) => dispatch_ui_and_run_deferred(hwnd, UiEvent::RequestOpenMedia),
                    Some(ChromeHit::MemoryButton) => dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate("browso://memory".to_string())),
                    Some(ChromeHit::MenuButton) => show_chrome_menu(hwnd),
                    Some(ChromeHit::Bookmark(i)) => {
                        if let Some(bm) = DEFAULT_BOOKMARKS_BAR.get(i) {
                            dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate(bm.url.to_string()));
                        }
                    }
                    Some(ChromeHit::UpdateNow) => dispatch_ui_and_run_deferred(hwnd, UiEvent::AcceptUpdate),
                    Some(ChromeHit::DismissUpdate) => dispatch_ui_and_run_deferred(hwnd, UiEvent::DismissUpdate),
                    Some(ChromeHit::WinMinimize) => { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
                    Some(ChromeHit::WinMaximize) => {
                        if IsZoomed(hwnd).as_bool() {
                            let _ = ShowWindow(hwnd, SW_RESTORE);
                        } else {
                            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                        }
                    }
                    Some(ChromeHit::WinClose) => PostQuitMessage(0),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_CHAR => DefWindowProcW(hwnd, msg, wparam, lparam),
            WM_SYSKEYDOWN => {
                if wparam.0 == 'T' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::TranslatePage);
                    return LRESULT(0);
                }
                if wparam.0 == 'D' as usize {
                    focus_address_edit();
                    return LRESULT(0);
                }
                if wparam.0 == VK_LEFT.0 as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::GoBack);
                    return LRESULT(0);
                }
                if wparam.0 == VK_RIGHT.0 as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::GoForward);
                    return LRESULT(0);
                }
                if wparam.0 == VK_HOME.0 as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::OpenHome);
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_KEYDOWN => {
                let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let shift_down = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                if wparam.0 == VK_F11.0 as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::ToggleFullscreen);
                    let enter_fs = TL_STATE.with(|c| {
                        c.borrow().as_ref().map(|s| s.borrow().chrome.fullscreen).unwrap_or(false)
                    });
                    apply_fullscreen_window(hwnd, enter_fs);
                    return LRESULT(0);
                }
                if wparam.0 == VK_F5.0 as usize || (ctrl_down && wparam.0 == 'R' as usize) {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::Reload);
                    return LRESULT(0);
                }
                if wparam.0 == VK_F6.0 as usize || (ctrl_down && (wparam.0 == 'L' as usize || wparam.0 == 'K' as usize)) {
                    focus_address_edit();
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == VK_TAB.0 as usize {
                    if shift_down {
                        dispatch_ui_and_run_deferred(hwnd, UiEvent::PrevTab);
                    } else {
                        dispatch_ui_and_run_deferred(hwnd, UiEvent::NextTab);
                    }
                    return LRESULT(0);
                }
                if ctrl_down && (b'1' as usize..=b'9' as usize).contains(&wparam.0) {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::SelectTab(wparam.0 - b'1' as usize));
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == VK_OEM_PLUS.0 as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::ZoomIn);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == VK_OEM_MINUS.0 as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::ZoomOut);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == '0' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::ZoomReset);
                    return LRESULT(0);
                }
                if ctrl_down && shift_down && wparam.0 == 'B' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::ToggleBookmarksBar);
                    return LRESULT(0);
                }
                if ctrl_down && shift_down && wparam.0 == 'O' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate("browso://bookmarks".to_string()));
                    return LRESULT(0);
                }
                if ctrl_down && shift_down && wparam.0 == 'T' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::ReopenClosedTab);
                    return LRESULT(0);
                }
                if ctrl_down && shift_down && wparam.0 == 'N' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::NewPrivateWindow);
                    return LRESULT(0);
                }
                if ctrl_down && shift_down && wparam.0 == 'E' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::NewEmberTab);
                    return LRESULT(0);
                }
                if ctrl_down && shift_down && wparam.0 == 'V' as usize {
                    if let Some(clip) = read_clipboard_text(hwnd) {
                        dispatch_ui_and_run_deferred(hwnd, UiEvent::PasteAndGo(clip));
                    }
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == 'W' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::CloseActiveTab);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == 'D' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::BookmarkCurrentTab);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == 'F' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::FindInPage);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == 'S' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::SavePage);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == 'O' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::RequestOpenMedia);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == 'J' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::OpenDownloads);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == 0xBCusize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::OpenSettings);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == 'T' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::NewTab);
                    return LRESULT(0);
                }
                if ctrl_down && wparam.0 == 'H' as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::Navigate("browso://history".to_string()));
                    return LRESULT(0);
                }
                let is_fs = TL_STATE.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .map(|s| s.borrow().chrome.fullscreen)
                        .unwrap_or(false)
                });
                if is_fs && wparam.0 == VK_ESCAPE.0 as usize {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::ExitFullscreen);
                    apply_fullscreen_window(hwnd, false);
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_DROPFILES => {
                let hdrop = HDROP(wparam.0 as *mut core::ffi::c_void);
                let count = DragQueryFileW(hdrop, u32::MAX, None);
                let mut paths = Vec::with_capacity(count as usize);
                for i in 0..count {
                    let len = DragQueryFileW(hdrop, i, None) as usize;
                    if len > 0 {
                        let mut buf = vec![0u16; len + 1];
                        DragQueryFileW(hdrop, i, Some(&mut buf));
                        if let Ok(s) = String::from_utf16(&buf[..len]) {
                            paths.push(PathBuf::from(s));
                        }
                    }
                }
                DragFinish(hdrop);
                if !paths.is_empty() {
                    dispatch_ui_and_run_deferred(hwnd, UiEvent::OpenMediaFiles(paths));
                }
                LRESULT(0)
            }
            WM_APP_WORKER_DONE => {
                let deferred = TL_STATE.with(|s_cell| {
                    TL_RX.with(|r_cell| {
                        TL_WAKEUP.with(|w_cell| {
                            if let (Some(st), Some(rx), Some(wk)) = (
                                s_cell.borrow().as_ref(),
                                r_cell.borrow().as_ref(),
                                w_cell.borrow().as_ref(),
                            ) {
                                drain_worker_events(rx, wk, st).1
                            } else {
                                Vec::new()
                            }
                        })
                    })
                });
                if let Some(st_rc) = TL_STATE.with(|c| c.borrow().clone()) {
                    run_deferred_actions(deferred, &st_rc);
                }
                sync_address_edit_layout();
                sync_address_edit_text(false);
                let _ = InvalidateRect(Some(hwnd), None, false);
                if let Some(eh) = edit_hwnd() {
                    let _ = InvalidateRect(Some(eh), None, true);
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == TIMER_MAINT_ID {
                    let now_ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    TL_STATE.with(|cell| {
                        if let Some(st_rc) = cell.borrow().as_ref() {
                            let mut st = st_rc.borrow_mut();
                            let burn = st.settings.burn_min;
                            st.tabs.burn_expired_ember_tabs(now_ms, burn);
                            st.chrome.ram_mb = current_process_ram_mb();
                        }
                    });
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_ACTIVATE => {
                let active = (wparam.0 & 0xFFFF) != 0;
                TL_STATE.with(|cell| {
                    if let Some(st_rc) = cell.borrow().as_ref() {
                        st_rc.borrow_mut().chrome.focused = active;
                    }
                });
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = KillTimer(Some(hwnd), TIMER_MAINT_ID);
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn run_window_loop(
        boot: Instant,
        state: &Rc<RefCell<AppState>>,
        rx: Receiver<WorkerEvent>,
        wakeup: CoalescedWakeup,
    ) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let _gdiplus = gdiplus_paint::GdiPlusToken::startup();

        TL_STATE.with(|c| *c.borrow_mut() = Some(Rc::clone(state)));
        TL_RX.with(|c| *c.borrow_mut() = Some(rx));
        TL_WAKEUP.with(|c| *c.borrow_mut() = Some(wakeup));

        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let class_name = w!("BrowsoMainWindowClass");
            let app_icon = LoadIconW(Some(hinst.into()), windows::core::PCWSTR(1 as *const u16)).unwrap_or_default();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst.into(),
                hIcon: app_icon,
                hIconSm: app_icon,
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let (x, y, w_px, h_px, profile_dir) = {
                let st = state.borrow();
                (
                    st.window.x,
                    st.window.y,
                    st.window.width.max(480),
                    st.window.height.max(360),
                    st.profile_dir.clone(),
                )
            };

            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class_name,
                w!("Browso"),
                WS_OVERLAPPEDWINDOW,
                x,
                y,
                w_px,
                h_px,
                None,
                None,
                Some(hinst.into()),
                None,
            )
            .expect("CreateWindowExW failed");

            MAIN_HWND.store(hwnd.0 as isize, Ordering::Release);
            DragAcceptFiles(hwnd, true);
            create_address_edit(hwnd, hinst.into());

            // Trigger WM_NCCALCSIZE immediately so Windows strips the default caption bar (single clean chrome!)
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );

            // Request native rounded window corners on Windows 11 (Apple × Madify polish)
            let corner_pref: u32 = 2; // DWMWCP_ROUND
            let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                hwnd,
                windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(33),
                &corner_pref as *const u32 as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );

            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetTimer(Some(hwnd), TIMER_MAINT_ID, TIMER_MAINT_MS, None);

            // Use the TRUE client rect (post-NCCALCSIZE) so WebView2 never clips the bottom edge
            let mut client_rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut client_rc);
            let cw = (client_rc.right - client_rc.left).max(480);
            let ch = (client_rc.bottom - client_rc.top).max(360);

            // Record T+0ms -> shell window paint milestone, then attach WebView2 asynchronously
            {
                let mut st = state.borrow_mut();
                st.window.width = cw;
                st.window.height = ch;
                st.chrome.width = cw;
                st.chrome.ram_mb = current_process_ram_mb();
                st.sync_bookmark_star();
                st.telemetry
                    .set_startup_to_shell_paint_ms(boot.elapsed().as_millis() as u64);
                let doh = resolve_dns_server(&st.settings.dns_mode, &st.settings.dns_custom_url);
                st.webview.attach_to_hwnd(hwnd, &profile_dir, cw, ch, doh.as_deref());
                let _ = st.dispatch_event(UiEvent::StartupComplete);
            }
            sync_address_edit_layout();
            sync_address_edit_text(true);

            // Blocking Win32 message loop (0% idle CPU when unfocused)
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            MAIN_HWND.store(0, Ordering::Release);
            CoUninitialize();
        }

        TL_STATE.with(|c| *c.borrow_mut() = None);
        TL_RX.with(|c| *c.borrow_mut() = None);
        TL_WAKEUP.with(|c| *c.borrow_mut() = None);
    }
}

fn main() {
    let boot = Instant::now();
    let args = LaunchArgs::parse(std::env::args().skip(1));
    let resolver = ProfileResolver::new(args.profile.as_deref());
    let profile_dir = resolver.resolve_profile_dir();
    let _ = std::fs::create_dir_all(&profile_dir);

    #[cfg(target_os = "windows")]
    let _mutex_guard = if !args.private {
        match platform_win::ProfileMutex::acquire(&profile_dir.to_string_lossy()) {
            Some(g) => Some(g),
            None => return,
        }
    } else {
        None
    };

    let (window, settings, restored_downloads) = load_minimal_startup_state(&profile_dir);
    let telemetry = Telemetry::new();
    let (tx, rx) = ComputePool::create_channel();
    let wakeup = CoalescedWakeup::new(Arc::new(FnWakeup(|| {
        #[cfg(target_os = "windows")]
        platform_win::post_worker_done_wakeup();
    })));
    let pool = ComputePool::new(tx.clone(), wakeup.clone());
    let persist = PersistWorker::start(profile_dir.clone());

    let mut tabs = TabManager::new();
    let kind = if args.private { TabKind::Private } else { TabKind::Normal };
    if args.urls.is_empty() {
        tabs.open_tab("browso://home", kind);
    } else {
        for u in &args.urls {
            tabs.open_tab(u, kind);
        }
    }

    let shared = WebViewShared::new(
        generate_session_nonce(),
        settings.adblock,
        telemetry.clone(),
        tx.clone(),
        wakeup.clone(),
    );
    let download_mgr = DownloadManager::new(tx.clone(), wakeup.clone());
    let state = Rc::new(RefCell::new(AppState::new(
        hwnd,
        profile_dir,
        window,
        settings,
        tabs,
        FilterEngine::new(),
        restored_downloads,
        download_mgr,
        persist.handle(),
        telemetry.clone(),
        WebViewHost::new(shared),
    )));

    // Hydrate bookmarks, history, notes, DPAPI vault, extensions, wallpaper, and OAuth session
    if !args.private {
        let mut st = state.borrow_mut();
        let dir = st.profile_dir.clone();
        st.bookmarks = load_or_quarantine::<BookmarksState>(&dir.join("bookmarks.json"));
        st.history = load_or_quarantine::<HistoryState>(&dir.join("history.json"));
        st.notes = load_or_quarantine::<NotesState>(&dir.join("notes.json"));
        st.passwords = load_or_quarantine::<PasswordsState>(&dir.join("passwords.json"));
        st.extensions = load_or_quarantine::<ExtensionsState>(&dir.join("extensions.json"));
        let sess = load_or_quarantine::<OAuthSession>(&dir.join("oauth_session.json"));
        if !sess.email.is_empty() {
            st.oauth_session = Some(sess);
        }
        st.sync_wallpaper_virtual_url();
        st.restore_downloads_on_startup();
    }

    // Off-thread EasyList compilation on Lane 2 (baseline + optional <profile>/filters/*.txt)
    let filter_dir = state.borrow().profile_dir.join("filters");
    pool.spawn(JobPriority::Normal, move |tx, wk| {
        let mut engine = FilterEngine::from_rules(include_str!("../../../assets/filters/baseline.txt"));
        engine.add_rules_from_dir(&filter_dir);
        let _ = tx.send(WorkerEvent::AdblockCompiled(Arc::new(engine)));
        wk.signal();
    });

    // Background direct-from-site favicon pre-warm for default speed-dial sites (Lane 2)
    if !args.private {
        let fav_dir = state.borrow().profile_dir.clone();
        pool.spawn(JobPriority::Low, move |tx, wk| {
            for site in ["https://www.google.com", "https://www.youtube.com", "https://github.com", "https://www.wikipedia.org"] {
                if let (Some(host), Some(path)) = (
                    crate::integrations::favicon::host_from_url(site),
                    crate::integrations::favicon::fetch_and_cache_favicon(&fav_dir, site),
                ) {
                    let _ = tx.send(WorkerEvent::FaviconReady {
                        host,
                        path: path.to_string_lossy().to_string(),
                    });
                    wk.signal();
                }
            }
        });
    }

    // Optional quiet background update check on Lane 2 when BROWSO_UPDATE_REPO is configured
    let should_check_updates = {
        let st = state.borrow();
        st.settings.updates && !args.private && !crate::integrations::update::UPDATE_REPO.trim().is_empty()
    };
    if should_check_updates {
        pool.spawn(JobPriority::Low, |tx, wk| {
            if let Ok(Some(rel)) = crate::integrations::update::check_latest_release() {
                let _ = tx.send(WorkerEvent::UpdateAvailable {
                    version: rel.version,
                    download_url: rel.download_url,
                    sha256: rel.sha256,
                });
                wk.signal();
            }
        });
    }

    #[cfg(target_os = "windows")]
    platform_win::run_window_loop(boot, &state, rx, wakeup);

    #[cfg(not(target_os = "windows"))]
    {
        telemetry.set_startup_to_shell_paint_ms(boot.elapsed().as_millis() as u64);
        std::thread::sleep(Duration::from_millis(25));
        let (_, deferred) = drain_worker_events(&rx, &wakeup, &state);
        run_deferred_actions(deferred, &state);
    }

    // Pause active WinHTTP downloads cleanly (preserving .part files & checkpoints), then flush Lane 1
    state.borrow_mut().pause_active_downloads_for_shutdown();
    let (win_bytes, set_bytes, dl_bytes) = {
        let st = state.borrow();
        (
            serde_json::to_vec(&st.window).unwrap_or_default(),
            serde_json::to_vec(&st.settings).unwrap_or_default(),
            serde_json::to_vec(&st.downloads.to_persisted_state()).unwrap_or_default(),
        )
    };
    persist.enqueue_immediate(StoreKind::Window, win_bytes);
    persist.enqueue_immediate(StoreKind::Settings, set_bytes);
    persist.enqueue_immediate(StoreKind::DownloadsQueue, dl_bytes);
    drop(pool);
    persist.flush_and_shutdown(Duration::from_millis(1500));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_and_urls() {
        let a = LaunchArgs::parse(["--private", "--profile=dev", "https://example.com"]);
        assert!(a.private);
        assert_eq!(a.profile.as_deref(), Some("dev"));
        assert_eq!(a.urls, vec!["https://example.com"]);
    }
}
