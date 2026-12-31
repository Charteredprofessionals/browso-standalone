//! Frameless animated GDI+ installer & uninstaller window for Browso.
//! Features smooth ocean/cyan animated aurora background, rounded modern controls,
//! shortcut / remove-data checkboxes, background worker thread progress, and hover feedback.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Instant;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, InvalidateRect, ScreenToClient, SelectObject, SetBkMode,
    SetTextColor, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
    FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, HDC, PAINTSTRUCT,
    SRCCOPY, TRANSPARENT,
};
use windows::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArcI, GdipClosePathFigure, GdipCreateFromHDC,
    GdipCreateLineBrushFromRectI, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill,
    GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen,
    GdipDrawLineI, GdipDrawPath, GdipFillEllipseI, GdipFillPath, GdipFillRectangleI,
    GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap, GdipSetSmoothingMode,
    GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, GpBrush, GpGraphics, GpLineGradient,
    GpPath, GpPen, GpSolidFill, LineCapRound, LineJoinRound, LinearGradientModeForwardDiagonal,
    SmoothingModeAntiAlias, UnitPixel, WrapModeTileFlipX,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, KillTimer, LoadCursorW, LoadIconW, PostMessageW, PostQuitMessage,
    RegisterClassExW, SetCursor, SetTimer, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    HTCAPTION, IDC_ARROW, IDC_HAND, MSG, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WINDOW_EX_STYLE,
    WM_APP, WM_DESTROY, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR,
    WM_TIMER, WNDCLASSEXW, WS_POPUP, WS_VISIBLE,
};

use crate::{execute_install, execute_uninstall, APP_VERSION};

const WIN_W: i32 = 740;
const WIN_H: i32 = 460;
const TIMER_ANIM_ID: usize = 1;
const TIMER_ANIM_MS: u32 = 33;
const WM_APP_SETUP_NOTE: u32 = WM_APP + 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuiMode {
    Install,
    Update,
    Uninstall,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum GuiPage {
    Ready,
    Working,
    Done(String),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    None,
    Close,
    PrimaryBtn,
    SecondaryBtn,
    OptionCheck,
}

enum WorkerNote {
    Progress(f32, &'static str),
    Finished(Result<String, String>),
}

struct SetupGui {
    mode: GuiMode,
    page: GuiPage,
    install_dir: PathBuf,
    explicit_source: Option<PathBuf>,
    no_registry: bool,
    opt_checked: bool,
    hover: Hit,
    tracking_leave: bool,
    started_at: Instant,
    progress_goal: f32,
    progress_shown: f32,
    status_text: String,
    rx: Receiver<WorkerNote>,
    tx: Sender<WorkerNote>,
    exit_ok: bool,
}

thread_local! {
    static TL_GUI: RefCell<Option<SetupGui>> = const { RefCell::new(None) };
}

fn rect_contains(x: i32, y: i32, rx: i32, ry: i32, rw: i32, rh: i32) -> bool {
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}

fn hit_test(page: &GuiPage, x: i32, y: i32) -> Hit {
    if rect_contains(x, y, WIN_W - 46, 12, 34, 34) {
        return Hit::Close;
    }
    match page {
        GuiPage::Ready => {
            if rect_contains(x, y, 48, 290, 420, 32) {
                return Hit::OptionCheck;
            }
            if rect_contains(x, y, 48, 376, 184, 46) {
                return Hit::PrimaryBtn;
            }
            if rect_contains(x, y, 246, 376, 116, 46) {
                return Hit::SecondaryBtn;
            }
        }
        GuiPage::Done(_) | GuiPage::Failed(_) => {
            if rect_contains(x, y, 48, 376, 184, 46) {
                return Hit::PrimaryBtn;
            }
        }
        GuiPage::Working => {}
    }
    Hit::None
}

fn spawn_worker(hwnd: HWND, gui: &mut SetupGui) {
    gui.page = GuiPage::Working;
    gui.progress_goal = 0.12;
    gui.progress_shown = 0.04;
    gui.status_text = match gui.mode {
        GuiMode::Uninstall => "Removing Browso files and shortcuts...".to_string(),
        _ => "Preparing atomic installation...".to_string(),
    };

    let mode = gui.mode;
    let install_dir = gui.install_dir.clone();
    let explicit_source = gui.explicit_source.clone();
    let no_registry = gui.no_registry;
    let opt = gui.opt_checked;
    let tx = gui.tx.clone();
    let hwnd_raw = hwnd.0 as isize;

    thread::spawn(move || {
        let notify = || {
            let h = HWND(hwnd_raw as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(Some(h), WM_APP_SETUP_NOTE, WPARAM(0), LPARAM(0));
            }
        };
        let res = match mode {
            GuiMode::Uninstall => {
                let _ = tx.send(WorkerNote::Progress(0.35, "Removing shortcuts and registry entry..."));
                notify();
                let r = execute_uninstall(&install_dir, false, no_registry, opt);
                let _ = tx.send(WorkerNote::Progress(1.0, "Cleanup complete."));
                notify();
                r
            }
            GuiMode::Install | GuiMode::Update => {
                let _ = tx.send(WorkerNote::Progress(0.30, "Extracting Browso.exe and assets..."));
                notify();
                let r = execute_install(
                    &install_dir,
                    explicit_source,
                    !opt,
                    no_registry,
                );
                let _ = tx.send(WorkerNote::Progress(1.0, "Finalizing setup..."));
                notify();
                r
            }
        };
        let _ = tx.send(WorkerNote::Finished(res));
        notify();
    });
}

fn drain_notes(gui: &mut SetupGui) {
    while let Ok(note) = gui.rx.try_recv() {
        match note {
            WorkerNote::Progress(p, msg) => {
                gui.progress_goal = p.clamp(0.0, 1.0);
                gui.status_text = msg.to_string();
            }
            WorkerNote::Finished(Ok(msg)) => {
                gui.progress_goal = 1.0;
                gui.progress_shown = 1.0;
                gui.exit_ok = true;
                gui.page = GuiPage::Done(msg);
            }
            WorkerNote::Finished(Err(err)) => {
                gui.exit_ok = false;
                gui.page = GuiPage::Failed(err);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            if pt.y >= 0 && pt.y < 52 && !rect_contains(pt.x, pt.y, WIN_W - 46, 12, 34, 34) {
                return LRESULT(HTCAPTION as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let need_track = TL_GUI.with(|c| {
                let mut g = c.borrow_mut();
                if let Some(gui) = g.as_mut() {
                    let prev = gui.hover;
                    gui.hover = hit_test(&gui.page, x, y);
                    let need = !gui.tracking_leave;
                    gui.tracking_leave = true;
                    return (need, prev != gui.hover);
                }
                (false, false)
            });
            if need_track.0 {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }
            if need_track.1 {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            TL_GUI.with(|c| {
                if let Some(gui) = c.borrow_mut().as_mut() {
                    gui.tracking_leave = false;
                    gui.hover = Hit::None;
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let interactive = TL_GUI.with(|c| {
                c.borrow()
                    .as_ref()
                    .map(|g| g.hover != Hit::None)
                    .unwrap_or(false)
            });
            let cur_id = if interactive { IDC_HAND } else { IDC_ARROW };
            if let Ok(cur) = LoadCursorW(None, cur_id) {
                SetCursor(Some(cur));
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let action = TL_GUI.with(|c| {
                let mut g = c.borrow_mut();
                let gui = g.as_mut()?;
                let hit = hit_test(&gui.page, x, y);
                match hit {
                    Hit::Close | Hit::SecondaryBtn => return Some("quit"),
                    Hit::OptionCheck => {
                        gui.opt_checked = !gui.opt_checked;
                        return Some("repaint");
                    }
                    Hit::PrimaryBtn => match gui.page {
                        GuiPage::Ready => {
                            spawn_worker(hwnd, gui);
                            return Some("repaint");
                        }
                        GuiPage::Done(_) => {
                            if gui.mode != GuiMode::Uninstall {
                                let exe = gui.install_dir.join("Browso.exe");
                                if exe.exists() {
                                    let _ = std::process::Command::new(exe).spawn();
                                }
                            }
                            return Some("quit");
                        }
                        GuiPage::Failed(_) => return Some("quit"),
                        GuiPage::Working => {}
                    },
                    Hit::None => {}
                }
                None
            });
            match action {
                Some("quit") => PostQuitMessage(0),
                Some("repaint") => {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_SETUP_NOTE => {
            TL_GUI.with(|c| {
                if let Some(gui) = c.borrow_mut().as_mut() {
                    drain_notes(gui);
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_ANIM_ID {
                TL_GUI.with(|c| {
                    if let Some(gui) = c.borrow_mut().as_mut() {
                        gui.progress_shown += (gui.progress_goal - gui.progress_shown) * 0.14;
                    }
                });
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            TL_GUI.with(|c| {
                if let Some(gui) = c.borrow().as_ref() {
                    paint(hdc, rc.right - rc.left, rc.bottom - rc.top, gui);
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_ANIM_ID);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint(hdc: HDC, w: i32, h: i32, gui: &SetupGui) {
    if w <= 0 || h <= 0 {
        return;
    }
    let mem_dc = CreateCompatibleDC(Some(hdc));
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, bmp.into());

    let t = gui.started_at.elapsed().as_secs_f32();
    let pulse = (t * 1.4).sin() * 0.5 + 0.5;
    let is_remove = gui.mode == GuiMode::Uninstall;
    let accent_a: u32 = if is_remove { 0xFFE11D48 } else { 0xFF2563EB };
    let accent_b: u32 = if is_remove { 0xFFF97316 } else { 0xFF06B6D4 };

    let mut g: *mut GpGraphics = std::ptr::null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g).0 == 0 && !g.is_null() {
        let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);

        // Animated dark gradient backdrop
        let bg_rect = windows::Win32::Graphics::GdiPlus::Rect { X: 0, Y: 0, Width: w, Height: h };
        let mut grad: *mut GpLineGradient = std::ptr::null_mut();
        let top_col = if is_remove { 0xFF1A0F14 } else { 0xFF0B1020 };
        let bot_col = if is_remove { 0xFF110D17 } else { 0xFF131A2D };
        if GdipCreateLineBrushFromRectI(&bg_rect, top_col, bot_col, LinearGradientModeForwardDiagonal, WrapModeTileFlipX, &mut grad).0 == 0 && !grad.is_null() {
            let _ = GdipFillRectangleI(g, grad as *mut GpBrush, 0, 0, w, h);
            let _ = GdipDeleteBrush(grad as *mut GpBrush);
        }

        // Animated glowing aurora orbs moving smoothly behind content
        let ox1 = (w as f32 * 0.72 + (t * 0.55).sin() * 44.0) as i32;
        let oy1 = (h as f32 * 0.16 + (t * 0.42).cos() * 26.0) as i32;
        let glow_alpha = (28.0 + pulse * 18.0 + gui.progress_shown * 28.0).min(85.0) as u32;
        fill_circle(g, (glow_alpha << 24) | (accent_a & 0x00FF_FFFF), ox1 - 190, oy1 - 190, 380);
        let ox2 = (w as f32 * 0.88 + (t * 0.35).cos() * 32.0) as i32;
        let oy2 = (h as f32 * 0.78 + (t * 0.50).sin() * 22.0) as i32;
        fill_circle(g, ((glow_alpha.saturating_sub(6)) << 24) | (accent_b & 0x00FF_FFFF), ox2 - 170, oy2 - 170, 340);

        // Crisp subtle window border
        draw_round_border(g, 0x33FFFFFF, 1, 1, w - 2, h - 2, 14);

        // Brand emblem squircle on top-left
        fill_round_grad(g, accent_a, accent_b, 48, 42, 46, 46, 12);

        // Close button
        if gui.hover == Hit::Close {
            fill_circle(g, 0x44FFFFFF, w - 44, 14, 30);
        }
        draw_x_icon(g, 0xFFCFD6E6, w - 29, 29, 5);

        match &gui.page {
            GuiPage::Ready => {
                // Checkbox
                let cb_x = 48;
                let cb_y = 296;
                if gui.opt_checked {
                    fill_round_rect(g, accent_a, cb_x, cb_y, 20, 20, 6);
                    draw_check(g, 0xFFFFFFFF, cb_x + 10, cb_y + 10);
                } else {
                    draw_round_border(g, 0x66FFFFFF, cb_x, cb_y, 20, 20, 6);
                }

                // Primary action button
                let p_col = if gui.hover == Hit::PrimaryBtn { accent_b } else { accent_a };
                fill_round_grad(g, p_col, accent_b, 48, 376, 184, 46, 12);
                // Cancel button
                let s_col = if gui.hover == Hit::SecondaryBtn { 0x33FFFFFF } else { 0x1AFFFFFF };
                fill_round_rect(g, s_col, 246, 376, 116, 46, 12);
            }
            GuiPage::Working => {
                // Smooth animated progress bar
                let bx = 48;
                let by = 298;
                let bw = w - 96;
                fill_round_rect(g, 0x26FFFFFF, bx, by, bw, 10, 5);
                let fill_w = ((bw as f32) * gui.progress_shown.clamp(0.05, 1.0)) as i32;
                fill_round_grad(g, accent_a, accent_b, bx, by, fill_w.max(12), 10, 5);
            }
            GuiPage::Done(_) => {
                fill_circle(g, 0xFF10B981, 48, 260, 40);
                draw_check_lg(g, 0xFFFFFFFF, 68, 280);
                let p_col = if gui.hover == Hit::PrimaryBtn { accent_b } else { accent_a };
                fill_round_grad(g, p_col, accent_b, 48, 376, 184, 46, 12);
            }
            GuiPage::Failed(_) => {
                fill_circle(g, 0xFFE11D48, 48, 260, 40);
                draw_x_icon(g, 0xFFFFFFFF, 68, 280, 7);
                fill_round_rect(g, 0x33FFFFFF, 48, 376, 184, 46, 12);
            }
        }

        let _ = GdipDeleteGraphics(g);
    }

    // Typography
    let _ = SetBkMode(mem_dc, TRANSPARENT);
    let f_logo = make_font(-26, 700);
    let f_title = make_font(-30, 600);
    let f_body = make_font(-14, 400);
    let f_btn = make_font(-14, 600);

    let old = SelectObject(mem_dc, f_logo.into());
    let _ = SetTextColor(mem_dc, COLORREF(0x00FFFFFF));
    draw_text_center(mem_dc, "B", 48, 42, 94, 88);

    SelectObject(mem_dc, f_title.into());
    let heading = match (&gui.page, gui.mode) {
        (GuiPage::Ready, GuiMode::Install) => format!("Install Browso {APP_VERSION}"),
        (GuiPage::Ready, GuiMode::Update) => format!("Update Browso to {APP_VERSION}"),
        (GuiPage::Ready, GuiMode::Uninstall) => "Uninstall Browso".to_string(),
        (GuiPage::Working, GuiMode::Uninstall) => "Removing Browso...".to_string(),
        (GuiPage::Working, _) => "Installing Browso...".to_string(),
        (GuiPage::Done(_), GuiMode::Uninstall) => "Browso Removed".to_string(),
        (GuiPage::Done(_), _) => "You're all set!".to_string(),
        (GuiPage::Failed(_), _) => "Setup Failed".to_string(),
    };
    draw_text_left(mem_dc, &heading, 48, 124, w - 48, 170);

    SelectObject(mem_dc, f_body.into());
    let _ = SetTextColor(mem_dc, COLORREF(0x00C9BFC8));
    match &gui.page {
        GuiPage::Ready => {
            let desc = match gui.mode {
                GuiMode::Uninstall => format!(
                    "Removes Browso from:\n{}\nNo administrator rights required.",
                    gui.install_dir.display()
                ),
                _ => format!(
                    "Fast, lightweight browser with IDM-style downloads & media player.\nInstalls per-user to: {}  (No admin rights needed)",
                    gui.install_dir.display()
                ),
            };
            draw_text_wrap(mem_dc, &desc, 48, 184, w - 80, 260);
            let _ = SetTextColor(mem_dc, COLORREF(0x00F3F4F6));
            let opt_label = match gui.mode {
                GuiMode::Uninstall => "Also delete bookmarks, history, passwords & settings",
                _ => "Create Desktop and Start Menu shortcuts",
            };
            draw_text_left(mem_dc, opt_label, 80, 294, w - 48, 320);

            SelectObject(mem_dc, f_btn.into());
            let _ = SetTextColor(mem_dc, COLORREF(0x00FFFFFF));
            let primary = match gui.mode {
                GuiMode::Install => "Install now",
                GuiMode::Update => "Update now",
                GuiMode::Uninstall => "Uninstall",
            };
            draw_text_center(mem_dc, primary, 48, 376, 232, 422);
            draw_text_center(mem_dc, "Cancel", 246, 376, 362, 422);
        }
        GuiPage::Working => {
            draw_text_left(mem_dc, &gui.status_text, 48, 254, w - 48, 286);
        }
        GuiPage::Done(msg) => {
            draw_text_wrap(mem_dc, msg, 102, 258, w - 60, 340);
            SelectObject(mem_dc, f_btn.into());
            let _ = SetTextColor(mem_dc, COLORREF(0x00FFFFFF));
            let primary = if gui.mode == GuiMode::Uninstall { "Close" } else { "Open Browso" };
            draw_text_center(mem_dc, primary, 48, 376, 232, 422);
        }
        GuiPage::Failed(err) => {
            draw_text_wrap(mem_dc, err, 102, 258, w - 60, 340);
            SelectObject(mem_dc, f_btn.into());
            let _ = SetTextColor(mem_dc, COLORREF(0x00FFFFFF));
            draw_text_center(mem_dc, "Close", 48, 376, 232, 422);
        }
    }

    let _ = SelectObject(mem_dc, old);
    let _ = DeleteObject(f_logo.into());
    let _ = DeleteObject(f_title.into());
    let _ = DeleteObject(f_body.into());
    let _ = DeleteObject(f_btn.into());

    let _ = BitBlt(hdc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
    let _ = SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(mem_dc);
}

unsafe fn make_font(height: i32, weight: i32) -> windows::Win32::Graphics::Gdi::HFONT {
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    CreateFontW(
        height, 0, 0, 0, weight, 0, 0, 0,
        FONT_CHARSET(0), FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0), FONT_QUALITY(5), 0,
        PCWSTR(face.as_ptr()),
    )
}

unsafe fn fill_circle(g: *mut GpGraphics, argb: u32, x: i32, y: i32, d: i32) {
    let mut b: *mut GpSolidFill = std::ptr::null_mut();
    if GdipCreateSolidFill(argb, &mut b).0 == 0 && !b.is_null() {
        let _ = GdipFillEllipseI(g, b as *mut GpBrush, x, y, d, d);
        let _ = GdipDeleteBrush(b as *mut GpBrush);
    }
}

unsafe fn fill_round_rect(g: *mut GpGraphics, argb: u32, x: i32, y: i32, w: i32, h: i32, r: i32) {
    let path = round_path(x, y, w, h, r);
    if !path.is_null() {
        let mut b: *mut GpSolidFill = std::ptr::null_mut();
        if GdipCreateSolidFill(argb, &mut b).0 == 0 && !b.is_null() {
            let _ = GdipFillPath(g, b as *mut GpBrush, path);
            let _ = GdipDeleteBrush(b as *mut GpBrush);
        }
        let _ = GdipDeletePath(path);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn fill_round_grad(g: *mut GpGraphics, c1: u32, c2: u32, x: i32, y: i32, w: i32, h: i32, r: i32) {
    let path = round_path(x, y, w, h, r);
    if !path.is_null() {
        let rc = windows::Win32::Graphics::GdiPlus::Rect { X: x, Y: y, Width: w.max(1), Height: h.max(1) };
        let mut grad: *mut GpLineGradient = std::ptr::null_mut();
        if GdipCreateLineBrushFromRectI(&rc, c1, c2, LinearGradientModeForwardDiagonal, WrapModeTileFlipX, &mut grad).0 == 0 && !grad.is_null() {
            let _ = GdipFillPath(g, grad as *mut GpBrush, path);
            let _ = GdipDeleteBrush(grad as *mut GpBrush);
        }
        let _ = GdipDeletePath(path);
    }
}

unsafe fn draw_round_border(g: *mut GpGraphics, argb: u32, x: i32, y: i32, w: i32, h: i32, r: i32) {
    let path = round_path(x, y, w, h, r);
    if !path.is_null() {
        let pen = make_pen(argb, 1.3);
        if !pen.is_null() {
            let _ = GdipDrawPath(g, pen, path);
            let _ = GdipDeletePen(pen);
        }
        let _ = GdipDeletePath(path);
    }
}

unsafe fn round_path(x: i32, y: i32, w: i32, h: i32, radius: i32) -> *mut GpPath {
    let r = radius.min(w / 2).min(h / 2).max(1);
    let d = r * 2;
    let mut path: *mut GpPath = std::ptr::null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path).0 != 0 {
        return std::ptr::null_mut();
    }
    let _ = GdipAddPathArcI(path, x, y, d, d, 180.0, 90.0);
    let _ = GdipAddPathArcI(path, x + w - d, y, d, d, 270.0, 90.0);
    let _ = GdipAddPathArcI(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    let _ = GdipAddPathArcI(path, x, y + h - d, d, d, 90.0, 90.0);
    let _ = GdipClosePathFigure(path);
    path
}

unsafe fn make_pen(argb: u32, width: f32) -> *mut GpPen {
    let mut p: *mut GpPen = std::ptr::null_mut();
    if GdipCreatePen1(argb, width, UnitPixel, &mut p).0 == 0 && !p.is_null() {
        let _ = GdipSetPenStartCap(p, LineCapRound);
        let _ = GdipSetPenEndCap(p, LineCapRound);
        let _ = GdipSetPenLineJoin(p, LineJoinRound);
        p
    } else {
        std::ptr::null_mut()
    }
}

unsafe fn draw_x_icon(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32, r: i32) {
    let p = make_pen(argb, 1.7);
    if !p.is_null() {
        let _ = GdipDrawLineI(g, p, cx - r, cy - r, cx + r, cy + r);
        let _ = GdipDrawLineI(g, p, cx + r, cy - r, cx - r, cy + r);
        let _ = GdipDeletePen(p);
    }
}

unsafe fn draw_check(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
    let p = make_pen(argb, 2.0);
    if !p.is_null() {
        let _ = GdipDrawLineI(g, p, cx - 4, cy, cx - 1, cy + 4);
        let _ = GdipDrawLineI(g, p, cx - 1, cy + 4, cx + 5, cy - 4);
        let _ = GdipDeletePen(p);
    }
}

unsafe fn draw_check_lg(g: *mut GpGraphics, argb: u32, cx: i32, cy: i32) {
    let p = make_pen(argb, 2.6);
    if !p.is_null() {
        let _ = GdipDrawLineI(g, p, cx - 8, cy, cx - 2, cy + 7);
        let _ = GdipDrawLineI(g, p, cx - 2, cy + 7, cx + 9, cy - 7);
        let _ = GdipDeletePen(p);
    }
}

unsafe fn draw_text_left(hdc: HDC, text: &str, l: i32, t: i32, r: i32, b: i32) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut rc = RECT { left: l, top: t, right: r, bottom: b };
    let _ = DrawTextW(hdc, &mut wide, &mut rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
}

unsafe fn draw_text_wrap(hdc: HDC, text: &str, l: i32, t: i32, r: i32, b: i32) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut rc = RECT { left: l, top: t, right: r, bottom: b };
    let _ = DrawTextW(hdc, &mut wide, &mut rc, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
}

unsafe fn draw_text_center(hdc: HDC, text: &str, l: i32, t: i32, r: i32, b: i32) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut rc = RECT { left: l, top: t, right: r, bottom: b };
    let _ = DrawTextW(hdc, &mut wide, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
}

pub fn run_gui(
    mode: GuiMode,
    install_dir: PathBuf,
    explicit_source: Option<PathBuf>,
    no_registry: bool,
) -> Result<String, String> {
    let mut gdip_token = 0usize;
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    unsafe {
        let _ = GdiplusStartup(&mut gdip_token, &input, std::ptr::null_mut());
    }

    let (tx, rx) = channel();
    let default_opt = mode != GuiMode::Uninstall;
    TL_GUI.with(|c| {
        *c.borrow_mut() = Some(SetupGui {
            mode,
            page: GuiPage::Ready,
            install_dir,
            explicit_source,
            no_registry,
            opt_checked: default_opt,
            hover: Hit::None,
            tracking_leave: false,
            started_at: Instant::now(),
            progress_goal: 0.0,
            progress_shown: 0.0,
            status_text: String::new(),
            rx,
            tx,
            exit_ok: true,
        });
    });

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("BrowsoSetupGuiClass");
        // MAKEINTRESOURCEW(1): Win32 integer icon resource ID, must stay 1 (not dangling::<u16>() which is 2).
        #[allow(clippy::manual_dangling_ptr)]
        let app_icon = LoadIconW(Some(hinst.into()), PCWSTR(1 as *const u16)).unwrap_or_default();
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

        let sx = (GetSystemMetrics(SM_CXSCREEN) - WIN_W) / 2;
        let sy = (GetSystemMetrics(SM_CYSCREEN) - WIN_H) / 2;
        let title = HSTRING::from(if mode == GuiMode::Uninstall {
            "Uninstall Browso"
        } else {
            "Browso Setup"
        });
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class_name,
            &title,
            WS_POPUP | WS_VISIBLE,
            sx.max(0),
            sy.max(0),
            WIN_W,
            WIN_H,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .map_err(|e| format!("failed to create setup window: {e}"))?;

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetTimer(Some(hwnd), TIMER_ANIM_ID, TIMER_ANIM_MS, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if gdip_token != 0 {
            GdiplusShutdown(gdip_token);
        }
    }

    let ok = TL_GUI.with(|c| {
        c.borrow_mut().take().map(|g| g.exit_ok).unwrap_or(true)
    });
    if ok {
        Ok("Setup finished.".into())
    } else {
        Err("Setup failed.".into())
    }
}
