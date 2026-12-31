//! Native Win32/GDI+ media player with Media Foundation backend.
//! Provides hardware-accelerated video playback with compact, modern UI.

use std::path::PathBuf;
use std::rc::Rc;
use std::cell::RefCell;

use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::engine::media_foundation::{MediaEngine, PlaybackState};
use crate::state::commands::DeferredUiAction;
use crate::ui::chrome::RectI;
use crate::ui::theme::ThemePalette;

const PLAYER_CLASS_NAME: &str = "BrowsoNativePlayerClass";
const TIMER_UPDATE_ID: usize = 1;
const TIMER_UPDATE_MS: u32 = 100;

pub struct NativePlayer {
    hwnd: HWND,
    engine: MediaEngine,
    state: Rc<RefCell<PlayerState>>,
}

struct PlayerState {
    palette: ThemePalette,
    playlist: Vec<MediaItem>,
    current_index: usize,
    
    // Playback state
    duration: f64,
    position: f64,
    volume: f32,
    muted: bool,
    playback_rate: f32,
    seeking: bool,
    
    // UI state
    viewport_rect: RectI,
    controls_rect: RectI,
    playlist_rect: RectI,
    progress_rect: RectI,
    
    hovered_control: Option<PlayerControl>,
    show_playlist: bool,
    show_settings: bool,
    
    // Layout
    width: i32,
    height: i32,
}

#[derive(Debug, Clone)]
pub struct MediaItem {
    pub path: PathBuf,
    pub title: String,
    pub duration: f64,
    pub played: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlayerControl {
    PlayPause,
    Previous,
    Next,
    Volume,
    Progress,
    Mute,
    Fullscreen,
    PictureInPicture,
    Settings,
    ClosedCaptions,
    PlaybackRate,
    PlaylistItem(usize),
}

impl NativePlayer {
    /// Create a new native media player window.
    pub fn create(parent_hwnd: HWND, palette: ThemePalette, width: i32, height: i32) -> Result<Self, String> {
        unsafe {
            // Register window class
            Self::register_window_class()?;

            // Create child window
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                HSTRING::from(PLAYER_CLASS_NAME).as_wide(),
                HSTRING::from("Browso Media Player").as_wide(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                width,
                height,
                Some(parent_hwnd),
                None,
                GetModuleHandleW(None).ok(),
                None,
            )
            .map_err(|e| format!("Failed to create player window: {e}"))?;

            // Initialize Media Foundation engine
            let engine = MediaEngine::new(hwnd, width as u32, height as u32)?;

            let state = Rc::new(RefCell::new(PlayerState {
                palette,
                playlist: Vec::new(),
                current_index: 0,
                duration: 0.0,
                position: 0.0,
                volume: 0.7,
                muted: false,
                playback_rate: 1.0,
                seeking: false,
                viewport_rect: RectI::default(),
                controls_rect: RectI::default(),
                playlist_rect: RectI::default(),
                progress_rect: RectI::default(),
                hovered_control: None,
                show_playlist: true,
                show_settings: false,
                width,
                height,
            }));

            // Store state pointer in window user data
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&state) as isize);

            // Start update timer
            SetTimer(hwnd, TIMER_UPDATE_ID, TIMER_UPDATE_MS, None);

            Ok(Self {
                hwnd,
                engine,
                state,
            })
        }
    }

    unsafe fn register_window_class() -> Result<(), String> {
        let class_name = HSTRING::from(PLAYER_CLASS_NAME);
        let hinstance = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW failed: {e}"))?;

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(Self::wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).ok(),
            lpszClassName: class_name.as_wide(),
            ..Default::default()
        };

        if RegisterClassExW(&wc) == 0 {
            let err = windows::Win32::Foundation::GetLastError();
            if err.0 != 1410 { // ERROR_CLASS_ALREADY_EXISTS
                return Err(format!("RegisterClassExW failed: {err:?}"));
            }
        }

        Ok(())
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<PlayerState>;
        
        if state_ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }

        let state_rc = Rc::from_raw(state_ptr);
        let result = match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                
                Self::paint(hdc, &state_rc);
                
                EndPaint(hwnd, &ps);
                std::mem::forget(state_rc);
                LRESULT(0)
            }
            WM_SIZE => {
                let width = (lparam.0 & 0xFFFF) as i32;
                let height = ((lparam.0 >> 16) & 0xFFFF) as i32;
                
                state_rc.borrow_mut().width = width;
                state_rc.borrow_mut().height = height;
                Self::recalculate_layout(&state_rc);
                
                InvalidateRect(Some(hwnd), None, false);
                std::mem::forget(state_rc);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                
                Self::handle_click(&state_rc, x, y);
                InvalidateRect(Some(hwnd), None, false);
                std::mem::forget(state_rc);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                
                Self::handle_mouse_move(&state_rc, x, y);
                InvalidateRect(Some(hwnd), None, false);
                std::mem::forget(state_rc);
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let vk_code = wparam.0 as u16;
                Self::handle_key(&state_rc, vk_code);
                InvalidateRect(Some(hwnd), None, false);
                std::mem::forget(state_rc);
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == TIMER_UPDATE_ID {
                    // Update will happen in main loop
                }
                std::mem::forget(state_rc);
                LRESULT(0)
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER_UPDATE_ID);
                std::mem::forget(state_rc);
                LRESULT(0)
            }
            _ => {
                std::mem::forget(state_rc);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        };

        result
    }

    unsafe fn paint(hdc: HDC, state_rc: &Rc<RefCell<PlayerState>>) {
        let state = state_rc.borrow();
        
        // Create memory DC for double buffering
        let mem_dc = CreateCompatibleDC(Some(hdc));
        let bitmap = CreateCompatibleBitmap(hdc, state.width, state.height);
        SelectObject(mem_dc, bitmap);

        // Clear background
        let bg_brush = CreateSolidBrush(COLORREF(Self::argb_to_colorref(state.palette.strip_argb)));
        let rect = RECT {
            left: 0,
            top: 0,
            right: state.width,
            bottom: state.height,
        };
        FillRect(mem_dc, &rect, bg_brush);
        DeleteObject(bg_brush);

        // Note: Video rendering happens in Media Foundation's swap chain
        // We only draw UI overlays here

        // Draw progress bar
        Self::draw_progress_bar(mem_dc, &state);

        // Draw controls
        Self::draw_controls(mem_dc, &state);

        // Draw playlist if visible
        if state.show_playlist {
            Self::draw_playlist(mem_dc, &state);
        }

        // Blit to screen
        BitBlt(
            hdc,
            0,
            0,
            state.width,
            state.height,
            mem_dc,
            0,
            0,
            windows::Win32::Graphics::Gdi::SRCCOPY,
        );

        // Cleanup
        DeleteDC(mem_dc);
        DeleteObject(bitmap);
    }

    unsafe fn draw_progress_bar(hdc: HDC, state: &PlayerState) {
        let rect = &state.progress_rect;
        if rect.width() == 0 {
            return;
        }

        // Background track
        let track_brush = CreateSolidBrush(COLORREF(0x30FFFFFF));
        let track_rect = RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        FillRect(hdc, &track_rect, track_brush);
        DeleteObject(track_brush);

        // Progress fill
        if state.duration > 0.0 {
            let progress = (state.position / state.duration).min(1.0).max(0.0);
            let fill_width = (rect.width() as f64 * progress) as i32;

            let fill_brush = CreateSolidBrush(COLORREF(Self::argb_to_colorref(state.palette.accent.argb)));
            let fill_rect = RECT {
                left: rect.left,
                top: rect.top,
                right: rect.left + fill_width,
                bottom: rect.bottom,
            };
            FillRect(hdc, &fill_rect, fill_brush);
            DeleteObject(fill_brush);
        }
    }

    unsafe fn draw_controls(hdc: HDC, state: &PlayerState) {
        let rect = &state.controls_rect;
        if rect.width() == 0 {
            return;
        }

        // Control bar background
        let bg_brush = CreateSolidBrush(COLORREF(Self::argb_to_colorref(state.palette.toolbar_argb)));
        let bg_rect = RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        FillRect(hdc, &bg_rect, bg_brush);
        DeleteObject(bg_brush);

        // Draw buttons (simplified - real implementation would use GDI+ for vector icons)
        let button_y = rect.top + 10;
        let button_size = 32;
        
        // Previous button
        Self::draw_button(hdc, rect.left + 20, button_y, button_size, "◀", state);
        
        // Play/Pause button
        let play_icon = if state.seeking { "▶" } else { "⏸" };
        Self::draw_button(hdc, rect.left + 60, button_y, button_size, play_icon, state);
        
        // Next button
        Self::draw_button(hdc, rect.left + 100, button_y, button_size, "▶", state);

        // Time display
        let time_text = format!(
            "{} / {}",
            Self::format_time(state.position),
            Self::format_time(state.duration)
        );
        Self::draw_text(hdc, rect.left + 150, button_y + 8, &time_text, state.palette.text_colorref);

        // Volume control (right side)
        let vol_x = rect.right - 120;
        Self::draw_button(hdc, vol_x, button_y, button_size, "🔊", state);

        // Playback rate display
        let rate_text = format!("{:.2}x", state.playback_rate);
        Self::draw_text(hdc, rect.right - 50, button_y + 8, &rate_text, state.palette.text_colorref);
    }

    unsafe fn draw_playlist(hdc: HDC, state: &PlayerState) {
        let rect = &state.playlist_rect;
        if rect.width() == 0 {
            return;
        }

        // Playlist background
        let bg_brush = CreateSolidBrush(COLORREF(Self::argb_to_colorref(state.palette.toolbar_argb)));
        let bg_rect = RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        FillRect(hdc, &bg_rect, bg_brush);
        DeleteObject(bg_brush);

        // Header
        Self::draw_text(hdc, rect.left + 10, rect.top + 10, "Playlist", state.palette.text_colorref);

        // Items
        let mut y = rect.top + 40;
        for (i, item) in state.playlist.iter().enumerate() {
            let is_current = i == state.current_index;
            let text_color = if is_current {
                state.palette.text_colorref
            } else {
                state.palette.muted_colorref
            };

            let marker = if is_current { "▶" } else if item.played { "✓" } else { " " };
            let line = format!("{} {}. {}", marker, i + 1, item.title);
            
            Self::draw_text(hdc, rect.left + 10, y, &line, text_color);
            y += 25;

            if y > rect.bottom - 10 {
                break;
            }
        }
    }

    unsafe fn draw_button(hdc: HDC, x: i32, y: i32, size: i32, label: &str, state: &PlayerState) {
        // Simple button with border
        let border_pen = CreatePen(PS_SOLID, 1, COLORREF(Self::argb_to_colorref(state.palette.pill_border_argb)));
        let old_pen = SelectObject(hdc, border_pen);

        let _ = Rectangle(hdc, x, y, x + size, y + size);

        SelectObject(hdc, old_pen);
        DeleteObject(border_pen);

        // Draw label
        Self::draw_text(hdc, x + 8, y + 8, label, state.palette.text_colorref);
    }

    unsafe fn draw_text(hdc: HDC, x: i32, y: i32, text: &str, color: u32) {
        SetTextColor(hdc, COLORREF(color));
        SetBkMode(hdc, TRANSPARENT);

        let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        TextOutW(hdc, x, y, &text_w[..text_w.len() - 1]);
    }

    fn recalculate_layout(state_rc: &Rc<RefCell<PlayerState>>) {
        let mut state = state_rc.borrow_mut();
        
        let controls_height = 60;
        let progress_height = 4;
        let playlist_width = if state.show_playlist { 300 } else { 0 };

        // Viewport (video area)
        state.viewport_rect = RectI {
            left: 0,
            top: 0,
            right: state.width - playlist_width,
            bottom: state.height - controls_height - progress_height - 10,
        };

        // Progress bar
        state.progress_rect = RectI {
            left: 10,
            top: state.viewport_rect.bottom + 5,
            right: state.width - playlist_width - 10,
            bottom: state.viewport_rect.bottom + 5 + progress_height,
        };

        // Controls
        state.controls_rect = RectI {
            left: 0,
            top: state.progress_rect.bottom + 5,
            right: state.width - playlist_width,
            bottom: state.height,
        };

        // Playlist
        if state.show_playlist {
            state.playlist_rect = RectI {
                left: state.width - playlist_width,
                top: 0,
                right: state.width,
                bottom: state.height,
            };
        } else {
            state.playlist_rect = RectI::default();
        }
    }

    fn handle_click(state_rc: &Rc<RefCell<PlayerState>>, x: i32, y: i32) {
        let state = state_rc.borrow();
        
        // Check progress bar click
        if state.progress_rect.contains(x, y) && state.duration > 0.0 {
            let progress = (x - state.progress_rect.left) as f64 / state.progress_rect.width() as f64;
            let new_position = (progress * state.duration).clamp(0.0, state.duration);
            drop(state);
            // Will seek in update loop
        }

        // Check control buttons
        // Simplified - real implementation would have proper hit testing
    }

    fn handle_mouse_move(state_rc: &Rc<RefCell<PlayerState>>, x: i32, y: i32) {
        let mut state = state_rc.borrow_mut();
        
        // Update hovered control for visual feedback
        state.hovered_control = None;
        
        if state.progress_rect.contains(x, y) {
            state.hovered_control = Some(PlayerControl::Progress);
        }
    }

    fn handle_key(state_rc: &Rc<RefCell<PlayerState>>, vk_code: u16) {
        // Handle keyboard shortcuts
        match vk_code as u8 {
            b' ' => {
                // Toggle play/pause
            }
            VK_LEFT.0 as u8 => {
                // Seek backward
            }
            VK_RIGHT.0 as u8 => {
                // Seek forward
            }
            _ => {}
        }
    }

    fn format_time(seconds: f64) -> String {
        let total_secs = seconds as i64;
        let hours = total_secs / 3600;
        let minutes = (total_secs % 3600) / 60;
        let secs = total_secs % 60;

        if hours > 0 {
            format!("{:02}:{:02}:{:02}", hours, minutes, secs)
        } else {
            format!("{:02}:{:02}", minutes, secs)
        }
    }

    fn argb_to_colorref(argb: u32) -> u32 {
        let r = (argb >> 16) & 0xFF;
        let g = (argb >> 8) & 0xFF;
        let b = argb & 0xFF;
        b << 16 | g << 8 | r
    }

    /// Load a playlist and start playing.
    pub fn load_playlist(&mut self, items: Vec<MediaItem>) {
        let mut state = self.state.borrow_mut();
        state.playlist = items;
        state.current_index = 0;
        drop(state);

        if !self.state.borrow().playlist.is_empty() {
            self.play_index(0);
        }
    }

    /// Play a specific playlist item.
    pub fn play_index(&mut self, index: usize) {
        let state = self.state.borrow();
        if index >= state.playlist.len() {
            return;
        }

        let item = &state.playlist[index];
        let path = item.path.clone();
        drop(state);

        if let Ok(()) = self.engine.load_file(&path) {
            let _ = self.engine.play();
            
            let mut state = self.state.borrow_mut();
            state.current_index = index;
            state.duration = self.engine.duration();
        }
    }

    /// Update player state (call this every frame).
    pub fn update(&mut self) {
        // Update position from engine
        let position = self.engine.position();
        let duration = self.engine.duration();
        
        let mut state = self.state.borrow_mut();
        state.position = position;
        state.duration = duration;

        // Check if playback ended
        if self.engine.is_ended() && state.current_index + 1 < state.playlist.len() {
            drop(state);
            self.play_index(self.state.borrow().current_index + 1);
        }

        // Render frame
        let _ = self.engine.render_frame();
    }

    /// Update theme colors.
    pub fn update_theme(&mut self, palette: ThemePalette) {
        self.state.borrow_mut().palette = palette;
        unsafe {
            InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Toggle play/pause.
    pub fn toggle_play_pause(&mut self) {
        match self.engine.state() {
            PlaybackState::Playing => {
                let _ = self.engine.pause();
            }
            PlaybackState::Paused | PlaybackState::Stopped => {
                let _ = self.engine.play();
            }
            _ => {}
        }
    }

    /// Play next item in playlist.
    pub fn next(&mut self) {
        let next_index = self.state.borrow().current_index + 1;
        self.play_index(next_index);
    }

    /// Play previous item in playlist.
    pub fn previous(&mut self) {
        let prev_index = self.state.borrow().current_index.saturating_sub(1);
        self.play_index(prev_index);
    }

    /// Seek to position in seconds.
    pub fn seek(&mut self, position: f64) {
        let _ = self.engine.seek(position);
    }

    /// Set volume (0.0 to 1.0).
    pub fn set_volume(&mut self, volume: f32) {
        let _ = self.engine.set_volume(volume);
        self.state.borrow_mut().volume = volume;
    }

    /// Toggle mute.
    pub fn toggle_mute(&mut self) {
        let muted = !self.engine.is_muted();
        let _ = self.engine.set_muted(muted);
        self.state.borrow_mut().muted = muted;
    }

    /// Set playback rate.
    pub fn set_playback_rate(&mut self, rate: f32) {
        let _ = self.engine.set_playback_rate(rate);
        self.state.borrow_mut().playback_rate = rate;
    }
}
