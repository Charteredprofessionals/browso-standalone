//! Native Win32/GDI+ EPUB reader with text rendering and navigation.
//! Provides fast, theme-synchronized e-book reading experience.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::cell::RefCell;
use std::time::{SystemTime, UNIX_EPOCH};

use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::engine::epub_parser::{EpubBook, TocEntry, TextRun};
use crate::ui::chrome::RectI;
use crate::ui::theme::ThemePalette;

const EPUB_CLASS_NAME: &str = "BrowsoNativeEpubClass";

pub struct NativeEpubReader {
    hwnd: HWND,
    state: Rc<RefCell<EpubState>>,
}

struct EpubState {
    palette: ThemePalette,
    book: Option<EpubBook>,
    
    // Reading position
    current_spine_index: usize,
    current_page: usize,
    total_pages: usize,
    
    // Rendering settings
    font_size: i32,
    font_family: String,
    line_spacing: f32,
    margin: i32,
    
    // UI state
    sidebar_visible: bool,
    sidebar_width: i32,
    content_rect: RectI,
    sidebar_rect: RectI,
    nav_rect: RectI,
    
    // Navigation
    bookmarks: Vec<EpubBookmark>,
    hovered_control: Option<EpubControl>,
    
    // Layout
    width: i32,
    height: i32,
    
    // Paginated content cache
    current_pages: Vec<PageContent>,
}

#[derive(Debug, Clone)]
pub struct EpubBookmark {
    pub spine_index: usize,
    pub page: usize,
    pub timestamp: u64,
    pub note: String,
}

#[derive(Debug, Clone)]
struct PageContent {
    runs: Vec<RenderedRun>,
    page_number: usize,
}

#[derive(Debug, Clone)]
struct RenderedRun {
    text: String,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    bold: bool,
    italic: bool,
    level: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EpubControl {
    PrevPage,
    NextPage,
    ToggleSidebar,
    TocItem(usize),
    Bookmark(usize),
    IncreaseFontSize,
    DecreaseFontSize,
}

impl NativeEpubReader {
    /// Create a new native EPUB reader window.
    pub fn create(parent_hwnd: HWND, palette: ThemePalette, width: i32, height: i32) -> Result<Self, String> {
        unsafe {
            // Register window class
            Self::register_window_class()?;

            // Create child window
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                HSTRING::from(EPUB_CLASS_NAME).as_wide(),
                HSTRING::from("Browso EPUB Reader").as_wide(),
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
            .map_err(|e| format!("Failed to create EPUB reader window: {e}"))?;

            let state = Rc::new(RefCell::new(EpubState {
                palette,
                book: None,
                current_spine_index: 0,
                current_page: 0,
                total_pages: 0,
                font_size: 16,
                font_family: "Georgia".to_string(),
                line_spacing: 1.6,
                margin: 60,
                sidebar_visible: false,
                sidebar_width: 250,
                content_rect: RectI::default(),
                sidebar_rect: RectI::default(),
                nav_rect: RectI::default(),
                bookmarks: Vec::new(),
                hovered_control: None,
                width,
                height,
                current_pages: Vec::new(),
            }));

            // Store state pointer in window user data
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&state) as isize);

            Ok(Self { hwnd, state })
        }
    }

    unsafe fn register_window_class() -> Result<(), String> {
        let class_name = HSTRING::from(EPUB_CLASS_NAME);
        let hinstance = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW failed: {e}"))?;

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(Self::wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).ok(),
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as isize),
            lpszClassName: class_name.as_wide(),
            ..Default::default()
        };

        if RegisterClassExW(&wc) == 0 {
            let err = windows::Win32::Foundation::GetLastError();
            if err.0 != 1410 {
                return Err(format!("RegisterClassExW failed: {err:?}"));
            }
        }

        Ok(())
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<EpubState>;
        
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
            WM_KEYDOWN => {
                let vk_code = wparam.0 as u16;
                Self::handle_key(&state_rc, vk_code);
                InvalidateRect(Some(hwnd), None, false);
                std::mem::forget(state_rc);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
                if delta > 0 {
                    Self::prev_page(&state_rc);
                } else {
                    Self::next_page(&state_rc);
                }
                InvalidateRect(Some(hwnd), None, false);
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

    unsafe fn paint(hdc: HDC, state_rc: &Rc<RefCell<EpubState>>) {
        let state = state_rc.borrow();
        
        // Create memory DC for double buffering
        let mem_dc = CreateCompatibleDC(Some(hdc));
        let bitmap = CreateCompatibleBitmap(hdc, state.width, state.height);
        SelectObject(mem_dc, bitmap);

        // Clear background with theme color
        let bg_brush = CreateSolidBrush(COLORREF(Self::argb_to_colorref(state.palette.strip_argb)));
        let rect = RECT {
            left: 0,
            top: 0,
            right: state.width,
            bottom: state.height,
        };
        FillRect(mem_dc, &rect, bg_brush);
        DeleteObject(bg_brush);

        // Draw sidebar if visible
        if state.sidebar_visible {
            Self::draw_sidebar(mem_dc, &state);
        }

        // Draw main content
        Self::draw_content(mem_dc, &state);

        // Draw navigation bar
        Self::draw_navigation(mem_dc, &state);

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

    unsafe fn draw_sidebar(hdc: HDC, state: &EpubState) {
        let rect = &state.sidebar_rect;
        
        // Sidebar background
        let sidebar_brush = CreateSolidBrush(COLORREF(Self::argb_to_colorref(state.palette.toolbar_argb)));
        let sidebar_rect = RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        FillRect(hdc, &sidebar_rect, sidebar_brush);
        DeleteObject(sidebar_brush);

        // Draw "Table of Contents" header
        Self::draw_text(hdc, rect.left + 10, rect.top + 10, "TABLE OF CONTENTS", state.palette.muted_colorref, 12, true);

        // Draw TOC entries
        if let Some(book) = &state.book {
            let mut y = rect.top + 40;
            for (i, entry) in book.toc.iter().take(20).enumerate() {
                let indent = entry.level * 15;
                let text = format!("{}", entry.label);
                Self::draw_text(
                    hdc,
                    rect.left + 10 + indent as i32,
                    y,
                    &text,
                    state.palette.text_colorref,
                    13,
                    false,
                );
                y += 25;

                if y > rect.bottom - 150 {
                    break;
                }
            }

            // Bookmarks section
            y = rect.bottom - 140;
            Self::draw_text(hdc, rect.left + 10, y, "BOOKMARKS", state.palette.muted_colorref, 12, true);
            y += 30;

            for bookmark in state.bookmarks.iter().take(3) {
                let text = format!("Page {}", bookmark.page + 1);
                Self::draw_text(hdc, rect.left + 20, y, &text, state.palette.text_colorref, 13, false);
                y += 25;
            }
        }
    }

    unsafe fn draw_content(hdc: HDC, state: &EpubState) {
        let rect = &state.content_rect;
        
        if let Some(book) = &state.book {
            if state.current_spine_index >= book.spine.len() {
                return;
            }

            // Get current spine item
            let spine_item = &book.spine[state.current_spine_index];
            
            // Load content (in real implementation, this would be cached)
            // For now, we'll just display a placeholder
            
            let title = format!("{}", book.metadata.title);
            let author = format!("by {}", book.metadata.author);
            
            // Draw book title
            Self::draw_text(
                hdc,
                rect.left + state.margin,
                rect.top + 20,
                &title,
                state.palette.text_colorref,
                24,
                true,
            );

            // Draw author
            Self::draw_text(
                hdc,
                rect.left + state.margin,
                rect.top + 60,
                &author,
                state.palette.muted_colorref,
                16,
                false,
            );

            // Draw chapter/page content
            let content_y = rect.top + 120;
            let content_text = format!(
                "Page {} of chapter {}\n\nContent would be rendered here with proper text layout...",
                state.current_page + 1,
                state.current_spine_index + 1
            );

            Self::draw_text_wrapped(
                hdc,
                rect.left + state.margin,
                content_y,
                rect.right - state.margin,
                rect.bottom - 100,
                &content_text,
                state.palette.text_colorref,
                state.font_size,
            );
        } else {
            // No book loaded
            let msg = "No EPUB loaded. Open an EPUB file to begin reading.";
            Self::draw_text_centered(
                hdc,
                rect.left + rect.width() / 2,
                rect.top + rect.height() / 2,
                msg,
                state.palette.muted_colorref,
                16,
            );
        }
    }

    unsafe fn draw_navigation(hdc: HDC, state: &EpubState) {
        let rect = &state.nav_rect;
        
        // Navigation bar background
        let nav_brush = CreateSolidBrush(COLORREF(Self::argb_to_colorref(state.palette.toolbar_argb)));
        let nav_rect = RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        FillRect(hdc, &nav_rect, nav_brush);
        DeleteObject(nav_brush);

        // Previous button
        Self::draw_button(hdc, rect.left + 20, rect.top + 10, 80, 30, "◀ Prev", state);

        // Page indicator
        let page_text = if state.total_pages > 0 {
            format!("Page {} of {}", state.current_page + 1, state.total_pages)
        } else {
            "Page 1 of 1".to_string()
        };
        Self::draw_text_centered(
            hdc,
            rect.left + rect.width() / 2,
            rect.top + 15,
            &page_text,
            state.palette.text_colorref,
            14,
        );

        // Next button
        Self::draw_button(
            hdc,
            rect.right - 100,
            rect.top + 10,
            80,
            30,
            "Next ▶",
            state,
        );
    }

    unsafe fn draw_button(hdc: HDC, x: i32, y: i32, w: i32, h: i32, label: &str, state: &EpubState) {
        // Button border
        let border_pen = CreatePen(PS_SOLID, 1, COLORREF(Self::argb_to_colorref(state.palette.pill_border_argb)));
        let old_pen = SelectObject(hdc, border_pen);

        let _ = Rectangle(hdc, x, y, x + w, y + h);

        SelectObject(hdc, old_pen);
        DeleteObject(border_pen);

        // Button label
        Self::draw_text_centered(hdc, x + w / 2, y + h / 2 - 7, label, state.palette.text_colorref, 13);
    }

    unsafe fn draw_text(hdc: HDC, x: i32, y: i32, text: &str, color: u32, size: i32, bold: bool) {
        let font_weight = if bold { FW_BOLD.0 } else { FW_NORMAL.0 };
        let font_name: Vec<u16> = "Georgia\0".encode_utf16().collect();
        
        let hfont = CreateFontW(
            -size,
            0,
            0,
            0,
            font_weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            windows::core::PCWSTR(font_name.as_ptr()),
        );

        let old_font = SelectObject(hdc, hfont);
        SetTextColor(hdc, COLORREF(color));
        SetBkMode(hdc, TRANSPARENT);

        let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        TextOutW(hdc, x, y, &text_w[..text_w.len() - 1]);

        SelectObject(hdc, old_font);
        DeleteObject(hfont);
    }

    unsafe fn draw_text_wrapped(
        hdc: HDC,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        text: &str,
        color: u32,
        size: i32,
    ) {
        let font_name: Vec<u16> = "Georgia\0".encode_utf16().collect();
        let hfont = CreateFontW(
            -size,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            windows::core::PCWSTR(font_name.as_ptr()),
        );

        let old_font = SelectObject(hdc, hfont);
        SetTextColor(hdc, COLORREF(color));
        SetBkMode(hdc, TRANSPARENT);

        let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let mut rect = RECT {
            left,
            top,
            right,
            bottom,
        };
        
        DrawTextW(hdc, &text_w[..text_w.len() - 1], &mut rect, DT_LEFT | DT_WORDBREAK);

        SelectObject(hdc, old_font);
        DeleteObject(hfont);
    }

    unsafe fn draw_text_centered(hdc: HDC, x: i32, y: i32, text: &str, color: u32, size: i32) {
        let font_name: Vec<u16> = "Georgia\0".encode_utf16().collect();
        let hfont = CreateFontW(
            -size,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            windows::core::PCWSTR(font_name.as_ptr()),
        );

        let old_font = SelectObject(hdc, hfont);
        SetTextColor(hdc, COLORREF(color));
        SetBkMode(hdc, TRANSPARENT);
        SetTextAlign(hdc, TA_CENTER);

        let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        TextOutW(hdc, x, y, &text_w[..text_w.len() - 1]);

        SetTextAlign(hdc, TA_LEFT);
        SelectObject(hdc, old_font);
        DeleteObject(hfont);
    }

    fn recalculate_layout(state_rc: &Rc<RefCell<EpubState>>) {
        let mut state = state_rc.borrow_mut();
        
        let nav_height = 50;
        let sidebar_width = if state.sidebar_visible { state.sidebar_width } else { 0 };

        // Content area
        state.content_rect = RectI {
            left: sidebar_width,
            top: 0,
            right: state.width,
            bottom: state.height - nav_height,
        };

        // Sidebar
        if state.sidebar_visible {
            state.sidebar_rect = RectI {
                left: 0,
                top: 0,
                right: sidebar_width,
                bottom: state.height - nav_height,
            };
        } else {
            state.sidebar_rect = RectI::default();
        }

        // Navigation bar
        state.nav_rect = RectI {
            left: 0,
            top: state.height - nav_height,
            right: state.width,
            bottom: state.height,
        };
    }

    fn handle_click(state_rc: &Rc<RefCell<EpubState>>, x: i32, y: i32) {
        let state = state_rc.borrow();
        
        // Check navigation buttons
        if state.nav_rect.contains(x, y) {
            let prev_btn = RectI {
                left: state.nav_rect.left + 20,
                top: state.nav_rect.top + 10,
                right: state.nav_rect.left + 100,
                bottom: state.nav_rect.top + 40,
            };
            
            let next_btn = RectI {
                left: state.nav_rect.right - 100,
                top: state.nav_rect.top + 10,
                right: state.nav_rect.right - 20,
                bottom: state.nav_rect.top + 40,
            };

            if prev_btn.contains(x, y) {
                drop(state);
                Self::prev_page(state_rc);
            } else if next_btn.contains(x, y) {
                drop(state);
                Self::next_page(state_rc);
            }
        }
    }

    fn handle_key(state_rc: &Rc<RefCell<EpubState>>, vk_code: u16) {
        match vk_code as u8 {
            VK_RIGHT.0 as u8 | VK_SPACE.0 as u8 | VK_NEXT.0 as u8 => {
                Self::next_page(state_rc);
            }
            VK_LEFT.0 as u8 | VK_PRIOR.0 as u8 => {
                Self::prev_page(state_rc);
            }
            VK_HOME.0 as u8 => {
                Self::goto_page(state_rc, 0);
            }
            b'D' | b'd' => {
                let mut state = state_rc.borrow_mut();
                state.sidebar_visible = !state.sidebar_visible;
                Self::recalculate_layout(&Rc::new(RefCell::new(state.clone())));
            }
            _ => {}
        }
    }

    fn next_page(state_rc: &Rc<RefCell<EpubState>>) {
        let mut state = state_rc.borrow_mut();
        
        if state.current_page + 1 < state.total_pages {
            state.current_page += 1;
        } else if let Some(book) = &state.book {
            if state.current_spine_index + 1 < book.spine.len() {
                state.current_spine_index += 1;
                state.current_page = 0;
                // Recalculate pages for new spine item
                state.total_pages = 10; // Placeholder
            }
        }
    }

    fn prev_page(state_rc: &Rc<RefCell<EpubState>>) {
        let mut state = state_rc.borrow_mut();
        
        if state.current_page > 0 {
            state.current_page -= 1;
        } else if state.current_spine_index > 0 {
            state.current_spine_index -= 1;
            state.total_pages = 10; // Placeholder
            state.current_page = state.total_pages - 1;
        }
    }

    fn goto_page(state_rc: &Rc<RefCell<EpubState>>, page: usize) {
        let mut state = state_rc.borrow_mut();
        state.current_page = page.min(state.total_pages.saturating_sub(1));
    }

    fn argb_to_colorref(argb: u32) -> u32 {
        let r = (argb >> 16) & 0xFF;
        let g = (argb >> 8) & 0xFF;
        let b = argb & 0xFF;
        b << 16 | g << 8 | r
    }

    /// Load an EPUB file for reading.
    pub fn load_epub(&mut self, path: &Path) -> Result<(), String> {
        let book = EpubBook::from_path(path)?;
        
        let mut state = self.state.borrow_mut();
        state.book = Some(book);
        state.current_spine_index = 0;
        state.current_page = 0;
        state.total_pages = 10; // Placeholder - would be calculated during pagination
        
        Self::recalculate_layout(&self.state);
        
        unsafe {
            InvalidateRect(Some(self.hwnd), None, false);
        }
        
        Ok(())
    }

    /// Update theme colors.
    pub fn update_theme(&mut self, palette: ThemePalette) {
        self.state.borrow_mut().palette = palette;
        unsafe {
            InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Navigate to next page.
    pub fn next_page(&mut self) {
        Self::next_page(&self.state);
        unsafe {
            InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Navigate to previous page.
    pub fn prev_page(&mut self) {
        Self::prev_page(&self.state);
        unsafe {
            InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Toggle sidebar visibility.
    pub fn toggle_sidebar(&mut self) {
        {
            let mut state = self.state.borrow_mut();
            state.sidebar_visible = !state.sidebar_visible;
        }
        Self::recalculate_layout(&self.state);
        unsafe {
            InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Add or remove a bookmark at current position.
    pub fn toggle_bookmark(&mut self) {
        let mut state = self.state.borrow_mut();
        
        let bookmark = EpubBookmark {
            spine_index: state.current_spine_index,
            page: state.current_page,
            timestamp: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            note: String::new(),
        };

        // Check if bookmark exists
        if let Some(pos) = state.bookmarks.iter().position(|b| {
            b.spine_index == bookmark.spine_index && b.page == bookmark.page
        }) {
            state.bookmarks.remove(pos);
        } else {
            state.bookmarks.push(bookmark);
        }

        drop(state);
        unsafe {
            InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Increase font size.
    pub fn increase_font_size(&mut self) {
        let mut state = self.state.borrow_mut();
        state.font_size = (state.font_size + 2).min(32);
        drop(state);
        unsafe {
            InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Decrease font size.
    pub fn decrease_font_size(&mut self) {
        let mut state = self.state.borrow_mut();
        state.font_size = (state.font_size - 2).max(10);
        drop(state);
        unsafe {
            InvalidateRect(Some(self.hwnd), None, false);
        }
    }
}
